//! AVIF: codificar con rav1e (vía `ravif`) y decodificar con rav1d (vía `avif-decode`).
//!
//! sharp usa libheif + libaom. rav1e es otro codificador AV1: la ESCALA de
//! calidad de `ravif` no es la de libaom/sharp (ravif q70 cuantiza mucho más que
//! sharp q70), por eso el rango de búsqueda está recalibrado (ver compresion.rs y
//! docs/COMPRESION-RUST-VS-SHARP.md). Siempre 4:4:4 (como `chromaSubsampling:
//! '4:4:4'`) y 8 bits, como sharp.

use ravif::{AlphaColorMode, BitDepth, ColorModel, Encoder, Img, RGB8, RGBA8};

/// Velocidad de rav1e (1 = lento y pequeño … 10 = rápido). Ver el documento
/// para la medida del compromiso. Con las 25 fotos del banco: velocidad 4 queda a
/// +3,0 % del peso de sharp/libaom y sigue siendo más rápida que sharp; velocidad 6
/// es ~1,5× más rápida que 4 pero pesa +9,0 % y deja 4 de las 12 JPEG sin ahorro.
pub const VELOCIDAD_AVIF: u8 = 4;

pub(crate) fn codificar(
    pixeles: &[u8],
    ancho: usize,
    alto: usize,
    canales: usize,
    calidad: f32,
    velocidad: u8,
    hilos: Option<usize>,
) -> Option<Vec<u8>> {
    if pixeles.len() != ancho * alto * canales || ancho == 0 || alto == 0 {
        return None;
    }
    let q = calidad.clamp(1.0, 100.0);
    let enc = Encoder::new()
        .with_quality(q)
        .with_alpha_quality(q)
        .with_speed(velocidad.clamp(1, 10))
        .with_bit_depth(BitDepth::Eight)
        .with_internal_color_model(ColorModel::YCbCr)
        .with_alpha_color_mode(AlphaColorMode::UnassociatedClean)
        .with_num_threads(hilos);
    let r = if canales == 4 {
        let px: Vec<RGBA8> = pixeles
            .as_chunks::<4>()
            .0
            .iter()
            .map(|p| RGBA8::new(p[0], p[1], p[2], p[3]))
            .collect();
        enc.encode_rgba(Img::new(&px[..], ancho, alto))
    } else {
        let px: Vec<RGB8> = pixeles
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| RGB8::new(p[0], p[1], p[2]))
            .collect();
        enc.encode_rgb(Img::new(&px[..], ancho, alto))
    };
    r.ok().map(|e| e.avif_file)
}

fn a8(v: u16) -> u8 {
    ((v as u32 * 255 + 32767) / 65535) as u8
}

/// Decodifica a 8 bits: devuelve (píxeles, ancho, alto, canales de origen).
/// Los canales de origen son 4 si el AVIF trae alfa, 3 si no (gris → RGB).
pub(crate) fn decodificar(datos: &[u8]) -> Option<(Vec<u8>, usize, usize, usize)> {
    use avif_decode::{Decoder, Image};
    let img = Decoder::from_avif(datos).ok()?.to_image().ok()?;
    let (w, h) = match &img {
        Image::Rgb8(i) => (i.width(), i.height()),
        Image::Rgb16(i) => (i.width(), i.height()),
        Image::Rgba8(i) => (i.width(), i.height()),
        Image::Rgba16(i) => (i.width(), i.height()),
        Image::Gray8(i) => (i.width(), i.height()),
        Image::Gray16(i) => (i.width(), i.height()),
    };
    let mut v = Vec::new();
    let canales = match img {
        Image::Rgb8(i) => {
            for p in i.pixels() {
                v.extend_from_slice(&[p.r, p.g, p.b]);
            }
            3
        }
        Image::Rgb16(i) => {
            for p in i.pixels() {
                v.extend_from_slice(&[a8(p.r), a8(p.g), a8(p.b)]);
            }
            3
        }
        Image::Rgba8(i) => {
            for p in i.pixels() {
                v.extend_from_slice(&[p.r, p.g, p.b, p.a]);
            }
            4
        }
        Image::Rgba16(i) => {
            for p in i.pixels() {
                v.extend_from_slice(&[a8(p.r), a8(p.g), a8(p.b), a8(p.a)]);
            }
            4
        }
        Image::Gray8(i) => {
            for p in i.pixels() {
                let g = p.value();
                v.extend_from_slice(&[g, g, g]);
            }
            3
        }
        Image::Gray16(i) => {
            for p in i.pixels() {
                let g = a8(p.value());
                v.extend_from_slice(&[g, g, g]);
            }
            3
        }
    };
    Some((v, w, h, canales))
}
