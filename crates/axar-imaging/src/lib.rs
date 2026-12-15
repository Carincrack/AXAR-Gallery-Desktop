//! axar-imaging: compresión honesta y medida de imágenes, sin sharp.
//!
//! Reconstruye el pipeline del panel Node (`compresion.js`, `calidad.js`,
//! `metadatos.js`, `firma.js`) con los mismos criterios:
//! SSIM global ≥ 0,99 (luma), SSIM de la peor zona 64×64 ≥ 0,97, PSNR ≥ 40 dB
//! (y del alfa si hay transparencia), lado máximo 3840 px sin ampliar, nunca más
//! grande que el original, transparencia conservada, formato por firma real,
//! EXIF/GPS fuera y orientación aplicada.
//!
//! Uso desde la interfaz (hilo de trabajo, con progreso y cancelación):
//! ```no_run
//! use axar_imaging::{comprimir_con, Control};
//! let (tx, rx) = std::sync::mpsc::channel();
//! let control = Control::nuevo().con_canal(tx);
//! let c2 = control.clone(); // c2.cancelar() desde el botón «Cancelar»
//! let bytes = std::fs::read("foto.jpg").unwrap();
//! let h = std::thread::spawn(move || comprimir_con(&bytes, &control));
//! for p in rx { println!("{:.0} %", p.fraccion * 100.0); }
//! let resultado = h.join().unwrap();
//! # let _ = (c2, resultado);
//! ```
//!
//! Ver docs/COMPRESION-RUST-VS-SHARP.md (elección de crates y banco contra sharp)
//! y docs/PARIDAD-imaging.md (pruebas portadas).

mod avif;
pub mod calidad;
mod compresion;
mod entrada;
mod error;
pub mod firma;
pub mod metadatos;
mod webp;

pub use avif::VELOCIDAD_AVIF;
pub use calidad::{medir_calidad, Metricas};
pub use compresion::{
    a_fijo, comprimir, comprimir_con, redondear, Ahorro, CandidatoInforme, Control, Etapa, Informe,
    InformeFinal, InformeOriginal, MetricasInforme, Progreso, Rango, Resultado, Umbral, RANGO_AVIF,
    RANGO_WEBP, UMBRAL,
};
pub use entrada::{LADO_MAXIMO, LIMITE_PIXELES, MAX_BYTES};
pub use error::{CodigoError, ErrorImagen};
pub use firma::{detectar_firma, Formato};

/// Imagen leída de un archivo: píxeles 8 bits, ya girados según EXIF y en sRGB
/// (sin reducir). Útil para comprobar resultados y para el banco de comparación.
#[derive(Debug, Clone)]
pub struct ImagenLeida {
    pub formato: Formato,
    pub datos: Vec<u8>,
    pub ancho: u32,
    pub alto: u32,
    pub canales: usize,
    /// Orientación EXIF que traía (1 = normal).
    pub orientacion: u8,
    pub exif: bool,
}

/// Lee y decodifica cualquier formato aceptado (mismas comprobaciones que la compresión).
pub fn leer_imagen(bytes: &[u8]) -> Result<ImagenLeida, ErrorImagen> {
    let (info, icc) = entrada::examinar(bytes)?;
    let mut px = entrada::decodificar(bytes, info.firma)?;
    entrada::a_srgb(&mut px, icc.as_deref());
    let px = entrada::orientar(px, info.meta.orientacion);
    Ok(ImagenLeida {
        formato: info.firma,
        datos: px.datos,
        ancho: px.ancho,
        alto: px.alto,
        canales: px.canales,
        orientacion: info.meta.orientacion,
        exif: info.meta.exif,
    })
}

/// Lee una imagen y la prepara EXACTAMENTE como la referencia de la compresión
/// (sRGB, girada, ≤ 3840 px). Devuelve (datos, ancho, alto, canales 3|4).
pub fn referencia(bytes: &[u8]) -> Result<(Vec<u8>, u32, u32, usize), ErrorImagen> {
    let (info, icc) = entrada::examinar(bytes)?;
    let mut px = entrada::decodificar(bytes, info.firma)?;
    entrada::a_srgb(&mut px, icc.as_deref());
    let px = entrada::reducir(entrada::orientar(px, info.meta.orientacion))?;
    Ok((px.datos, px.ancho, px.alto, px.canales))
}

/// Pasa píxeles de 3 a 4 canales (alfa 255) o de 4 a 3 (quita el alfa).
pub fn ajustar_canales(datos: Vec<u8>, de: usize, a: usize) -> Vec<u8> {
    compresion::ajustar_canales(datos, de, a)
}
