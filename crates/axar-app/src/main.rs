//! AXAR Gallery Desktop: arranque de la ventana.
//!
//! 1. Argumentos, carpeta de datos, registro a archivo y gancho de pánico (registro + diálogo).
//! 2. Instancia única por carpeta de datos (mutex con nombre; si ya hay una, se enfoca).
//! 3. Modo: demo (ImageKit falso) o real (credenciales del proveedor; si no hay, pantalla
//!    «Configurar acceso»).
//! 4. Ventana con glow (OpenGL); si no se puede crear el contexto, se reintenta con wgpu
//!    (DX12). `AXAR_RENDER=glow|wgpu` fuerza uno.
//! 5. Al cerrar: se guardan las preferencias y se espera al servicio (suelta el turno).

// En release, sin consola (subsistema «windows»); en debug se deja para ver los mensajes.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// el guion se lee mejor paso a paso; `Preparado` se crea una sola vez
#![allow(clippy::collapsible_match, clippy::large_enum_variant)]

use axar_app::actualizador::{ActualizacionSimulada, Actualizador, ActualizadorGithub, SinActualizador};
use axar_app::args::{self, ModoPedido};
use axar_app::credenciales::{self, AlmacenWindows, ProveedorCredenciales, SoloEntorno};
use axar_app::datos::{self, Carpeta, Preferencias, Ventana};
use axar_app::demo::{self, RelojDemo};
use axar_app::imagenes::{FuenteCdn, FuenteFalsa, FuenteImagenes};
use axar_app::registro_archivo::{self, RegistroArchivo};
use axar_app::servicio::{self, Arranque, Despertar, InfoApp, Servicio};
use axar_app::{sistema, NOMBRE_APP, VERSION};
use axar_imagekit::falso::{Fallo, ImagekitFalso};
use axar_imagekit::Almacen;
use axar_imagekit::Operacion;
use axar_sync::{ConfigGaleria, Identidad};
use axar_ui::eframe::{self, egui};
use axar_ui::geometria::Ancho;
use axar_ui::i18n::Idioma;
use axar_ui::modelo::{
    AccesoPendiente, DatosBorrador, Destino, Evento, Gravedad, Objetivo, Orden, Tipo,
};
use axar_ui::{conectar, AxarApp, EstadoBorrador, Seccion};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Código de salida que fija el guion automático (0 = bien).
static SALIDA: AtomicI32 = AtomicI32::new(0);

fn main() -> ExitCode {
    let a = match args::analizar(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(e) => {
            sistema::mensaje(NOMBRE_APP, &format!("{e}\n\n{}", args::AYUDA), true);
            return ExitCode::from(2);
        }
    };
    if a.ayuda {
        sistema::mensaje(NOMBRE_APP, args::AYUDA, false);
        return ExitCode::SUCCESS;
    }

    // --- carpeta de datos y registro ---
    let (raiz, personalizada) = match &a.datos {
        Some(d) => (d.clone(), true),
        None => match datos::carpeta_por_defecto() {
            Some(d) => (d, false),
            None => {
                sistema::mensaje(NOMBRE_APP, "No se encontró la carpeta de datos de la cuenta (%APPDATA%). Usa --datos <carpeta>.", true);
                return ExitCode::from(1);
            }
        },
    };
    let carpeta = match Carpeta::preparar(&raiz, personalizada) {
        Ok(c) => c,
        Err(e) => {
            sistema::mensaje(
                NOMBRE_APP,
                &format!("No se pudo crear la carpeta de datos ({e})."),
                true,
            );
            return ExitCode::from(1);
        }
    };
    let registro = RegistroArchivo::abrir(&carpeta.registro()).ok();
    if let Some(r) = &registro {
        registro_archivo::poner_global(r.clone());
    }
    instalar_gancho_panico();

    // --- instancia única (por carpeta de datos) ---
    // Tras guardar el acceso la app se reinicia sola: la copia nueva espera (hasta 8 s) a que la
    // anterior termine de cerrarse en vez de creer que ya hay otra abierta.
    let reinicio = std::env::var_os("AXAR_REINICIO").is_some();
    let mut intentos = 0;
    let toma = loop {
        let t = sistema::tomar_instancia(&nombre_mutex(&carpeta.raiz));
        if reinicio && matches!(t, Ok(None)) && intentos < 80 {
            intentos += 1;
            std::thread::sleep(std::time::Duration::from_millis(100));
            continue;
        }
        break t;
    };
    let _instancia = match toma {
        Ok(Some(i)) => Some(i),
        Ok(None) => {
            if let Some(r) = &registro {
                r.info(
                    "Ya había una ventana abierta con esta carpeta de datos: se le pasa el foco.",
                );
            }
            if !sistema::enfocar_ventana(NOMBRE_APP) {
                sistema::mensaje(NOMBRE_APP, "AXAR Gallery Desktop ya está abierto.", false);
            }
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            // sin mutex no se bloquea el arranque: se anota y se sigue
            if let Some(r) = &registro {
                r.aviso(&format!(
                    "No se pudo comprobar si ya había otra ventana abierta: {e}"
                ));
            }
            None
        }
    };

    let prefs = datos::cargar_preferencias(&carpeta.preferencias());
    if let (Some(p), Some(r)) = (&prefs.problema, &registro) {
        r.aviso(p);
    }
    let identidad =
        match datos::cargar_o_crear_identidad(&carpeta.instalacion(), a.nombre.as_deref()) {
            Ok(l) => {
                if let (Some(p), Some(r)) = (&l.problema, &registro) {
                    r.aviso(p);
                }
                l.valor
            }
            Err(e) => {
                if let Some(r) = &registro {
                    r.error(&format!(
                    "No se pudo guardar la identidad de la instalación ({e}); se usa una temporal."
                ));
                }
                Identidad::nueva("Instalación temporal")
            }
        };

    let guion = Guion::del_entorno();
    let renderizador = Arc::new(Mutex::new(String::from("(aún sin ventana)")));
    let info = |proveedor: &str| InfoApp {
        version: VERSION.into(),
        sistema: sistema::version_windows(),
        renderizador: renderizador.clone(),
        datos: carpeta.descripcion(),
        proveedor: proveedor.into(),
    };

    // --- modo ---
    let guardado = AlmacenWindows;
    let simular = a.simular_actualizacion;
    let preparado: Preparado = match a.modo {
        ModoPedido::Demo => Preparado::demo(
            info(guardado.nombre()),
            &identidad,
            simular,
            registro.clone(),
        ),
        ModoPedido::PorDefecto => match guardado.obtener() {
            Ok(c) => Preparado::real(c, info(guardado.nombre()), &identidad, registro.clone(), carpeta.raiz.clone()),
            Err(_) => Preparado::SinAcceso {
                acceso: AccesoPendiente {
                    formulario: true,
                    titulo: "Configurar acceso".into(),
                    explicacion: vec![
                        "Para administrar la galería hace falta conectar esta instalación con tu cuenta de ImageKit: la dirección y la clave privada.".into(),
                        "La clave se comprueba con ImageKit y se guarda cifrada en el Administrador de credenciales de Windows, con tu cuenta. No se muestra, no se copia, no se escribe en ningún archivo de la app y no viaja a ningún otro sitio.".into(),
                        "¿Solo quieres mirar cómo funciona? Usa el modo demo: trabaja con un ImageKit de mentira.".into(),
                    ],
                },
                info: info("ninguno"),
            },
        },
        ModoPedido::Real => {
            let entorno = SoloEntorno::del_proceso();
            match guardado
                .obtener()
                .or_else(|e1| entorno.obtener().map_err(|e2| (e1, e2)))
            {
                Ok(c) => Preparado::real(c, info(entorno.nombre()), &identidad, registro.clone(), carpeta.raiz.clone()),
                Err((e1, e2)) => {
                    let mut explicacion = vec!["Para administrar la galería real hace falta el acceso a ImageKit de esta instalación, y no hay ninguno configurado.".to_string()];
                    explicacion.extend(e1.faltan);
                    explicacion.push("Solo para pruebas manuales, el acceso también puede tomarse del entorno del proceso:".into());
                    explicacion.extend(e2.faltan);
                    explicacion.push("Mientras tanto, abre la app sin --real (o con --demo) para usar el modo demo con un ImageKit falso.".into());
                    Preparado::SinAcceso {
                        acceso: AccesoPendiente {
                            formulario: true,
                            titulo: "Configurar acceso".into(),
                            explicacion,
                        },
                        info: info("ninguno"),
                    }
                }
            }
        }
    };
    if let Some(r) = &registro {
        r.info(&format!(
            "Arranque: AXAR Gallery Desktop {VERSION}, {}, datos en {}, instalación {}….",
            sistema::version_windows(),
            carpeta.descripcion(),
            &identidad.id[..4]
        ));
    }

    // --- ventana ---
    let orden_render: Vec<eframe::Renderer> = match std::env::var("AXAR_RENDER").ok().as_deref() {
        Some("wgpu") => vec![eframe::Renderer::Wgpu],
        Some("glow") => vec![eframe::Renderer::Glow],
        _ => vec![eframe::Renderer::Glow, eframe::Renderer::Wgpu],
    };
    let compartido = Arc::new(Compartido {
        preparado: Mutex::new(Some(preparado)),
        servicio: Mutex::new(None),
        primer_fotograma: AtomicBool::new(false),
    });
    let mut resultado = Ok(());
    for (i, render) in orden_render.iter().enumerate() {
        let nombre = match render {
            eframe::Renderer::Glow => "glow (OpenGL)",
            _ => "wgpu (DX12)",
        };
        if *render == eframe::Renderer::Wgpu && std::env::var_os("WGPU_BACKEND").is_none() {
            // SAFETY: todavía no hay otros hilos que lean el entorno (el servicio arranca
            // dentro de la ventana y la ventana anterior, si la hubo, ya se cerró)
            unsafe { std::env::set_var("WGPU_BACKEND", "dx12") };
        }
        *renderizador.lock().unwrap_or_else(|e| e.into_inner()) = nombre.to_string();
        resultado = abrir_ventana(
            *render,
            &prefs.valor,
            &carpeta,
            compartido.clone(),
            registro.clone(),
            guion.clone(),
            renderizador.clone(),
        );
        match &resultado {
            Ok(()) => break,
            Err(e) => {
                let hay_otro = i + 1 < orden_render.len();
                if let Some(r) = &registro {
                    r.error(&format!(
                        "El renderizador {nombre} falló: {e}.{}",
                        if hay_otro {
                            " Se intenta con el siguiente."
                        } else {
                            ""
                        }
                    ));
                }
                // solo se reintenta si la ventana nunca llegó a pintarse
                if compartido.primer_fotograma.load(Ordering::SeqCst) || !hay_otro {
                    break;
                }
            }
        }
    }

    // --- cierre ordenado ---
    let servicio = compartido
        .servicio
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(s) = servicio {
        if !s.esperar_fin(Duration::from_secs(5)) {
            if let Some(r) = &registro {
                r.aviso("El servicio tardó más de 5 s en terminar; se cierra igualmente.");
            }
        }
    }
    if let Err(e) = resultado {
        if let Some(r) = &registro {
            r.error(&format!("No se pudo abrir la ventana: {e}"));
        }
        if !guion.activo() {
            sistema::mensaje(NOMBRE_APP, &format!("No se pudo abrir la ventana con ningún renderizador (ni OpenGL ni DirectX 12).\n\n{e}\n\nEl detalle está en el registro."), true);
        }
        return ExitCode::from(1);
    }
    match SALIDA.load(Ordering::SeqCst) {
        0 => ExitCode::SUCCESS,
        n => ExitCode::from(n.clamp(1, 255) as u8),
    }
}

/// Mutex por carpeta de datos: dos carpetas distintas (`--datos`) pueden abrirse a la vez.
fn nombre_mutex(raiz: &Path) -> String {
    let texto = raiz.to_string_lossy().to_lowercase();
    // FNV-1a: estable entre ejecuciones (DefaultHasher no lo garantiza)
    let mut h: u64 = 0xcbf29ce484222325;
    for b in texto.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("Local\\AXAR-Gallery-Desktop-{h:016x}")
}

/// Pánico: al registro y a un diálogo nativo antes de salir (en release, `panic = "abort"`).
fn instalar_gancho_panico() {
    std::panic::set_hook(Box::new(|info| {
        let donde = info
            .location()
            .map(|l| format!(" ({}:{})", l.file(), l.line()))
            .unwrap_or_default();
        let que = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "error interno".into());
        let hilo = std::thread::current()
            .name()
            .unwrap_or("sin nombre")
            .to_string();
        let texto = format!("Error interno en el hilo «{hilo}»: {que}{donde}");
        let texto = match registro_archivo::global() {
            Some(r) => {
                r.error(&texto);
                r.limpiar(&texto)
            }
            None => registro_archivo::limpiar(&texto, &[]),
        };
        if std::env::var_os("AXAR_GUION").is_none() {
            sistema::mensaje(NOMBRE_APP, &format!("AXAR Gallery Desktop tuvo un error interno y se va a cerrar.\n\n{texto}\n\nLo ya publicado en ImageKit no se pierde. Si vuelve a pasar, usa «Copiar diagnóstico» en el registro y envíalo."), true);
        }
    }));
}

// ------------------------------------------------------------------------------- modo

/// Lo que el servicio necesita, preparado antes de abrir la ventana.
enum Preparado {
    Galeria {
        almacen: Arc<dyn Almacen>,
        fuente: Arc<dyn FuenteImagenes>,
        identidad: Identidad,
        config: ConfigGaleria,
        demo: Option<ImagekitFalso>,
        actualizador: Box<dyn Actualizador>,
        info: InfoApp,
    },
    SinAcceso {
        acceso: AccesoPendiente,
        info: InfoApp,
    },
}

impl Preparado {
    fn demo(
        info: InfoApp,
        identidad: &Identidad,
        simular: bool,
        registro: Option<RegistroArchivo>,
    ) -> Self {
        let reloj = Arc::new(RelojDemo::default());
        let falso = ImagekitFalso::con_reloj(reloj.clone());
        let muestras = demo::carpeta_muestras();
        match demo::sembrar(&falso, &reloj, muestras.as_deref()) {
            Ok(s) => {
                if let Some(r) = &registro {
                    r.info(&format!(
                        "Modo demo: ImageKit FALSO sembrado con {} piezas (revisión {}), {}.",
                        s.piezas,
                        s.revision,
                        if s.con_fotos_de_muestra {
                            "fotos de recursos/muestras (solo pruebas, no distribuibles)"
                        } else {
                            "imágenes generadas"
                        }
                    ));
                }
            }
            Err(e) => {
                if let Some(r) = &registro {
                    r.error(&format!(
                        "No se pudo sembrar la galería de demostración: {e}"
                    ));
                }
            }
        }
        // un poco de latencia para que la demo se comporte como una red
        falso.latencia(Operacion::Subir, Duration::from_millis(250));
        falso.latencia(Operacion::Leer, Duration::from_millis(120));
        let actualizador: Box<dyn Actualizador> = if simular {
            Box::new(ActualizacionSimulada::nueva(VERSION))
        } else {
            Box::new(SinActualizador)
        };
        Preparado::Galeria {
            almacen: Arc::new(falso.clone()),
            fuente: Arc::new(FuenteFalsa(falso.clone())),
            identidad: identidad.clone(),
            config: ConfigGaleria::default(),
            demo: Some(falso),
            actualizador,
            info,
        }
    }

    /// Modo real. La clave se da de alta como secreto en el registro ANTES de usarla, así no
    /// puede aparecer en ningún archivo ni diagnóstico. En la fase 5 no se ejecuta (no hay
    /// credenciales).
    fn real(
        c: credenciales::Credenciales,
        info: InfoApp,
        identidad: &Identidad,
        registro: Option<RegistroArchivo>,
        datos: std::path::PathBuf,
    ) -> Self {
        if let Some(r) = &registro {
            r.ocultar(&c.clave);
        }
        let endpoint = c.url_endpoint.clone();
        match credenciales::construir_cliente(c) {
            Ok(cliente) => Preparado::Galeria {
                almacen: Arc::new(cliente),
                fuente: Arc::new(FuenteCdn::nueva(&endpoint)),
                identidad: identidad.clone(),
                config: ConfigGaleria::default(),
                demo: None,
                actualizador: Box::new(ActualizadorGithub::nuevo(VERSION, datos)),
                info,
            },
            Err(e) => Preparado::SinAcceso {
                acceso: AccesoPendiente {
                    formulario: true,
                    titulo: "Configurar acceso".into(),
                    explicacion: vec![format!("El acceso configurado no es válido: {e}")],
                },
                info,
            },
        }
    }
}

struct Compartido {
    preparado: Mutex<Option<Preparado>>,
    servicio: Mutex<Option<Servicio>>,
    primer_fotograma: AtomicBool,
}

fn abrir_ventana(
    render: eframe::Renderer,
    prefs: &Preferencias,
    carpeta: &Carpeta,
    compartido: Arc<Compartido>,
    registro: Option<RegistroArchivo>,
    guion: Guion,
    renderizador: Arc<Mutex<String>>,
) -> eframe::Result {
    // icono de la ventana y de la barra de tareas: el logo de AXAR
    let icono = image::load_from_memory(include_bytes!("../icono-256.png"))
        .ok()
        .map(|im| {
            let im = im.to_rgba8();
            egui::IconData { width: im.width(), height: im.height(), rgba: im.into_raw() }
        });
    let mut vp = egui::ViewportBuilder::default()
        .with_title(NOMBRE_APP)
        .with_min_inner_size([760.0, 560.0])
        .with_drag_and_drop(true);
    if let Some(i) = icono {
        vp = vp.with_icon(std::sync::Arc::new(i));
    }
    match (guion.tamano, prefs.ventana) {
        (Some(t), _) => vp = vp.with_inner_size(t),
        (None, Some(v)) => {
            vp = vp
                .with_inner_size([v.ancho, v.alto])
                .with_position([v.x, v.y]);
            if v.maximizada {
                vp = vp.with_maximized(true);
            }
        }
        (None, None) => vp = vp.with_inner_size([1440.0, 900.0]),
    }
    let opciones = eframe::NativeOptions {
        viewport: vp,
        renderer: render,
        ..Default::default()
    };
    let prefs = prefs.clone();
    let ruta_prefs = carpeta.preferencias();
    eframe::run_native(
        NOMBRE_APP,
        opciones,
        Box::new(move |cc| {
            let (ui_con, app_con) = conectar();
            let ctx = cc.egui_ctx.clone();
            let despertar: Despertar = Arc::new(move || ctx.request_repaint());
            let eventos = app_con.eventos.clone();
            let mut app = AxarApp::new(cc, ui_con);
            app.opciones.claro = prefs.tema == "claro";
            app.opciones.idioma = if prefs.idioma == "en" {
                Idioma::En
            } else {
                Idioma::Es
            };
            app.opciones.ancho = if prefs.vista == "telefono" {
                Ancho::Telefono
            } else {
                Ancho::Pc
            };
            let mut falso = None;
            let preparado = compartido
                .preparado
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            match preparado {
                Some(Preparado::Galeria {
                    almacen,
                    fuente,
                    identidad,
                    config,
                    demo,
                    actualizador,
                    info,
                }) => {
                    falso = demo.clone();
                    let s = Servicio::iniciar(
                        Arranque {
                            almacen,
                            fuente,
                            identidad,
                            config,
                            demo: demo.is_some(),
                            actualizador,
                            registro: registro.clone(),
                            info,
                            despertar,
                            reintentos: servicio::reintentos_por_defecto(),
                        },
                        app_con,
                    );
                    *compartido
                        .servicio
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = Some(s);
                }
                Some(Preparado::SinAcceso { acceso, info }) => {
                    if let Some(r) = &registro {
                        r.aviso(
                            "Modo real sin acceso configurado: se muestra «Configurar acceso».",
                        );
                    }
                    // el hilo termina solo cuando la interfaz suelta su punta del canal
                    let _ =
                        servicio::sin_acceso(app_con, acceso, info, registro.clone(), despertar);
                }
                None => {}
            }
            Ok(Box::new(VentanaApp {
                app,
                prefs,
                ruta_prefs,
                compartido,
                registro,
                renderizador,
                guion: guion.iniciar(eventos, falso),
                ventana: None,
                adaptador_anotado: false,
            }))
        }),
    )
}

// ------------------------------------------------------------------------------- ventana

struct VentanaApp {
    app: AxarApp,
    prefs: Preferencias,
    ruta_prefs: PathBuf,
    compartido: Arc<Compartido>,
    registro: Option<RegistroArchivo>,
    renderizador: Arc<Mutex<String>>,
    guion: GuionEnMarcha,
    /// Última posición/tamaño vistos (se guardan al cerrar).
    ventana: Option<Ventana>,
    adaptador_anotado: bool,
}

impl VentanaApp {
    fn anotar_adaptador(&mut self, frame: &eframe::Frame) {
        if self.adaptador_anotado {
            return;
        }
        self.adaptador_anotado = true;
        let mut texto = None;
        if let Some(rs) = frame.wgpu_render_state() {
            let i = rs.adapter.get_info();
            texto = Some(format!("wgpu {:?} · {}", i.backend, i.name));
        }
        if let Some(gl) = frame.gl() {
            use eframe::glow::HasContext;
            // SAFETY: lectura de cadenas del contexto OpenGL actual, en el hilo de la ventana
            texto = Some(unsafe {
                format!(
                    "glow · OpenGL {} · {}",
                    gl.get_parameter_string(eframe::glow::VERSION),
                    gl.get_parameter_string(eframe::glow::RENDERER)
                )
            });
        }
        if let Some(t) = texto {
            if let Some(r) = &self.registro {
                r.info(&format!("Ventana abierta con {t}."));
            }
            *self.renderizador.lock().unwrap_or_else(|e| e.into_inner()) = t;
        }
    }

    /// Guarda las preferencias si cambiaron tema, idioma o vista.
    fn guardar_si_cambia(&mut self) {
        let o = &self.app.opciones;
        let tema = if o.claro { "claro" } else { "oscuro" };
        let idioma = if o.idioma == Idioma::En { "en" } else { "es" };
        let vista = if o.ancho == Ancho::Telefono {
            "telefono"
        } else {
            "pc"
        };
        if self.prefs.tema != tema || self.prefs.idioma != idioma || self.prefs.vista != vista {
            self.prefs.tema = tema.into();
            self.prefs.idioma = idioma.into();
            self.prefs.vista = vista.into();
            self.escribir();
        }
    }

    fn escribir(&self) {
        if self.guion.activo() {
            return; // los guiones automáticos no cambian las preferencias
        }
        if let Err(e) = datos::guardar_preferencias(&self.ruta_prefs, &self.prefs) {
            if let Some(r) = &self.registro {
                r.aviso(&format!("No se pudieron guardar las preferencias: {e}"));
            }
        }
    }
}

impl eframe::App for VentanaApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        self.anotar_adaptador(frame);
        self.app.ui(ui, frame);
        self.compartido
            .primer_fotograma
            .store(true, Ordering::SeqCst);
        let ctx = ui.ctx().clone();
        // posición y tamaño (puntos lógicos); maximizada conserva el último tamaño normal
        let (exterior, interior, maximizada) = ctx.input(|i| {
            (
                i.viewport().outer_rect,
                i.viewport().inner_rect,
                i.viewport().maximized.unwrap_or(false),
            )
        });
        if let (Some(e), Some(i)) = (exterior, interior) {
            let normal = Ventana {
                x: e.min.x,
                y: e.min.y,
                ancho: i.width(),
                alto: i.height(),
                maximizada: false,
            };
            self.ventana = Some(if maximizada {
                Ventana {
                    maximizada: true,
                    ..self.ventana.unwrap_or(normal)
                }
            } else {
                normal
            });
        }
        self.guardar_si_cambia();
        self.guion.avanzar(&mut self.app, &ctx);
    }

    fn clear_color(&self, v: &egui::Visuals) -> [f32; 4] {
        self.app.clear_color(v)
    }
}

impl Drop for VentanaApp {
    fn drop(&mut self) {
        if let Some(v) = self.ventana.filter(|v| v.valida()) {
            self.prefs.ventana = Some(v);
            self.escribir();
        }
    }
}

// ------------------------------------------------------------------------------- guion

/// Guion automático para pruebas y capturas (variable `AXAR_GUION`):
/// - `humo`: espera a que la galería y sus imágenes estén en pantalla, deja constancia en
///   `AXAR_SALIDA\humo.txt` y cierra con código 0 (3 si en 60 s no lo consigue).
/// - `capturas`: recorre el flujo principal en modo demo y guarda `fase5-*.png` en
///   `AXAR_SALIDA` (por defecto docs/capturas).
/// - `acceso`: captura la pantalla «Configurar acceso» (con `--real` y sin credenciales).
#[derive(Clone)]
struct Guion {
    tipo: Option<String>,
    salida: PathBuf,
    tamano: Option<[f32; 2]>,
}

impl Guion {
    fn del_entorno() -> Self {
        let tipo = std::env::var("AXAR_GUION").ok().filter(|t| !t.is_empty());
        let salida = std::env::var_os("AXAR_SALIDA")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/capturas"));
        let tamano = tipo.as_ref().map(|_| [1440.0, 900.0]);
        Self {
            tipo,
            salida,
            tamano,
        }
    }
    fn activo(&self) -> bool {
        self.tipo.is_some()
    }
    fn iniciar(self, eventos: Sender<Evento>, falso: Option<ImagekitFalso>) -> GuionEnMarcha {
        if self.activo() {
            let _ = std::fs::create_dir_all(&self.salida);
        }
        GuionEnMarcha {
            g: self,
            eventos,
            falso,
            paso: 0,
            desde: None,
            inicio: Instant::now(),
            pendientes: Arc::new(AtomicUsize::new(0)),
            revision: 0,
            publicada: None,
        }
    }
}

struct GuionEnMarcha {
    g: Guion,
    eventos: Sender<Evento>,
    falso: Option<ImagekitFalso>,
    paso: usize,
    desde: Option<Instant>,
    inicio: Instant,
    pendientes: Arc<AtomicUsize>,
    revision: u64,
    publicada: Option<String>,
}

fn captura(salida: &Path, pendientes: &Arc<AtomicUsize>, ctx: &egui::Context, nombre: &str) {
    let ruta = salida.join(format!("{nombre}.png"));
    let pend = pendientes.clone();
    pend.fetch_add(1, Ordering::SeqCst);
    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
        egui::ScreenshotCallback::new(move |img| {
            let [w, h] = img.resolution();
            let mut buf = Vec::with_capacity(w * h * 4);
            for p in img.pixels() {
                buf.extend_from_slice(&p.to_srgba_unmultiplied());
            }
            if let Some(i) = image::RgbaImage::from_raw(w as u32, h as u32, buf) {
                let _ = i.save(&ruta);
            }
            pend.fetch_sub(1, Ordering::SeqCst);
        }),
    ));
    ctx.request_repaint();
}

impl GuionEnMarcha {
    fn activo(&self) -> bool {
        self.g.activo()
    }

    fn cerrar(&mut self, ctx: &egui::Context, codigo: i32, nota: &str) {
        SALIDA.store(codigo, Ordering::SeqCst);
        let _ = std::fs::write(
            self.g
                .salida
                .join(format!("{}.txt", self.g.tipo.as_deref().unwrap_or("guion"))),
            nota,
        );
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        self.paso = usize::MAX;
    }

    fn avanzar(&mut self, a: &mut AxarApp, ctx: &egui::Context) {
        let Some(tipo) = self.g.tipo.clone() else {
            return;
        };
        if self.paso == usize::MAX {
            return;
        }
        if self.pendientes.load(Ordering::SeqCst) > 0 {
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        if self.inicio.elapsed() > Duration::from_secs(240) {
            let nota = format!("tiempo agotado en el paso {}", self.paso);
            return self.cerrar(ctx, 3, &nota);
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        match tipo.as_str() {
            "humo" => self.humo(a, ctx),
            "capturas" => self.capturas(a, ctx),
            "acceso" => self.acceso(ctx),
            _ => self.cerrar(ctx, 2, "guion desconocido"),
        }
    }

    fn humo(&mut self, a: &mut AxarApp, ctx: &egui::Context) {
        if self.inicio.elapsed() > Duration::from_secs(60) {
            let nota = format!(
                "sin galería tras 60 s (revisión {:?}, {} imágenes)",
                a.revision(),
                a.imagenes_cargadas()
            );
            return self.cerrar(ctx, 3, &nota);
        }
        if a.revision().is_some() && a.imagenes_cargadas() >= 12 && a.medicion.fotogramas > 5 {
            let nota = format!(
                "ok\nrevision={}\nimagenes={}\nfotogramas={}\nsegundos={:.2}\n",
                a.revision().unwrap_or(0),
                a.imagenes_cargadas(),
                a.medicion.fotogramas,
                self.inicio.elapsed().as_secs_f64()
            );
            self.cerrar(ctx, 0, &nota);
        }
    }

    fn acceso(&mut self, ctx: &egui::Context) {
        if self.paso == 0 && self.esperado(1.5) {
            captura(
                &self.g.salida,
                &self.pendientes,
                ctx,
                "fase5-11-configurar-acceso",
            );
            self.siguiente();
        } else if self.paso == 1 {
            self.cerrar(ctx, 0, "ok");
        }
    }

    /// ¿Pasaron `s` segundos desde el paso anterior?
    fn esperado(&mut self, s: f32) -> bool {
        self.desde
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f32()
            >= s
    }

    fn siguiente(&mut self) {
        self.paso += 1;
        self.desde = Some(Instant::now());
    }

    fn capturas(&mut self, a: &mut AxarApp, ctx: &egui::Context) {
        let (sal, pend) = (self.g.salida.clone(), self.pendientes.clone());
        let cap = |n: &str| captura(&sal, &pend, ctx, n);
        let destino = Destino::Piezas {
            tipo: Tipo::Arte,
            destacada: true,
        };
        let datos = |alt_en: &str| DatosBorrador {
            titulo: "Valle con niebla".into(),
            autor: "integrante-1".into(),
            tipo: Some(Tipo::Arte),
            destacada: true,
            alt_es: "Montañas con niebla sobre un valle verde".into(),
            alt_en: alt_en.into(),
        };
        match self.paso {
            // 0-1. galería semilla en pantalla
            0 => {
                if a.revision().is_some() && a.imagenes_cargadas() >= 12 && self.esperado(1.5) {
                    self.siguiente();
                }
            }
            1 => {
                if self.esperado(0.4) {
                    cap("fase5-01-demo-oscuro-pc");
                    self.siguiente();
                }
            }
            // 2-3. soltar una foto real: compresión real con progreso
            2 => {
                let Some(f) = demo::carpeta_muestras().map(|c| c.join("muestra-09.jpg")) else {
                    return self.cerrar(ctx, 4, "faltan las fotos de recursos/muestras");
                };
                a.ir_a_seccion(Seccion::Destacadas);
                a.enviar_orden(Orden::PrepararArchivos {
                    destino: destino.clone(),
                    rutas: vec![f],
                });
                a.abrir_cajon(destino);
                self.siguiente();
            }
            3 => {
                if self.esperado(0.6) {
                    cap("fase5-02-comprimiendo");
                    self.siguiente();
                }
            }
            // 4-5. informe real; falta el alt en inglés (Publicar desactivado)
            4 => {
                if a.estados_borradores()
                    .first()
                    .is_some_and(|(_, e)| *e == EstadoBorrador::Listo)
                {
                    a.rellenar_borrador(datos(""));
                    self.siguiente();
                }
            }
            5 => {
                if self.esperado(1.0) {
                    cap("fase5-03-informe-real-falta-alt");
                    self.siguiente();
                }
            }
            // 6-8. publicar en el ImageKit falso y verla en Destacadas
            6 => {
                self.revision = a.revision().unwrap_or(0);
                a.rellenar_borrador(datos("Misty mountains over a green valley"));
                a.publicar_primero();
                self.siguiente();
            }
            7 => {
                if a.revision().unwrap_or(0) > self.revision && self.esperado(0.5) {
                    a.cerrar_cajon();
                    a.ir_a_seccion(Seccion::Destacadas);
                    self.publicada = a.galeria().and_then(|g| {
                        g.piezas
                            .iter()
                            .find(|p| p.titulo == "Valle con niebla")
                            .map(|p| p.id.clone())
                    });
                    self.siguiente();
                }
            }
            8 => {
                if self.esperado(1.5) {
                    cap("fase5-04-publicada-destacadas");
                    self.siguiente();
                }
            }
            // 9-11. editar la pieza publicada
            9 => {
                let Some(id) = self.publicada.clone() else {
                    return self.cerrar(ctx, 5, "no se encontró la pieza publicada");
                };
                a.abrir_edicion(&Objetivo::Pieza(id));
                a.rellenar_edicion(|e| {
                    e.titulo = "Valle con niebla al amanecer".into();
                    e.alt_en = "Misty mountains over a green valley at dawn".into();
                });
                self.siguiente();
            }
            10 => {
                if self.esperado(0.8) {
                    cap("fase5-05-editar");
                    self.siguiente();
                }
            }
            11 => {
                self.revision = a.revision().unwrap_or(0);
                a.guardar_edicion();
                self.siguiente();
            }
            // 12-13. error persistente: ImageKit no responde al recargar
            12 => {
                if a.revision().unwrap_or(0) > self.revision && self.esperado(1.5) {
                    if let Some(f) = &self.falso {
                        for _ in 0..8 {
                            f.fallar_proxima(Operacion::Leer, Fallo::SinConexion, 0);
                        }
                    }
                    a.enviar_orden(Orden::Recargar);
                    self.siguiente();
                }
            }
            13 => {
                if a.avisos_visibles()
                    .iter()
                    .any(|(g, _)| *g == Gravedad::Error)
                    && self.esperado(0.6)
                {
                    cap("fase5-06-error-persistente-sin-conexion");
                    self.siguiente();
                }
            }
            // 14-15. aviso de actualización (simulada)
            14 => {
                a.ir_a_seccion(Seccion::Portada);
                let _ = self.eventos.send(Evento::Actualizacion(
                    ActualizacionSimulada::nueva(VERSION).comprobar(),
                ));
                self.siguiente();
            }
            15 => {
                if self.esperado(1.4) {
                    cap("fase5-07-aviso-actualizacion");
                    self.siguiente();
                }
            }
            // 16-17. claro + inglés, PC
            16 => {
                let _ = self.eventos.send(Evento::Actualizacion(None));
                a.opciones.claro = true;
                a.opciones.idioma = Idioma::En;
                a.ir_a_seccion(Seccion::Galeria);
                self.siguiente();
            }
            17 => {
                if self.esperado(1.4) {
                    cap("fase5-08-claro-pc-ingles");
                    self.siguiente();
                }
            }
            // 18-19. oscuro, Teléfono
            18 => {
                a.opciones.claro = false;
                a.opciones.idioma = Idioma::Es;
                a.opciones.ancho = Ancho::Telefono;
                a.ir_a_seccion(Seccion::Destacadas);
                self.siguiente();
            }
            19 => {
                if self.esperado(1.4) {
                    cap("fase5-09-oscuro-telefono");
                    self.siguiente();
                }
            }
            // 20-22. registro con «Copiar diagnóstico»
            20 => {
                a.opciones.ancho = Ancho::Pc;
                a.abrir_registro();
                self.siguiente();
            }
            21 => {
                if self.esperado(1.0) {
                    cap("fase5-10-registro");
                    self.siguiente();
                }
            }
            22 => {
                if self.esperado(0.5) {
                    a.cerrar_dialogo();
                    self.cerrar(ctx, 0, "ok");
                }
            }
            _ => {}
        }
    }
}
