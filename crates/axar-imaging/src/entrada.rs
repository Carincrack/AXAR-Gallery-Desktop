//! Lectura de la entrada: firma, límites, animaciones, decodificación, color,
//! orientación y reducción. Produce la REFERENCIA contra la que se miden los
//! candidatos (en Node: `sharp().rotate().resize(3840, inside).toColourspace('srgb').raw()`).
//!
//! Orden de las operaciones (como en el pipeline de sharp): perfil ICC → sRGB,
//! orientación EXIF, reducción Lanczos3 con alfa premultiplicado.

use std::io::Cursor;

use fast_image_resize as fr;
use image::{ImageDecoder, ImageFormat, ImageReader, Limits};

use crate::error::ErrorImagen;
use crate::firma::{detectar_firma, Formato};
use crate::metadatos::{info_avif, info_webp, InfoMetadatos};
use crate::{avif, webp};

pub const LADO_MAXIMO: u32 = 3840;
pub const LIMITE_PIXELES: u64 = 120_000_000;
pub const MAX_BYTES: usize = 60 * 1024 * 1024;

/// Imagen decodificada en 8 bits, 3 o 4 canales, ya en sRGB y girada.
#[derive(Debug, Clone)]
pub(crate) struct Pixeles {
    pub datos: Vec<u8>,
    pub ancho: u32,
    pub alto: u32,
    pub canales: usize,
}

/// Lo que se sabe del original antes de procesarlo.
#[derive(Debug, Clone)]
pub(crate) struct Original {
    pub firma: Formato,
    /// Medidas tal como se ven (ya aplicada la orientación): `meta.autoOrient`.
    pub ancho_visto: u32,
    pub alto_visto: u32,
    pub meta: InfoMetadatos,
}

/// Comprueba firma, tamaño, coherencia y animación; no decodifica los píxeles.
pub(crate) fn examinar(original: &[u8]) -> Result<(Original, Option<Vec<u8>>), ErrorImagen> {
    if original.len() > MAX_BYTES {
        return Err(ErrorImagen::archivo_grande());
    }
    let firma = detectar_firma(original).ok_or_else(ErrorImagen::formato)?;
    let (ancho, alto, meta, icc) = match firma {
        Formato::Webp => {
            let r = webp::rasgos(original).ok_or_else(ErrorImagen::corrupta)?;
            if r.animada {
                return Err(ErrorImagen::animada());
            }
            let icc = crate::metadatos::bloques_riff(original)
                .into_iter()
                .find(|(t, _)| t == b"ICCP")
                .map(|(_, d)| d.to_vec());
            (r.ancho, r.alto, info_webp(original), icc)
        }
        Formato::Avif => {
            if original.get(8..12) == Some(b"avis") {
                return Err(ErrorImagen::animada());
            }
            let (w, h) = dimensiones_avif(original).ok_or_else(ErrorImagen::corrupta)?;
            (w, h, info_avif(original), None)
        }
        _ => {
            if firma == Formato::Gif && fotogramas_gif(original) > 1
                || firma == Formato::Tiff && paginas_tiff(original) > 1
                || firma == Formato::Png && png_animado(original)
            {
                return Err(ErrorImagen::animada());
            }
            let mut dec = decodificador(original, firma)?;
            let (w, h) = dec.dimensions();
            let icc = dec.icc_profile().ok().flatten();
            let exif = dec.exif_metadata().ok().flatten();
            let orientacion = dec.orientation().map(|o| o.to_exif()).unwrap_or(1);
            let meta = InfoMetadatos {
                orientacion,
                exif: exif.is_some(),
                xmp: dec.xmp_metadata().ok().flatten().is_some(),
                iptc: dec.iptc_metadata().ok().flatten().is_some(),
            };
            (w, h, meta, icc)
        }
    };
    if ancho == 0 || alto == 0 {
        return Err(ErrorImagen::corrupta());
    }
    if ancho as u64 * alto as u64 > LIMITE_PIXELES {
        return Err(ErrorImagen::demasiados_pixeles());
    }
    let girada = meta.orientacion >= 5;
    let (ancho_visto, alto_visto) = if girada { (alto, ancho) } else { (ancho, alto) };
    Ok((
        Original {
            firma,
            ancho_visto,
            alto_visto,
            meta,
        },
        icc,
    ))
}

fn limites() -> Limits {
    let mut l = Limits::default();
    l.max_image_width = Some(65_535);
    l.max_image_height = Some(65_535);
    // 120 MP × 8 bytes (RGBA16) + margen.
    l.max_alloc = Some(LIMITE_PIXELES * 8 + 64 * 1024 * 1024);
    l
}

fn formato_image(f: Formato) -> ImageFormat {
    match f {
        Formato::Jpeg => ImageFormat::Jpeg,
        Formato::Png => ImageFormat::Png,
        Formato::Gif => ImageFormat::Gif,
        Formato::Tiff => ImageFormat::Tiff,
        Formato::Webp => ImageFormat::WebP,
        Formato::Avif => ImageFormat::Avif,
    }
}

fn decodificador(
    original: &[u8],
    firma: Formato,
) -> Result<Box<dyn ImageDecoder + '_>, ErrorImagen> {
    let mut lector = ImageReader::with_format(Cursor::new(original), formato_image(firma));
    lector.limits(limites());
    // Si la cabecera no es del formato de la firma (p. ej. un PNG con 3 bytes de
    // JPEG delante), el decodificador falla aquí y se informa como dañada (Node: «corrupta»).
    let dec = lector.into_decoder().map_err(|_| ErrorImagen::corrupta())?;
    Ok(Box::new(dec))
}

/// Decodifica los píxeles completos (8 bits; 3 o 4 canales) sin girar ni convertir.
pub(crate) fn decodificar(original: &[u8], firma: Formato) -> Result<Pixeles, ErrorImagen> {
    match firma {
        Formato::Webp => {
            let r = webp::rasgos(original).ok_or_else(ErrorImagen::corrupta)?;
            let canales = if r.alfa { 4 } else { 3 };
            let (datos, ancho, alto) =
                webp::decodificar(original, canales).ok_or_else(ErrorImagen::corrupta)?;
            Ok(Pixeles {
                datos,
                ancho,
                alto,
                canales,
            })
        }
        Formato::Avif => {
            let (datos, ancho, alto, canales) =
                avif::decodificar(original).ok_or_else(ErrorImagen::corrupta)?;
            Ok(Pixeles {
                datos,
                ancho: ancho as u32,
                alto: alto as u32,
                canales,
            })
        }
        _ => {
            let dec = decodificador(original, firma)?;
            let img =
                image::DynamicImage::from_decoder(dec).map_err(|_| ErrorImagen::corrupta())?;
            let (ancho, alto) = (img.width(), img.height());
            if img.color().has_alpha() {
                Ok(Pixeles {
                    datos: img.into_rgba8().into_raw(),
                    ancho,
                    alto,
                    canales: 4,
                })
            } else {
                Ok(Pixeles {
                    datos: img.into_rgb8().into_raw(),
                    ancho,
                    alto,
                    canales: 3,
                })
            }
        }
    }
}

/// Convierte a sRGB con el perfil ICC incrustado (si es RGB y válido).
/// Intención perceptual, como sharp. Si el perfil no se entiende se ignora (como
/// libvips, que avisa y sigue tratando la imagen como sRGB).
pub(crate) fn a_srgb(p: &mut Pixeles, icc: Option<&[u8]>) {
    use moxcms::{ColorProfile, DataColorSpace, Layout, RenderingIntent, TransformOptions};
    let Some(icc) = icc else { return };
    let Ok(perfil) = ColorProfile::new_from_slice(icc) else {
        return;
    };
    if perfil.color_space != DataColorSpace::Rgb {
        return;
    }
    let srgb = ColorProfile::new_srgb();
    let layout = if p.canales == 4 {
        Layout::Rgba
    } else {
        Layout::Rgb
    };
    let opciones = TransformOptions {
        rendering_intent: RenderingIntent::Perceptual,
        ..Default::default()
    };
    let Ok(t) = perfil.create_transform_8bit(layout, &srgb, layout, opciones) else {
        return;
    };
    let mut salida = vec![0u8; p.datos.len()];
    if t.transform(&p.datos, &mut salida).is_ok() {
        p.datos = salida;
    }
}

/// Aplica la orientación EXIF (1..=8) moviendo píxeles.
pub(crate) fn orientar(p: Pixeles, orientacion: u8) -> Pixeles {
    if !(2..=8).contains(&orientacion) {
        return p;
    }
    let (w, h, c) = (p.ancho as usize, p.alto as usize, p.canales);
    let girada = orientacion >= 5;
    let (nw, nh) = if girada { (h, w) } else { (w, h) };
    let mut out = vec![0u8; p.datos.len()];
    for y in 0..h {
        for x in 0..w {
            // Destino de (x, y) según la etiqueta EXIF.
            let (dx, dy) = match orientacion {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (h - 1 - y, x),
                7 => (h - 1 - y, w - 1 - x),
                _ => (y, w - 1 - x), // 8
            };
            let o = (y * w + x) * c;
            let d = (dy * nw + dx) * c;
            out[d..d + c].copy_from_slice(&p.datos[o..o + c]);
        }
    }
    Pixeles {
        datos: out,
        ancho: nw as u32,
        alto: nh as u32,
        canales: c,
    }
}

/// Medidas tras «inside 3840 sin ampliar» (redondeo como sharp).
pub(crate) fn medidas_reducidas(ancho: u32, alto: u32) -> (u32, u32) {
    let lado = ancho.max(alto);
    if lado <= LADO_MAXIMO {
        return (ancho, alto);
    }
    let m = LADO_MAXIMO as f64;
    if ancho >= alto {
        let h = ((alto as f64 * m / ancho as f64).round() as u32).max(1);
        (LADO_MAXIMO, h)
    } else {
        let w = ((ancho as f64 * m / alto as f64).round() as u32).max(1);
        (w, LADO_MAXIMO)
    }
}

/// Reduce con Lanczos3 (alfa premultiplicado) si pasa de 3840 px. Nunca amplía.
pub(crate) fn reducir(p: Pixeles) -> Result<Pixeles, ErrorImagen> {
    let (nw, nh) = medidas_reducidas(p.ancho, p.alto);
    if (nw, nh) == (p.ancho, p.alto) {
        return Ok(p);
    }
    let tipo = if p.canales == 4 {
        fr::PixelType::U8x4
    } else {
        fr::PixelType::U8x3
    };
    let origen = fr::images::Image::from_vec_u8(p.ancho, p.alto, p.datos, tipo)
        .map_err(ErrorImagen::interno)?;
    let mut destino = fr::images::Image::new(nw, nh, tipo);
    let opciones = fr::ResizeOptions::new()
        .resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::Lanczos3))
        .use_alpha(true);
    fr::Resizer::new()
        .resize(&origen, &mut destino, &opciones)
        .map_err(ErrorImagen::interno)?;
    Ok(Pixeles {
        datos: destino.into_vec(),
        ancho: nw,
        alto: nh,
        canales: p.canales,
    })
}

// --- Detección de animaciones / varias páginas ---------------------------------

/// Número de fotogramas de un GIF (recorriendo sus bloques; para en 2).
pub(crate) fn fotogramas_gif(d: &[u8]) -> usize {
    let mut i = 13usize;
    let Some(&flags) = d.get(10) else { return 0 };
    if flags & 0x80 != 0 {
        i += 3 * (1usize << ((flags & 0x07) + 1));
    }
    let saltar_subbloques = |mut i: usize| -> Option<usize> {
        loop {
            let n = *d.get(i)? as usize;
            i += 1;
            if n == 0 {
                return Some(i);
            }
            i += n;
        }
    };
    let mut cuenta = 0;
    while let Some(&b) = d.get(i) {
        match b {
            0x21 => match saltar_subbloques(i + 2) {
                Some(j) => i = j,
                None => break,
            },
            0x2c => {
                cuenta += 1;
                if cuenta > 1 {
                    break;
                }
                let Some(&f) = d.get(i + 9) else { break };
                i += 10;
                if f & 0x80 != 0 {
                    i += 3 * (1usize << ((f & 0x07) + 1));
                }
                match saltar_subbloques(i + 1) {
                    Some(j) => i = j,
                    None => break,
                }
            }
            _ => break, // 0x3b (fin) o basura
        }
    }
    cuenta
}

/// Número de páginas (IFD) de un TIFF; para en 2.
pub(crate) fn paginas_tiff(d: &[u8]) -> usize {
    let le = d.first() == Some(&0x49);
    let u16_en = |o: usize| -> Option<usize> {
        let b = d.get(o..o + 2)?;
        Some(if le {
            u16::from_le_bytes([b[0], b[1]])
        } else {
            u16::from_be_bytes([b[0], b[1]])
        } as usize)
    };
    let u32_en = |o: usize| -> Option<usize> {
        let b = d.get(o..o + 4)?;
        let a = [b[0], b[1], b[2], b[3]];
        Some(if le {
            u32::from_le_bytes(a)
        } else {
            u32::from_be_bytes(a)
        } as usize)
    };
    let mut cuenta = 0;
    let mut ifd = u32_en(4).unwrap_or(0);
    while ifd != 0 && cuenta < 2 {
        let Some(n) = u16_en(ifd) else { break };
        cuenta += 1;
        ifd = u32_en(ifd + 2 + n * 12).unwrap_or(0);
    }
    cuenta
}

/// ¿PNG animado (APNG con más de un fotograma)? Más estricto que sharp, que
/// mostraría solo el primero: la regla es «animaciones rechazadas».
pub(crate) fn png_animado(d: &[u8]) -> bool {
    let mut i = 8usize;
    while i + 8 <= d.len() {
        let largo = u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]) as usize;
        let tipo = &d[i + 4..i + 8];
        if tipo == b"acTL" {
            let n = d
                .get(i + 8..i + 12)
                .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
                .unwrap_or(0);
            return n > 1;
        }
        if tipo == b"IDAT" || tipo == b"IEND" {
            return false;
        }
        i = i.saturating_add(12).saturating_add(largo);
    }
    false
}

/// Ancho y alto de un AVIF leyendo la caja `ispe` del elemento principal.
fn dimensiones_avif(d: &[u8]) -> Option<(u32, u32)> {
    // Primero se valida la estructura con el parser real.
    avif_parse_ok(d)?;
    let i = d.windows(4).position(|w| w == b"ispe")?;
    let b = d.get(i + 8..i + 16)?;
    Some((
        u32::from_be_bytes([b[0], b[1], b[2], b[3]]),
        u32::from_be_bytes([b[4], b[5], b[6], b[7]]),
    ))
}

fn avif_parse_ok(d: &[u8]) -> Option<()> {
    avif_decode::Decoder::from_avif(d).ok().map(|_| ())
}
