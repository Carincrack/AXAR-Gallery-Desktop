//! Errores con mensaje para la persona (equivalente a `ErrorImagen` de compresion.js).

use std::fmt;

/// Tipo de error. Los cuatro primeros son los códigos de compresion.js
/// (`'formato' | 'corrupta' | 'animada' | 'demasiado-grande'`); `Cancelada`
/// es nuevo (la app de escritorio puede cancelar desde la interfaz) e `Interno`
/// cubre fallos de un códec que no dependen del archivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodigoError {
    Formato,
    Corrupta,
    Animada,
    DemasiadoGrande,
    Cancelada,
    Interno,
}

impl CodigoError {
    /// El código como texto, igual que en Node.
    pub fn como_texto(self) -> &'static str {
        match self {
            CodigoError::Formato => "formato",
            CodigoError::Corrupta => "corrupta",
            CodigoError::Animada => "animada",
            CodigoError::DemasiadoGrande => "demasiado-grande",
            CodigoError::Cancelada => "cancelada",
            CodigoError::Interno => "interno",
        }
    }
}

/// Error de imagen: un código y un mensaje en español listo para mostrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorImagen {
    pub codigo: CodigoError,
    pub mensaje: String,
}

impl ErrorImagen {
    pub fn nuevo(codigo: CodigoError, mensaje: impl Into<String>) -> Self {
        Self {
            codigo,
            mensaje: mensaje.into(),
        }
    }

    pub(crate) fn formato() -> Self {
        Self::nuevo(
            CodigoError::Formato,
            "Este archivo no es una imagen JPG, PNG, WebP, AVIF, TIFF o GIF.",
        )
    }

    pub(crate) fn corrupta() -> Self {
        Self::nuevo(
            CodigoError::Corrupta,
            "No se pudo leer la imagen: parece dañada o incompleta.",
        )
    }

    pub(crate) fn animada() -> Self {
        Self::nuevo(
            CodigoError::Animada,
            "Las imágenes animadas o de varias páginas no se admiten. Exporta un solo fotograma.",
        )
    }

    pub(crate) fn archivo_grande() -> Self {
        // Mismo texto que el 413 del panel (app.js, MAX_BYTES_IMAGEN).
        Self::nuevo(
            CodigoError::DemasiadoGrande,
            "El archivo es demasiado grande.",
        )
    }

    pub(crate) fn demasiados_pixeles() -> Self {
        Self::nuevo(
            CodigoError::DemasiadoGrande,
            "La imagen es demasiado grande: pasa de 120 megapíxeles.",
        )
    }

    pub(crate) fn cancelada() -> Self {
        Self::nuevo(CodigoError::Cancelada, "Compresión cancelada.")
    }

    pub(crate) fn interno(detalle: impl fmt::Display) -> Self {
        Self::nuevo(
            CodigoError::Interno,
            format!("Fallo interno al procesar la imagen: {detalle}"),
        )
    }
}

impl fmt::Display for ErrorImagen {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.mensaje)
    }
}

impl std::error::Error for ErrorImagen {}
