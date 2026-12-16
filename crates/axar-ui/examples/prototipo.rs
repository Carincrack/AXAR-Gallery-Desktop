//! Prototipo de la interfaz de AXAR Gallery Desktop (fase 1).
//!
//! `cargo run -p axar-ui --release --example prototipo`
//!
//! Variables de entorno:
//! - `AXAR_RENDER=glow|wgpu` — renderizador (por defecto glow). wgpu se fuerza a DX12.
//! - `AXAR_GUION=capturas|medir` — recorrido automático (capturas PNG o mediciones) y cierre.
//! - `AXAR_SALIDA=<carpeta>` — dónde guardar capturas y medidas (por defecto docs/capturas).
//!
//! Todo lo que hay detrás de la interfaz está SIMULADO aquí: ImageKit, compresión,
//! publicación y actualizaciones. Las fotos son las de muestra de la galería
//! (recursos/muestras), solo para pruebas: su licencia no está confirmada y no se distribuyen.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axar_ui::eframe::{self, egui};
use axar_ui::modelo::*;
use axar_ui::{conectar, AxarApp, Seccion};

const MUESTRAS: [(&str, &str, Tipo, &str, bool); 12] = [
    ("muestra-01", "Cañón", Tipo::Conceptos, "i1", true),
    ("muestra-02", "Figura", Tipo::Arte, "i2", true),
    ("muestra-03", "Ruta", Tipo::Edits, "i1", false),
    ("muestra-04", "Volumen", Tipo::Modelos, "i1", false),
    ("muestra-05", "Vertical", Tipo::Arte, "i2", false),
    ("muestra-06", "Horizonte", Tipo::Conceptos, "i2", false),
    ("muestra-07", "Criatura", Tipo::Modelos, "i2", false),
    ("muestra-08", "Retrato", Tipo::Arte, "i1", false),
    ("muestra-09", "Entorno", Tipo::Conceptos, "i1", false),
    ("muestra-10", "Secuencia", Tipo::Edits, "i1", false),
    ("muestra-11", "Objeto", Tipo::Modelos, "i2", false),
    ("muestra-12", "Atmósfera", Tipo::Edits, "i2", true),
];

fn carpeta_muestras() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../recursos/muestras")
}

fn hora() -> String {
    let s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    // hora UTC aproximada; en la app real la da axar-app con la zona local
    format!("{:02}:{:02}:{:02}", (s / 3600) % 24, (s / 60) % 60, s % 60)
}

fn decodificar(ruta: &Path, max: u32) -> Result<(Pixeles, u64), String> {
    let bytes =
        std::fs::read(ruta).map_err(|e| format!("No se pudo leer «{}»: {e}", ruta.display()))?;
    let img = image::load_from_memory(&bytes).map_err(|_| {
        format!(
            "«{}» no es un JPG o PNG válido (el prototipo solo decodifica esos dos; el motor real será axar-imaging).",
            ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        )
    })?;
    let img = if img.width().max(img.height()) > max {
        img.thumbnail(max, max)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Ok((
        Pixeles {
            ancho: rgba.width(),
            alto: rgba.height(),
            rgba: Arc::from(rgba.into_raw().into_boxed_slice()),
        },
        bytes.len() as u64,
    ))
}

// ------------------------------------------------------------------------------------
// Simulador: hace de «resto de la app» detrás del canal Orden/Evento
// ------------------------------------------------------------------------------------

struct Simulador {
    tx: Sender<Evento>,
    ctx: egui::Context,
    g: VistaGaleria,
    siguiente: u64,
    publicaciones: u32,
    borradores: Vec<(u64, Destino, ImagenVista)>,
    act_inicio: Option<Instant>,
}

impl Simulador {
    fn enviar(&self, e: Evento) {
        let _ = self.tx.send(e);
        self.ctx.request_repaint();
    }
    fn registro(&self, gravedad: Gravedad, texto: impl Into<String>) {
        self.enviar(Evento::Registro(EntradaRegistro {
            hora: hora(),
            gravedad,
            texto: texto.into(),
        }));
    }
    fn galeria_inicial() -> VistaGaleria {
        let dims: Vec<(u32, u32, u64)> = MUESTRAS
            .iter()
            .map(|(a, ..)| {
                let ruta = carpeta_muestras().join(format!("{a}.jpg"));
                let bytes = std::fs::metadata(&ruta).map(|m| m.len()).unwrap_or(0);
                let (w, h) = image::image_dimensions(&ruta).unwrap_or((1600, 1000));
                (w, h, bytes)
            })
            .collect();
        let piezas = MUESTRAS
            .iter()
            .zip(&dims)
            .map(|((a, t, tipo, autor, dest), (w, h, b))| PiezaVista {
                id: a.to_string(),
                titulo: t.to_string(),
                tipo: *tipo,
                autor: autor.to_string(),
                destacada: *dest,
                imagen: ImagenVista {
                    id: a.to_string(),
                    ancho: *w,
                    alto: *h,
                    bytes: *b,
                },
                alt: AltVista::default(),
            })
            .collect();
        let img = |a: &str, i: usize| ImagenVista {
            id: a.to_string(),
            ancho: dims[i].0,
            alto: dims[i].1,
            bytes: dims[i].2,
        };
        VistaGaleria {
            revision: 9,
            piezas,
            // una imagen subida para el panel 3 (Edits): la galería la coloca en el 1.º → aviso
            portada: vec![PortadaVista {
                id: "portada-edits".into(),
                orden: 2,
                imagen: img("muestra-12", 11),
                titulo: String::new(),
                alt: AltVista::default(),
            }],
            equipo: vec![
                IntegranteVista {
                    id: "i1".into(),
                    nombre: "Integrante 1".into(),
                    logo: None,
                    alt: AltVista::default(),
                },
                IntegranteVista {
                    id: "i2".into(),
                    nombre: "Integrante 2".into(),
                    logo: None,
                    alt: AltVista::default(),
                },
            ],
            marca: vec![LogoVista {
                id: "logo-1".into(),
                titulo: "Logo".into(),
                imagen: img("muestra-06", 5),
                alt: AltVista::default(),
            }],
            sueltos: vec![SueltoVista {
                file_id: "suelto-1".into(),
                ruta: "/axar-gallery/piezas/arte/figura-1410818787.avif (simulado)".into(),
                bytes: 186_778,
                reciente: false,
            }],
        }
    }

    fn arrancar(&mut self, con_actualizacion: bool) {
        self.enviar(Evento::Modo { demo: true });
        self.enviar(Evento::Galeria(self.g.clone()));
        self.registro(
            Gravedad::Info,
            "Galería leída de ImageKit (simulado): revisión 9, 12 piezas.",
        );
        self.registro(Gravedad::Error, "No se pudo borrar «portada-edits-a494e27381.avif» de ImageKit (simulado): la pieza ya salió del índice.");
        // fotos: se decodifican en paralelo y llegan según estén
        for (a, ..) in MUESTRAS {
            let tx = self.tx.clone();
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                if let Ok((px, _)) = decodificar(&carpeta_muestras().join(format!("{a}.jpg")), 1600)
                {
                    let _ = tx.send(Evento::Imagen {
                        id: a.to_string(),
                        pixeles: px,
                    });
                    ctx.request_repaint();
                }
            });
        }
        if con_actualizacion {
            self.act_inicio = None;
            let tx = self.tx.clone();
            let ctx = self.ctx.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(3));
                let _ = tx.send(Evento::Actualizacion(Some(disponible())));
                ctx.request_repaint();
            });
        }
    }

    fn atender(&mut self, o: Orden) {
        match o {
            Orden::Recargar => {
                self.enviar(Evento::Galeria(self.g.clone()));
                self.enviar(Evento::Aviso {
                    gravedad: Gravedad::Info,
                    texto: "Galería recargada (simulado).".into(),
                    reintentar: None,
                });
            }
            Orden::PrepararArchivos { destino, rutas } => {
                for ruta in rutas {
                    let id = self.siguiente;
                    self.siguiente += 1;
                    let nombre = ruta
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.enviar(Evento::BorradorNuevo {
                        borrador: id,
                        nombre_archivo: nombre.clone(),
                        destino: destino.clone(),
                    });
                    let tx = self.tx.clone();
                    let ctx = self.ctx.clone();
                    let (tx2, destino2) = (self.tx.clone(), destino.clone());
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_millis(1200));
                        match decodificar(&ruta, 1600) {
                            Ok((px, bytes)) => {
                                let clave = format!("borrador:{id}");
                                let vista = ImagenVista {
                                    id: clave.clone(),
                                    ancho: px.ancho,
                                    alto: px.alto,
                                    bytes: (bytes as f64 * 0.919) as u64,
                                };
                                let informe = InformeCompresion {
                                    bytes_antes: bytes,
                                    bytes_despues: vista.bytes,
                                    formato: "AVIF · calidad 70".into(),
                                    ancho: px.ancho,
                                    alto: px.alto,
                                    ssim: Some(0.9927),
                                    ssim_peor_zona: Some(0.985),
                                    psnr: Some(41.0),
                                    intentos: 10,
                                    sin_perdida_visible: true,
                                    veredicto:
                                        "(Simulado) Sin pérdida visible según nuestra medida."
                                            .into(),
                                    candidatos: Vec::new(),
                                    milisegundos: 1200,
                                };
                                let _ = tx.send(Evento::Imagen {
                                    id: clave,
                                    pixeles: px,
                                });
                                let _ = tx.send(Evento::BorradorListo {
                                    borrador: id,
                                    informe,
                                    vista: vista.clone(),
                                });
                                let _ = tx2.send(Evento::Registro(EntradaRegistro {
                                    hora: hora(),
                                    gravedad: Gravedad::Info,
                                    texto: format!(
                                        "«{nombre}» comprimida (simulado) para {destino2:?}."
                                    ),
                                }));
                            }
                            Err(m) => {
                                let _ = tx.send(Evento::BorradorFallido {
                                    borrador: id,
                                    mensaje: m,
                                });
                            }
                        }
                        ctx.request_repaint();
                    });
                    // se recuerda para publicar
                    self.borradores.push((
                        id,
                        destino.clone(),
                        ImagenVista {
                            id: format!("borrador:{id}"),
                            ancho: 1,
                            alto: 1,
                            bytes: 0,
                        },
                    ));
                }
            }
            Orden::Publicar { borrador, datos } => {
                self.publicaciones += 1;
                if self.publicaciones == 1 {
                    // el primer intento falla siempre: así se ve el error persistente
                    let m = format!(
                        "La imagen se subió, pero no se pudo guardar el índice de la galería, así que la imagen («pieza-{borrador}.avif») se ha retirado de ImageKit para no dejar nada a medias. La galería sigue como estaba. Tu borrador sigue aquí: vuelve a intentarlo."
                    );
                    self.enviar(Evento::PublicacionFallida {
                        borrador,
                        mensaje: m.clone(),
                    });
                    self.enviar(Evento::Aviso {
                        gravedad: Gravedad::Error,
                        texto: m.clone(),
                        reintentar: Some(Orden::Publicar { borrador, datos }),
                    });
                    self.registro(Gravedad::Error, m);
                    return;
                }
                let Some((_, destino, _)) =
                    self.borradores.iter().find(|b| b.0 == borrador).cloned()
                else {
                    return;
                };
                let img = ImagenVista {
                    id: format!("borrador:{borrador}"),
                    ancho: 1600,
                    alto: 1000,
                    bytes: 263_782,
                };
                match destino {
                    Destino::Piezas { tipo, .. } => self.g.piezas.insert(
                        0,
                        PiezaVista {
                            id: format!("p{borrador}"),
                            titulo: datos.titulo.clone(),
                            tipo: datos.tipo.unwrap_or(tipo),
                            autor: datos.autor.clone(),
                            destacada: datos.destacada,
                            imagen: img,
                            alt: AltVista {
                                es: datos.alt_es.clone(),
                                en: datos.alt_en.clone(),
                            },
                        },
                    ),
                    Destino::Portada { panel } => {
                        self.g.portada.retain(|p| p.orden != panel);
                        self.g.portada.push(PortadaVista {
                            id: format!("portada{borrador}"),
                            orden: panel,
                            imagen: img,
                            titulo: datos.titulo.clone(),
                            alt: AltVista::default(),
                        });
                    }
                    Destino::Logo { integrante } => {
                        if let Some(a) = self.g.equipo.iter_mut().find(|a| a.id == integrante) {
                            a.logo = Some(img);
                        }
                    }
                    Destino::Marca => self.g.marca.push(LogoVista {
                        id: format!("logo{borrador}"),
                        titulo: datos.titulo.clone(),
                        imagen: img,
                        alt: AltVista::default(),
                    }),
                }
                self.g.revision += 1;
                self.enviar(Evento::Publicado { borrador });
                self.enviar(Evento::Galeria(self.g.clone()));
                self.enviar(Evento::Aviso {
                    gravedad: Gravedad::Bien,
                    texto: format!(
                        "Publicada «{}» (simulado). Revisión {}.",
                        datos.titulo, self.g.revision
                    ),
                    reintentar: None,
                });
                self.registro(
                    Gravedad::Bien,
                    format!("Publicada «{}» (simulado).", datos.titulo),
                );
            }
            Orden::Descartar { borrador } => self.borradores.retain(|b| b.0 != borrador),
            Orden::Borrar(obj) => {
                let que = format!("{obj:?}");
                match obj {
                    Objetivo::Pieza(id) => self.g.piezas.retain(|p| p.id != id),
                    Objetivo::Portada(id) => self.g.portada.retain(|p| p.id != id),
                    Objetivo::Integrante(id) => self.g.equipo.retain(|a| a.id != id),
                    Objetivo::LogoDe(id) => {
                        if let Some(a) = self.g.equipo.iter_mut().find(|a| a.id == id) {
                            a.logo = None;
                        }
                    }
                    Objetivo::Marca(id) => self.g.marca.retain(|l| l.id != id),
                    Objetivo::Suelto(id) => self.g.sueltos.retain(|s| s.file_id != id),
                }
                self.g.revision += 1;
                self.enviar(Evento::Galeria(self.g.clone()));
                self.enviar(Evento::Aviso {
                    gravedad: Gravedad::Info,
                    texto: format!("Borrado (simulado): {que}. El archivo se borró de ImageKit."),
                    reintentar: None,
                });
                self.registro(Gravedad::Info, format!("Borrado {que} (simulado)."));
            }
            Orden::CambiarDestacada { pieza } => {
                if let Some(p) = self.g.piezas.iter_mut().find(|p| p.id == pieza) {
                    p.destacada = !p.destacada;
                }
                self.g.revision += 1;
                self.enviar(Evento::Galeria(self.g.clone()));
            }
            Orden::Mover {
                lista, id, antes, ..
            } => {
                fn mover<T>(v: &mut [T], i: Option<usize>, antes: bool) {
                    if let Some(i) = i {
                        if antes && i > 0 {
                            v.swap(i, i - 1);
                        } else if !antes && i + 1 < v.len() {
                            v.swap(i, i + 1);
                        }
                    }
                }
                match lista {
                    Lista::Piezas => {
                        let i = self.g.piezas.iter().position(|p| p.id == id);
                        mover(&mut self.g.piezas, i, antes)
                    }
                    Lista::Equipo => {
                        let i = self.g.equipo.iter().position(|p| p.id == id);
                        mover(&mut self.g.equipo, i, antes)
                    }
                    Lista::Marca => {
                        let i = self.g.marca.iter().position(|p| p.id == id);
                        mover(&mut self.g.marca, i, antes)
                    }
                }
                self.g.revision += 1;
                self.enviar(Evento::Galeria(self.g.clone()));
            }
            Orden::AnadirIntegrante { nombre } => {
                let id = format!("i{}", self.g.equipo.len() + 1 + self.siguiente as usize);
                self.g.equipo.push(IntegranteVista {
                    id,
                    nombre: nombre.clone(),
                    logo: None,
                    alt: AltVista::default(),
                });
                self.g.revision += 1;
                self.enviar(Evento::Galeria(self.g.clone()));
                self.registro(
                    Gravedad::Bien,
                    format!("Añadido «{nombre}» al equipo (simulado)."),
                );
            }
            Orden::ActualizarAhora => self.act_inicio = Some(Instant::now()),
            Orden::PosponerActualizacion => {
                self.registro(Gravedad::Info, "Actualización pospuesta.")
            }
            Orden::CancelarPreparacion { .. }
            | Orden::Editar { .. }
            | Orden::BuscarSueltos
            | Orden::GuardarAcceso { .. }
            | Orden::GuardarHook { .. }
            | Orden::UsarDemo
            | Orden::ExportarAcceso { .. }
            | Orden::ImportarAcceso { .. }
            | Orden::CopiarDiagnostico => self.enviar(Evento::Aviso {
                gravedad: Gravedad::Info,
                texto: "El prototipo no simula esto: lo hace la app real (axar-app).".into(),
                reintentar: None,
            }),
        }
    }

    /// Avanza la actualización simulada: 3 s descargando, 0,8 s verificando, 1,2 s instalando.
    fn tic(&mut self) {
        let Some(t0) = self.act_inicio else { return };
        let t = t0.elapsed().as_secs_f32();
        let total = 18_874_368u64;
        let estado = if t < 3.0 {
            EstadoActualizacion::Descargando {
                nueva: "0.2.0".into(),
                hecho: (total as f32 * t / 3.0) as u64,
                total,
            }
        } else if t < 3.8 {
            EstadoActualizacion::Verificando {
                nueva: "0.2.0".into(),
            }
        } else if t < 5.0 {
            EstadoActualizacion::Instalando {
                nueva: "0.2.0".into(),
            }
        } else {
            self.act_inicio = None;
            if std::env::var("AXAR_ACT_FALLA").is_ok() {
                EstadoActualizacion::Fallida {
                    instalada: "0.1.0".into(),
                    motivo: "el SHA-256 del instalador no coincide con el firmado".into(),
                }
            } else {
                EstadoActualizacion::Correcta {
                    version: "0.2.0".into(),
                }
            }
        };
        self.enviar(Evento::Actualizacion(Some(estado)));
    }
}

fn disponible() -> EstadoActualizacion {
    EstadoActualizacion::Disponible {
        instalada: "0.1.0".into(),
        nueva: "0.2.0".into(),
        notas_es: "arrastrar varias imágenes a la vez, registro más claro y correcciones de la vista de teléfono.".into(),
        notas_en: "drag several images at once, clearer log and phone view fixes.".into(),
    }
}

// ------------------------------------------------------------------------------------
// Guion automático (capturas y mediciones)
// ------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Modo {
    Normal,
    Capturas,
    Medir,
}

struct Prototipo {
    app: AxarApp,
    modo: Modo,
    salida: PathBuf,
    render: String,
    eventos: Sender<Evento>,
    paso: usize,
    desde: Option<Instant>,
    pendientes: Arc<AtomicUsize>,
    inicio: Instant,
    t_fotos: Option<f64>,
    animando_hasta: Option<Instant>,
    escrito: bool,
    adaptador: String,
}

impl Prototipo {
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

    /// Avanza el guion de capturas. Cada paso espera `espera` segundos y luego actúa.
    fn guion_capturas(&mut self, ctx: &egui::Context) {
        if self.app.imagenes_cargadas() < 12 || self.pendientes.load(Ordering::SeqCst) > 0 {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        let t = self
            .desde
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f32();
        let esperas = [
            1.5, 1.0, 1.4, 1.0, 1.4, 1.0, 1.4, 1.0, 1.4, 1.0, 3.0, 1.0, 1.0, 1.4, 0.3, 1.0, 0.5,
            2.5,
        ];
        if self.paso >= esperas.len() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if t < esperas[self.paso] {
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        let (sal, pend) = (self.salida.clone(), self.pendientes.clone());
        let cap = |n: &str| Self::captura(&sal, &pend, ctx, n);
        let a = &mut self.app;
        let datos = |alt_en: &str| DatosBorrador {
            titulo: "Entorno".into(),
            autor: "i1".into(),
            tipo: Some(Tipo::Arte),
            destacada: true,
            alt_es: "Montañas con niebla sobre un valle verde".into(),
            alt_en: alt_en.into(),
        };
        match self.paso {
            0 => cap("01-oscuro-pc"),
            1 => {
                a.ir_a_seccion(Seccion::Galeria);
                a.pieza_resaltada = Some(1);
            }
            2 => cap("01b-oscuro-pc-galeria-controles"),
            3 => {
                a.pieza_resaltada = None;
                a.ir_a_seccion(Seccion::Equipo);
            }
            4 => cap("01c-oscuro-pc-equipo-marca"),
            5 => {
                a.ir_a_seccion(Seccion::Portada);
                a.opciones.claro = true;
                a.opciones.idioma = axar_ui::i18n::Idioma::En;
            }
            6 => cap("02-claro-pc-ingles"),
            7 => {
                a.opciones.claro = false;
                a.opciones.idioma = axar_ui::i18n::Idioma::Es;
                a.opciones.ancho = axar_ui::geometria::Ancho::Telefono;
            }
            8 => cap("03-oscuro-telefono"),
            9 => {
                a.opciones.ancho = axar_ui::geometria::Ancho::Pc;
                a.ir_a_seccion(Seccion::Destacadas);
                let ruta = carpeta_muestras().join("muestra-09.jpg");
                a.enviar_orden(Orden::PrepararArchivos {
                    destino: Destino::Piezas {
                        tipo: Tipo::Arte,
                        destacada: true,
                    },
                    rutas: vec![ruta],
                });
                a.abrir_cajon(Destino::Piezas {
                    tipo: Tipo::Arte,
                    destacada: true,
                });
            }
            10 => {
                a.rellenar_borrador(datos(""));
                a.ir_a_seccion(Seccion::Destacadas);
            }
            11 => cap("04-cajon-subida"),
            12 => {
                let _ = self.eventos.send(Evento::Actualizacion(Some(disponible())));
                a.cerrar_cajon();
                a.ir_a_seccion(Seccion::Portada);
            }
            13 => cap("05-aviso-actualizacion"),
            14 => {
                let _ = self.eventos.send(Evento::Actualizacion(Some(
                    EstadoActualizacion::Descargando {
                        nueva: "0.2.0".into(),
                        hecho: 8_493_465,
                        total: 18_874_368,
                    },
                )));
            }
            15 => cap("05b-actualizacion-descargando"),
            16 => {
                let _ = self.eventos.send(Evento::Actualizacion(None));
                a.abrir_cajon(Destino::Piezas {
                    tipo: Tipo::Arte,
                    destacada: true,
                });
                a.rellenar_borrador(datos("Misty mountains over a green valley"));
                a.publicar_primero();
            }
            17 => cap("06-error-persistente"),
            _ => {}
        }
        self.paso += 1;
        self.desde = Some(Instant::now());
        ctx.request_repaint();
    }

    fn guion_medir(&mut self, ctx: &egui::Context) {
        if self.t_fotos.is_none() && self.app.imagenes_cargadas() >= 12 {
            self.t_fotos = axar_ui::sistema::segundos_desde_creacion();
            // 8 s animando los paneles: cambia el activo cada 0,9 s
            self.animando_hasta = Some(Instant::now() + Duration::from_secs(8));
            self.desde = Some(Instant::now());
            self.app.medicion.intervalos_animando.clear();
            self.app.medicion.cpu_animando.clear();
        }
        if let (Some(fin), Some(d)) = (self.animando_hasta, self.desde) {
            if Instant::now() < fin {
                let i = (d.elapsed().as_secs_f32() / 0.9) as usize % 4;
                self.app.opciones.panel_activo = i;
                ctx.request_repaint();
            } else if !self.escrito {
                self.escrito = true;
                self.animando_hasta = None;
                self.escribir_medidas_animacion();
                // hilo aparte: al minuto mide memoria y CPU en reposo (sin fotogramas) y cierra
                let salida = self.salida.join(format!("medidas-{}.txt", self.render));
                let inicio = self.inicio;
                let ctx2 = ctx.clone();
                let bytes_tex = self.app.bytes_texturas();
                std::thread::spawn(move || {
                    while inicio.elapsed() < Duration::from_secs(50) {
                        std::thread::sleep(Duration::from_millis(200));
                    }
                    let cpu0 = axar_ui::sistema::cpu_proceso().unwrap_or(0.0);
                    let t0 = Instant::now();
                    std::thread::sleep(Duration::from_secs(20));
                    let cpu1 = axar_ui::sistema::cpu_proceso().unwrap_or(0.0);
                    let pared = t0.elapsed().as_secs_f64();
                    let (ws, privado) = axar_ui::sistema::memoria_proceso().unwrap_or((0, 0));
                    let nucleos = std::thread::available_parallelism()
                        .map(|n| n.get())
                        .unwrap_or(1) as f64;
                    let uso = (cpu1 - cpu0) / pared * 100.0;
                    let texto = format!(
                        "reposo_desde_s={:.1}\nventana_reposo_s={pared:.1}\ncpu_reposo_un_nucleo_pct={uso:.3}\ncpu_reposo_equipo_pct={:.4}\nconjunto_trabajo_mb={:.1}\nprivado_mb={:.1}\ntexturas_mb={:.1}\n",
                        inicio.elapsed().as_secs_f64(),
                        uso / nucleos,
                        ws as f64 / 1048576.0,
                        privado as f64 / 1048576.0,
                        bytes_tex as f64 / 1048576.0
                    );
                    let previo = std::fs::read_to_string(&salida).unwrap_or_default();
                    let _ = std::fs::write(&salida, previo + &texto);
                    ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
                    ctx2.request_repaint();
                });
            }
        }
    }

    fn escribir_medidas_animacion(&self) {
        let m = &self.app.medicion;
        let est = |v: &[f32]| -> (f32, f32, f32, usize) {
            if v.is_empty() {
                return (0.0, 0.0, 0.0, 0);
            }
            let mut s = v.to_vec();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let media = s.iter().sum::<f32>() / s.len() as f32;
            let p95 = s[((s.len() as f32 * 0.95) as usize).min(s.len() - 1)];
            let max = *s.last().unwrap();
            (media, p95, max, s.len())
        };
        let (im, ip95, imax, n) = est(&m.intervalos_animando);
        let (cm, cp95, cmax, _) = est(&m.cpu_animando);
        let texto = format!(
            "render={}\nadaptador={}\nprimer_fotograma_s={:.3}\nfotos_cargadas_s={:.3}\nreducir_animaciones={}\nanimacion_fotogramas={n}\nintervalo_media_ms={im:.2}\nintervalo_p95_ms={ip95:.2}\nintervalo_max_ms={imax:.2}\ncpu_ui_media_ms={cm:.3}\ncpu_ui_p95_ms={cp95:.3}\ncpu_ui_max_ms={cmax:.3}\nppp={:.2}\n",
            self.render,
            self.adaptador,
            m.primer_fotograma.unwrap_or(-1.0),
            self.t_fotos.unwrap_or(-1.0),
            self.app.reducir_animaciones(),
            ventana_ppp(),
        );
        let _ = std::fs::write(
            self.salida.join(format!("medidas-{}.txt", self.render)),
            texto,
        );
    }
}

fn ventana_ppp() -> f32 {
    PPP.load(Ordering::Relaxed) as f32 / 100.0
}
static PPP: AtomicUsize = AtomicUsize::new(100);

impl eframe::App for Prototipo {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.adaptador.is_empty() {
            #[cfg(feature = "render-wgpu")]
            if let Some(rs) = frame.wgpu_render_state() {
                let i = rs.adapter.get_info();
                self.adaptador = format!("wgpu {:?} · {} · {}", i.backend, i.name, i.driver_info);
            }
            #[cfg(feature = "render-glow")]
            if let Some(gl) = frame.gl() {
                use eframe::glow::HasContext;
                self.adaptador = unsafe {
                    format!(
                        "OpenGL {} · {}",
                        gl.get_parameter_string(eframe::glow::VERSION),
                        gl.get_parameter_string(eframe::glow::RENDERER)
                    )
                };
            }
        }
        PPP.store(
            (ui.ctx().pixels_per_point() * 100.0) as usize,
            Ordering::Relaxed,
        );
        self.app.ui(ui, frame);
        let ctx = ui.ctx().clone();
        match self.modo {
            Modo::Capturas => self.guion_capturas(&ctx),
            Modo::Medir => self.guion_medir(&ctx),
            Modo::Normal => {}
        }
    }
    fn clear_color(&self, v: &egui::Visuals) -> [f32; 4] {
        self.app.clear_color(v)
    }
}

fn main() -> eframe::Result {
    let inicio = Instant::now();
    let render = std::env::var("AXAR_RENDER").unwrap_or_else(|_| "glow".into());
    let modo = match std::env::var("AXAR_GUION").as_deref() {
        Ok("capturas") => Modo::Capturas,
        Ok("medir") => Modo::Medir,
        _ => Modo::Normal,
    };
    let salida = std::env::var("AXAR_SALIDA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/capturas"));
    let _ = std::fs::create_dir_all(&salida);
    let renderer = match render.as_str() {
        #[cfg(feature = "render-wgpu")]
        "wgpu" => {
            // DX12, el backend nativo de Windows
            if std::env::var("WGPU_BACKEND").is_err() {
                std::env::set_var("WGPU_BACKEND", "dx12");
            }
            eframe::Renderer::Wgpu
        }
        #[cfg(feature = "render-glow")]
        _ => eframe::Renderer::Glow,
        #[cfg(not(feature = "render-glow"))]
        _ => eframe::Renderer::Wgpu,
    };
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("AXAR Gallery Desktop · prototipo de interfaz")
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([760.0, 560.0])
            .with_drag_and_drop(true),
        renderer,
        ..Default::default()
    };
    let (ui_con, app_con) = conectar();
    let eventos = app_con.eventos.clone();
    eframe::run_native(
        "AXAR Gallery Desktop",
        opciones,
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || {
                let mut sim = Simulador {
                    tx: app_con.eventos,
                    ctx,
                    g: Simulador::galeria_inicial(),
                    siguiente: 1,
                    publicaciones: 0,
                    borradores: Vec::new(),
                    act_inicio: None,
                };
                sim.arrancar(modo == Modo::Normal);
                loop {
                    // sin actualización en curso, el hilo duerme hasta la siguiente orden (CPU en reposo = 0)
                    let r = if sim.act_inicio.is_some() {
                        app_con.ordenes.recv_timeout(Duration::from_millis(100))
                    } else {
                        app_con
                            .ordenes
                            .recv()
                            .map_err(|_| RecvTimeoutError::Disconnected)
                    };
                    match r {
                        Ok(o) => sim.atender(o),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    sim.tic();
                }
            });
            Ok(Box::new(Prototipo {
                app: AxarApp::new(cc, ui_con),
                modo,
                salida,
                render,
                eventos,
                paso: 0,
                desde: None,
                pendientes: Arc::new(AtomicUsize::new(0)),
                inicio,
                t_fotos: None,
                animando_hasta: None,
                escrito: false,
                adaptador: String::new(),
            }))
        }),
    )
}
