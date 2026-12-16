//! La aplicación de interfaz: estado, bucle de fotograma y reparto del espacio.
//!
//! Orden de pintado de cada fotograma:
//! 1. eventos del canal → estado;
//! 2. barra superior fija;
//! 3. cuerpo con scroll: aviso, escala, lienzo (5 secciones), archivos sueltos;
//! 4. cajón lateral de subida (si está abierto);
//! 5. capas flotantes: aviso de actualización, avisos, diálogo;
//! 6. archivos soltados desde el Explorador;
//! 7. repintado solo si hay una animación en marcha.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

use eframe::egui::{self, pos2, vec2, Id, Pos2, Rect, Stroke, Ui};

use crate::animacion::Animador;
use crate::componentes::{self as c, Chip, Estilo, Tam, Txt};
use crate::geometria::{escala_lienzo, Ancho};
use crate::i18n::{Idioma, T};
use crate::modelo::*;
use crate::tema::{marco, medidas, tiempos, Paleta};
use crate::texturas::Texturas;
use crate::tipografia;

/// Las cinco secciones, en el orden de la web.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Seccion {
    Portada,
    Destacadas,
    Galeria,
    Equipo,
    Marca,
}

impl Seccion {
    pub const TODAS: [Seccion; 5] = [
        Seccion::Portada,
        Seccion::Destacadas,
        Seccion::Galeria,
        Seccion::Equipo,
        Seccion::Marca,
    ];
    pub fn texto(self) -> T {
        match self {
            Seccion::Portada => T::Portada,
            Seccion::Destacadas => T::Destacadas,
            Seccion::Galeria => T::Galeria,
            Seccion::Equipo => T::Equipo,
            Seccion::Marca => T::Marca,
        }
    }
    pub fn indice(self) -> usize {
        Self::TODAS.iter().position(|s| *s == self).unwrap()
    }
}

/// Filtro del muro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filtro {
    Todo,
    Tipo(Tipo),
}

/// Opciones de la vista previa (solo en memoria; no tocan la web).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OpcionesVista {
    pub ancho: Ancho,
    pub claro: bool,
    pub idioma: Idioma,
    pub filtro: Filtro,
    /// Panel de la portada desplegado.
    pub panel_activo: usize,
}

impl Default for OpcionesVista {
    fn default() -> Self {
        Self {
            ancho: Ancho::Pc,
            claro: false,
            idioma: Idioma::Es,
            filtro: Filtro::Todo,
            panel_activo: 0,
        }
    }
}

impl OpcionesVista {
    pub fn paleta(&self) -> Paleta {
        if self.claro {
            Paleta::CLARA
        } else {
            Paleta::OSCURA
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum EstadoBorrador {
    Preparando,
    Listo,
    Publicando,
    Publicado,
    Fallido(String),
}

/// Un borrador en el cajón.
#[derive(Clone, Debug)]
pub struct Borrador {
    pub id: u64,
    pub nombre_archivo: String,
    pub destino: Destino,
    pub estado: EstadoBorrador,
    pub informe: Option<InformeCompresion>,
    pub vista: Option<ImagenVista>,
    pub datos: DatosBorrador,
    pub error: Option<String>,
    pub intentos_abiertos: bool,
    /// Avance de la compresión (0–1) y qué se está probando.
    pub progreso: Option<(f32, String)>,
}

impl Borrador {
    /// Se ve en la vista previa: aún no publicado y con imagen.
    pub fn vivo(&self) -> bool {
        self.vista.is_some() && !matches!(self.estado, EstadoBorrador::Publicado)
    }
    pub fn necesita_titulo(&self) -> bool {
        matches!(self.destino, Destino::Piezas { .. })
    }
}

#[derive(Clone, Debug)]
pub struct Aviso {
    pub id: u64,
    pub gravedad: Gravedad,
    pub texto: String,
    pub reintentar: Option<Orden>,
    pub creado: f64,
}

#[derive(Clone, Debug)]
pub enum Dialogo {
    Confirmar {
        objetivo: Objetivo,
        que: String,
    },
    Registro,
    /// «Compartir acceso»: elegir la contraseña del archivo de acceso.
    CompartirAcceso,
    /// «Web automática»: pegar el Deploy Hook de Vercel.
    WebAutomatica,
    /// Se pidió cerrar la ventana con borradores sin publicar.
    Salir {
        pendientes: usize,
    },
}

/// Qué clase de elemento se edita (decide los campos de la ventana «Editar»).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaseEdicion {
    Pieza,
    Portada,
    Integrante,
    Marca,
}

/// Ventana «Editar»: valores originales y los que se están escribiendo.
#[derive(Clone, Debug)]
pub struct EstadoEdicion {
    pub objetivo: Objetivo,
    pub clase: ClaseEdicion,
    /// «Cañón», «Integrante 1», «la imagen del panel Arte»…
    pub que: String,
    pub titulo: String,
    pub nombre: String,
    pub autor: String,
    pub destacada: bool,
    pub alt_es: String,
    pub alt_en: String,
    /// Tiene imagen (los integrantes sin logo no tienen texto alternativo).
    pub con_imagen: bool,
    pub tipo: Option<Tipo>,
    pub original: Box<EstadoEdicionValores>,
}

/// Copia de los valores al abrir la ventana (para enviar solo lo que cambió).
#[derive(Clone, Debug, PartialEq)]
pub struct EstadoEdicionValores {
    pub titulo: String,
    pub nombre: String,
    pub autor: String,
    pub destacada: bool,
    pub alt_es: String,
    pub alt_en: String,
}

impl EstadoEdicion {
    fn valores(&self) -> EstadoEdicionValores {
        EstadoEdicionValores {
            titulo: self.titulo.clone(),
            nombre: self.nombre.clone(),
            autor: self.autor.clone(),
            destacada: self.destacada,
            alt_es: self.alt_es.clone(),
            alt_en: self.alt_en.clone(),
        }
    }

    /// Abre la edición de `objetivo` con los valores de la galería. `None` si ya no existe.
    pub fn desde(g: &VistaGaleria, objetivo: &Objetivo) -> Option<Self> {
        let vacio = |clase, que: String, objetivo: Objetivo| EstadoEdicion {
            objetivo,
            clase,
            que,
            titulo: String::new(),
            nombre: String::new(),
            autor: String::new(),
            destacada: false,
            alt_es: String::new(),
            alt_en: String::new(),
            con_imagen: true,
            tipo: None,
            original: Box::new(EstadoEdicionValores {
                titulo: String::new(),
                nombre: String::new(),
                autor: String::new(),
                destacada: false,
                alt_es: String::new(),
                alt_en: String::new(),
            }),
        };
        let mut e = match objetivo {
            Objetivo::Pieza(id) => {
                let p = g.piezas.iter().find(|p| &p.id == id)?;
                let mut e = vacio(
                    ClaseEdicion::Pieza,
                    format!("«{}»", p.titulo),
                    objetivo.clone(),
                );
                e.titulo = p.titulo.clone();
                e.autor = p.autor.clone();
                e.destacada = p.destacada;
                e.alt_es = p.alt.es.clone();
                e.alt_en = p.alt.en.clone();
                e.tipo = Some(p.tipo);
                e
            }
            Objetivo::Portada(id) => {
                let p = g.portada.iter().find(|p| &p.id == id)?;
                let panel = Tipo::TODOS
                    .get(p.orden)
                    .map(|t| t.texto().en(Idioma::Es))
                    .unwrap_or("?");
                let mut e = vacio(
                    ClaseEdicion::Portada,
                    format!("la imagen del panel {panel}"),
                    objetivo.clone(),
                );
                e.titulo = p.titulo.clone();
                e.alt_es = p.alt.es.clone();
                e.alt_en = p.alt.en.clone();
                e
            }
            Objetivo::Marca(id) => {
                let p = g.marca.iter().find(|p| &p.id == id)?;
                let que = if p.titulo.is_empty() {
                    "este logo".to_owned()
                } else {
                    format!("«{}»", p.titulo)
                };
                let mut e = vacio(ClaseEdicion::Marca, que, objetivo.clone());
                e.titulo = p.titulo.clone();
                e.alt_es = p.alt.es.clone();
                e.alt_en = p.alt.en.clone();
                e
            }
            Objetivo::Integrante(id) | Objetivo::LogoDe(id) => {
                let p = g.equipo.iter().find(|p| &p.id == id)?;
                let mut e = vacio(
                    ClaseEdicion::Integrante,
                    p.nombre.clone(),
                    Objetivo::Integrante(id.clone()),
                );
                e.nombre = p.nombre.clone();
                e.alt_es = p.alt.es.clone();
                e.alt_en = p.alt.en.clone();
                e.con_imagen = p.logo.is_some();
                e
            }
            Objetivo::Suelto(_) => return None,
        };
        e.original = Box::new(e.valores());
        Some(e)
    }

    /// Solo los campos que cambiaron (y que se pueden cambiar en esta sección).
    pub fn cambios(&self) -> Edicion {
        let o = &self.original;
        let mut c = Edicion::default();
        match self.clase {
            ClaseEdicion::Pieza => {
                if self.titulo != o.titulo {
                    c.titulo = Some(self.titulo.clone());
                }
                if self.autor != o.autor {
                    c.autor = Some(self.autor.clone());
                }
                if self.destacada != o.destacada {
                    c.destacada = Some(self.destacada);
                }
            }
            ClaseEdicion::Portada | ClaseEdicion::Marca => {
                if self.titulo != o.titulo {
                    c.titulo = Some(self.titulo.clone());
                }
            }
            ClaseEdicion::Integrante => {
                if self.nombre != o.nombre {
                    c.nombre = Some(self.nombre.clone());
                }
            }
        }
        if self.con_imagen && (self.alt_es != o.alt_es || self.alt_en != o.alt_en) {
            c.alt = Some(AltVista {
                es: self.alt_es.clone(),
                en: self.alt_en.clone(),
            });
        }
        c
    }

    /// ¿Se puede guardar? (texto alternativo en los dos idiomas, título o nombre obligatorios).
    pub fn valida(&self) -> bool {
        let alt_ok =
            !self.con_imagen || (!self.alt_es.trim().is_empty() && !self.alt_en.trim().is_empty());
        let nombre_ok = match self.clase {
            ClaseEdicion::Pieza => !self.titulo.trim().is_empty(),
            ClaseEdicion::Integrante => !self.nombre.trim().is_empty(),
            _ => true,
        };
        alt_ok && nombre_ok
    }
}

/// Datos de rendimiento que el prototipo usa para medir (no afectan a la interfaz).
#[derive(Default, Clone, Debug)]
pub struct Medicion {
    pub fotogramas: u64,
    /// Instante del primer fotograma completo (segundos desde la creación del proceso).
    pub primer_fotograma: Option<f64>,
    /// Intervalos entre fotogramas mientras hay animación (ms).
    pub intervalos_animando: Vec<f32>,
    /// Tiempo de CPU de `ui()` por fotograma mientras hay animación (ms).
    pub cpu_animando: Vec<f32>,
    pub ultimo: Option<Instant>,
}

/// La interfaz completa. Crea una con [`AxarApp::new`] y pásala a `eframe::run_native`.
pub struct AxarApp {
    pub(crate) con: Conexion,
    pub opciones: OpcionesVista,
    pub(crate) galeria: Option<Arc<VistaGaleria>>,
    pub(crate) demo: bool,
    pub(crate) texturas: Texturas,
    pub(crate) anim: Animador,
    pub(crate) borradores: Vec<Borrador>,
    pub(crate) cajon_abierto: bool,
    pub(crate) cajon_destino: Option<Destino>,
    pub(crate) avisos: Vec<Aviso>,
    pub(crate) siguiente_aviso: u64,
    pub(crate) registro: Vec<EntradaRegistro>,
    pub(crate) actualizacion: Option<EstadoActualizacion>,
    pub(crate) dialogo: Option<Dialogo>,
    pub(crate) ir_a: Option<Seccion>,
    pub(crate) seccion_actual: Seccion,
    pub(crate) nuevo_integrante: String,
    /// Zonas donde se puede soltar un archivo (se rehacen en cada fotograma).
    pub(crate) zonas: Vec<(Rect, Destino)>,
    pub(crate) arrastrando: bool,
    pub(crate) selector_tx: Sender<(Destino, Vec<PathBuf>)>,
    pub(crate) selector_rx: Receiver<(Destino, Vec<PathBuf>)>,
    pub(crate) sueltos_abiertos: bool,
    /// Id de la portada que necesita versión gris (se calcula al llegar la galería).
    pub(crate) ids_portada: Vec<String>,
    /// Borrador cuyo error de publicación hay que mostrar (desplaza el cajón hasta él).
    pub(crate) ir_a_error: Option<u64>,
    pub medicion: Medicion,
    /// Forzar el estado «encima» de una pieza (capturas automáticas): índice en el muro.
    pub pieza_resaltada: Option<usize>,
    /// Ventana «Editar» abierta.
    pub(crate) edicion: Option<EstadoEdicion>,
    pub(crate) conexion: EstadoConexion,
    pub(crate) trabajando: Option<String>,
    pub(crate) acceso: Option<AccesoPendiente>,
    /// Formulario «Configurar acceso». La clave se borra de memoria al enviarse.
    pub(crate) acceso_endpoint: String,
    pub(crate) acceso_clave: String,
    pub(crate) acceso_estado: Option<EstadoAcceso>,
    /// Contraseña del archivo de acceso (importar o compartir). Se borra al enviarla.
    pub(crate) acceso_contrasena: String,
    pub(crate) acceso_hook: String,
    /// Posición del scroll del cajón de subida.
    pub(crate) cajon_scroll: f32,
    pub(crate) lateral_abierta: bool,
    /// Pantalla de bienvenida al abrir: instante de inicio, de salida y si ya terminó.
    pub(crate) bienvenida_ini: Option<f64>,
    pub(crate) bienvenida_fin: Option<f64>,
    pub(crate) bienvenida_hecha: bool,
    /// Pantalla de carga: texto, instante en que empezó y hasta cuándo se enseña «Listo».
    pub(crate) carga_texto: String,
    pub(crate) carga_desde: Option<f64>,
    pub(crate) carga_visible: bool,
    pub(crate) listo_hasta: Option<f64>,
    /// La persona confirmó cerrar con borradores sin publicar.
    pub(crate) cierre_confirmado: bool,
}

impl AxarApp {
    pub fn new(cc: &eframe::CreationContext<'_>, con: Conexion) -> Self {
        tipografia::instalar(&cc.egui_ctx);
        instalar_estilo(&cc.egui_ctx);
        let (tx, rx) = channel();
        let mut anim = Animador::default();
        anim.reducir = crate::sistema::reducir_animaciones();
        Self {
            con,
            opciones: OpcionesVista::default(),
            galeria: None,
            demo: true,
            texturas: Texturas::default(),
            anim,
            borradores: Vec::new(),
            cajon_abierto: false,
            cajon_destino: None,
            avisos: Vec::new(),
            siguiente_aviso: 1,
            registro: Vec::new(),
            actualizacion: None,
            dialogo: None,
            ir_a: None,
            seccion_actual: Seccion::Portada,
            nuevo_integrante: String::new(),
            zonas: Vec::new(),
            arrastrando: false,
            selector_tx: tx,
            selector_rx: rx,
            sueltos_abiertos: false,
            ids_portada: Vec::new(),
            ir_a_error: None,
            medicion: Medicion::default(),
            pieza_resaltada: None,
            edicion: None,
            conexion: EstadoConexion::Conectando,
            trabajando: None,
            acceso: None,
            acceso_endpoint: String::new(),
            acceso_clave: String::new(),
            acceso_estado: None,
            acceso_contrasena: String::new(),
            acceso_hook: String::new(),
            cajon_scroll: 0.0,
            lateral_abierta: false,
            bienvenida_ini: None,
            bienvenida_fin: None,
            bienvenida_hecha: false,
            carga_texto: String::new(),
            carga_desde: None,
            carga_visible: false,
            listo_hasta: None,
            cierre_confirmado: false,
        }
    }

    /// Abre la ventana «Editar» de un elemento (capturas automáticas y controles).
    pub fn abrir_edicion(&mut self, objetivo: &Objetivo) {
        let e = self
            .galeria
            .as_ref()
            .and_then(|g| EstadoEdicion::desde(g, objetivo));
        match e {
            Some(e) => self.edicion = Some(e),
            None => self.avisar(
                Gravedad::Error,
                "Ese elemento ya no existe. Pulsa «Recargar».".into(),
                Some(Orden::Recargar),
            ),
        }
    }
    /// Cambia los campos de la ventana «Editar» abierta (capturas automáticas).
    pub fn rellenar_edicion(&mut self, f: impl FnOnce(&mut EstadoEdicion)) {
        if let Some(e) = &mut self.edicion {
            f(e);
        }
    }
    /// Pulsa «Guardar» en la ventana «Editar» (capturas automáticas).
    pub fn guardar_edicion(&mut self) {
        if let Some(e) = self.edicion.take() {
            let edicion = e.cambios();
            if !edicion.esta_vacia() && e.valida() {
                self.enviar(Orden::Editar {
                    objetivo: e.objetivo.clone(),
                    edicion,
                });
            }
        }
    }
    /// Abre la carpeta de archivos sueltos (capturas automáticas).
    pub fn mostrar_sueltos(&mut self, abiertos: bool) {
        self.sueltos_abiertos = abiertos;
    }
    /// Borradores aún sin publicar.
    pub fn pendientes(&self) -> usize {
        self.borradores_pendientes()
    }
    /// Abre el registro (capturas automáticas).
    pub fn abrir_registro(&mut self) {
        self.dialogo = Some(Dialogo::Registro);
    }
    pub fn cerrar_dialogo(&mut self) {
        self.dialogo = None;
        self.edicion = None;
    }
    /// Estado de cada borrador (pruebas y capturas).
    pub fn estados_borradores(&self) -> Vec<(u64, EstadoBorrador)> {
        self.borradores
            .iter()
            .map(|b| (b.id, b.estado.clone()))
            .collect()
    }
    /// Revisión de la galería que se está viendo.
    pub fn revision(&self) -> Option<u64> {
        self.galeria.as_ref().map(|g| g.revision)
    }
    /// La galería que se está viendo.
    pub fn galeria(&self) -> Option<&VistaGaleria> {
        self.galeria.as_deref()
    }
    /// Avisos visibles (texto y gravedad).
    pub fn avisos_visibles(&self) -> Vec<(Gravedad, String)> {
        self.avisos
            .iter()
            .map(|a| (a.gravedad, a.texto.clone()))
            .collect()
    }

    // --- API para el prototipo y las capturas automáticas ---------------------------

    pub fn ir_a_seccion(&mut self, s: Seccion) {
        self.ir_a = Some(s);
    }
    pub fn abrir_cajon(&mut self, destino: Destino) {
        self.cajon_abierto = true;
        self.cajon_destino = Some(destino);
    }
    pub fn cerrar_cajon(&mut self) {
        if !self.cajon_abierto {
            return;
        }
        self.cajon_abierto = false;
        let n = self.borradores_pendientes();
        if n > 0 {
            let es = self.opciones.idioma;
            let t = if n == 1 {
                T::QuedanSinPublicarUna.en(es).to_owned()
            } else {
                T::QuedanSinPublicar.con(es, &[("n", &n.to_string())])
            };
            self.avisar(Gravedad::Info, t, None);
        }
    }
    /// Borradores que todavía no se han publicado (el chip «Borradores (n)» de la barra).
    pub(crate) fn borradores_pendientes(&self) -> usize {
        self.borradores
            .iter()
            .filter(|b| !matches!(b.estado, EstadoBorrador::Publicado))
            .count()
    }
    /// Rellena los campos del primer borrador (capturas).
    pub fn rellenar_borrador(&mut self, datos: DatosBorrador) {
        if let Some(b) = self.borradores.first_mut() {
            b.datos = datos;
        }
    }
    /// Pulsa «Publicar» en el primer borrador (capturas automáticas).
    pub fn publicar_primero(&mut self) {
        if let Some(id) = self.borradores.first().map(|b| b.id) {
            self.publicar(id);
        }
    }
    /// Envía una orden como si la hubiera dado la persona (capturas automáticas).
    pub fn enviar_orden(&mut self, o: Orden) {
        self.enviar(o);
    }
    pub fn reducir_animaciones(&self) -> bool {
        self.anim.reducir
    }
    pub fn hay_animacion(&self) -> bool {
        self.anim.en_marcha
    }
    pub fn bytes_texturas(&self) -> u64 {
        self.texturas.bytes_gpu
    }
    pub fn imagenes_cargadas(&self) -> usize {
        self.texturas.len()
    }

    // --- Utilidades internas ---------------------------------------------------------------

    pub(crate) fn enviar(&mut self, o: Orden) {
        if self.con.ordenes.send(o).is_err() {
            self.avisar(
                Gravedad::Error,
                "La parte de la app que hace el trabajo no responde. Cierra y vuelve a abrir."
                    .into(),
                None,
            );
        }
    }

    pub(crate) fn avisar(&mut self, gravedad: Gravedad, texto: String, reintentar: Option<Orden>) {
        let id = self.siguiente_aviso;
        self.siguiente_aviso += 1;
        self.avisos.push(Aviso {
            id,
            gravedad,
            texto,
            reintentar,
            creado: self.anim.ahora,
        });
        if self.avisos.len() > 5 {
            // nunca se quitan errores sin que la persona los cierre: se descarta el aviso no-error más viejo
            if let Some(i) = self
                .avisos
                .iter()
                .position(|a| a.gravedad != Gravedad::Error)
            {
                self.avisos.remove(i);
            }
        }
    }

    pub(crate) fn errores_registro(&self) -> usize {
        self.registro
            .iter()
            .filter(|e| e.gravedad == Gravedad::Error)
            .count()
    }

    /// Abre el cajón para `destino` y el selector de archivos nativo (en otro hilo para no
    /// bloquear la ventana).
    pub(crate) fn elegir_archivos(&mut self, ctx: &egui::Context, destino: Destino) {
        self.abrir_cajon(destino.clone());
        let tx = self.selector_tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let r = rfd::FileDialog::new()
                .set_title("Elegir imágenes")
                .add_filter(
                    "Imágenes",
                    &["jpg", "jpeg", "png", "webp", "avif", "tif", "tiff", "gif"],
                )
                .pick_files();
            if let Some(rutas) = r {
                let _ = tx.send((destino, rutas));
                ctx.request_repaint();
            }
        });
    }

    pub(crate) fn texto_destino(&self, d: &Destino) -> String {
        let i = Idioma::Es;
        match d {
            Destino::Portada { panel } => format!(
                "{} · {} {}",
                T::Portada.en(i),
                T::PanelN.con(i, &[("n", &(panel + 1).to_string())]),
                Tipo::TODOS[*panel].texto().en(i)
            ),
            Destino::Piezas {
                tipo,
                destacada: true,
            } => format!("{} · {}", T::Destacadas.en(i), tipo.texto().en(i)),
            Destino::Piezas {
                tipo,
                destacada: false,
            } => format!("{} · {}", T::Galeria.en(i), tipo.texto().en(i)),
            Destino::Logo { integrante } => {
                let n = self
                    .galeria
                    .as_ref()
                    .map(|g| g.nombre_autor(integrante))
                    .unwrap_or_default();
                format!("{} · {}", T::Equipo.en(i), n)
            }
            Destino::Marca => T::Marca.en(i).to_owned(),
        }
    }

    fn procesar_eventos(&mut self, ctx: &egui::Context) {
        while let Ok(ev) = self.con.eventos.try_recv() {
            match ev {
                Evento::Modo { demo } => self.demo = demo,
                Evento::Galeria(g) => {
                    self.ids_portada = ids_portada(&g);
                    self.galeria = Some(Arc::new(g));
                    for id in self.ids_portada.clone() {
                        self.texturas.con_gris(ctx, &id);
                    }
                }
                Evento::Imagen { id, pixeles } => {
                    let gris = self.ids_portada.contains(&id) || id.starts_with("borrador:");
                    self.texturas.insertar(ctx, &id, pixeles, gris);
                }
                Evento::BorradorNuevo {
                    borrador,
                    nombre_archivo,
                    destino,
                } => {
                    let (tipo, destacada) = match &destino {
                        Destino::Piezas { tipo, destacada } => (Some(*tipo), *destacada),
                        Destino::Portada { panel } => (Some(Tipo::TODOS[*panel]), false),
                        _ => (None, false),
                    };
                    let autor = self
                        .galeria
                        .as_ref()
                        .and_then(|g| g.equipo.first().map(|a| a.id.clone()))
                        .unwrap_or_default();
                    let titulo = if matches!(destino, Destino::Marca) {
                        "Logo".to_owned()
                    } else {
                        String::new()
                    };
                    self.borradores.push(Borrador {
                        id: borrador,
                        nombre_archivo,
                        destino,
                        estado: EstadoBorrador::Preparando,
                        informe: None,
                        vista: None,
                        datos: DatosBorrador {
                            titulo,
                            autor,
                            tipo,
                            destacada,
                            ..Default::default()
                        },
                        error: None,
                        intentos_abiertos: false,
                        progreso: None,
                    });
                    self.cajon_abierto = true;
                }
                Evento::Progreso {
                    borrador,
                    fraccion,
                    texto,
                } => {
                    if let Some(b) = self.borradores.iter_mut().find(|b| b.id == borrador) {
                        b.progreso = Some((fraccion, texto));
                    }
                }
                Evento::BorradorListo {
                    borrador,
                    informe,
                    vista,
                } => {
                    if let Some(b) = self.borradores.iter_mut().find(|b| b.id == borrador) {
                        b.estado = EstadoBorrador::Listo;
                        b.informe = Some(informe);
                        b.vista = Some(vista);
                        b.progreso = None;
                    }
                }
                Evento::BorradorCancelado { borrador } => {
                    let nombre = self
                        .borradores
                        .iter()
                        .find(|b| b.id == borrador)
                        .map(|b| b.nombre_archivo.clone());
                    self.borradores.retain(|b| b.id != borrador);
                    if let Some(n) = nombre {
                        self.avisar(
                            Gravedad::Info,
                            format!("Compresión de «{n}» cancelada."),
                            None,
                        );
                    }
                }
                Evento::BorradorFallido { borrador, mensaje } => {
                    if let Some(b) = self.borradores.iter_mut().find(|b| b.id == borrador) {
                        b.estado = EstadoBorrador::Fallido(mensaje.clone());
                    }
                    self.avisar(Gravedad::Error, mensaje, None);
                }
                Evento::Publicado { borrador } => {
                    if let Some(b) = self.borradores.iter_mut().find(|b| b.id == borrador) {
                        b.estado = EstadoBorrador::Publicado;
                        b.error = None;
                    }
                }
                Evento::PublicacionFallida { borrador, mensaje } => {
                    if let Some(b) = self.borradores.iter_mut().find(|b| b.id == borrador) {
                        b.estado = EstadoBorrador::Listo;
                        b.error = Some(mensaje);
                    }
                    self.ir_a_error = Some(borrador);
                    self.cajon_abierto = true;
                }
                Evento::Aviso {
                    gravedad,
                    texto,
                    reintentar,
                } => self.avisar(gravedad, texto, reintentar),
                Evento::Registro(e) => {
                    self.registro.push(e);
                    if self.registro.len() > 1000 {
                        self.registro.drain(..self.registro.len() - 1000);
                    }
                }
                Evento::Actualizacion(a) => self.actualizacion = a,
                Evento::Conexion(c) => self.conexion = c,
                Evento::Trabajando(t) => self.trabajando = t,
                Evento::Diagnostico(texto) => {
                    ctx.copy_text(texto);
                    self.avisar(Gravedad::Bien, "Diagnóstico copiado al portapapeles. No lleva claves ni rutas completas de tu equipo.".into(), None);
                }
                Evento::Acceso(a) => self.acceso = a,
                Evento::EstadoAcceso(e) => {
                    if e.is_some() {
                        // la clave ya salió hacia quien la guarda: fuera de la memoria de la pantalla
                        zeroize::Zeroize::zeroize(&mut self.acceso_clave);
                    }
                    self.acceso_estado = e;
                }
            }
        }
        while let Ok((destino, rutas)) = self.selector_rx.try_recv() {
            self.enviar(Orden::PrepararArchivos { destino, rutas });
        }
        // los píxeles en CPU solo hacen falta para hacer versiones grises de la portada
        if self.texturas.len() >= 12 && !self.ids_portada.is_empty() {
            let conservar = self.ids_portada.clone();
            self.texturas.soltar_pixeles_salvo(&conservar);
        }
    }

    /// Archivos arrastrados desde el Explorador. winit 0.30 no informa de la posición
    /// del cursor durante el arrastre en Windows: se usa la última posición conocida del
    /// puntero al soltar; si no cae en ninguna zona, va al destino del cajón (ver
    /// «Fidelidad» en PROTOTIPO-UI.md).
    fn archivos_soltados(&mut self, ctx: &egui::Context) {
        let (encima, soltados, puntero) = ctx.input(|i| {
            (
                !i.raw.hovered_files.is_empty(),
                i.raw.dropped_files.clone(),
                i.pointer.latest_pos(),
            )
        });
        self.arrastrando = encima;
        if soltados.is_empty() {
            return;
        }
        let rutas: Vec<PathBuf> = soltados.iter().map(|f| f.path().to_path_buf()).collect();
        let destino = puntero
            .and_then(|p| {
                self.zonas
                    .iter()
                    .rev()
                    .find(|(r, _)| r.contains(p))
                    .map(|(_, d)| d.clone())
            })
            .or_else(|| self.cajon_destino.clone())
            .unwrap_or(Destino::Piezas {
                tipo: Tipo::Arte,
                destacada: false,
            });
        self.abrir_cajon(destino.clone());
        self.enviar(Orden::PrepararArchivos { destino, rutas });
    }

    pub(crate) fn zona(&mut self, r: Rect, d: Destino) {
        self.zonas.push((r, d));
    }
}

/// Imágenes que se ven en la portada (necesitan versión gris), con la regla de la web.
pub(crate) fn ids_portada(g: &VistaGaleria) -> Vec<String> {
    (0..4)
        .filter_map(|i| fuente_panel(g, i).map(|(img, _)| img.id.clone()))
        .collect()
}

/// Origen de cada panel de la portada, con la regla de la galería al compilar:
/// panel i = portada[i] por orden; si no, la primera pieza de ese tipo; si no, muestra.
pub(crate) enum OrigenPanel {
    Subida,
    OtraSubida(usize),
    Pieza(String),
}

pub(crate) fn fuente_panel(g: &VistaGaleria, i: usize) -> Option<(&ImagenVista, OrigenPanel)> {
    let mut subidas: Vec<&PortadaVista> = g.portada.iter().collect();
    subidas.sort_by_key(|p| p.orden);
    if let Some(s) = subidas.get(i) {
        let o = if s.orden == i {
            OrigenPanel::Subida
        } else {
            OrigenPanel::OtraSubida(s.orden)
        };
        return Some((&s.imagen, o));
    }
    let tipo = Tipo::TODOS[i];
    g.piezas
        .iter()
        .find(|p| p.tipo == tipo)
        .map(|p| (&p.imagen, OrigenPanel::Pieza(p.titulo.clone())))
}

fn instalar_estilo(ctx: &egui::Context) {
    ctx.all_styles_mut(|s| {
        s.visuals = egui::Visuals::dark();
        s.visuals.panel_fill = marco::MARCO;
        s.visuals.window_fill = marco::DIALOGO;
        s.visuals.extreme_bg_color = marco::CAMPO;
        s.visuals.selection.bg_fill = crate::tema::con_alfa(marco::VIOLETA, 0.6);
        s.visuals.selection.stroke = Stroke::new(1.0, marco::TEXTO);
        s.visuals.text_cursor.stroke = Stroke::new(2.0, marco::ACENTO);
        s.visuals.override_text_color = Some(marco::TEXTO);
        s.visuals.hyperlink_color = marco::ACENTO;
        s.spacing.scroll = egui::style::ScrollStyle {
            bar_width: 8.0,
            floating: true,
            ..egui::style::ScrollStyle::solid()
        };
        s.visuals.widgets.inactive.bg_fill = marco::CHIP_ACTIVO;
        s.visuals.widgets.hovered.bg_fill = marco::ACENTO;
        s.visuals.widgets.active.bg_fill = marco::ACENTO;
        s.interaction.selectable_labels = false;
    });
}

impl eframe::App for AxarApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let t_cpu = Instant::now();
        let ctx = ui.ctx().clone();
        self.anim.empezar(ctx.input(|i| i.time));
        self.procesar_eventos(&ctx);
        self.zonas.clear();

        // cerrar la ventana con borradores sin publicar: se pregunta antes
        if ctx.input(|i| i.viewport().close_requested()) && !self.cierre_confirmado {
            let n = self.borradores_pendientes();
            if n > 0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialogo = Some(Dialogo::Salir { pendientes: n });
            }
        }

        let pantalla = ui.max_rect();
        ui.painter().rect_filled(pantalla, 0.0, marco::MARCO);
        let margen = medidas::margen(pantalla.width());

        // sin acceso a la galería real: solo la pantalla «Configurar acceso»
        if let Some(acceso) = self.acceso.clone() {
            self.pantalla_acceso(ui, pantalla, margen, &acceso);
            self.pintar_avisos(&ctx, pantalla, margen);
            self.pintar_dialogo(&ctx);
            self.pantalla_bienvenida(&ctx, pantalla);
            self.medicion.fotogramas += 1;
            return;
        }

        // 2. barra superior
        let alto_barra = self.barra(ui, pantalla, margen);

        // 3. cuerpo (se estrecha al abrir el cajón, con transición de 0,25 s)
        // la columna de iconos de la izquierda (sidebar) reserva su sitio: el cuerpo y el cajón no la pisan
        let util = Rect::from_min_max(pos2(pantalla.left() + crate::lateral::RIEL, pantalla.top()), pantalla.max);
        let estrecho = pantalla.width() < 900.0;
        let abierto = self.anim.valor(
            Id::unique("cajon"),
            if self.cajon_abierto { 1.0 } else { 0.0 },
            tiempos::CAJON,
        );
        let ancho_cajon = if estrecho {
            util.width()
        } else {
            medidas::ANCHO_CAJON.min(util.width())
        };
        let hueco_cajon = if estrecho { 0.0 } else { ancho_cajon * abierto };
        let cuerpo = Rect::from_min_max(
            pos2(util.left(), pantalla.top() + alto_barra),
            util.right_bottom(),
        );
        self.cuerpo(ui, cuerpo, margen, hueco_cajon);

        // 4. cajón
        if abierto > 0.001 {
            let x = util.right() - ancho_cajon * abierto;
            let r = Rect::from_min_size(pos2(x, cuerpo.top()), vec2(ancho_cajon, cuerpo.height()));
            self.cajon(ui, r);
        }

        // 5. capas flotantes
        self.barra_lateral(&ctx, pantalla, alto_barra);
        self.aviso_actualizacion(&ctx, pantalla, alto_barra, margen);
        self.pintar_avisos(&ctx, pantalla, margen);
        self.pintar_dialogo(&ctx);
        self.pintar_edicion(&ctx);
        self.pantalla_carga(&ctx, pantalla);
        self.pantalla_bienvenida(&ctx, pantalla);

        // 6. arrastrar y soltar
        self.archivos_soltados(&ctx);
        if self.arrastrando {
            let p = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                Id::unique("arrastre"),
            ));
            p.rect_stroke(
                pantalla.shrink(2.0),
                0.0,
                Stroke::new(2.0, marco::ACENTO),
                egui::StrokeKind::Inside,
            );
        }

        // 7. repintado
        if self.anim.en_marcha {
            ctx.request_repaint();
        }
        // avisos informativos: se cierran solos a los 8 s (los errores nunca)
        let ahora = self.anim.ahora;
        let antes = self.avisos.len();
        self.avisos
            .retain(|a| a.gravedad == Gravedad::Error || ahora - a.creado < 8.0);
        if self.avisos.len() != antes {
            ctx.request_repaint();
        }
        if let Some(prox) = self
            .avisos
            .iter()
            .filter(|a| a.gravedad != Gravedad::Error)
            .map(|a| a.creado + 8.0 - ahora)
            .reduce(f64::min)
        {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(prox.max(0.05)));
        }

        // medición
        let m = &mut self.medicion;
        m.fotogramas += 1;
        let ahora_i = Instant::now();
        if self.anim.en_marcha {
            if let Some(u) = m.ultimo {
                m.intervalos_animando
                    .push((ahora_i - u).as_secs_f32() * 1000.0);
            }
            m.cpu_animando.push(t_cpu.elapsed().as_secs_f32() * 1000.0);
        }
        m.ultimo = Some(ahora_i);
        if m.fotogramas == 2 && m.primer_fotograma.is_none() {
            // la 2.ª pasada empieza cuando el 1.er fotograma ya se presentó
            m.primer_fotograma = crate::sistema::segundos_desde_creacion();
        }
        if m.fotogramas == 1 {
            ctx.request_repaint();
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::from(marco::MARCO).to_array()
    }
}

impl AxarApp {
    /// Cuerpo desplazable: aviso de compilación, escala, lienzo y archivos sueltos.
    fn cuerpo(&mut self, ui: &mut Ui, rect: Rect, margen: f32, hueco_cajon: f32) {
        let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(rect).id_salt("cuerpo"));
        hijo.set_clip_rect(rect);
        let destino = self.ir_a.take();
        let salida = egui::ScrollArea::vertical().id_salt("scroll-cuerpo").auto_shrink([false, false]).show(&mut hijo, |ui| {
            let ancho_util = (rect.width() - 2.0 * margen - hueco_cajon).max(200.0);
            let x0 = rect.left() + margen;
            let mut y = ui.max_rect().top() + 14.0;
            // aviso «cuándo se ve en la web»
            let ancho_aviso = ancho_util.min(120.0 * 8.2);
            let suave = Txt::new(tipografia::NORMAL, 0.92 * medidas::REM, marco::SUAVE);
            let fuerte = Txt::new(450, 0.92 * medidas::REM, marco::TEXTO);
            let fuerte_s = format!("{} ", T::AvisoCompilarFuerte.en(Idioma::Es));
            let g = c::componer_tramos(ui, &[(&fuerte_s, fuerte), (T::AvisoCompilar.en(Idioma::Es), suave)], ancho_aviso - 28.0);
            let r = Rect::from_min_size(pos2(x0, y), vec2(g.size().x + 28.0, g.size().y + 20.0));
            ui.painter().rect_filled(r, 0.0, marco::AVISO_COMPILAR);
            ui.painter().vline(r.left() + 1.0, r.y_range(), Stroke::new(2.0, marco::ACENTO));
            ui.painter().galley(r.min + vec2(14.0, 10.0), g, marco::SUAVE);
            y = r.bottom() + 14.0;

            // escala
            let ancho = self.opciones.ancho;
            let k = escala_lienzo(ancho_util, ancho);
            let n = (ancho.unidades() as u32).to_string();
            let escala = if k < 0.999 {
                T::EscalaReducida.con(Idioma::Es, &[("n", &n), ("p", &format!("{}", (k * 100.0).round() as u32))])
            } else {
                T::Escala.con(Idioma::Es, &[("n", &n)])
            };
            let te = Txt::new(tipografia::NORMAL, 0.8 * medidas::REM, marco::SUAVE);
            let ge = c::componer(ui, &escala, te, f32::INFINITY);
            let w_lienzo = ancho.unidades() * k;
            let lx = x0 + (ancho_util - w_lienzo) * 0.5;
            ui.painter().galley(pos2(x0 + ancho_util - ge.size().x, y), ge, marco::SUAVE);
            y += 18.0 + 6.0;

            // lienzo
            let fin = self.lienzo(ui, lx, y, k, destino);
            y = fin + 40.0;

            // archivos sueltos
            ui.painter().hline(x0..=x0 + ancho_util, y, Stroke::new(1.0, marco::LINEA));
            y += 18.0;
            let id = Id::unique("sueltos");
            let t = format!("{} {}", if self.sueltos_abiertos { "▼" } else { "▶" }, T::ArchivosSueltos.en(Idioma::Es));
            let g = c::componer(ui, &t, Txt::new(tipografia::NORMAL, medidas::REM, marco::SUAVE), f32::INFINITY);
            let rs = Rect::from_min_size(pos2(x0, y), g.size());
            let resp = ui.interact(rs, id, egui::Sense::click());
            ui.painter().galley(rs.min, g, if resp.hovered() { marco::TEXTO } else { marco::SUAVE });
            c::foco(ui, &resp);
            let ab = self.sueltos_abiertos;
            resp.widget_info(move || egui::WidgetInfo::selected(egui::Role::Button, true, ab, T::ArchivosSueltos.en(Idioma::Es)));
            if resp.clicked() {
                self.sueltos_abiertos = !self.sueltos_abiertos;
                if self.sueltos_abiertos {
                    self.enviar(Orden::BuscarSueltos);
                }
            }
            y = rs.bottom() + 10.0;
            if self.sueltos_abiertos {
                let r = c::texto(ui, pos2(x0, y), T::ArchivosSueltosAyuda.en(Idioma::Es), Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::SUAVE), ancho_util.min(70.0 * 8.0));
                y = r.bottom() + 10.0;
                let lista: Vec<SueltoVista> = self.galeria.as_ref().map(|g| g.sueltos.clone()).unwrap_or_default();
                if lista.is_empty() {
                    let r = c::texto(ui, pos2(x0, y), T::SinSueltos.en(Idioma::Es), Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::TEXTO), ancho_util);
                    y = r.bottom() + 8.0;
                }
                let mut borrar = None;
                for s in lista {
                    let ch = Chip::new(T::Borrar.en(Idioma::Es), Estilo::ChipPeligro, Tam::Pequeno).habilitado(!s.reciente).etiqueta(format!("Borrar el archivo suelto {}", s.ruta));
                    let tc = ch.tamano(ui);
                    let nota = if s.reciente { " · reciente: puede ser una publicación en curso; se podrá borrar en unos minutos" } else { "" };
                    let linea = format!("{} · {}{nota}", s.ruta, crate::i18n::tamano(Idioma::Es, s.bytes));
                    let g = c::componer(ui, &linea, Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::TEXTO), ancho_util - tc.x - 12.0);
                    let alto = g.size().y.max(tc.y);
                    ui.painter().galley(pos2(x0, y + (alto - g.size().y) * 0.5), g, marco::TEXTO);
                    let rb = Rect::from_min_size(pos2(x0 + ancho_util - tc.x, y + (alto - tc.y) * 0.5), tc);
                    if ch.pintar(ui, &mut self.anim, Id::unique(("suelto", &s.file_id)), rb, marco::TEXTO).clicked() {
                        borrar = Some(s.clone());
                    }
                    y += alto + 6.0;
                    ui.painter().hline(x0..=x0 + ancho_util, y - 3.0, Stroke::new(1.0, marco::LINEA));
                }
                if let Some(s) = borrar {
                    self.dialogo = Some(Dialogo::Confirmar { objetivo: Objetivo::Suelto(s.file_id.clone()), que: format!("el archivo suelto «{}»", s.ruta) });
                }
                let resp = c::enlace(ui, Id::unique("buscar-sueltos"), pos2(x0, y + 4.0), "Volver a buscar", true);
                if resp.clicked() {
                    self.enviar(Orden::BuscarSueltos);
                }
                y = resp.rect.bottom() + 4.0;
            }
            y += 120.0;
            let usado = y - ui.max_rect().top();
            ui.allocate_space(vec2(ui.available_width(), usado));
        });
        // sección actual: la última cuyo rótulo ya pasó por arriba
        let _ = salida;
    }
}

/// Pinta un rótulo pequeño de grupo y devuelve su ancho (barra: «Ver como», «Tema»…).
pub(crate) fn rotulo_grupo(ui: &Ui, pos: Pos2, s: &str) -> f32 {
    let g = c::componer(
        ui,
        s,
        Txt::new(tipografia::NORMAL, 0.8 * medidas::REM, marco::SUAVE),
        f32::INFINITY,
    );
    let w = g.size().x;
    ui.painter().galley(
        pos2(pos.x, pos.y + 15.0 - g.size().y * 0.5),
        g,
        marco::SUAVE,
    );
    w
}
