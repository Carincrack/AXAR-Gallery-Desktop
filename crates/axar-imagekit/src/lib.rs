//! axar-imagekit: dónde viven los archivos de la galería.
//!
//! - [`Almacen`]: lo que el resto de la aplicación necesita de ImageKit (subir, borrar, listar
//!   una carpeta, purgar una URL de la CDN y leer un archivo público con marca única `?v=`).
//! - [`cliente::ClienteImagekit`]: cliente REAL (HTTPS con rustls, sin openssl), equivalente a
//!   `src/imagekit.js` del panel Node.
//! - `falso::ImagekitFalso` (feature `testkit`): ImageKit en memoria con inyección de fallos
//!   y compuertas para provocar carreras entre varios clientes de forma determinista.
//!
//! ## Diseño: API BLOQUEANTE pensada para usarse desde hilos
//!
//! La interfaz (egui) es síncrona y repinta en un bucle; la sincronización (`axar-sync`) ejecuta
//! las operaciones en su propio hilo, una a una. Con una API bloqueante:
//! - no hace falta un runtime async (tokio) ni mezclar dos modelos de ejecución;
//! - cada operación es una llamada normal fácil de leer, probar y cancelar por tiempo (90 s);
//! - el trait es `Send + Sync`, así que se comparte con `Arc<dyn Almacen>` entre el hilo de la
//!   cola, el de latido del turno y el de purgas.
//!   El volumen (unas pocas peticiones por acción de una persona) no justifica async.

#![cfg_attr(test, allow(linker_messages))]

pub mod cliente;
#[cfg(feature = "testkit")]
pub mod falso;

use std::fmt;

pub use axar_core::Secreto;

/// Operación de ImageKit (para errores y registro).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operacion {
    Subir,
    Borrar,
    Listar,
    Purgar,
    Leer,
}

impl Operacion {
    pub fn como_texto(self) -> &'static str {
        match self {
            Operacion::Subir => "subir",
            Operacion::Borrar => "borrar",
            Operacion::Listar => "listar",
            Operacion::Purgar => "purgar",
            Operacion::Leer => "leer",
        }
    }
}

/// Error de ImageKit con un estado HTTP y un detalle SIN secretos.
/// `estado` = 0 si no hubo respuesta (sin conexión, tiempo agotado o respuesta perdida).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorAlmacen {
    pub operacion: Operacion,
    pub estado: u16,
    pub detalle: String,
}

impl ErrorAlmacen {
    pub fn nuevo(operacion: Operacion, estado: u16, detalle: impl Into<String>) -> Self {
        Self {
            operacion,
            estado,
            detalle: sanear_detalle(&detalle.into()),
        }
    }
    /// Sin respuesta: la operación pudo hacerse o no (ambiguo).
    pub fn sin_respuesta(&self) -> bool {
        self.estado == 0
    }
    /// ¿Pudo haberse hecho igualmente? (sin respuesta o error del servidor)
    pub fn es_ambiguo(&self) -> bool {
        self.estado == 0 || self.estado >= 500
    }
    /// Clave rechazada o revocada.
    pub fn es_clave(&self) -> bool {
        self.estado == 401 || self.estado == 403
    }
    /// ¿Rechazo definitivo de la petición (4xx salvo clave y límite)?
    pub fn es_rechazo(&self) -> bool {
        (400..500).contains(&self.estado) && !self.es_clave() && self.estado != 429
    }
}

impl fmt::Display for ErrorAlmacen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ImageKit {} falló ({})",
            self.operacion.como_texto(),
            self.estado
        )
    }
}

impl std::error::Error for ErrorAlmacen {}

/// Detalle apto para el registro: sin caracteres de control y como mucho 300 caracteres.
pub fn sanear_detalle(t: &str) -> String {
    t.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(300)
        .collect()
}

/// Petición de subida.
#[derive(Debug, Clone, Copy)]
pub struct Subida<'a> {
    pub datos: &'a [u8],
    /// Nombre final (ya saneado por nosotros).
    pub nombre: &'a str,
    pub carpeta: &'a str,
    pub mime: &'a str,
    /// `overwriteFile`. Por defecto NO: preferimos un error a pisar otro archivo.
    pub sobrescribir: bool,
}

/// Respuesta de una subida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivoSubido {
    pub file_id: String,
    pub file_path: String,
    pub url: Option<String>,
    pub bytes: Option<u64>,
    pub ancho: Option<u64>,
    pub alto: Option<u64>,
}

/// Un archivo de un listado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivoRemoto {
    pub file_id: String,
    pub file_path: String,
    pub nombre: String,
    pub bytes: u64,
    /// `createdAt` (ISO), si el servicio lo da.
    pub creado: Option<String>,
}

/// Lo que la aplicación necesita del almacén. Bloqueante; `Send + Sync` para usarlo desde hilos.
pub trait Almacen: Send + Sync {
    /// Sube un archivo a `carpeta/nombre` (sin sufijo aleatorio).
    fn subir(&self, s: &Subida<'_>) -> Result<ArchivoSubido, ErrorAlmacen>;
    /// Borra por `fileId`.
    fn borrar(&self, file_id: &str) -> Result<(), ErrorAlmacen>;
    /// Archivos de UNA carpeta (no recursivo, como el real; todas las páginas).
    fn listar(&self, carpeta: &str) -> Result<Vec<ArchivoRemoto>, ErrorAlmacen>;
    /// Pide a la CDN que olvide su copia de una URL.
    fn purgar(&self, url: &str) -> Result<(), ErrorAlmacen>;
    /// Lee un archivo PÚBLICO por la CDN con una marca única `?v=` (sin clave).
    /// `None` = no existe (404).
    fn leer_publico(&self, ruta: &str) -> Result<Option<String>, ErrorAlmacen>;
    /// URL base pública (`https://ik.imagekit.io/tu_id`).
    fn url_endpoint(&self) -> String;

    /// Lee el manifest público.
    fn leer_manifest(&self) -> Result<Option<String>, ErrorAlmacen> {
        self.leer_publico(axar_core::RUTA_MANIFEST)
    }
}

impl<T: Almacen + ?Sized> Almacen for std::sync::Arc<T> {
    fn subir(&self, s: &Subida<'_>) -> Result<ArchivoSubido, ErrorAlmacen> {
        (**self).subir(s)
    }
    fn borrar(&self, file_id: &str) -> Result<(), ErrorAlmacen> {
        (**self).borrar(file_id)
    }
    fn listar(&self, carpeta: &str) -> Result<Vec<ArchivoRemoto>, ErrorAlmacen> {
        (**self).listar(carpeta)
    }
    fn purgar(&self, url: &str) -> Result<(), ErrorAlmacen> {
        (**self).purgar(url)
    }
    fn leer_publico(&self, ruta: &str) -> Result<Option<String>, ErrorAlmacen> {
        (**self).leer_publico(ruta)
    }
    fn url_endpoint(&self) -> String {
        (**self).url_endpoint()
    }
}

/// Lo que el almacén demuestra saber hacer (se comprueba al iniciar).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capacidades {
    /// `Some(true)`: una segunda subida con `overwriteFile=false` al mismo nombre se RECHAZA
    /// (exclusión mutua posible). `Some(false)`: la sobrescribe. `None`: no se pudo saber.
    pub rechaza_duplicados: Option<bool>,
    /// Explicación para el registro.
    pub detalle: String,
}

/// Prueba si el almacén rechaza subidas duplicadas con `overwriteFile=false`.
/// Sube dos veces `carpeta/sonda-<marca>.json` y borra lo que quede.
pub fn sondear_capacidades(a: &dyn Almacen, carpeta: &str, marca: &str) -> Capacidades {
    let nombre = format!("sonda-{marca}.json");
    let subir = |contenido: &str| {
        a.subir(&Subida {
            datos: contenido.as_bytes(),
            nombre: &nombre,
            carpeta,
            mime: "application/json",
            sobrescribir: false,
        })
    };
    let primera = match subir("{\"sonda\":1}") {
        Ok(p) => p,
        Err(e) => {
            return Capacidades {
                rechaza_duplicados: None,
                detalle: format!("no se pudo crear el archivo de sonda ({e})"),
            }
        }
    };
    let r = match subir("{\"sonda\":2}") {
        Err(e) if e.es_rechazo() => Capacidades {
            rechaza_duplicados: Some(true),
            detalle: format!(
                "la segunda subida con overwriteFile=false se rechazó ({})",
                e.estado
            ),
        },
        Ok(segunda) => {
            if segunda.file_id != primera.file_id {
                let _ = a.borrar(&segunda.file_id);
            }
            Capacidades {
                rechaza_duplicados: Some(false),
                detalle: "la segunda subida con overwriteFile=false NO se rechazó: el almacén sobrescribe o duplica".into(),
            }
        }
        Err(e) => Capacidades {
            rechaza_duplicados: None,
            detalle: format!("la comprobación no fue concluyente ({e})"),
        },
    };
    let _ = a.borrar(&primera.file_id);
    r
}

/// Codificación de `encodeURIComponent`.
pub fn codificar_componente(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    for b in t.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            s.push(b as char);
        } else {
            s.push_str(&format!("%{b:02X}"));
        }
    }
    s
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn errores_sin_control_ni_longitud() {
        let e = ErrorAlmacen::nuevo(Operacion::Subir, 500, format!("a\nb{}", "x".repeat(500)));
        assert!(!e.detalle.contains('\n'));
        assert_eq!(e.detalle.chars().count(), 300);
        assert_eq!(e.to_string(), "ImageKit subir falló (500)");
        assert!(e.es_ambiguo() && !e.es_rechazo());
        assert!(ErrorAlmacen::nuevo(Operacion::Subir, 400, "").es_rechazo());
        assert!(ErrorAlmacen::nuevo(Operacion::Subir, 403, "").es_clave());
    }

    #[test]
    fn codifica_como_encode_uri_component() {
        assert_eq!(
            codificar_componente("/axar gallery/ñ"),
            "%2Faxar%20gallery%2F%C3%B1"
        );
        assert_eq!(codificar_componente("abc-_.!~*'()"), "abc-_.!~*'()");
    }
}
