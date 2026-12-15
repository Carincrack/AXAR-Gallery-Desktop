//! Quitar metadatos SIN recodificar la imagen (port de `metadatos.js`) y leer
//! los metadatos que importan para decidir (orientación, ¿trae EXIF/XMP/IPTC?).
//!
//! Solo se usa cuando la mejor opción es conservar el archivo original (ningún
//! candidato era más pequeño). Aun así no publicamos el EXIF de la cámara: puede
//! llevar GPS, número de serie, fecha y hora. JPEG y PNG se limpian copiando
//! bloque a bloque y saltando los de metadatos; los píxeles comprimidos no se tocan.
//!
//! Diferencia con Node: allí un JPEG mal formado lanza una excepción genérica;
//! aquí devuelve `None` y el pipeline cae a «original-sin-cambios» como cuando no
//! se sabe limpiar, sin fallo del proceso. Las lecturas fuera de rango tampoco
//! pueden provocar pánico.

/// Segmento APP1 Exif mínimo con una sola etiqueta: la orientación.
fn exif_solo_orientacion(orientacion: u8) -> Vec<u8> {
    let datos: [u8; 32] = [
        0x45,
        0x78,
        0x69,
        0x66,
        0x00,
        0x00, // "Exif\0\0"
        0x4d,
        0x4d,
        0x00,
        0x2a,
        0x00,
        0x00,
        0x00,
        0x08, // "MM", 42, IFD en el byte 8
        0x00,
        0x01, // 1 entrada
        0x01,
        0x12,
        0x00,
        0x03,
        0x00,
        0x00,
        0x00,
        0x01, // 0x0112, SHORT, 1 valor
        0x00,
        orientacion,
        0x00,
        0x00, // valor + relleno
        0x00,
        0x00,
        0x00,
        0x00, // no hay más IFD
    ];
    let largo = datos.len() + 2;
    let mut v = vec![0xff, 0xe1, (largo >> 8) as u8, (largo & 0xff) as u8];
    v.extend_from_slice(&datos);
    v
}

/// Copia un JPEG dejando APP0 (JFIF), APP2 ICC, APP14 (Adobe) y los segmentos de
/// imagen; quita APP1 (EXIF/XMP), APP13 (IPTC), comentarios y el resto de APPn.
/// Con orientación 2..=8 añade un EXIF que solo lleva la orientación.
pub fn limpiar_jpeg(original: &[u8], orientacion: u8) -> Option<Vec<u8>> {
    if original.len() < 2 {
        return None;
    }
    let mut salida = Vec::with_capacity(original.len());
    salida.extend_from_slice(&original[..2]); // SOI
    if (2..=8).contains(&orientacion) {
        salida.extend(exif_solo_orientacion(orientacion));
    }
    let mut i = 2usize;
    while i < original.len() {
        if original[i] != 0xff {
            return None; // JPEG mal formado
        }
        let marcador = *original.get(i + 1)?;
        if marcador == 0xff {
            i += 1; // relleno
            continue;
        }
        if marcador == 0x01 || (0xd0..=0xd7).contains(&marcador) {
            salida.extend_from_slice(&original[i..i + 2]);
            i += 2;
            continue;
        }
        if marcador == 0xd9 {
            salida.extend_from_slice(&original[i..i + 2]);
            break;
        }
        let largo = u16::from_be_bytes([*original.get(i + 2)?, *original.get(i + 3)?]) as usize;
        let fin = i + 2 + largo;
        if marcador == 0xda {
            // SOS: de aquí al final son datos de imagen, se copian tal cual.
            salida.extend_from_slice(&original[i..]);
            break;
        }
        let es_icc = marcador == 0xe2
            && original
                .get(i + 4..i + 15)
                .is_some_and(|s| s == b"ICC_PROFILE");
        let es_app = (0xe0..=0xef).contains(&marcador);
        let conservar = !es_app || marcador == 0xe0 || marcador == 0xee || es_icc;
        if marcador != 0xfe && conservar {
            salida.extend_from_slice(&original[i..fin.min(original.len())]);
        }
        i = fin;
    }
    Some(salida)
}

/// Copia un PNG sin los bloques de texto, EXIF ni fecha.
pub fn limpiar_png(original: &[u8]) -> Option<Vec<u8>> {
    const QUITAR: [&[u8; 4]; 5] = [b"tEXt", b"zTXt", b"iTXt", b"eXIf", b"tIME"];
    if original.len() < 8 {
        return None;
    }
    let mut salida = Vec::with_capacity(original.len());
    salida.extend_from_slice(&original[..8]);
    let mut i = 8usize;
    while i + 8 <= original.len() {
        let largo = u32::from_be_bytes(original[i..i + 4].try_into().ok()?) as usize;
        let tipo: [u8; 4] = original[i + 4..i + 8].try_into().ok()?;
        let fin = i.saturating_add(12).saturating_add(largo);
        if !QUITAR.iter().any(|q| **q == tipo) {
            salida.extend_from_slice(&original[i..fin.min(original.len())]);
        }
        i = fin;
        if &tipo == b"IEND" {
            break;
        }
    }
    Some(salida)
}

/// Lo que se sabe de los metadatos de un archivo (equivalente a lo que el panel
/// lee de `sharp().metadata()`: `orientation`, `exif`, `xmp`, `iptc`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InfoMetadatos {
    pub orientacion: u8,
    pub exif: bool,
    pub xmp: bool,
    pub iptc: bool,
}

/// Recorre los bloques RIFF de un WebP: (tipo, datos).
pub(crate) fn bloques_riff(datos: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut v = Vec::new();
    let mut i = 12usize;
    while i + 8 <= datos.len() {
        let tipo: [u8; 4] = [datos[i], datos[i + 1], datos[i + 2], datos[i + 3]];
        let largo =
            u32::from_le_bytes([datos[i + 4], datos[i + 5], datos[i + 6], datos[i + 7]]) as usize;
        let ini = i + 8;
        let fin = ini.saturating_add(largo).min(datos.len());
        v.push((tipo, &datos[ini..fin]));
        i = ini.saturating_add(largo).saturating_add(largo & 1);
    }
    v
}

/// Quita el prefijo "Exif\0\0" si lo trae.
pub(crate) fn sin_prefijo_exif(d: &[u8]) -> &[u8] {
    d.strip_prefix(b"Exif\0\0").unwrap_or(d)
}

/// Orientación (1..=8) de un bloque EXIF en formato TIFF; 1 si no hay o no vale.
pub(crate) fn orientacion_de_exif(exif: &[u8]) -> u8 {
    image::metadata::Orientation::from_exif_chunk(sin_prefijo_exif(exif))
        .map(|o| o.to_exif())
        .unwrap_or(1)
}

/// Metadatos de un WebP (bloques EXIF y XMP).
pub(crate) fn info_webp(datos: &[u8]) -> InfoMetadatos {
    let mut info = InfoMetadatos {
        orientacion: 1,
        ..Default::default()
    };
    for (tipo, cuerpo) in bloques_riff(datos) {
        match &tipo {
            b"EXIF" => {
                info.exif = true;
                info.orientacion = orientacion_de_exif(cuerpo);
            }
            b"XMP " => info.xmp = true,
            _ => {}
        }
    }
    info
}

/// Metadatos de un AVIF: busca elementos `Exif` o `mime` (XMP) en la caja `iinf`.
/// Es una búsqueda conservadora en la cabecera: si aparece, se da por presente
/// (en ese caso el original no se publica «limpio»: se trata como en Node cuando
/// sharp detecta EXIF/XMP en un AVIF). La orientación de AVIF va en `irot/imir`,
/// no en EXIF, y no se aplica (ver limitaciones en el documento).
pub(crate) fn info_avif(datos: &[u8]) -> InfoMetadatos {
    let cabecera = &datos[..datos.len().min(64 * 1024)];
    let tiene = |aguja: &[u8]| cabecera.windows(aguja.len()).any(|w| w == aguja);
    InfoMetadatos {
        orientacion: 1,
        exif: tiene(b"Exif"),
        xmp: tiene(b"application/rdf+xml"),
        iptc: false,
    }
}
