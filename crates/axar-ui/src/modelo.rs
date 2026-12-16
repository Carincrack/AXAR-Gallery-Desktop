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

/// Texto alternativo en los dos idiomas (vacío = no tiene).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AltVista {
    pub es: String,
    pub en: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PiezaVista {
    pub id: String,
    pub titulo: String,
    pub tipo: Tipo,
    pub autor: String,
    pub destacada: bool,
    pub imagen: ImagenVista,
    pub alt: AltVista,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IntegranteVista {
    pub id: String,
    pub nombre: String,
    pub logo: Option<ImagenVista>,
    /// Texto alternativo del logo (si tiene).
    pub alt: AltVista,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LogoVista {
    pub id: String,
    pub titulo: String,
    pub imagen: ImagenVista,
    pub alt: AltVista,
}

/// Imagen subida para un panel de la portada (`orden` = panel para el que se subió).
#[derive(Clone, Debug, PartialEq)]
pub struct PortadaVista {
    pub id: String,
    pub orden: usize,
    pub imagen: ImagenVista,
    pub titulo: String,
    pub alt: AltVista,
}

/// Archivo en ImageKit que el índice de la galería no usa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SueltoVista {
    pub file_id: String,
    pub ruta: String,
    pub bytes: u64,
    /// Subido hace muy poco (puede ser una publicación en curso): no se deja borrar aún.
    pub reciente: bool,
}

/// Todo lo que la vista previa necesita de la galería, ya ordenado.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VistaGaleria {
    pub revision: u64,
    pub piezas: Vec<PiezaVista>,
    pub portada: Vec<PortadaVista>,
    pub equipo: Vec<IntegranteVista>,
    pub marca: Vec<LogoVista>,
    pub sueltos: Vec<SueltoVista>,
}

impl VistaGaleria {
    pub fn nombre_autor(&self, id: &str) -> String {
        self.equipo
            .iter()
            .find(|a| a.id == id)
            .map(|a| a.nombre.clone())
            .unwrap_or_else(|| id.to_owned())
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

/// Un candidato probado por el compresor (fila de «Ver los N intentos»).
#[derive(Clone, Debug, PartialEq)]
pub struct IntentoVista {
    /// webp, avif, webp-sin-perdida…
    pub formato: String,
    pub calidad: Option<u8>,
    pub bytes: u64,
    pub ssim: Option<f64>,
    pub ssim_peor_zona: Option<f64>,
    /// `None` con `ssim` presente = idéntica (PSNR infinito).
    pub psnr: Option<f64>,
    pub pasa: bool,
}

/// Informe de compresión de un borrador (lo calcula axar-imaging).
#[derive(Clone, Debug, PartialEq)]
pub struct InformeCompresion {
    pub bytes_antes: u64,
    pub bytes_despues: u64,
    /// Formato final, legible («AVIF · calidad 70», «WebP sin pérdida», «JPEG original limpio»).
    pub formato: String,
    pub ancho: u32,
    pub alto: u32,
    /// `None` = no se midió (se conservó el original sin recodificar).
    pub ssim: Option<f64>,
    pub ssim_peor_zona: Option<f64>,
    /// `None` con `ssim` presente = idéntica (PSNR infinito).
    pub psnr: Option<f64>,
    pub intentos: u32,
    /// Pasa el umbral (SSIM ≥ 0,99, peor zona ≥ 0,97, PSNR ≥ 40 dB) o es sin pérdida.
    pub sin_perdida_visible: bool,
    /// El veredicto tal como lo redacta el compresor.
    pub veredicto: String,
    pub candidatos: Vec<IntentoVista>,
    pub milisegundos: u64,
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
    /// Archivo suelto de ImageKit (por `fileId`).
    Suelto(String),
    Marca(String),
}

/// Cambios de una edición: solo van los campos que la persona cambió.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Edicion {
    pub titulo: Option<String>,
    pub nombre: Option<String>,
    pub autor: Option<String>,
    pub destacada: Option<bool>,
    /// El texto alternativo va siempre completo (los dos idiomas).
    pub alt: Option<AltVista>,
}

impl Edicion {
    pub fn esta_vacia(&self) -> bool {
        *self == Edicion::default()
    }
}

/// Texto que no debe verse ni registrarse (la clave privada de ImageKit al configurar el acceso).
/// `Debug` no muestra el contenido y se borra de la memoria al soltarse.
#[derive(Clone, PartialEq)]
pub struct Reservado(String);

impl Reservado {
    pub fn nuevo(s: String) -> Self {
        Self(s)
    }
    /// Solo para pasarlo a quien lo guarda (Credential Manager) o lo usa.
    pub fn contenido(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Debug for Reservado {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Reservado(«oculto»)")
    }
}

impl Drop for Reservado {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.0);
    }
}

/// Estado de la comprobación de un acceso nuevo a ImageKit.
#[derive(Clone, Debug, PartialEq)]
pub enum EstadoAcceso {
    Comprobando,
    /// No se pudo: texto para la persona (sin la clave).
    Fallo(String),
}

/// Órdenes de la interfaz al resto de la app.
#[derive(Clone, Debug, PartialEq)]
pub enum Orden {
    Recargar,
    /// Configurar acceso: comprueba la dirección y la clave contra ImageKit y, si valen, las
    /// guarda en el Administrador de credenciales de Windows y reinicia la app conectada.
    GuardarAcceso {
        endpoint: String,
        clave: Reservado,
        /// Deploy Hook de Vercel (vacío = sin actualización automática de la web).
        hook: Reservado,
    },
    /// Guarda (o borra, si va vacío) el Deploy Hook de Vercel.
    GuardarHook {
        hook: Reservado,
    },
    /// Desde «Configurar acceso»: reinicia la app en modo demo (ImageKit falso).
    UsarDemo,
    /// Crea un archivo de acceso cifrado (`.axaraccess`) para otra persona del equipo.
    ExportarAcceso {
        contrasena: Reservado,
    },
    /// Importa un archivo de acceso (elige el archivo en un cuadro de Windows).
    ImportarAcceso {
        contrasena: Reservado,
    },
    /// Comprimir y medir estos archivos como borradores para `destino`.
    PrepararArchivos {
        destino: Destino,
        rutas: Vec<PathBuf>,
    },
    /// Cancela la compresión de un borrador que aún se está preparando.
    CancelarPreparacion {
        borrador: u64,
    },
    Publicar {
        borrador: u64,
        datos: DatosBorrador,
    },
    Descartar {
        borrador: u64,
    },
    Borrar(Objetivo),
    /// Cambia textos, autor o destacada de un elemento (`Objetivo::LogoDe` no se edita).
    Editar {
        objetivo: Objetivo,
        edicion: Edicion,
    },
    CambiarDestacada {
        pieza: String,
    },
    /// Intercambia `id` con su vecino dentro de `visibles` (la lista tal como se ve: p. ej.
    /// solo las destacadas, o solo las del filtro activo). Vacío = la lista completa.
    Mover {
        lista: Lista,
        id: String,
        antes: bool,
        visibles: Vec<String>,
    },
    AnadirIntegrante {
        nombre: String,
    },
    /// Vuelve a pedir la lista de archivos sueltos.
    BuscarSueltos,
    /// Prepara el diagnóstico (llega como [`Evento::Diagnostico`] para copiarlo).
    CopiarDiagnostico,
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
    Disponible {
        instalada: String,
        nueva: String,
        notas_es: String,
        notas_en: String,
    },
    Descargando {
        nueva: String,
        hecho: u64,
        total: u64,
    },
    Verificando {
        nueva: String,
    },
    Instalando {
        nueva: String,
    },
    Correcta {
        version: String,
    },
    Fallida {
        instalada: String,
        motivo: String,
    },
}

/// Estado de la conexión con el almacén (se ve en la barra).
#[derive(Clone, Debug, PartialEq)]
pub enum EstadoConexion {
    /// Leyendo por primera vez.
    Conectando,
    EnLinea,
    /// No se pudo leer: se reintenta sola en `reintento_s` segundos (`None` = no se reintenta).
    SinConexion {
        mensaje: String,
        reintento_s: Option<u64>,
    },
}

/// Lo que falta para poder administrar la galería real (pantalla «Configurar acceso»).
#[derive(Clone, Debug, PartialEq)]
pub struct AccesoPendiente {
    /// Mostrar el formulario para escribir dirección y clave.
    pub formulario: bool,
    pub titulo: String,
    /// Párrafos de explicación (qué falta, por qué y qué viene después).
    pub explicacion: Vec<String>,
}

/// Eventos del resto de la app hacia la interfaz.
#[derive(Clone, Debug)]
pub enum Evento {
    Modo {
        demo: bool,
    },
    Galeria(VistaGaleria),
    /// Píxeles de una imagen ya publicada o de un borrador (por `id`).
    Imagen {
        id: String,
        pixeles: Pixeles,
    },
    BorradorNuevo {
        borrador: u64,
        nombre_archivo: String,
        destino: Destino,
    },
    /// Avance de la compresión (0–1) y qué se está probando.
    Progreso {
        borrador: u64,
        fraccion: f32,
        texto: String,
    },
    BorradorListo {
        borrador: u64,
        informe: InformeCompresion,
        vista: ImagenVista,
    },
    BorradorFallido {
        borrador: u64,
        mensaje: String,
    },
    /// La compresión se canceló: la tarjeta desaparece.
    BorradorCancelado {
        borrador: u64,
    },
    Publicado {
        borrador: u64,
    },
    PublicacionFallida {
        borrador: u64,
        mensaje: String,
    },
    /// Aviso flotante. Los errores se quedan hasta que se cierran.
    Aviso {
        gravedad: Gravedad,
        texto: String,
        reintentar: Option<Orden>,
    },
    Registro(EntradaRegistro),
    Actualizacion(Option<EstadoActualizacion>),
    Conexion(EstadoConexion),
    /// Operación en curso («Guardando el orden…»); `None` = en reposo.
    Trabajando(Option<String>),
    /// Texto del diagnóstico, listo para copiar al portapapeles.
    Diagnostico(String),
    /// Resultado de comprobar el acceso nuevo (`None` = nada en curso).
    EstadoAcceso(Option<EstadoAcceso>),
    /// `Some`: no se puede administrar la galería real; se muestra «Configurar acceso».
    Acceso(Option<AccesoPendiente>),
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
    (
        Conexion {
            ordenes: to,
            eventos: re,
        },
        ConexionApp {
            ordenes: ro,
            eventos: te,
        },
    )
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sin_alt_en_los_dos_idiomas_no_se_publica() {
        let mut d = DatosBorrador {
            titulo: "Cañón".into(),
            ..Default::default()
        };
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
        assert!(matches!(
            ui.eventos.recv().unwrap(),
            Evento::Modo { demo: true }
        ));
    }
}
