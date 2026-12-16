//! El SERVICIO: traduce las [`Orden`]es de la interfaz a llamadas a `axar_sync::Galeria`
//! y a `axar_imaging`, y devuelve [`Evento`]s. Nada bloqueante ocurre en el hilo de la
//! interfaz: este módulo tiene sus propios hilos (ver docs/FASE5-APP.md, «Hilos»).
//!
//! ```text
//!  interfaz ──Orden──▶ despachador ──▶ compresión (1 hilo, cola; Control = progreso/cancelar)
//!     ▲                    │       └─▶ operaciones (1 hilo, en serie) ──▶ Galeria (su cola)
//!     └──────Evento────────┴── imágenes (3 hilos: leer + decodificar las publicadas)
//! ```
//!
//! - El despachador nunca espera a ImageKit: reparte y, cada medio segundo, pasa el registro
//!   de `axar-sync` a la interfaz y al archivo, recoge los avisos tardíos de la vigilancia,
//!   avanza el actualizador y reintenta la lectura si no hay conexión.
//! - Las operaciones sobre la galería van en serie en su hilo: cada una toma como revisión
//!   base la del manifest más reciente que conoce el servicio, así dos clics seguidos no
//!   chocan entre sí (y sí detectan lo que haya guardado otra persona).
//! - Cada evento despierta a egui (`Despertar`) para que repinte solo cuando hace falta.

use crate::actualizador::Actualizador;
use crate::imagenes::{a_pixeles, Cargador, FuenteImagenes, LADO_VISTA};
use crate::registro_archivo::RegistroArchivo;
use crate::vista;
use axar_core::{Alt, Manifest, Seccion};
use axar_imagekit::Almacen;
use axar_imaging::{CodigoError, Control, Etapa};
use axar_sync::{
    Borrador, Borradores, Codigo, ConfigGaleria, DatosPublicacion, EdicionPedida, ErrorGaleria,
    Galeria, Identidad, Resultado, Severidad, Tarea,
};
use axar_ui::i18n::{tamano, Idioma};
use axar_ui::modelo::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Pide a la interfaz que repinte (en la app: `egui::Context::request_repaint`).
pub type Despertar = Arc<dyn Fn() + Send + Sync>;

/// Datos para el diagnóstico.
#[derive(Clone)]
pub struct InfoApp {
    pub version: String,
    pub sistema: String,
    /// Lo rellena la ventana cuando sabe qué renderizador se usa.
    pub renderizador: Arc<Mutex<String>>,
    /// Carpeta de datos, ya sin la ruta del perfil.
    pub datos: String,
    /// Proveedor de credenciales (texto).
    pub proveedor: String,
}

/// Todo lo que el servicio necesita para arrancar.
pub struct Arranque {
    pub almacen: Arc<dyn Almacen>,
    pub fuente: Arc<dyn FuenteImagenes>,
    pub identidad: Identidad,
    pub config: ConfigGaleria,
    pub demo: bool,
    pub actualizador: Box<dyn Actualizador>,
    pub registro: Option<RegistroArchivo>,
    pub info: InfoApp,
    pub despertar: Despertar,
    /// Pausas entre reintentos automáticos de la lectura cuando no hay conexión.
    pub reintentos: Vec<Duration>,
}

/// Reintentos automáticos por defecto: 5 s, 15 s, 30 s y luego cada minuto.
pub fn reintentos_por_defecto() -> Vec<Duration> {
    [5, 15, 30, 60]
        .into_iter()
        .map(Duration::from_secs)
        .collect()
}

/// Configuración rápida para pruebas (esperas de milisegundos, sin vigilancia automática).
pub fn config_pruebas() -> ConfigGaleria {
    let mut c = ConfigGaleria {
        esperas_lectura: vec![Duration::from_millis(20), Duration::from_millis(20)],
        gracia_sueltos: Duration::from_secs(600),
        ..ConfigGaleria::default()
    };
    c.concurrencia.esperas_verificacion =
        vec![Duration::from_millis(10), Duration::from_millis(20)];
    c.concurrencia.vigilancia_automatica = false;
    c.concurrencia.turno.latido = false;
    c
}

/// Un borrador ya comprimido, esperando «Publicar».
#[derive(Clone)]
struct Pendiente {
    /// Clave en `Borradores` (caducidad 3 h, máx. 60 y 1,5 GB, como en Node).
    clave: String,
    destino: Destino,
    nombre: String,
    pixeles: Option<Pixeles>,
}

struct EstadoConexionInterno {
    cargada: bool,
    fallos: usize,
    proximo: Option<Instant>,
    mensaje: String,
    ultimo_mostrado: Option<u64>,
    en_linea: bool,
}

/// Estado compartido por los hilos del servicio.
struct Ctx {
    eventos: Sender<Evento>,
    despertar: Despertar,
    registro: Option<RegistroArchivo>,
    galeria: Galeria,
    borradores: Borradores,
    pendientes: Mutex<HashMap<u64, Pendiente>>,
    controles: Mutex<HashMap<u64, Control>>,
    sueltos: Mutex<Vec<SueltoVista>>,
    cargador: Cargador,
    demo: bool,
    info: InfoApp,
    identidad: Identidad,
    conexion: Mutex<EstadoConexionInterno>,
    reintentos: Vec<Duration>,
    siguiente: Mutex<u64>,
    /// Deploy Hook de Vercel (solo galería real; secreto).
    hook: Mutex<Option<axar_core::Secreto>>,
    ultimo_hook: Mutex<u64>,
}

fn bloquear<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn gravedad(s: Severidad) -> Gravedad {
    match s {
        Severidad::Info | Severidad::Aviso => Gravedad::Info,
        Severidad::Error => Gravedad::Error,
    }
}

impl Ctx {
    fn enviar(&self, e: Evento) {
        let _ = self.eventos.send(e);
        (self.despertar)();
    }

    /// Al registro (archivo e interfaz).
    fn anotar(&self, s: Severidad, texto: &str) {
        let limpio = match &self.registro {
            Some(r) => {
                r.anotar(s, texto);
                r.limpiar(texto)
            }
            None => crate::registro_archivo::limpiar(texto, &[]),
        };
        let g = if s == Severidad::Info && texto.starts_with("Publicada") {
            Gravedad::Bien
        } else {
            gravedad(s)
        };
        self.enviar(Evento::Registro(EntradaRegistro {
            hora: crate::sistema::ahora().corta(),
            gravedad: g,
            texto: limpio,
        }));
    }

    fn aviso(&self, g: Gravedad, texto: impl Into<String>, reintentar: Option<Orden>) {
        self.enviar(Evento::Aviso {
            gravedad: g,
            texto: texto.into(),
            reintentar,
        });
    }

    fn trabajando(&self, t: Option<String>) {
        self.enviar(Evento::Trabajando(t));
    }

    /// Envía la galería a la interfaz y pide las imágenes que falten.
    fn publicar_vista(&self, m: &Manifest) {
        let sueltos = bloquear(&self.sueltos).clone();
        self.enviar(Evento::Galeria(vista::galeria(m, &sueltos)));
        self.cargador.pedir(vista::rutas(m));
    }

    fn marcar_en_linea(&self) {
        let mut c = bloquear(&self.conexion);
        if !c.en_linea {
            c.en_linea = true;
            c.fallos = 0;
            c.proximo = None;
            c.ultimo_mostrado = None;
            drop(c);
            self.enviar(Evento::Conexion(EstadoConexion::EnLinea));
        }
    }

    /// Un error de una operación: si es de conexión, se refleja en la barra.
    fn marcar_error(&self, e: &ErrorGaleria) {
        if matches!(e.codigo, Codigo::SinConexion | Codigo::Clave) {
            let mut c = bloquear(&self.conexion);
            c.en_linea = false;
            c.mensaje = e.mensaje.clone();
            drop(c);
            self.enviar(Evento::Conexion(EstadoConexion::SinConexion {
                mensaje: e.mensaje.clone(),
                reintento_s: None,
            }));
        }
    }

    fn revision(&self) -> Option<u64> {
        self.galeria.manifest().map(|m| m.revision)
    }
}

/// Operaciones del hilo de operaciones.
enum Op {
    Orden(Orden),
    Recarga { manual: bool },
}

/// Trabajo del hilo de compresión.
struct Compresion {
    borrador: u64,
    ruta: PathBuf,
}

/// Manejador del servicio en marcha.
pub struct Servicio {
    /// La galería (las pruebas la usan para comprobar el estado).
    pub galeria: Galeria,
    hilo: Option<JoinHandle<()>>,
}

impl Servicio {
    /// Arranca el servicio con la otra punta de los canales de la interfaz.
    pub fn iniciar(a: Arranque, con: ConexionApp) -> Servicio {
        let galeria = Galeria::iniciar(
            a.almacen.clone(),
            Arc::new(axar_core::RelojSistema),
            a.identidad.clone(),
            a.config.clone(),
        );
        let registro_ui = a.registro.clone();
        let eventos = con.eventos.clone();
        let despertar = a.despertar.clone();
        let cargador = Cargador::iniciar(
            a.fuente.clone(),
            eventos.clone(),
            despertar.clone(),
            move |t| {
                if let Some(r) = &registro_ui {
                    r.aviso(&t);
                }
            },
        );
        let ctx = Arc::new(Ctx {
            eventos: con.eventos,
            despertar: a.despertar,
            registro: a.registro,
            galeria: galeria.clone(),
            borradores: Borradores::nuevo(Arc::new(axar_core::RelojSistema)),
            pendientes: Mutex::new(HashMap::new()),
            controles: Mutex::new(HashMap::new()),
            sueltos: Mutex::new(Vec::new()),
            cargador,
            demo: a.demo,
            info: a.info,
            identidad: a.identidad,
            conexion: Mutex::new(EstadoConexionInterno {
                cargada: false,
                fallos: 0,
                proximo: None,
                mensaje: String::new(),
                ultimo_mostrado: None,
                en_linea: false,
            }),
            reintentos: if a.reintentos.is_empty() {
                reintentos_por_defecto()
            } else {
                a.reintentos
            },
            siguiente: Mutex::new(1),
            hook: Mutex::new(if a.demo { None } else { crate::credenciales::AlmacenWindows::leer_hook() }),
            ultimo_hook: Mutex::new(0),
        });
        let actualizador = a.actualizador;
        let ordenes = con.ordenes;
        let hilo = std::thread::Builder::new()
            .name("axar-servicio".into())
            .spawn(move || despachar(ctx, ordenes, actualizador))
            .expect("hilo del servicio");
        Servicio {
            galeria,
            hilo: Some(hilo),
        }
    }

    /// Espera a que el servicio termine (la interfaz ya soltó su punta del canal), como mucho
    /// `max`. Al terminar se suelta el turno de edición.
    pub fn esperar_fin(mut self, max: Duration) -> bool {
        let Some(h) = self.hilo.take() else {
            return true;
        };
        let fin = Instant::now() + max;
        while !h.is_finished() {
            if Instant::now() > fin {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = h.join();
        true
    }
}

fn despachar(ctx: Arc<Ctx>, ordenes: Receiver<Orden>, mut actualizador: Box<dyn Actualizador>) {
    let (tx_op, rx_op) = channel::<Op>();
    let (tx_comp, rx_comp) = channel::<Compresion>();
    let c1 = ctx.clone();
    let h_op = std::thread::Builder::new()
        .name("axar-operaciones".into())
        .spawn(move || {
            for op in rx_op {
                operar(&c1, op);
            }
        });
    let c2 = ctx.clone();
    let h_comp = std::thread::Builder::new()
        .name("axar-compresion".into())
        .spawn(move || {
            for t in rx_comp {
                comprimir(&c2, t);
            }
        });

    let modo = if ctx.demo {
        "MODO DEMO (ImageKit FALSO en memoria)"
    } else {
        "ImageKit REAL"
    };
    ctx.anotar(Severidad::Info, &format!("AXAR Gallery Desktop {} arrancó en {modo}. {} · renderizador: {} · actualizaciones: {}.", ctx.info.version, ctx.info.sistema, bloquear(&ctx.info.renderizador), actualizador.descripcion()));
    ctx.enviar(Evento::Modo { demo: ctx.demo });
    ctx.enviar(Evento::Conexion(EstadoConexion::Conectando));
    let _ = tx_op.send(Op::Recarga { manual: false });
    if let Some(e) = actualizador.comprobar() {
        ctx.enviar(Evento::Actualizacion(Some(e)));
    }

    let mut ultimo_registro: Option<(String, String)> = None;
    let mut ultima_auto = Instant::now();
    loop {
        let espera = if actualizador.en_curso() {
            Duration::from_millis(100)
        } else {
            Duration::from_millis(500)
        };
        match ordenes.recv_timeout(espera) {
            Ok(o) => atender(&ctx, o, &tx_op, &tx_comp, actualizador.as_mut()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // --- tareas periódicas (baratas) ---
        if let Some(e) = actualizador.avanzar() {
            ctx.enviar(Evento::Actualizacion(Some(e)));
        }
        pasar_registro(&ctx, &mut ultimo_registro);
        let tardios = ctx.galeria.tomar_avisos_tardios();
        if !tardios.is_empty() {
            for t in tardios {
                ctx.anotar(Severidad::Aviso, &t);
                ctx.aviso(Gravedad::Error, t, Some(Orden::Recargar));
            }
            if let Some(m) = ctx.galeria.manifest() {
                ctx.publicar_vista(&m);
            }
        }
        reintento_automatico(&ctx, &tx_op);
        // tiempo real: con la galería real, se vuelve a leer sola cada 15 s
        if !ctx.demo && ultima_auto.elapsed() >= Duration::from_secs(15) {
            ultima_auto = Instant::now();
            if bloquear(&ctx.conexion).cargada {
                let _ = tx_op.send(Op::Recarga { manual: false });
            }
        }
    }
    // la interfaz se cerró: se cancelan las compresiones y se dejan terminar los hilos
    for c in bloquear(&ctx.controles).values() {
        c.cancelar();
    }
    drop(tx_op);
    drop(tx_comp);
    if let Ok(h) = h_op {
        let _ = h.join();
    }
    if let Ok(h) = h_comp {
        let _ = h.join();
    }
    let _ = ctx.galeria.liberar_turno().esperar();
    pasar_registro(&ctx, &mut ultimo_registro);
    if let Some(r) = &ctx.registro {
        r.info("AXAR Gallery Desktop se cerró.");
    }
}

/// Copia al archivo y a la interfaz las entradas nuevas del registro de `axar-sync`.
fn pasar_registro(ctx: &Ctx, ultimo: &mut Option<(String, String)>) {
    let entradas = ctx.galeria.registro().entradas();
    let desde = match ultimo {
        Some((f, m)) => entradas
            .iter()
            .rposition(|e| &e.fecha == f && &e.mensaje == m)
            .map(|i| i + 1)
            .unwrap_or(0),
        None => 0,
    };
    for e in &entradas[desde..] {
        ctx.anotar(e.severidad, &e.mensaje);
    }
    if let Some(e) = entradas.last() {
        *ultimo = Some((e.fecha.clone(), e.mensaje.clone()));
    }
}

fn reintento_automatico(ctx: &Ctx, tx_op: &Sender<Op>) {
    let mut c = bloquear(&ctx.conexion);
    let Some(p) = c.proximo else { return };
    let ahora = Instant::now();
    if p <= ahora {
        c.proximo = None;
        drop(c);
        let _ = tx_op.send(Op::Recarga { manual: false });
        return;
    }
    let s = (p - ahora).as_secs_f64().ceil() as u64;
    if c.ultimo_mostrado != Some(s) {
        c.ultimo_mostrado = Some(s);
        let mensaje = c.mensaje.clone();
        drop(c);
        ctx.enviar(Evento::Conexion(EstadoConexion::SinConexion {
            mensaje,
            reintento_s: Some(s),
        }));
    }
}

fn atender(
    ctx: &Ctx,
    o: Orden,
    tx_op: &Sender<Op>,
    tx_comp: &Sender<Compresion>,
    act: &mut dyn Actualizador,
) {
    match o {
        Orden::PrepararArchivos { destino, rutas } => {
            for ruta in rutas {
                let id = {
                    let mut s = bloquear(&ctx.siguiente);
                    let id = *s;
                    *s += 1;
                    id
                };
                let nombre = ruta
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "imagen".into());
                bloquear(&ctx.controles).insert(id, Control::nuevo());
                ctx.enviar(Evento::BorradorNuevo {
                    borrador: id,
                    nombre_archivo: nombre.clone(),
                    destino: destino.clone(),
                });
                bloquear(&ctx.pendientes).insert(
                    id,
                    Pendiente {
                        clave: String::new(),
                        destino: destino.clone(),
                        nombre,
                        pixeles: None,
                    },
                );
                let _ = tx_comp.send(Compresion { borrador: id, ruta });
            }
        }
        Orden::CancelarPreparacion { borrador } => {
            if let Some(c) = bloquear(&ctx.controles).get(&borrador) {
                c.cancelar();
            }
        }
        Orden::Descartar { borrador } => {
            if let Some(c) = bloquear(&ctx.controles).remove(&borrador) {
                c.cancelar();
            }
            if let Some(p) = bloquear(&ctx.pendientes).remove(&borrador) {
                if !p.clave.is_empty() {
                    ctx.borradores.quitar(&p.clave);
                }
                ctx.anotar(
                    Severidad::Info,
                    &format!("Borrador «{}» descartado.", p.nombre),
                );
            }
        }
        Orden::CopiarDiagnostico => {
            let d = crate::diagnostico::componer(&crate::diagnostico::Datos {
                info: &ctx.info,
                demo: ctx.demo,
                identidad: &ctx.identidad,
                manifest: ctx.galeria.manifest().as_ref(),
                capas: ctx.galeria.capas(),
                borradores: bloquear(&ctx.pendientes).len(),
                errores_sesion: ctx.galeria.registro().errores(),
                ultimos_errores: ctx
                    .registro
                    .as_ref()
                    .map(|r| r.ultimos_errores())
                    .unwrap_or_default(),
                actualizador: act.descripcion(),
                registro: ctx.registro.as_ref(),
            });
            ctx.enviar(Evento::Diagnostico(d));
        }
        Orden::ExportarAcceso { contrasena } => {
            if ctx.demo {
                ctx.aviso(Gravedad::Error, "En modo demo no hay ningún acceso real que compartir.", None);
                return;
            }
            match exportar_acceso(contrasena.contenido()) {
                Ok(Some(nombre)) => {
                    ctx.anotar(Severidad::Info, "Archivo de acceso creado (cifrado).");
                    ctx.aviso(
                        Gravedad::Bien,
                        format!("Archivo de acceso creado: {nombre}. Mándaselo a tu colega y dile la contraseña POR OTRO canal."),
                        None,
                    );
                }
                Ok(None) => {}
                Err(m) => ctx.aviso(Gravedad::Error, m, None),
            }
        }
        Orden::GuardarHook { hook } => {
            let url = hook.contenido().trim().to_string();
            let r = if url.is_empty() { Ok(()) } else { crate::despliegue::validar(&url) }
                .and_then(|_| crate::credenciales::AlmacenWindows::guardar_hook(&url));
            match r {
                Ok(()) => {
                    *bloquear(&ctx.hook) = (!url.is_empty()).then(|| axar_core::Secreto::from(url.as_str()));
                    ctx.anotar(Severidad::Info, "Actualización automática de la web: configurada.");
                    ctx.aviso(Gravedad::Bien, if url.is_empty() { "Actualización automática de la web desactivada." } else { "Listo: desde ahora la web se actualiza sola al publicar." }, None);
                }
                Err(m) => ctx.aviso(Gravedad::Error, m, None),
            }
        }
        Orden::ActualizarAhora => {
            ctx.anotar(
                Severidad::Info,
                &format!("Actualizar ahora: {}.", act.descripcion()),
            );
            act.actualizar_ahora();
        }
        Orden::PosponerActualizacion => {
            ctx.anotar(Severidad::Info, "Actualización pospuesta.");
            act.posponer();
        }
        Orden::Recargar => {
            let _ = tx_op.send(Op::Recarga { manual: true });
        }
        otra => {
            let _ = tx_op.send(Op::Orden(otra));
        }
    }
}

// ------------------------------------------------------------------------- compresión

fn texto_etapa(e: &Etapa) -> String {
    match e {
        Etapa::Leyendo => "Leyendo la imagen…".into(),
        Etapa::Candidato {
            formato,
            calidad,
            bytes,
            pasa,
        } => {
            let f = match *formato {
                "webp" => "WebP",
                "avif" => "AVIF",
                "webp-sin-perdida" => "WebP sin pérdida",
                o => o,
            };
            let q = calidad.map(|q| format!(" {q}")).unwrap_or_default();
            format!(
                "Probado {f}{q}: {} {}",
                tamano(Idioma::Es, *bytes as u64),
                if *pasa { "✓" } else { "✗" }
            )
        }
        Etapa::Hecho => "Terminado".into(),
    }
}

fn comprimir(ctx: &Arc<Ctx>, t: Compresion) {
    let id = t.borrador;
    let Some(control) = bloquear(&ctx.controles).get(&id).cloned() else {
        return;
    }; // descartado
    let nombre = bloquear(&ctx.pendientes)
        .get(&id)
        .map(|p| p.nombre.clone())
        .unwrap_or_default();
    let cancelado = |ctx: &Ctx| {
        bloquear(&ctx.controles).remove(&id);
        bloquear(&ctx.pendientes).remove(&id);
        ctx.anotar(
            Severidad::Info,
            &format!("Compresión de «{nombre}» cancelada."),
        );
        ctx.enviar(Evento::BorradorCancelado { borrador: id });
    };
    let fallo = |ctx: &Ctx, m: String| {
        bloquear(&ctx.controles).remove(&id);
        bloquear(&ctx.pendientes).remove(&id);
        ctx.anotar(
            Severidad::Error,
            &format!("«{nombre}» no se pudo preparar: {m}"),
        );
        ctx.enviar(Evento::BorradorFallido {
            borrador: id,
            mensaje: format!("«{nombre}»: {m}"),
        });
    };
    if control.cancelado() {
        return cancelado(ctx);
    }
    let bytes = match std::fs::metadata(&t.ruta) {
        Ok(m) if m.len() > axar_imaging::MAX_BYTES as u64 => {
            return fallo(ctx, "El archivo es demasiado grande (máximo 60 MB).".into())
        }
        Ok(_) => match std::fs::read(&t.ruta) {
            Ok(b) => b,
            Err(e) => return fallo(ctx, format!("no se pudo leer el archivo ({e}).")),
        },
        Err(e) => return fallo(ctx, format!("no se pudo leer el archivo ({e}).")),
    };
    let (tx, despertar) = (ctx.eventos.clone(), ctx.despertar.clone());
    let control = control.con_progreso(move |p| {
        let _ = tx.send(Evento::Progreso {
            borrador: id,
            fraccion: p.fraccion,
            texto: texto_etapa(&p.etapa),
        });
        despertar();
    });
    ctx.enviar(Evento::Progreso {
        borrador: id,
        fraccion: 0.0,
        texto: "Leyendo la imagen…".into(),
    });
    match axar_imaging::comprimir_con(&bytes, &control) {
        Ok(res) => {
            let px = a_pixeles(&res.buffer, LADO_VISTA).ok();
            let inf = &res.informe;
            let vista_img = ImagenVista {
                id: format!("borrador:{id}"),
                ancho: inf.final_.ancho,
                alto: inf.final_.alto,
                bytes: res.buffer.len() as u64,
            };
            let b = Borrador {
                datos: Arc::new(res.buffer.clone()),
                extension: res.extension.into(),
                mime: res.mime.into(),
                informe: vista::informe_publicacion(inf),
                nombre_original: nombre.clone(),
            };
            // ¿se descartó mientras se comprimía?
            if bloquear(&ctx.controles).remove(&id).is_none() || control.cancelado() {
                if control.cancelado() {
                    return cancelado(ctx);
                }
                return;
            }
            let Some(clave) = ctx.borradores.guardar(b) else {
                return fallo(ctx, "hay demasiadas imágenes sin publicar (máximo 60 o 1,5 GB entre todas). Publica o descarta alguna y vuelve a soltarla.".into());
            };
            if let Some(p) = bloquear(&ctx.pendientes).get_mut(&id) {
                p.clave = clave;
                p.pixeles = px.clone();
            }
            if let Some(px) = px {
                ctx.enviar(Evento::Imagen {
                    id: vista_img.id.clone(),
                    pixeles: px,
                });
            }
            let medida = match (inf.metricas.ssim, inf.metricas.psnr) {
                (Some(s), Some(p)) if matches!(inf.decision, "webp" | "avif") => {
                    format!(", SSIM {s:.4}, PSNR {p:.1} dB")
                }
                _ => String::new(),
            };
            ctx.anotar(
                Severidad::Info,
                &format!(
                    "«{nombre}» preparada: {} → {} ({}{medida}) en {:.1} s, {} intentos.",
                    tamano(Idioma::Es, inf.original.bytes as u64),
                    tamano(Idioma::Es, inf.final_.bytes as u64),
                    vista::nombre_formato(inf),
                    inf.milisegundos as f64 / 1000.0,
                    inf.candidatos.len()
                ),
            );
            ctx.enviar(Evento::BorradorListo {
                borrador: id,
                informe: vista::informe(inf),
                vista: vista_img,
            });
        }
        Err(e) if e.codigo == CodigoError::Cancelada => cancelado(ctx),
        Err(e) => fallo(ctx, e.mensaje),
    }
}

// ------------------------------------------------------------------------- operaciones

/// Tras un cambio confirmado en ImageKit, pide a Vercel que reconstruya la web.
fn operar(ctx: &Ctx, op: Op) {
    let escritura = !matches!(op, Op::Recarga { .. });
    let antes = ctx.revision();
    operar_interno(ctx, op);
    let (Some(a), Some(d)) = (antes, ctx.revision()) else { return };
    if !escritura || d <= a || ctx.demo {
        return;
    }
    let Some(url) = bloquear(&ctx.hook).as_ref().map(|s| s.exponer().to_string()) else { return };
    {
        let mut u = bloquear(&ctx.ultimo_hook);
        if *u >= d {
            return;
        }
        *u = d;
    }
    match crate::despliegue::lanzar(&url) {
        Ok(()) => {
            ctx.anotar(Severidad::Info, &format!("Vercel aceptó el build de la revisión {d}."));
            ctx.aviso(Gravedad::Info, "Publicado. La web pública se está actualizando (tarda un minuto o dos).", None);
        }
        Err(m) => {
            *bloquear(&ctx.ultimo_hook) = 0;
            ctx.anotar(Severidad::Aviso, &format!("Vercel no aceptó el build: {m}."));
            ctx.aviso(Gravedad::Error, format!("El contenido SÍ se publicó en ImageKit, pero la web pública todavía no se actualizó: {m}. Se reintentará con la próxima publicación."), None);
        }
    }
}

fn operar_interno(ctx: &Ctx, op: Op) {
    match op {
        Op::Recarga { manual } => recargar(ctx, manual),
        Op::Orden(o) => {
            if ctx.revision().is_none() && !matches!(o, Orden::BuscarSueltos) {
                ctx.aviso(Gravedad::Error, "Todavía no se ha podido leer la galería, así que no se ha cambiado nada. Pulsa «Recargar».", Some(Orden::Recargar));
                if let Orden::Publicar { borrador, .. } = o {
                    ctx.enviar(Evento::PublicacionFallida { borrador, mensaje: "Todavía no se ha podido leer la galería. Pulsa «Recargar» y vuelve a intentarlo.".into() });
                }
                return;
            }
            match o.clone() {
                Orden::Publicar { borrador, datos } => publicar(ctx, borrador, datos),
                Orden::Borrar(obj) => borrar(ctx, obj, o),
                Orden::Editar { objetivo, edicion } => editar(ctx, objetivo, edicion, o),
                Orden::CambiarDestacada { pieza } => {
                    let actual = ctx
                        .galeria
                        .manifest()
                        .and_then(|m| m.pieza(&pieza).map(|p| (p.destacada, p.titulo.clone())));
                    let Some((d, titulo)) = actual else {
                        return ctx.aviso(
                            Gravedad::Error,
                            "Esa pieza ya no existe. Pulsa «Recargar».",
                            Some(Orden::Recargar),
                        );
                    };
                    let c = EdicionPedida {
                        destacada: Some(!d),
                        ..Default::default()
                    };
                    let texto = if d {
                        format!("«{titulo}» ya no sale en Destacadas")
                    } else {
                        format!("«{titulo}» sale en Destacadas")
                    };
                    cambio(
                        ctx,
                        o,
                        "Guardando…",
                        move |g, base| g.editar(Seccion::Piezas, &pieza, c, base),
                        Some(texto),
                    );
                }
                Orden::Mover {
                    lista,
                    id,
                    antes,
                    visibles,
                } => {
                    let s = vista::seccion_lista(lista);
                    let Some(m) = ctx.galeria.manifest() else {
                        return;
                    };
                    let Some(ids) = vista::mover(&m.ids_por_orden(s), &id, antes, &visibles) else {
                        return;
                    };
                    cambio(
                        ctx,
                        o,
                        "Guardando el orden…",
                        move |g, base| g.ordenar(s, ids, base),
                        None,
                    );
                }
                Orden::AnadirIntegrante { nombre } => {
                    let texto = format!("«{}» se añadió al equipo", nombre.trim());
                    cambio(
                        ctx,
                        o,
                        "Añadiendo al equipo…",
                        move |g, base| g.agregar_integrante(&nombre, base),
                        Some(texto),
                    );
                }
                Orden::BuscarSueltos => buscar_sueltos(ctx, true),
                _ => {}
            }
        }
    }
}

fn recargar(ctx: &Ctx, manual: bool) {
    // las lecturas automáticas (cada pocos segundos) son silenciosas: sin cartel ni registro
    // salvo que la galería haya cambiado (alguien del equipo publicó algo)
    let silenciosa = !manual && bloquear(&ctx.conexion).cargada;
    if !silenciosa {
        ctx.trabajando(Some("Leyendo la galería…".into()));
    }
    let r = ctx.galeria.cargar().esperar();
    if !silenciosa {
        ctx.trabajando(None);
    }
    match r {
        Ok(m) => {
            static ULTIMA: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);
            let cambio = ULTIMA.swap(m.revision as u64, std::sync::atomic::Ordering::Relaxed) != m.revision as u64;
            let primera = !bloquear(&ctx.conexion).cargada;
            bloquear(&ctx.conexion).cargada = true;
            ctx.marcar_en_linea();
            if !silenciosa || cambio {
                ctx.anotar(
                    Severidad::Info,
                    &format!(
                        "Galería leída: revisión {}, {} piezas, {} en el equipo.",
                        m.revision,
                        m.piezas.len(),
                        m.equipo.len()
                    ),
                );
                ctx.publicar_vista(&m);
                if silenciosa && cambio {
                    ctx.aviso(Gravedad::Info, format!("El equipo publicó cambios · revisión {}.", m.revision), None);
                }
            }
            if primera || manual {
                buscar_sueltos(ctx, false);
            }
            if manual {
                ctx.aviso(
                    Gravedad::Info,
                    format!("Galería recargada · revisión {}.", m.revision),
                    None,
                );
            }
        }
        Err(e) => {
            ctx.anotar(
                Severidad::Error,
                &format!("No se pudo leer la galería: {}", e.mensaje),
            );
            let reintentable = matches!(
                e.codigo,
                Codigo::SinConexion | Codigo::Imagekit | Codigo::Desfasado | Codigo::Incierto
            );
            let mut c = bloquear(&ctx.conexion);
            c.en_linea = false;
            c.mensaje = e.mensaje.clone();
            c.fallos += 1;
            let primero = c.fallos == 1;
            let espera =
                reintentable.then(|| ctx.reintentos[(c.fallos - 1).min(ctx.reintentos.len() - 1)]);
            c.proximo = espera.map(|d| Instant::now() + d);
            c.ultimo_mostrado = espera.map(|d| d.as_secs());
            drop(c);
            if matches!(
                e.codigo,
                Codigo::SinConexion | Codigo::Clave | Codigo::Imagekit
            ) {
                ctx.enviar(Evento::Conexion(EstadoConexion::SinConexion {
                    mensaje: e.mensaje.clone(),
                    reintento_s: espera.map(|d| d.as_secs()),
                }));
            }
            // un error persistente por racha (no uno por cada reintento automático)
            if manual || primero {
                let extra = match espera {
                    Some(d) => format!(" Se volverá a intentar sola en {} s.", d.as_secs()),
                    None => String::new(),
                };
                ctx.aviso(
                    Gravedad::Error,
                    format!("{}{extra}", e.mensaje),
                    Some(Orden::Recargar),
                );
            }
        }
    }
}

fn buscar_sueltos(ctx: &Ctx, manual: bool) {
    if manual {
        ctx.trabajando(Some("Buscando archivos sueltos…".into()));
    }
    let r = ctx.galeria.listar_sueltos().esperar();
    if manual {
        ctx.trabajando(None);
    }
    match r {
        Ok(lista) => {
            *bloquear(&ctx.sueltos) = lista.iter().map(vista::suelto).collect();
            if let Some(m) = ctx.galeria.manifest() {
                ctx.publicar_vista(&m);
            }
            if manual {
                let n = lista.len();
                ctx.aviso(
                    Gravedad::Info,
                    if n == 0 {
                        "No hay archivos sueltos.".to_string()
                    } else {
                        format!("{n} archivo(s) suelto(s) en ImageKit.")
                    },
                    None,
                );
            }
        }
        Err(e) => {
            ctx.anotar(
                Severidad::Error,
                &format!("No se pudieron listar los archivos sueltos: {}", e.mensaje),
            );
            if manual {
                ctx.marcar_error(&e);
                ctx.aviso(Gravedad::Error, e.mensaje, Some(Orden::BuscarSueltos));
            }
        }
    }
}

/// Un cambio sin imagen: espera el resultado y lo cuenta (o deja el error persistente con
/// «Reintentar», que repite la misma orden).
fn cambio(
    ctx: &Ctx,
    original: Orden,
    trabajando: &str,
    f: impl FnOnce(&Galeria, u64) -> Tarea<Resultado>,
    ok: Option<String>,
) {
    let Some(base) = ctx.revision() else { return };
    ctx.trabajando(Some(trabajando.into()));
    let r = f(&ctx.galeria, base).esperar();
    ctx.trabajando(None);
    terminar_cambio(ctx, original, r, ok);
}

fn terminar_cambio(
    ctx: &Ctx,
    original: Orden,
    r: Result<Resultado, ErrorGaleria>,
    ok: Option<String>,
) {
    match r {
        Ok(res) => {
            ctx.marcar_en_linea();
            ctx.publicar_vista(&res.manifest);
            if let Some(t) = ok {
                let t = format!("{t} · revisión {}.", res.manifest.revision);
                ctx.anotar(Severidad::Info, &t);
                ctx.aviso(Gravedad::Bien, t, None);
            } else {
                ctx.anotar(
                    Severidad::Info,
                    &format!("Guardado · revisión {}.", res.manifest.revision),
                );
            }
            for a in res.avisos {
                ctx.anotar(Severidad::Info, &a);
                ctx.aviso(Gravedad::Info, a, None);
            }
        }
        Err(e) => {
            ctx.anotar(Severidad::Error, &e.mensaje);
            ctx.marcar_error(&e);
            ctx.aviso(Gravedad::Error, e.mensaje.clone(), Some(original));
            if matches!(
                e.codigo,
                Codigo::AMedias | Codigo::Pisado | Codigo::Incierto
            ) {
                buscar_sueltos(ctx, false);
            }
        }
    }
}

fn borrar(ctx: &Ctx, obj: Objetivo, original: Orden) {
    match &obj {
        Objetivo::Suelto(file_id) => {
            ctx.trabajando(Some("Borrando el archivo suelto…".into()));
            let r = ctx.galeria.borrar_suelto(file_id).esperar();
            ctx.trabajando(None);
            match r {
                Ok(m) => {
                    ctx.anotar(Severidad::Info, &m);
                    ctx.aviso(Gravedad::Bien, m, None);
                    buscar_sueltos(ctx, false);
                }
                Err(e) => {
                    ctx.anotar(Severidad::Error, &e.mensaje);
                    ctx.marcar_error(&e);
                    ctx.aviso(Gravedad::Error, e.mensaje, Some(original));
                }
            }
        }
        Objetivo::LogoDe(id) => {
            let id = id.clone();
            let nombre = ctx
                .galeria
                .manifest()
                .and_then(|m| m.integrante(&id).map(|p| p.nombre.clone()))
                .unwrap_or_default();
            cambio(
                ctx,
                original,
                "Quitando el logo…",
                move |g, base| g.quitar_imagen_integrante(&id, base),
                Some(format!("Se quitó el logo de {nombre}")),
            );
        }
        _ => {
            let Some((s, id)) = vista::seccion_de(&obj) else {
                return;
            };
            let id = id.to_string();
            let que = ctx
                .galeria
                .manifest()
                .map(|m| nombre_elemento(&m, s, &id))
                .unwrap_or_default();
            cambio(
                ctx,
                original,
                "Borrando…",
                move |g, base| g.borrar(s, &id, base),
                Some(format!("Borrado: {que}")),
            );
        }
    }
}

fn nombre_elemento(m: &Manifest, s: Seccion, id: &str) -> String {
    match s {
        Seccion::Piezas => m.pieza(id).map(|p| format!("«{}»", p.titulo)),
        Seccion::Equipo => m.integrante(id).map(|p| p.nombre.clone()),
        Seccion::Portada => m.portada.iter().find(|p| p.id == id).map(|p| {
            format!(
                "la imagen del panel {}",
                axar_core::NOMBRE_HUECO
                    .get(p.orden as usize)
                    .unwrap_or(&"?")
            )
        }),
        Seccion::Marca => m.marca.iter().find(|p| p.id == id).map(|p| {
            if p.titulo.is_empty() {
                "un logo".to_string()
            } else {
                format!("«{}»", p.titulo)
            }
        }),
    }
    .unwrap_or_else(|| "el elemento".into())
}

fn editar(ctx: &Ctx, obj: Objetivo, e: Edicion, original: Orden) {
    let Some((s, id)) = vista::seccion_de(&obj) else {
        return ctx.aviso(Gravedad::Error, "Eso no se puede editar.", None);
    };
    if let Some(a) = &e.alt {
        if a.es.trim().is_empty() || a.en.trim().is_empty() {
            return ctx.aviso(
                Gravedad::Error,
                "Falta el texto alternativo en español y en inglés. No se ha cambiado nada.",
                None,
            );
        }
    }
    let c = EdicionPedida {
        titulo: e.titulo,
        nombre: e.nombre,
        tipo: None,
        autor: e.autor,
        destacada: e.destacada,
        alt: e.alt.map(|a| Alt::nuevo(&a.es, &a.en)),
    };
    let id = id.to_string();
    let que = ctx
        .galeria
        .manifest()
        .map(|m| nombre_elemento(&m, s, &id))
        .unwrap_or_default();
    cambio(
        ctx,
        original,
        "Guardando los cambios…",
        move |g, base| g.editar(s, &id, c, base),
        Some(format!("Guardado: {que}")),
    );
}

fn datos_publicacion(destino: &Destino, d: &DatosBorrador) -> DatosPublicacion {
    let alt = Some(Alt::nuevo(&d.alt_es, &d.alt_en));
    let base = DatosPublicacion {
        titulo: d.titulo.clone(),
        alt,
        ..Default::default()
    };
    match destino {
        Destino::Piezas { tipo, .. } => DatosPublicacion {
            seccion: Some(Seccion::Piezas),
            tipo: Some(vista::tipo_a_nucleo(d.tipo.unwrap_or(*tipo))),
            autor: (!d.autor.is_empty()).then(|| d.autor.clone()),
            destacada: d.destacada,
            ..base
        },
        Destino::Portada { panel } => DatosPublicacion {
            seccion: Some(Seccion::Portada),
            hueco: Some(*panel as i64),
            ..base
        },
        Destino::Logo { integrante } => DatosPublicacion {
            seccion: Some(Seccion::Equipo),
            integrante: Some(integrante.clone()),
            titulo: String::new(),
            ..base
        },
        Destino::Marca => DatosPublicacion {
            seccion: Some(Seccion::Marca),
            ..base
        },
    }
}

fn publicar(ctx: &Ctx, borrador: u64, datos: DatosBorrador) {
    let fallar = |m: String, reintentar: bool| {
        ctx.anotar(Severidad::Error, &format!("No se publicó: {m}"));
        ctx.enviar(Evento::PublicacionFallida {
            borrador,
            mensaje: m.clone(),
        });
        ctx.aviso(
            Gravedad::Error,
            m,
            reintentar.then(|| Orden::Publicar {
                borrador,
                datos: datos.clone(),
            }),
        );
    };
    let Some(p) = bloquear(&ctx.pendientes).get(&borrador).cloned() else {
        return fallar(
            "Ese borrador ya no existe (se descartó). Vuelve a soltar la imagen.".into(),
            false,
        );
    };
    let Some(b) = ctx.borradores.obtener(&p.clave) else {
        return fallar("El borrador caducó (duran 3 horas sin publicar) o aún no está listo. Vuelve a soltar la imagen.".into(), false);
    };
    // la regla del panel, también aquí: sin texto alternativo en los dos idiomas no se sube nada
    let (falta_es, falta_en) = datos.falta_alt();
    if falta_es || falta_en {
        return fallar("Falta el texto alternativo en español y en inglés (describe lo que se ve, para quien no puede verlo). No se ha subido nada.".into(), false);
    }
    let Some(m0) = ctx.galeria.manifest() else {
        return;
    };
    let antes = m0.rutas_usadas();
    let titulo = if datos.titulo.trim().is_empty() {
        p.nombre.clone()
    } else {
        datos.titulo.trim().to_string()
    };
    ctx.trabajando(Some(format!("Publicando «{titulo}»…")));
    let r = ctx
        .galeria
        .publicar(b, datos_publicacion(&p.destino, &datos), m0.revision)
        .esperar();
    ctx.trabajando(None);
    match r {
        Ok(res) => {
            ctx.marcar_en_linea();
            ctx.borradores.quitar(&p.clave);
            bloquear(&ctx.pendientes).remove(&borrador);
            // la vista previa de lo publicado ya está decodificada: no se vuelve a leer
            for ruta in res.manifest.rutas_usadas().difference(&antes) {
                ctx.cargador.marcar(ruta);
                if let Some(px) = &p.pixeles {
                    ctx.enviar(Evento::Imagen {
                        id: ruta.clone(),
                        pixeles: px.clone(),
                    });
                }
            }
            ctx.enviar(Evento::Publicado { borrador });
            ctx.publicar_vista(&res.manifest);
            let t = format!("Publicada «{titulo}» · revisión {}.", res.manifest.revision);
            ctx.anotar(Severidad::Info, &t);
            ctx.aviso(Gravedad::Bien, t, None);
            for a in res.avisos {
                ctx.anotar(Severidad::Info, &a);
                ctx.aviso(Gravedad::Info, a, None);
            }
        }
        Err(e) => {
            ctx.marcar_error(&e);
            fallar(e.mensaje.clone(), true);
            if matches!(
                e.codigo,
                Codigo::AMedias | Codigo::Pisado | Codigo::Incierto
            ) {
                buscar_sueltos(ctx, false);
            }
        }
    }
}

/// Servicio mínimo cuando no se puede administrar la galería real (sin credenciales):
/// enseña «Configurar acceso» y solo atiende «Copiar diagnóstico».
pub fn sin_acceso(
    con: ConexionApp,
    acceso: AccesoPendiente,
    info: InfoApp,
    registro: Option<RegistroArchivo>,
    despertar: Despertar,
) -> JoinHandle<()> {
    std::thread::Builder::new()
        .name("axar-servicio-sin-acceso".into())
        .spawn(move || {
            let enviar = |e: Evento| {
                let _ = con.eventos.send(e);
                despertar();
            };
            enviar(Evento::Modo { demo: false });
            enviar(Evento::Acceso(Some(acceso)));
            for o in con.ordenes {
                match &o {
                    Orden::GuardarAcceso { endpoint, clave, hook } => {
                        enviar(Evento::EstadoAcceso(Some(EstadoAcceso::Comprobando)));
                        match comprobar_y_guardar_acceso(endpoint, clave.contenido(), hook.contenido()) {
                            Ok(()) => {
                                if let Some(r) = &registro {
                                    r.info("Acceso a ImageKit comprobado y guardado en el Administrador de credenciales de Windows.");
                                }
                                reiniciar_app(&[]);
                            }
                            Err(m) => enviar(Evento::EstadoAcceso(Some(EstadoAcceso::Fallo(m)))),
                        }
                        continue;
                    }
                    Orden::UsarDemo => {
                        reiniciar_app(&["--demo"]);
                        continue;
                    }
                    Orden::ImportarAcceso { contrasena } => {
                        enviar(Evento::EstadoAcceso(Some(EstadoAcceso::Comprobando)));
                        match importar_acceso(contrasena.contenido()) {
                            Ok(Some(())) => {
                                if let Some(r) = &registro {
                                    r.info("Acceso importado desde un archivo .axaraccess y guardado en el Administrador de credenciales de Windows.");
                                }
                                reiniciar_app(&[]);
                            }
                            Ok(None) => enviar(Evento::EstadoAcceso(None)),
                            Err(m) => enviar(Evento::EstadoAcceso(Some(EstadoAcceso::Fallo(m)))),
                        }
                        continue;
                    }
                    _ => {}
                }
                if o == Orden::CopiarDiagnostico {
                    let id = Identidad::nueva("—");
                    let d = crate::diagnostico::componer(&crate::diagnostico::Datos {
                        info: &info,
                        demo: false,
                        identidad: &id,
                        manifest: None,
                        capas: axar_sync::CapasActivas {
                            revision: false,
                            turno: false,
                            verificacion: false,
                            detalle_turno: "sin acceso".into(),
                        },
                        borradores: 0,
                        errores_sesion: 0,
                        ultimos_errores: registro
                            .as_ref()
                            .map(|r| r.ultimos_errores())
                            .unwrap_or_default(),
                        actualizador: String::new(),
                        registro: registro.as_ref(),
                    });
                    enviar(Evento::Diagnostico(d));
                }
            }
        })
        .expect("hilo del servicio")
}

/// Prueba el acceso con una petición real (listar una carpeta) y, si ImageKit lo acepta, lo
/// guarda en el Administrador de credenciales de Windows. Los textos nunca llevan la clave.
fn comprobar_y_guardar_acceso(endpoint: &str, clave: &str, hook: &str) -> Result<(), String> {
    if !hook.trim().is_empty() {
        crate::despliegue::validar(hook)?;
    }
    use axar_core::Secreto;
    use axar_imagekit::Almacen;
    let endpoint = endpoint.trim();
    let cliente = crate::credenciales::construir_cliente(crate::credenciales::Credenciales {
        url_endpoint: endpoint.to_string(),
        clave: Secreto::from(clave.trim()),
    })?;
    match cliente.listar("/axar-gallery") {
        Ok(_) => {}
        // la carpeta puede no existir todavía: la clave sí fue aceptada
        Err(e) if e.estado == 404 => {}
        Err(e) if e.estado == 401 || e.estado == 403 => {
            return Err("ImageKit rechazó esa clave. Revisa que sea la clave PRIVADA de esta cuenta y que no tenga espacios.".into());
        }
        Err(e) if e.estado == 0 => {
            return Err("No hay conexión con ImageKit. Revisa tu internet y vuelve a intentarlo.".into());
        }
        Err(e) => {
            return Err(format!("ImageKit respondió con un error ({}). Inténtalo de nuevo.", e.estado));
        }
    }
    crate::credenciales::AlmacenWindows::guardar(endpoint, &Secreto::from(clave.trim()))?;
    if !hook.trim().is_empty() {
        crate::credenciales::AlmacenWindows::guardar_hook(hook)?;
    }
    Ok(())
}

/// Abre otra copia de la app (conservando `--datos`) y cierra esta.
fn reiniciar_app(extra: &[&str]) {
    let mut args: Vec<String> = Vec::new();
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--demo" | "--real" => {}
            "--datos" | "--nombre" => {
                args.push(a);
                if let Some(v) = it.next() {
                    args.push(v);
                }
            }
            _ => args.push(a),
        }
    }
    args.extend(extra.iter().map(|s| s.to_string()));
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe)
            .args(args)
            .env("AXAR_REINICIO", "1")
            .spawn();
    }
    std::process::exit(0);
}

/// Acceso de esta instalación: Administrador de credenciales o, para pruebas manuales, el entorno.
fn acceso_actual() -> Option<crate::credenciales::Credenciales> {
    use crate::credenciales::{AlmacenWindows, ProveedorCredenciales, SoloEntorno};
    AlmacenWindows
        .obtener()
        .ok()
        .or_else(|| SoloEntorno::del_proceso().obtener().ok())
}

/// Pide dónde guardar y crea el archivo de acceso cifrado. `Ok(None)` = la persona canceló.
fn exportar_acceso(contrasena: &str) -> Result<Option<String>, String> {
    let c = acceso_actual().ok_or("Esta instalación no tiene un acceso guardado que compartir.")?;
    let acceso = axar_secrets::Acceso { endpoint: c.url_endpoint.clone(), clave: c.clave.exponer().to_string(), hook: crate::credenciales::AlmacenWindows::leer_hook().map(|h| h.exponer().to_string()).unwrap_or_default() };
    let bytes = axar_secrets::crear(&acceso, contrasena, axar_secrets::Coste::FUERTE).map_err(|e| e.to_string())?;
    drop(acceso);
    let Some(ruta) = rfd::FileDialog::new()
        .set_title("Guardar el archivo de acceso")
        .set_file_name("acceso-axar.axaraccess")
        .add_filter("Acceso de AXAR", &["axaraccess"])
        .save_file()
    else {
        return Ok(None);
    };
    std::fs::write(&ruta, bytes).map_err(|e| format!("No se pudo guardar el archivo: {e}"))?;
    Ok(Some(ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()))
}

/// Pide el archivo, lo descifra, comprueba la clave con ImageKit y la guarda en Windows.
/// `Ok(None)` = la persona canceló.
fn importar_acceso(contrasena: &str) -> Result<Option<()>, String> {
    let Some(ruta) = rfd::FileDialog::new()
        .set_title("Elegir el archivo de acceso")
        .add_filter("Acceso de AXAR", &["axaraccess"])
        .pick_file()
    else {
        return Ok(None);
    };
    let bytes = std::fs::read(&ruta).map_err(|e| format!("No se pudo leer el archivo: {e}"))?;
    if bytes.len() > 4096 {
        return Err("Ese archivo es demasiado grande para ser un archivo de acceso.".into());
    }
    let acceso = axar_secrets::abrir(&bytes, contrasena).map_err(|e| e.to_string())?;
    comprobar_y_guardar_acceso(&acceso.endpoint, &acceso.clave, &acceso.hook)?;
    Ok(Some(()))
}
