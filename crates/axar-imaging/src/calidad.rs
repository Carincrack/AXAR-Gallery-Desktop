//! Métricas de calidad: SSIM sobre luma y PSNR sobre RGB.
//!
//! Port EXACTO de `calidad.js` del panel Node, para que los números sean
//! comparables con los de sharp. Se respetan los mismos tipos intermedios que en
//! JavaScript: la luma, el núcleo gaussiano y los desenfoques horizontales se
//! guardan en `f32` (allí son `Float32Array`) y toda la aritmética se hace en
//! `f64` (los `number` de JavaScript), en el mismo orden de operaciones.
//!
//! Única diferencia deliberada: las franjas de filas se procesan en paralelo
//! (rayon). Cada píxel se calcula con las mismas operaciones; solo cambia el orden
//! de la suma global (sumas parciales por franja), lo que mueve el SSIM medio en
//! el orden de 1e-15. Las zonas de 64 × 64 caben enteras en una franja, así que su
//! suma es bit a bit la de Node.
//!
//! Entrada: dos imágenes del MISMO tamaño en píxeles crudos con 3 canales (RGB) o
//! 4 (RGBA). Con transparencia se componen sobre gris medio antes de medir y el
//! alfa se mide aparte con su propio PSNR.

use rayon::prelude::*;

const TAMANO_VENTANA: usize = 11;
const RADIO: usize = (TAMANO_VENTANA - 1) / 2; // 5
const SIGMA: f64 = 1.5;
const GRIS_FONDO: f64 = 128.0;

/// Lado de las zonas para la «peor zona».
pub const LADO_ZONA: usize = 64;

/// Filas por franja. En Node son 128; aquí 64 (menos memoria por hilo). No cambia
/// ningún valor por píxel: el desenfoque de cada fila es el mismo en cualquier franja.
const FILAS_POR_FRANJA: usize = LADO_ZONA;

fn c1() -> f64 {
    let a = 0.01f64 * 255.0;
    a * a
}

fn c2() -> f64 {
    let a = 0.03f64 * 255.0;
    a * a
}

/// Pesos de la gaussiana 1D normalizados, guardados en f32 como en `nucleoGaussiano()`.
fn nucleo_gaussiano() -> [f32; TAMANO_VENTANA] {
    let mut pesos = [0f32; TAMANO_VENTANA];
    let mut suma = 0f64;
    for (i, p) in pesos.iter_mut().enumerate() {
        let x = i as f64 - RADIO as f64;
        *p = (-(x * x) / (2.0 * SIGMA * SIGMA)).exp() as f32;
        suma += *p as f64;
    }
    for p in pesos.iter_mut() {
        *p = (*p as f64 / suma) as f32;
    }
    pesos
}

/// Resultado de [`medir_calidad`]. `psnr` = `f64::INFINITY` si son idénticas;
/// `psnr_alfa` solo existe con 4 canales.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metricas {
    pub ssim: f64,
    pub ssim_peor_zona: f64,
    pub psnr: f64,
    pub psnr_alfa: Option<f64>,
}

/// Luma BT.601 (compuesta sobre gris si hay alfa), en f32 como `aLuma()`.
fn a_luma(pixeles: &[u8], ancho: usize, alto: usize, canales: usize) -> Vec<f32> {
    let n = ancho * alto;
    let mut luma = Vec::with_capacity(n);
    for px in pixeles.chunks_exact(canales).take(n) {
        let mut r = px[0] as f64;
        let mut g = px[1] as f64;
        let mut b = px[2] as f64;
        if canales == 4 {
            let a = px[3] as f64 / 255.0;
            r = r * a + GRIS_FONDO * (1.0 - a);
            g = g * a + GRIS_FONDO * (1.0 - a);
            b = b * a + GRIS_FONDO * (1.0 - a);
        }
        luma.push((0.299 * r + 0.587 * g + 0.114 * b) as f32);
    }
    luma
}

/// Suma de SSIM de una franja y sumas por zona (una fila de zonas: la franja mide 64 filas).
struct Franja {
    suma: f64,
    zonas: Vec<f64>,
    cuentas: Vec<u32>,
}

#[allow(clippy::too_many_arguments)]
fn procesar_franja(
    x: &[f32],
    y: &[f32],
    ancho: usize,
    alto: usize,
    inicio: usize,
    nucleo: &[f32; TAMANO_VENTANA],
    zonas_x: usize,
) -> Franja {
    let (c1, c2) = (c1(), c2());
    let fin = alto.min(inicio + FILAS_POR_FRANJA);
    let desde = inicio as isize - RADIO as isize;
    let filas = fin - inicio + 2 * RADIO;
    let mut hx = vec![0f32; filas * ancho];
    let mut hy = vec![0f32; filas * ancho];
    let mut hxx = vec![0f32; filas * ancho];
    let mut hyy = vec![0f32; filas * ancho];
    let mut hxy = vec![0f32; filas * ancho];

    // 1) Desenfoque horizontal de x, y, x², y², xy (filas con halo; el borde se repite).
    for f in 0..filas {
        let fila_real = (desde + f as isize).clamp(0, alto as isize - 1) as usize;
        let base = fila_real * ancho;
        let salida = f * ancho;
        for c in 0..ancho {
            let (mut sx, mut sy, mut sxx, mut syy, mut sxy) = (0f64, 0f64, 0f64, 0f64, 0f64);
            for (k, &wk) in nucleo.iter().enumerate() {
                let cc = (c as isize + k as isize - RADIO as isize).clamp(0, ancho as isize - 1)
                    as usize;
                let w = wk as f64;
                let vx = x[base + cc] as f64;
                let vy = y[base + cc] as f64;
                sx += w * vx;
                sy += w * vy;
                sxx += w * vx * vx;
                syy += w * vy * vy;
                sxy += w * vx * vy;
            }
            hx[salida + c] = sx as f32;
            hy[salida + c] = sy as f32;
            hxx[salida + c] = sxx as f32;
            hyy[salida + c] = syy as f32;
            hxy[salida + c] = sxy as f32;
        }
    }

    // 2) Desenfoque vertical de las filas reales y SSIM de cada píxel.
    let mut suma = 0f64;
    let mut zonas = vec![0f64; zonas_x];
    let mut cuentas = vec![0u32; zonas_x];
    for fila in inicio..fin {
        let f_local = (fila as isize - desde) as usize;
        for c in 0..ancho {
            let (mut mx, mut my, mut exx, mut eyy, mut exy) = (0f64, 0f64, 0f64, 0f64, 0f64);
            for (k, &wk) in nucleo.iter().enumerate() {
                let p = (f_local + k - RADIO) * ancho + c;
                let w = wk as f64;
                mx += w * hx[p] as f64;
                my += w * hy[p] as f64;
                exx += w * hxx[p] as f64;
                eyy += w * hyy[p] as f64;
                exy += w * hxy[p] as f64;
            }
            let vx = exx - mx * mx;
            let vy = eyy - my * my;
            let cov = exy - mx * my;
            let s = ((2.0 * mx * my + c1) * (2.0 * cov + c2))
                / ((mx * mx + my * my + c1) * (vx + vy + c2));
            suma += s;
            let z = c / LADO_ZONA;
            zonas[z] += s;
            cuentas[z] += 1;
        }
    }
    Franja {
        suma,
        zonas,
        cuentas,
    }
}

/// SSIM medio sobre luma y SSIM de la peor zona de 64 × 64 (`ssimLuma`).
pub fn ssim_luma(
    referencia: &[u8],
    candidata: &[u8],
    ancho: usize,
    alto: usize,
    canales: usize,
) -> (f64, f64) {
    if ancho == 0 || alto == 0 {
        return (f64::NAN, 1.0);
    }
    let nucleo = nucleo_gaussiano();
    let (x, y) = rayon::join(
        || a_luma(referencia, ancho, alto, canales),
        || a_luma(candidata, ancho, alto, canales),
    );
    let zonas_x = ancho.div_ceil(LADO_ZONA);
    let inicios: Vec<usize> = (0..alto).step_by(FILAS_POR_FRANJA).collect();
    let franjas: Vec<Franja> = inicios
        .par_iter()
        .map(|&inicio| procesar_franja(&x, &y, ancho, alto, inicio, &nucleo, zonas_x))
        .collect();

    let mut suma_total = 0f64;
    let mut peor = 1f64;
    for fr in &franjas {
        suma_total += fr.suma;
        for (s, &n) in fr.zonas.iter().zip(&fr.cuentas) {
            if n > 0 {
                peor = peor.min(s / n as f64);
            }
        }
    }
    (suma_total / (ancho * alto) as f64, peor)
}

/// PSNR en dB a partir del error cuadrático medio. Idénticas → infinito.
fn psnr_desde_mse(mse: f64) -> f64 {
    if mse == 0.0 {
        f64::INFINITY
    } else {
        10.0 * ((255.0 * 255.0) / mse).log10()
    }
}

/// PSNR de color (compuesto sobre gris si hay alfa) y, con alfa, PSNR del alfa.
pub fn psnr(
    referencia: &[u8],
    candidata: &[u8],
    ancho: usize,
    alto: usize,
    canales: usize,
) -> (f64, Option<f64>) {
    let n = ancho * alto;
    let mut suma_color = 0f64;
    let mut suma_alfa = 0f64;
    for (r, c) in referencia
        .chunks_exact(canales)
        .zip(candidata.chunks_exact(canales))
        .take(n)
    {
        if canales == 4 {
            let ar = r[3] as f64 / 255.0;
            let ac = c[3] as f64 / 255.0;
            for k in 0..3 {
                let vr = r[k] as f64 * ar + GRIS_FONDO * (1.0 - ar);
                let vc = c[k] as f64 * ac + GRIS_FONDO * (1.0 - ac);
                suma_color += (vr - vc) * (vr - vc);
            }
            let d = r[3] as f64 - c[3] as f64;
            suma_alfa += d * d;
        } else {
            for k in 0..3 {
                let d = r[k] as f64 - c[k] as f64;
                suma_color += d * d;
            }
        }
    }
    (
        psnr_desde_mse(suma_color / (n * 3) as f64),
        (canales == 4).then(|| psnr_desde_mse(suma_alfa / n as f64)),
    )
}

/// Las dos métricas juntas (`medirCalidad`). Devuelve `None` si los tamaños no
/// cuadran (en Node, «Las dos imágenes deben tener el mismo tamaño…»).
pub fn medir_calidad(
    referencia: &[u8],
    candidata: &[u8],
    ancho: usize,
    alto: usize,
    canales: usize,
) -> Option<Metricas> {
    if referencia.len() != candidata.len()
        || !(canales == 3 || canales == 4)
        || referencia.len() != ancho * alto * canales
    {
        return None;
    }
    let ((ssim, ssim_peor_zona), (psnr, psnr_alfa)) = rayon::join(
        || ssim_luma(referencia, candidata, ancho, alto, canales),
        || psnr(referencia, candidata, ancho, alto, canales),
    );
    Some(Metricas {
        ssim,
        ssim_peor_zona,
        psnr,
        psnr_alfa,
    })
}
