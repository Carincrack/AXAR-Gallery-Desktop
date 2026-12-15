//! Reconoce el tipo REAL de un archivo por sus primeros bytes («número mágico»),
//! sin fiarse de la extensión (equivale a `src/firma.js`), y aplica los límites de entrada.
//!
//! Solo se aceptan imágenes rasterizadas. SVG queda fuera a propósito (es un documento que
//! puede llevar scripts y referencias externas). Las animaciones y los archivos de varias
//! páginas también se rechazan (en Node lo hacía sharp con `pages > 1`; aquí se detecta en
//! la propia estructura del archivo: GIF con varios fotogramas, WebP animado, APNG, AVIF
//! secuencia `avis` y TIFF de varias páginas).
//!
//! Diferencia declarada con Node: un APNG (PNG animado) se rechaza; sharp/libvips lo leía
//! como su primer fotograma. El encargo pide rechazar animaciones.

use std::fmt;

/// 60 MB por archivo (igual que `MAX_BYTES_IMAGEN` del panel).
pub const LIMITE_BYTES_IMAGEN: usize = 60 * 1024 * 1024;
/// ~120 MP de entrada como máximo (igual que `LIMITE_PIXELES` del panel).
pub const LIMITE_PIXELES: u64 = 120_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Formato {
    Jpeg,
    Png,
    Webp,
    Avif,
    Tiff,
    Gif,
}

impl Formato {
    pub fn como_texto(self) -> &'static str {
        match self {
            Formato::Jpeg => "jpeg",
            Formato::Png => "png",
            Formato::Webp => "webp",
            Formato::Avif => "avif",
            Formato::Tiff => "tiff",
            Formato::Gif => "gif",
        }
    }
}

/// `detectarFirma` del panel: `None` si no es un formato reconocido.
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
    if &b[4..8] == b"ftyp" {
        let marcas = &b[8..b.len().min(32)];
        if marcas.windows(4).any(|w| w == b"avif" || w == b"avis") {
            return Some(Formato::Avif);
        }
    }
    None
}

/// Todos los formatos que reconoce [`detectar_firma`] se aceptan como entrada.
pub fn formato_aceptado(f: Option<Formato>) -> bool {
    f.is_some()
}

/// ¿Parece un SVG (o XML)? Solo para dar un mensaje más claro.
pub fn parece_svg(b: &[u8]) -> bool {
    let inicio = &b[..b.len().min(1024)];
    let texto = String::from_utf8_lossy(inicio).to_ascii_lowercase();
    let t = texto.trim_start_matches('\u{feff}').trim_start();
    t.starts_with("<?xml") || t.starts_with("<svg") || t.contains("<svg")
}

fn u16be(b: &[u8], i: usize) -> Option<u32> {
    Some(u16::from_be_bytes([*b.get(i)?, *b.get(i + 1)?]) as u32)
}
fn u16le(b: &[u8], i: usize) -> Option<u32> {
    Some(u16::from_le_bytes([*b.get(i)?, *b.get(i + 1)?]) as u32)
}
fn u32be(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?))
}
fn u32le(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

/// GIF: cuenta los descriptores de imagen recorriendo los bloques.
fn fotogramas_gif(b: &[u8]) -> usize {
    let mut i = 13;
    if b.len() < 13 {
        return 0;
    }
    if b[10] & 0x80 != 0 {
        i += 3 * (1 << ((b[10] & 0x07) + 1));
    }
    let saltar_subbloques = |mut i: usize| -> Option<usize> {
        loop {
            let n = *b.get(i)? as usize;
            i += 1;
            if n == 0 {
                return Some(i);
            }
            i += n;
        }
    };
    let mut n = 0;
    while let Some(&c) = b.get(i) {
        match c {
            0x2c => {
                n += 1;
                let flags = match b.get(i + 9) {
                    Some(f) => *f,
                    None => return n,
                };
                i += 10;
                if flags & 0x80 != 0 {
                    i += 3 * (1 << ((flags & 0x07) + 1));
                }
                i += 1; // tamaño mínimo de código LZW
                match saltar_subbloques(i) {
                    Some(j) => i = j,
                    None => return n,
                }
            }
            0x21 => match saltar_subbloques(i + 2) {
                Some(j) => i = j,
                None => return n,
            },
            _ => return n, // 0x3b (fin) o datos inesperados
        }
    }
    n
}

/// PNG: ¿hay un bloque `acTL` (APNG)?
fn es_apng(b: &[u8]) -> bool {
    let mut i = 8;
    while let (Some(len), Some(tipo)) = (u32be(b, i), b.get(i + 4..i + 8)) {
        if tipo == b"acTL" {
            return true;
        }
        if tipo == b"IDAT" || tipo == b"IEND" {
            return false;
        }
        i += 12 + len as usize;
    }
    false
}

/// WebP: bandera de animación en VP8X o bloques ANIM/ANMF.
fn es_webp_animado(b: &[u8]) -> bool {
    let mut i = 12;
    while let (Some(tipo), Some(len)) = (b.get(i..i + 4), u32le(b, i + 4)) {
        if tipo == b"VP8X" && b.get(i + 8).is_some_and(|f| f & 0x02 != 0) {
            return true;
        }
        if tipo == b"ANIM" || tipo == b"ANMF" {
            return true;
        }
        i += 8 + len as usize + (len as usize & 1);
    }
    false
}

/// TIFF: ¿la primera IFD enlaza con otra (varias páginas)?
fn tiff_varias_paginas(b: &[u8]) -> bool {
    let le = b[0] == 0x49;
    let leer16 = |i| if le { u16le(b, i) } else { u16be(b, i) };
    let leer32 = |i| if le { u32le(b, i) } else { u32be(b, i) };
    let Some(ifd) = leer32(4) else { return false };
    let Some(n) = leer16(ifd as usize) else {
        return false;
    };
    let sig = ifd as usize + 2 + 12 * n as usize;
    leer32(sig).is_some_and(|x| x != 0)
}

/// ¿Archivo animado o de varias páginas?
pub fn es_animada(b: &[u8], f: Formato) -> bool {
    match f {
        Formato::Gif => fotogramas_gif(b) > 1,
        Formato::Png => es_apng(b),
        Formato::Webp => es_webp_animado(b),
        Formato::Avif => b.get(8..12) == Some(b"avis"),
        Formato::Tiff => tiff_varias_paginas(b),
        Formato::Jpeg => false,
    }
}

/// Dimensiones leídas de la cabecera, si se pueden saber sin decodificar.
pub fn dimensiones(b: &[u8], f: Formato) -> Option<(u32, u32)> {
    match f {
        Formato::Png => Some((u32be(b, 16)?, u32be(b, 20)?)),
        Formato::Gif => Some((u16le(b, 6)?, u16le(b, 8)?)),
        Formato::Webp => {
            let tipo = b.get(12..16)?;
            if tipo == b"VP8X" {
                let w = u32le(&[*b.get(24)?, *b.get(25)?, *b.get(26)?, 0], 0)? + 1;
                let h = u32le(&[*b.get(27)?, *b.get(28)?, *b.get(29)?, 0], 0)? + 1;
                Some((w, h))
            } else if tipo == b"VP8 " {
                Some((u16le(b, 26)? & 0x3fff, u16le(b, 28)? & 0x3fff))
            } else if tipo == b"VP8L" {
                let v = u32le(b, 21)?;
                Some(((v & 0x3fff) + 1, ((v >> 14) & 0x3fff) + 1))
            } else {
                None
            }
        }
        Formato::Jpeg => {
            let mut i = 2;
            while i + 9 < b.len() {
                if b[i] != 0xff {
                    i += 1;
                    continue;
                }
                let m = b[i + 1];
                if m == 0xff {
                    i += 1;
                    continue;
                }
                if matches!(m, 0xc0..=0xcf) && !matches!(m, 0xc4 | 0xc8 | 0xcc) {
                    return Some((u16be(b, i + 7)?, u16be(b, i + 5)?));
                }
                if matches!(m, 0xd0..=0xd9) || m == 0x01 {
                    i += 2;
                    continue;
                }
                i += 2 + u16be(b, i + 2)? as usize;
            }
            None
        }
        Formato::Avif => {
            let p = b.windows(4).position(|w| w == b"ispe")?;
            Some((u32be(b, p + 8)?, u32be(b, p + 12)?))
        }
        Formato::Tiff => None,
    }
}

/// Por qué se rechaza un archivo. Mensajes para la persona, en español.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorArchivo {
    Vacio,
    DemasiadoPesado { bytes: usize },
    Svg,
    FormatoNoAdmitido,
    Animada,
    DemasiadosPixeles { ancho: u32, alto: u32 },
}

impl fmt::Display for ErrorArchivo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorArchivo::Vacio => write!(f, "El archivo está vacío."),
            ErrorArchivo::DemasiadoPesado { .. } => {
                write!(f, "La imagen pesa demasiado (máximo 60 MB por archivo).")
            }
            ErrorArchivo::Svg => write!(
                f,
                "Los SVG no se admiten (pueden llevar código). Expórtalo como PNG y vuelve a soltarlo."
            ),
            ErrorArchivo::FormatoNoAdmitido => write!(
                f,
                "Este archivo no es una imagen JPG, PNG, WebP, AVIF, TIFF o GIF."
            ),
            ErrorArchivo::Animada => write!(
                f,
                "Las imágenes animadas o de varias páginas no se admiten. Exporta un solo fotograma."
            ),
            ErrorArchivo::DemasiadosPixeles { ancho, alto } => write!(
                f,
                "La imagen es demasiado grande ({ancho} × {alto} píxeles; máximo 120 megapíxeles)."
            ),
        }
    }
}

impl std::error::Error for ErrorArchivo {}

/// Archivo reconocido y dentro de los límites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArchivoReconocido {
    pub formato: Formato,
    pub dimensiones: Option<(u32, u32)>,
}

/// Comprobación completa de entrada: peso, firma real, SVG, animación y megapíxeles.
pub fn reconocer(b: &[u8]) -> Result<ArchivoReconocido, ErrorArchivo> {
    if b.is_empty() {
        return Err(ErrorArchivo::Vacio);
    }
    if b.len() > LIMITE_BYTES_IMAGEN {
        return Err(ErrorArchivo::DemasiadoPesado { bytes: b.len() });
    }
    let Some(formato) = detectar_firma(b) else {
        return Err(if parece_svg(b) {
            ErrorArchivo::Svg
        } else {
            ErrorArchivo::FormatoNoAdmitido
        });
    };
    if es_animada(b, formato) {
        return Err(ErrorArchivo::Animada);
    }
    let dims = dimensiones(b, formato);
    comprobar_pixeles(dims)?;
    Ok(ArchivoReconocido {
        formato,
        dimensiones: dims,
    })
}

/// Rechaza más de 120 MP (los decodificadores deben llamarla también tras leer el tamaño real).
pub fn comprobar_pixeles(dims: Option<(u32, u32)>) -> Result<(), ErrorArchivo> {
    if let Some((ancho, alto)) = dims {
        if ancho as u64 * alto as u64 > LIMITE_PIXELES {
            return Err(ErrorArchivo::DemasiadosPixeles { ancho, alto });
        }
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn png(ancho: u32, alto: u32, actl: bool) -> Vec<u8> {
        let mut v = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        v.extend_from_slice(&13u32.to_be_bytes());
        v.extend_from_slice(b"IHDR");
        v.extend_from_slice(&ancho.to_be_bytes());
        v.extend_from_slice(&alto.to_be_bytes());
        v.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        if actl {
            v.extend_from_slice(&8u32.to_be_bytes());
            v.extend_from_slice(b"acTL");
            v.extend_from_slice(&[0; 12]);
        }
        v.extend_from_slice(&0u32.to_be_bytes());
        v.extend_from_slice(b"IDAT");
        v.extend_from_slice(&[0; 4]);
        v
    }

    fn gif(fotogramas: usize) -> Vec<u8> {
        let mut v = b"GIF89a".to_vec();
        v.extend_from_slice(&[10, 0, 10, 0, 0, 0, 0]);
        for _ in 0..fotogramas {
            v.extend_from_slice(&[0x21, 0xf9, 4, 0, 0, 0, 0, 0]);
            v.extend_from_slice(&[0x2c, 0, 0, 0, 0, 10, 0, 10, 0, 0, 2, 2, 0x44, 0x01, 0]);
        }
        v.push(0x3b);
        v
    }

    #[test]
    fn firma_real_no_la_extension() {
        assert_eq!(detectar_firma(&png(10, 10, false)), Some(Formato::Png));
        assert_eq!(detectar_firma(b"hola, no soy una imagen"), None);
        assert_eq!(
            detectar_firma(&[0xff, 0xd8, 0xff]),
            None,
            "menos de 12 bytes"
        );
        let mut jpg = vec![0xff, 0xd8, 0xff, 0xe0];
        jpg.extend_from_slice(&[0; 20]);
        assert_eq!(detectar_firma(&jpg), Some(Formato::Jpeg));
        let mut avif = vec![0, 0, 0, 0x1c];
        avif.extend_from_slice(b"ftypavif");
        avif.extend_from_slice(&[0; 8]);
        assert_eq!(detectar_firma(&avif), Some(Formato::Avif));
    }

    #[test]
    fn svg_rechazado_con_mensaje_claro() {
        let svg = b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"></svg>";
        assert_eq!(reconocer(svg), Err(ErrorArchivo::Svg));
        assert_eq!(
            reconocer(b"  <svg onload=alert(1)></svg>"),
            Err(ErrorArchivo::Svg)
        );
        assert_eq!(
            reconocer(b"texto plano con nombre .jpg"),
            Err(ErrorArchivo::FormatoNoAdmitido)
        );
    }

    #[test]
    fn animaciones_rechazadas() {
        assert_eq!(reconocer(&gif(1)).map(|r| r.formato), Ok(Formato::Gif));
        assert_eq!(reconocer(&gif(3)), Err(ErrorArchivo::Animada));
        assert_eq!(reconocer(&png(5, 5, true)), Err(ErrorArchivo::Animada));
        let mut webp = b"RIFF\0\0\0\0WEBPVP8X".to_vec();
        webp.extend_from_slice(&10u32.to_le_bytes());
        webp.extend_from_slice(&[0x02, 0, 0, 0, 9, 0, 0, 9, 0, 0]);
        assert_eq!(reconocer(&webp), Err(ErrorArchivo::Animada));
        let mut avis = vec![0, 0, 0, 0x1c];
        avis.extend_from_slice(b"ftypavis");
        avis.extend_from_slice(&[0; 8]);
        assert_eq!(reconocer(&avis), Err(ErrorArchivo::Animada));
    }

    #[test]
    fn limites() {
        assert_eq!(
            reconocer(&png(20_000, 7_000, false)),
            Err(ErrorArchivo::DemasiadosPixeles {
                ancho: 20_000,
                alto: 7_000
            })
        );
        assert!(
            reconocer(&png(10_000, 12_000, false)).is_ok(),
            "120 MP justos"
        );
        let mut grande = png(10, 10, false);
        grande.resize(LIMITE_BYTES_IMAGEN + 1, 0);
        assert!(matches!(
            reconocer(&grande),
            Err(ErrorArchivo::DemasiadoPesado { .. })
        ));
        assert_eq!(reconocer(&[]), Err(ErrorArchivo::Vacio));
        assert_eq!(
            dimensiones(&gif(1), Formato::Gif),
            Some((10, 10)),
            "dimensiones de GIF"
        );
    }
}
