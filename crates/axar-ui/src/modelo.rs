//! Frontera de la interfaz con el resto de la app.
//!
//! La interfaz NO conoce ImageKit, el manifest ni el compresor. Solo:
//! - recibe [`Evento`]s con **modelos de vista propios** (este módulo), y
//! - envía [`Orden`]es describiendo lo que la persona quiere hacer.
//!
//! En la fase 5, `axar-app` traducirá entre estos tipos y los de `axar-core`/`axar-sync`.
//! En el prototipo, un simulador (examples/prototipo.rs) responde con datos de muestra.

use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// Los cuatro tipos de pieza, en el orden de la web (y de los paneles de la portada).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tipo {
    Arte,
    Conceptos,
    Edits,
    Modelos,
}

impl Tipo {
    pub const TODOS: [Tipo; 4] = [Tipo::Arte, Tipo::Conceptos, Tipo::Edits, Tipo::Modelos];
    pub fn texto(self) -> crate::i18n::T {
        use crate::i18n::T;
        match self {
            Tipo::Arte => T::TipoArte,
            Tipo::Conceptos => T::TipoConceptos,
            Tipo::Edits => T::TipoEdits,
            Tipo::Modelos => T::TipoModelos,
        }
    }
}

/// Píxeles ya decodificados (RGBA8, sRGB, sin premultiplicar). La interfaz no decodifica:
/// los recibe hechos y solo los sube a la GPU.
#[derive(Clone)]
pub struct Pixeles {
    pub ancho: u32,
    pub alto: u32,
    pub rgba: Arc<[u8]>,
}

impl std::fmt::Debug for Pixeles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pixeles({}×{})", self.ancho, self.alto)
    }
}

/// Una imagen tal como la necesita la vista: identificador estable + medidas reales
/// (para respetar la proporción antes de tener los píxeles) + bytes publicados.
#[derive(Clone, Debug, PartialEq)]
pub struct ImagenVista {
    pub id: String,
    pub ancho: u32,
    pub alto: u32,
    pub bytes: u64,
}

impl ImagenVista {
    pub fn proporcion(&self) -> f32 {
        self.ancho.max(1) as f32 / self.alto.max(1) as f32
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PiezaVista {
    pub id: String,
    pub titulo: String,
    pub tipo: Tipo,
    pub autor: String,
    pub destacada: bool,
    pub imagen: ImagenVista,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntegranteVista {
    pub id: String,
    pub nombre: String,
    pub logo: Option<ImagenVista>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogoVista {
    pub id: String,
    pub titulo: String,
    pub imagen: ImagenVista,
}

/// Imagen subida para un panel de la portada (`orden` = panel para el que se subió).
#[derive(Clone, Debug, PartialEq)]
pub struct PortadaVista {
    pub id: String,
    pub orden: usize,
    pub imagen: ImagenVista,
}

/// Todo lo que la vista previa necesita de la galería, ya ordenado.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VistaGaleria {
    pub revision: u64,
    pub piezas: Vec<PiezaVista>,
    pub portada: Vec<PortadaVista>,
    pub equipo: Vec<IntegranteVista>,
    pub marca: Vec<LogoVista>,
    pub sueltos: Vec<String>,
}

impl VistaGaleria {
    pub fn nombre_autor(&self, id: &str) -> String {
        self.equipo.iter().find(|a| a.id == id).map(|a| a.nombre.clone()).unwrap_or_else(|| id.to_owned())
    }
}

/// A dónde va lo que se sube.
#[derive(Clone, Debug, PartialEq)]
pub enum Destino {
    Portada { panel: usize },
    Piezas { tipo: Tipo, destacada: bool },
    Logo { integrante: String },
    Marca,
}

/// Informe de compresión de un borrador (lo calcula axar-imaging; aquí, simulado).
#[derive(Clone, Debug, PartialEq)]
pub struct InformeCompresion {
    pub bytes_antes: u64,
    pub bytes_despues: u64,
    pub formato: String,
    pub ancho: u32,
    pub alto: u32,
    pub ssim: f64,
    pub ssim_peor_zona: f64,
    pub psnr: f64,
    pub intentos: u32,
    /// Pasa el umbral (SSIM ≥ 0,99, peor zona ≥ 0,97, PSNR ≥ 40 dB).
    pub sin_perdida_visible: bool,
}

/// Lo que la persona puede editar de un borrador antes de publicarlo.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DatosBorrador {
    pub titulo: String,
    pub autor: String,
    pub tipo: Option<Tipo>,
    pub destacada: bool,
    pub alt_es: String,
    pub alt_en: String,
}

impl DatosBorrador {
    /// Regla del panel: sin texto alternativo en los dos idiomas no se publica.
    pub fn falta_alt(&self) -> (bool, bool) {
        (self.alt_es.trim().is_empty(), self.alt_en.trim().is_empty())
    }
    pub fn publicable(&self, necesita_titulo: bool) -> bool {
        let (es, en) = self.falta_alt();
        !es && !en && (!necesita_titulo || !self.titulo.trim().is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lista {
    Piezas,
    Equipo,
    Marca,
}

/// Qué se quiere borrar (siempre tras confirmación).
#[derive(Clone, Debug, PartialEq)]
pub enum Objetivo {
    Pieza(String),
    Portada(String),
    Integrante(String),
    LogoDe(String),
    Marca(String),
}

/// Órdenes de la interfaz al resto de la app.
#[derive(Clone, Debug, PartialEq)]
pub enum Orden {
    Recargar,
    /// Comprimir y medir estos archivos como borradores para `destino`.
    PrepararArchivos { destino: Destino, rutas: Vec<PathBuf> },
    Publicar { borrador: u64, datos: DatosBorrador },
    Descartar { borrador: u64 },
    Borrar(Objetivo),
    CambiarDestacada { pieza: String },
    Mover { lista: Lista, id: String, antes: bool },
    AnadirIntegrante { nombre: String },
    ActualizarAhora,
    PosponerActualizacion,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gravedad {
    Info,
    Bien,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EntradaRegistro {
    /// `HH:MM:SS` ya formateada por quien la crea.
    pub hora: String,
    pub gravedad: Gravedad,
    pub texto: String,
}

/// Estados del aviso de actualización (arriba a la derecha).
#[derive(Clone, Debug, PartialEq)]
pub enum EstadoActualizacion {
    Disponible { instalada: String, nueva: String, notas_es: String, notas_en: String },
    Descargando { nueva: String, hecho: u64, total: u64 },
    Verificando { nueva: String },
    Instalando { nueva: String },
    Correcta { version: String },
    Fallida { instalada: String, motivo: String },
}

/// Eventos del resto de la app hacia la interfaz.
#[derive(Clone, Debug)]
pub enum Evento {
    Modo { demo: bool },
    Galeria(VistaGaleria),
    /// Píxeles de una imagen ya publicada o de un borrador (por `id`).
    Imagen { id: String, pixeles: Pixeles },
    BorradorNuevo { borrador: u64, nombre_archivo: String, destino: Destino },
    BorradorListo { borrador: u64, informe: InformeCompresion, vista: ImagenVista },
    BorradorFallido { borrador: u64, mensaje: String },
    Publicado { borrador: u64 },
    PublicacionFallida { borrador: u64, mensaje: String },
    /// Aviso flotante. Los errores se quedan hasta que se cierran.
    Aviso { gravedad: Gravedad, texto: String, reintentar: Option<Orden> },
    Registro(EntradaRegistro),
    Actualizacion(Option<EstadoActualizacion>),
}

/// Los dos extremos del canal, del lado de la interfaz.
pub struct Conexion {
    pub ordenes: Sender<Orden>,
    pub eventos: Receiver<Evento>,
}

/// Los dos extremos del canal, del lado del resto de la app.
pub struct ConexionApp {
    pub ordenes: Receiver<Orden>,
    pub eventos: Sender<Evento>,
}

/// Crea el par de canales.
pub fn conectar() -> (Conexion, ConexionApp) {
    let (to, ro) = channel();
    let (te, re) = channel();
    (Conexion { ordenes: to, eventos: re }, ConexionApp { ordenes: ro, eventos: te })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sin_alt_en_los_dos_idiomas_no_se_publica() {
        let mut d = DatosBorrador { titulo: "Cañón".into(), ..Default::default() };
        assert!(!d.publicable(true));
        d.alt_es = "Un cañón".into();
        assert!(!d.publicable(true));
        d.alt_en = "   ".into();
        assert!(!d.publicable(true), "solo espacios no cuenta");
        d.alt_en = "A canyon".into();
        assert!(d.publicable(true));
        d.titulo.clear();
        assert!(!d.publicable(true));
        assert!(d.publicable(false), "logos y portada: título opcional");
    }

    #[test]
    fn canales_en_los_dos_sentidos() {
        let (ui, app) = conectar();
        ui.ordenes.send(Orden::Recargar).unwrap();
        assert_eq!(app.ordenes.recv().unwrap(), Orden::Recargar);
        app.eventos.send(Evento::Modo { demo: true }).unwrap();
        assert!(matches!(ui.eventos.recv().unwrap(), Evento::Modo { demo: true }));
    }
}
