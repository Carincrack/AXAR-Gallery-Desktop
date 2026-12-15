//! Reconoce el tipo REAL de un archivo por sus primeros bytes («número mágico»),
//! sin fiarse de la extensión. Port exacto de `firma.js` del panel Node.
//! Solo se aceptan formatos de imagen rasterizada. SVG queda fuera a propósito:
//! es un documento que puede llevar scripts y referencias externas.

use serde::Serialize;

/// Formatos de imagen que reconoce la firma (todos se aceptan).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Formato {
    Jpeg,
    Png,
    Webp,
    Avif,
    Tiff,
    Gif,
}

impl Formato {
    /// Nombre igual al de `firma.js` (`'jpeg'`, `'png'`…).
    pub fn nombre(self) -> &'static str {
        match self {
            Formato::Jpeg => "jpeg",
            Formato::Png => "png",
            Formato::Webp => "webp",
            Formato::Avif => "avif",
            Formato::Tiff => "tiff",
            Formato::Gif => "gif",
        }
    }

    /// Extensión de archivo (tabla `EXTENSIONES` de compresion.js).
    pub fn extension(self) -> &'static str {
        match self {
            Formato::Jpeg => "jpg",
            Formato::Png => "png",
            Formato::Webp => "webp",
            Formato::Avif => "avif",
            Formato::Tiff => "tif",
            Formato::Gif => "gif",
        }
    }

    /// Tipo MIME (tabla `MIMES` de compresion.js).
    pub fn mime(self) -> &'static str {
        match self {
            Formato::Jpeg => "image/jpeg",
            Formato::Png => "image/png",
            Formato::Webp => "image/webp",
            Formato::Avif => "image/avif",
            Formato::Tiff => "image/tiff",
            Formato::Gif => "image/gif",
        }
    }
}

/// Devuelve el formato según los primeros bytes, o `None` si no es uno aceptado.
/// Igual que `detectarFirma`: menos de 12 bytes → `None`.
pub fn detectar_firma(b: &[u8]) -> Option<Formato> {
    if b.len() < 12 {
        return None;
    }
    if b[0] == 0xff && b[1] == 0xd8 && b[2] == 0xff {
        return Some(Formato::Jpeg);
    }
    if b[0] == 0x89 && &b[1..4] == b"PNG" && b[4] == 0x0d && b[5] == 0x0a {
        return Some(Formato::Png);
    }
    if &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        return Some(Formato::Webp);
    }
    if &b[0..6] == b"GIF87a" || &b[0..6] == b"GIF89a" {
        return Some(Formato::Gif);
    }
    if b[0..4] == [0x49, 0x49, 0x2a, 0x00] || b[0..4] == [0x4d, 0x4d, 0x00, 0x2a] {
        return Some(Formato::Tiff);
    }
    // AVIF: caja ISO-BMFF "ftyp" con marca avif/avis entre los bytes 8 y 32.
    if &b[4..8] == b"ftyp" {
        let marcas = &b[8..b.len().min(32)];
        if marcas.windows(4).any(|w| w == b"avif" || w == b"avis") {
            return Some(Formato::Avif);
        }
    }
    None
}

/// Igual que `formatoAceptado`: todo lo que reconoce [`detectar_firma`] se acepta.
pub fn formato_aceptado(f: Option<Formato>) -> bool {
    f.is_some()
}
