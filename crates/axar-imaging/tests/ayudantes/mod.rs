//! Ayudantes de las pruebas: imágenes sintéticas generadas por código
//! (port de pruebas/ayudantes.js del panel Node, sin sharp).
#![allow(dead_code)]

use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};

pub enum Salida {
    Png,
    Jpeg(u8),
}

/// Píxeles RGB(A) con una función (x, y) → [r, g, b, a], codificados en PNG o JPEG.
pub fn imagen(
    ancho: u32,
    alto: u32,
    canales: usize,
    salida: Salida,
    pixel: impl Fn(u32, u32) -> [u8; 4],
) -> Vec<u8> {
    let crudo = crudo(ancho, alto, canales, pixel);
    codificar(&crudo, ancho, alto, canales, salida)
}

pub fn crudo(
    ancho: u32,
    alto: u32,
    canales: usize,
    pixel: impl Fn(u32, u32) -> [u8; 4],
) -> Vec<u8> {
    let mut d = Vec::with_capacity((ancho * alto) as usize * canales);
    for y in 0..alto {
        for x in 0..ancho {
            d.extend_from_slice(&pixel(x, y)[..canales]);
        }
    }
    d
}

pub fn codificar(d: &[u8], ancho: u32, alto: u32, canales: usize, salida: Salida) -> Vec<u8> {
    let tipo = if canales == 4 {
        ExtendedColorType::Rgba8
    } else {
        ExtendedColorType::Rgb8
    };
    let mut v = Vec::new();
    match salida {
        Salida::Png => PngEncoder::new(&mut v)
            .write_image(d, ancho, alto, tipo)
            .unwrap(),
        Salida::Jpeg(q) => JpegEncoder::new_with_quality(&mut v, q)
            .write_image(d, ancho, alto, tipo)
            .unwrap(),
    }
    v
}

/// Generador pseudoaleatorio con semilla (el mismo LCG que ayudantes.js).
pub fn azar(semilla: u32) -> impl FnMut() -> f64 {
    let mut s = semilla;
    move || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        s as f64 / 4294967296.0
    }
}

pub fn degradado(ancho: u32, alto: u32) -> Vec<u8> {
    imagen(ancho, alto, 3, Salida::Png, |x, y| {
        [
            (x as f64 / ancho as f64 * 255.0).round() as u8,
            (y as f64 / alto as f64 * 255.0).round() as u8,
            128,
            255,
        ]
    })
}

pub fn ruido(ancho: u32, alto: u32) -> Vec<u8> {
    let mut r = azar(7);
    let mut d = Vec::new();
    for _ in 0..ancho * alto * 3 {
        d.push((r() * 256.0).floor() as u8);
    }
    codificar(&d, ancho, alto, 3, Salida::Png)
}

/// Logo plano con transparencia (igual que planaConTransparencia de Node).
pub fn plana_con_transparencia() -> Vec<u8> {
    imagen(300, 200, 4, Salida::Png, |x, y| {
        let (x, y) = (x as i32, y as i32);
        let dentro = (x - 150).pow(2) + (y - 100).pow(2) < 70 * 70;
        let barra = x > 40 && x < 260 && y > 160 && y < 175;
        if dentro {
            [107, 53, 231, 255]
        } else if barra {
            [248, 247, 251, 255]
        } else {
            [0, 0, 0, 0]
        }
    })
}

/// Foto «realista» sintética: degradado + ruido suave + ondas (fotoSintetica de Node).
pub fn foto_sintetica(ancho: u32, alto: u32, salida: Salida) -> Vec<u8> {
    let d = foto_cruda(ancho, alto);
    codificar(&d, ancho, alto, 3, salida)
}

pub fn foto_cruda(ancho: u32, alto: u32) -> Vec<u8> {
    let mut r = azar(3);
    let mut d = Vec::with_capacity((ancho * alto * 3) as usize);
    let c = |v: f64| v.round().clamp(0.0, 255.0) as u8;
    for y in 0..alto {
        for x in 0..ancho {
            let n = (r() - 0.5) * 18.0;
            let ondas = 40.0 * (x as f64 / 37.0).sin() * (y as f64 / 53.0).cos();
            d.push(c(x as f64 / ancho as f64 * 200.0 + ondas + n));
            d.push(c(y as f64 / alto as f64 * 180.0 + n + 30.0));
            d.push(c(120.0 - ondas + n));
        }
    }
    d
}

// --- Texto y bordes nítidos (en Node: un SVG rasterizado por sharp) ---------------

/// Tipografía de mapa de bits 5 × 7 (solo los caracteres que se usan).
fn glifo(c: char) -> [&'static str; 7] {
    match c {
        'A' => [
            ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
        'X' => [
            "#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#",
        ],
        'R' => [
            "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
        ],
        'G' => [
            ".###.", "#...#", "#....", "#.###", "#...#", "#...#", ".###.",
        ],
        'L' => [
            "#....", "#....", "#....", "#....", "#....", "#....", "#####",
        ],
        'E' => [
            "#####", "#....", "#....", "####.", "#....", "#....", "#####",
        ],
        'Y' => [
            "#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#..",
        ],
        'T' => [
            "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#..",
        ],
        'O' => [
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
        'C' => [
            ".###.", "#...#", "#....", "#....", "#....", "#...#", ".###.",
        ],
        'N' => [
            "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#",
        ],
        'P' => [
            "####.", "#...#", "#...#", "####.", "#....", "#....", "#....",
        ],
        'S' => [
            ".####", "#....", "#....", ".###.", "....#", "....#", "####.",
        ],
        'D' => [
            "####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####.",
        ],
        'I' => [
            "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "#####",
        ],
        'M' => [
            "#...#", "##.##", "#.#.#", "#.#.#", "#...#", "#...#", "#...#",
        ],
        '0' => [
            ".###.", "#...#", "#..##", "#.#.#", "##..#", "#...#", ".###.",
        ],
        '1' => [
            "..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###.",
        ],
        '2' => [
            ".###.", "#...#", "....#", "...#.", "..#..", ".#...", "#####",
        ],
        '3' => [
            "####.", "....#", "....#", ".###.", "....#", "....#", "####.",
        ],
        '4' => [
            "...#.", "..##.", ".#.#.", "#..#.", "#####", "...#.", "...#.",
        ],
        '5' => [
            "#####", "#....", "####.", "....#", "....#", "#...#", ".###.",
        ],
        '6' => [
            ".###.", "#....", "#....", "####.", "#...#", "#...#", ".###.",
        ],
        '7' => [
            "#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#...",
        ],
        '8' => [
            ".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###.",
        ],
        '9' => [
            ".###.", "#...#", "#...#", ".####", "....#", "....#", ".###.",
        ],
        _ => ["....."; 7],
    }
}

struct Lienzo {
    w: u32,
    h: u32,
    d: Vec<f64>,
}

impl Lienzo {
    /// Pinta con cobertura (4 × 4 submuestras por píxel): bordes suavizados como un SVG.
    fn pintar(
        &mut self,
        color: [u8; 3],
        cubre: impl Fn(f64, f64) -> bool,
        caja: (u32, u32, u32, u32),
    ) {
        let (x0, y0, x1, y1) = caja;
        for y in y0..y1.min(self.h) {
            for x in x0..x1.min(self.w) {
                let mut n = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        if cubre(
                            x as f64 + (sx as f64 + 0.5) / 4.0,
                            y as f64 + (sy as f64 + 0.5) / 4.0,
                        ) {
                            n += 1;
                        }
                    }
                }
                if n > 0 {
                    let a = n as f64 / 16.0;
                    let p = ((y * self.w + x) * 3) as usize;
                    for (v, c) in self.d[p..p + 3].iter_mut().zip(color) {
                        *v = *v * (1.0 - a) + c as f64 * a;
                    }
                }
            }
        }
    }

    fn texto(&mut self, x: f64, y: f64, escala: f64, color: [u8; 3], t: &str) {
        let mut cx = x;
        for ch in t.chars() {
            let g = glifo(ch);
            let caja = (
                cx as u32,
                y as u32,
                (cx + 5.0 * escala) as u32 + 1,
                (y + 7.0 * escala) as u32 + 1,
            );
            let ox = cx;
            self.pintar(
                color,
                |px, py| {
                    let gx = ((px - ox) / escala).floor();
                    let gy = ((py - y) / escala).floor();
                    (0.0..5.0).contains(&gx)
                        && (0.0..7.0).contains(&gy)
                        && g[gy as usize].as_bytes()[gx as usize] == b'#'
                },
                caja,
            );
            cx += 6.0 * escala;
        }
    }
}

/// Texto y bordes nítidos (fondo claro, raya fina, texto grande y pequeño, línea oblicua).
pub fn texto_y_bordes() -> Vec<u8> {
    let (w, h) = (640u32, 360u32);
    let mut l = Lienzo {
        w,
        h,
        d: [248.0, 247.0, 251.0].repeat((w * h) as usize),
    };
    l.pintar(
        [13, 11, 18],
        |_, y| (20.0..22.0).contains(&y),
        (20, 20, 620, 22),
    );
    l.texto(30.0, 60.0, 8.0, [13, 11, 18], "AXAR GALLERY");
    l.texto(
        30.0,
        170.0,
        3.0,
        [107, 53, 231],
        "ARTE CONCEPTOS EDITS MODELOS 0123456789",
    );
    // Línea de (30, 300) a (610, 240) con 3 px de grosor.
    let (ax, ay, bx, by) = (30.0f64, 300.0f64, 610.0f64, 240.0f64);
    l.pintar(
        [13, 11, 18],
        |px, py| {
            let (dx, dy) = (bx - ax, by - ay);
            let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            let (qx, qy) = (ax + t * dx, ay + t * dy);
            ((px - qx).powi(2) + (py - qy).powi(2)).sqrt() <= 1.5
        },
        (25, 235, 615, 305),
    );
    let d: Vec<u8> = l.d.iter().map(|v| v.round() as u8).collect();
    codificar(&d, w, h, 3, Salida::Png)
}

// --- Metadatos a mano ---------------------------------------------------------------

/// CRC-32 de PNG.
pub fn crc32(datos: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in datos {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
    }
    !c
}

pub fn bloque_png(tipo: &[u8; 4], datos: &[u8]) -> Vec<u8> {
    let mut v = (datos.len() as u32).to_be_bytes().to_vec();
    v.extend_from_slice(tipo);
    v.extend_from_slice(datos);
    let mut c = tipo.to_vec();
    c.extend_from_slice(datos);
    v.extend_from_slice(&crc32(&c).to_be_bytes());
    v
}

/// Inserta bloques justo después de IHDR (byte 33).
pub fn png_con_bloques(png: &[u8], bloques: &[Vec<u8>]) -> Vec<u8> {
    let mut v = png[..33].to_vec();
    for b in bloques {
        v.extend_from_slice(b);
    }
    v.extend_from_slice(&png[33..]);
    v
}

/// EXIF en formato TIFF big-endian: IFD0 con orientación, Artist y Copyright
/// opcionales, y un IFD GPS con GPSLatitudeRef = 'N'.
pub fn exif_tiff(
    orientacion: Option<u16>,
    artista: Option<&str>,
    copyright: Option<&str>,
    gps: bool,
) -> Vec<u8> {
    // Entradas: (etiqueta, tipo, cuenta, valor o datos)
    let mut entradas: Vec<(u16, u16, Vec<u8>)> = Vec::new();
    if let Some(o) = orientacion {
        entradas.push((0x0112, 3, o.to_be_bytes().to_vec()));
    }
    if let Some(a) = artista {
        let mut s = a.as_bytes().to_vec();
        s.push(0);
        entradas.push((0x013b, 2, s));
    }
    if let Some(c) = copyright {
        let mut s = c.as_bytes().to_vec();
        s.push(0);
        entradas.push((0x8298, 2, s));
    }
    if gps {
        entradas.push((0x8825, 4, vec![0, 0, 0, 0])); // se rellena abajo
    }
    let n = entradas.len();
    let ifd0 = 8usize;
    let fin_ifd0 = ifd0 + 2 + n * 12 + 4;
    let mut extra = Vec::new();
    let mut tiff = b"MM\0\x2a\0\0\0\x08".to_vec();
    tiff.extend_from_slice(&(n as u16).to_be_bytes());
    let mut gps_pos = None;
    for (etq, tipo, datos) in &entradas {
        tiff.extend_from_slice(&etq.to_be_bytes());
        tiff.extend_from_slice(&tipo.to_be_bytes());
        let cuenta = if *tipo == 3 || *tipo == 4 {
            1u32
        } else {
            datos.len() as u32
        };
        tiff.extend_from_slice(&cuenta.to_be_bytes());
        if *etq == 0x8825 {
            gps_pos = Some(tiff.len());
            tiff.extend_from_slice(&[0, 0, 0, 0]);
        } else if datos.len() <= 4 {
            let mut v = datos.clone();
            v.resize(4, 0);
            tiff.extend_from_slice(&v);
        } else {
            let off = (fin_ifd0 + extra.len()) as u32;
            tiff.extend_from_slice(&off.to_be_bytes());
            extra.extend_from_slice(datos);
            if extra.len() % 2 == 1 {
                extra.push(0);
            }
        }
    }
    tiff.extend_from_slice(&[0, 0, 0, 0]);
    tiff.extend_from_slice(&extra);
    if let Some(p) = gps_pos {
        let off = tiff.len() as u32;
        tiff[p..p + 4].copy_from_slice(&off.to_be_bytes());
        tiff.extend_from_slice(&1u16.to_be_bytes());
        tiff.extend_from_slice(&[0x00, 0x01, 0x00, 0x02, 0, 0, 0, 2, b'N', 0, 0, 0]);
        tiff.extend_from_slice(&[0, 0, 0, 0]);
    }
    tiff
}

/// Inserta un APP1 Exif justo después del SOI de un JPEG.
pub fn jpeg_con_exif(jpeg: &[u8], tiff: &[u8]) -> Vec<u8> {
    let mut seg = b"Exif\0\0".to_vec();
    seg.extend_from_slice(tiff);
    let largo = (seg.len() + 2) as u16;
    let mut v = jpeg[..2].to_vec();
    v.extend_from_slice(&[0xff, 0xe1]);
    v.extend_from_slice(&largo.to_be_bytes());
    v.extend_from_slice(&seg);
    v.extend_from_slice(&jpeg[2..]);
    v
}

pub fn contiene(pajar: &[u8], aguja: &[u8]) -> bool {
    pajar.windows(aguja.len()).any(|w| w == aguja)
}
