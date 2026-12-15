//! Compresión honesta y medida (port de `compresion.js`).
//!
//! Objetivo: que la imagen ocupe lo menos posible SIN pérdida de calidad visible.
//! «Sin pérdida visible» no es «sin pérdida matemática»: lo que se garantiza es
//! que la diferencia medida (SSIM sobre luma y PSNR, ver calidad.rs) queda por
//! encima del umbral. Si ningún formato con pérdida llega, se guarda sin pérdida.
//!
//! Pasos (idénticos a Node):
//!  1. Comprobar que es una imagen de verdad (firma + decodificador) y no animada.
//!  2. Referencia: sRGB con su perfil, girar según EXIF, como mucho 3840 px.
//!  3. Candidatos: WebP con pérdida y AVIF (calidad más baja que pasa el umbral)
//!     y WebP sin pérdida si es plana, tiene transparencia o nada pasó.
//!  4. El más pequeño que pase el umbral.
//!  5. Jamás devolver algo más grande que el original.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;

use crate::calidad::{medir_calidad, Metricas};
use crate::entrada::{self, Original, Pixeles, LADO_MAXIMO};
use crate::error::ErrorImagen;
use crate::firma::Formato;
use crate::metadatos::{limpiar_jpeg, limpiar_png};
use crate::{avif, webp};

// --- Ajustes (todos aquí, a la vista) ------------------------------------------

/// Umbral de calidad: el MISMO que Node (README, «Por qué este umbral»).
pub const UMBRAL: Umbral = Umbral {
    ssim: 0.99,
    ssim_peor_zona: 0.97,
    psnr: 40.0,
    psnr_alfa: 40.0,
};

/// Rango de calidades del WebP con pérdida (igual que Node: mismo libwebp).
pub const RANGO_WEBP: Rango = Rango { min: 60, max: 98 };
/// Rango de calidades de AVIF en la escala de `ravif`. En Node es 40–92 en la
/// escala de libaom; se recalibró porque las escalas no coinciden (ver documento).
pub const RANGO_AVIF: Rango = Rango { min: 56, max: 97 };
const PASOS_BUSQUEDA: usize = 4; // 1 prueba del máximo + 4 de búsqueda
const COLORES_PLANA: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Umbral {
    pub ssim: f64,
    pub ssim_peor_zona: f64,
    pub psnr: f64,
    pub psnr_alfa: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rango {
    pub min: u8,
    pub max: u8,
}

// --- Control desde la interfaz: progreso y cancelación ---------------------------

/// Etapa del trabajo, para mostrar progreso.
#[derive(Debug, Clone, PartialEq)]
pub enum Etapa {
    /// Leyendo y preparando la referencia.
    Leyendo,
    /// Probado un candidato (formato, calidad, bytes, ¿pasa?).
    Candidato {
        formato: &'static str,
        calidad: Option<u8>,
        bytes: usize,
        pasa: bool,
    },
    /// Terminado.
    Hecho,
}

/// Aviso de progreso: `fraccion` entre 0 y 1 (estimada: el número de
/// candidatos depende de la búsqueda) y la etapa.
#[derive(Debug, Clone, PartialEq)]
pub struct Progreso {
    pub fraccion: f32,
    pub etapa: Etapa,
}

type Aviso = Arc<dyn Fn(Progreso) + Send + Sync>;

/// Control de una compresión: se crea en el hilo de la interfaz, se clona y se
/// pasa al hilo de trabajo. `cancelar()` hace que `comprimir_con` devuelva
/// `CodigoError::Cancelada` en el siguiente punto de control (antes de cada
/// codificación y medida; la latencia máxima es una codificación AVIF).
#[derive(Clone, Default)]
pub struct Control {
    cancelado: Arc<AtomicBool>,
    aviso: Option<Aviso>,
    hechos: Arc<AtomicUsize>,
    /// Velocidad de rav1e (1–10). Por defecto [`crate::VELOCIDAD_AVIF`] (4).
    pub velocidad_avif: Option<u8>,
}

impl Control {
    pub fn nuevo() -> Self {
        Self::default()
    }

    /// Recibe avisos de progreso (se llama desde hilos de trabajo).
    pub fn con_progreso(mut self, f: impl Fn(Progreso) + Send + Sync + 'static) -> Self {
        self.aviso = Some(Arc::new(f));
        self
    }

    /// Envía el progreso por un canal (cómodo para egui: se lee en cada fotograma).
    pub fn con_canal(self, tx: std::sync::mpsc::Sender<Progreso>) -> Self {
        let tx = std::sync::Mutex::new(tx);
        self.con_progreso(move |p| {
            if let Ok(t) = tx.lock() {
                let _ = t.send(p);
            }
        })
    }

    pub fn cancelar(&self) {
        self.cancelado.store(true, Ordering::SeqCst);
    }

    pub fn cancelado(&self) -> bool {
        self.cancelado.load(Ordering::SeqCst)
    }

    fn comprobar(&self) -> Result<(), ErrorImagen> {
        if self.cancelado() {
            Err(ErrorImagen::cancelada())
        } else {
            Ok(())
        }
    }

    fn avisar(&self, etapa: Etapa) {
        if let Some(f) = &self.aviso {
            // ~12 pasos típicos: 1 lectura + 5 WebP + 5 AVIF + 1 sin pérdida.
            let n = match etapa {
                Etapa::Leyendo => 0,
                Etapa::Hecho => 12,
                Etapa::Candidato { .. } => self.hechos.fetch_add(1, Ordering::SeqCst) + 2,
            };
            let fraccion = if matches!(etapa, Etapa::Hecho) {
                1.0
            } else {
                (n as f32 / 12.0).min(0.99)
            };
            f(Progreso { fraccion, etapa });
        }
    }
}

// --- Informe (mismos campos que el de Node) --------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InformeOriginal {
    pub formato: &'static str,
    pub bytes: usize,
    pub ancho: u32,
    pub alto: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InformeFinal {
    pub formato: &'static str,
    pub bytes: usize,
    pub ancho: u32,
    pub alto: u32,
    pub calidad_codec: Option<u8>,
    pub sin_perdida: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ahorro {
    pub bytes: i64,
    pub porcentaje: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MetricasInforme {
    pub ssim: Option<f64>,
    pub ssim_peor_zona: Option<f64>,
    /// `None` = idéntica (PSNR infinito), como el `null` de Node.
    pub psnr: Option<f64>,
    pub psnr_alfa: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidatoInforme {
    pub formato: &'static str,
    pub calidad: Option<u8>,
    pub bytes: usize,
    pub ssim: Option<f64>,
    pub ssim_peor_zona: Option<f64>,
    pub psnr: Option<f64>,
    pub pasa: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Informe {
    pub original: InformeOriginal,
    #[serde(rename = "final")]
    pub final_: InformeFinal,
    pub ahorro: Ahorro,
    pub metricas: MetricasInforme,
    pub umbral: Umbral,
    pub decision: &'static str,
    pub reducida: bool,
    pub transparencia: bool,
    pub plana: bool,
    pub veredicto: String,
    pub candidatos: Vec<CandidatoInforme>,
    pub milisegundos: u64,
}

/// Resultado: el archivo final, su extensión, su MIME y el informe.
#[derive(Debug, Clone)]
pub struct Resultado {
    pub buffer: Vec<u8>,
    pub extension: &'static str,
    pub mime: &'static str,
    pub informe: Informe,
}

// --- Utilidades -------------------------------------------------------------------

/// `Number.prototype.toFixed` exacto: redondea el valor binario exacto a `d`
/// decimales con empate hacia arriba (en magnitud), como JavaScript.
pub fn a_fijo(n: f64, d: usize) -> String {
    if !n.is_finite() {
        return format!("{n}");
    }
    // Expansión decimal exacta (un f64 en este rango cabe en < 1100 cifras).
    let exacta = format!("{:.1100}", n.abs());
    let (ent, dec) = exacta.split_once('.').unwrap_or((&exacta, ""));
    let mut cifras: Vec<u8> = ent
        .bytes()
        .chain(dec.bytes().take(d))
        .map(|b| b - b'0')
        .collect();
    let resto = &dec[d.min(dec.len())..];
    if resto.as_bytes().first().is_some_and(|&c| c >= b'5') {
        let mut i = cifras.len();
        loop {
            if i == 0 {
                cifras.insert(0, 1);
                break;
            }
            i -= 1;
            if cifras[i] == 9 {
                cifras[i] = 0;
            } else {
                cifras[i] += 1;
                break;
            }
        }
    }
    let largo_ent = cifras.len() - d;
    let mut s = String::new();
    let todo_cero = cifras.iter().all(|&c| c == 0);
    if n < 0.0 && !todo_cero {
        s.push('-');
    }
    for (i, c) in cifras.iter().enumerate() {
        if i == largo_ent && d > 0 {
            s.push('.');
        }
        s.push((b'0' + c) as char);
    }
    s
}

/// `redondear(n, d)` de Node: número redondeado o `None` si no es finito.
pub fn redondear(n: f64, d: usize) -> Option<f64> {
    n.is_finite().then(|| a_fijo(n, d).parse().unwrap_or(n))
}

fn opt_redondear(n: Option<f64>, d: usize) -> Option<f64> {
    n.and_then(|v| redondear(v, d))
}

fn contar_colores(pixeles: &[u8], canales: usize, limite: usize) -> usize {
    let mut vistos = std::collections::HashSet::new();
    for p in pixeles.chunks_exact(canales) {
        let a = if canales == 4 { p[3] } else { 255 };
        vistos.insert(u32::from_be_bytes([p[0], p[1], p[2], a]));
        if vistos.len() > limite {
            return vistos.len();
        }
    }
    vistos.len()
}

fn usa_transparencia(pixeles: &[u8]) -> bool {
    pixeles.as_chunks::<4>().0.iter().any(|p| p[3] != 255)
}

fn pasa_umbral(m: &Metricas, con_alfa: bool) -> bool {
    m.ssim >= UMBRAL.ssim
        && m.ssim_peor_zona >= UMBRAL.ssim_peor_zona
        && m.psnr >= UMBRAL.psnr
        && (!con_alfa || m.psnr_alfa.is_some_and(|a| a >= UMBRAL.psnr_alfa))
}

// --- Codificar y medir un candidato -------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Codec {
    Webp,
    Avif,
    WebpSinPerdida,
}

impl Codec {
    fn nombre(self) -> &'static str {
        match self {
            Codec::Webp => "webp",
            Codec::Avif => "avif",
            Codec::WebpSinPerdida => "webp-sin-perdida",
        }
    }
}

struct Referencia {
    datos: Vec<u8>,
    ancho: u32,
    alto: u32,
    canales: usize,
    plana: bool,
}

#[derive(Clone)]
struct Candidato {
    codec: Codec,
    calidad: Option<u8>,
    buffer: Vec<u8>,
    m: Metricas,
    pasa: bool,
}

fn codificar(
    r: &Referencia,
    codec: Codec,
    calidad: Option<u8>,
    control: &Control,
) -> Result<Vec<u8>, ErrorImagen> {
    let q = calidad.unwrap_or(80) as f32;
    let salida = match codec {
        Codec::Webp => webp::codificar(
            &r.datos,
            r.ancho,
            r.alto,
            r.canales,
            webp::OpcionesWebp {
                calidad: q,
                esfuerzo: 5,
                sin_perdida: false,
                submuestreo_inteligente: true,
                calidad_alfa: 100,
            },
        ),
        Codec::WebpSinPerdida => webp::codificar(
            &r.datos,
            r.ancho,
            r.alto,
            r.canales,
            webp::OpcionesWebp {
                calidad: 80.0, // el valor por defecto de sharp
                esfuerzo: if r.plana { 6 } else { 4 },
                sin_perdida: true,
                submuestreo_inteligente: false,
                calidad_alfa: 100,
            },
        ),
        Codec::Avif => avif::codificar(
            &r.datos,
            r.ancho as usize,
            r.alto as usize,
            r.canales,
            q,
            control.velocidad_avif.unwrap_or(avif::VELOCIDAD_AVIF),
            None,
        ),
    };
    salida.ok_or_else(|| ErrorImagen::interno(format!("no se pudo codificar {}", codec.nombre())))
}

/// Decodifica un candidato a los mismos canales que la referencia
/// (`ensureAlpha()` / `removeAlpha()` en Node).
fn decodificar_candidato(r: &Referencia, codec: Codec, buf: &[u8]) -> Option<Vec<u8>> {
    let (datos, w, h, canales) = match codec {
        Codec::Avif => avif::decodificar(buf)?,
        _ => {
            let (d, w, h) = webp::decodificar(buf, r.canales)?;
            (d, w as usize, h as usize, r.canales)
        }
    };
    if (w, h) != (r.ancho as usize, r.alto as usize) {
        return None;
    }
    Some(ajustar_canales(datos, canales, r.canales))
}

pub(crate) fn ajustar_canales(datos: Vec<u8>, de: usize, a: usize) -> Vec<u8> {
    if de == a {
        return datos;
    }
    if de == 3 {
        datos
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect()
    } else {
        datos
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect()
    }
}

fn probar(
    r: &Referencia,
    codec: Codec,
    calidad: Option<u8>,
    control: &Control,
) -> Result<Candidato, ErrorImagen> {
    control.comprobar()?;
    let buffer = codificar(r, codec, calidad, control)?;
    control.comprobar()?;
    let vuelta = decodificar_candidato(r, codec, &buffer)
        .ok_or_else(|| ErrorImagen::interno(format!("no se pudo releer {}", codec.nombre())))?;
    let m = medir_calidad(
        &r.datos,
        &vuelta,
        r.ancho as usize,
        r.alto as usize,
        r.canales,
    )
    .ok_or_else(|| ErrorImagen::interno("medidas distintas"))?;
    let pasa = pasa_umbral(&m, r.canales == 4);
    control.avisar(Etapa::Candidato {
        formato: codec.nombre(),
        calidad,
        bytes: buffer.len(),
        pasa,
    });
    Ok(Candidato {
        codec,
        calidad,
        buffer,
        m,
        pasa,
    })
}

/// Busca la calidad MÁS BAJA que todavía pasa el umbral (búsqueda binaria).
fn buscar_calidad(
    r: &Referencia,
    codec: Codec,
    rango: Rango,
    control: &Control,
) -> Result<(Option<Candidato>, Vec<Candidato>), ErrorImagen> {
    let mut probados = Vec::new();
    let alto = probar(r, codec, Some(rango.max), control)?;
    probados.push(alto.clone());
    if !alto.pasa {
        return Ok((None, probados));
    }
    let mut mejor = alto;
    let (mut lo, mut hi) = (rango.min as i32, rango.max as i32);
    let mut paso = 0;
    while paso < PASOS_BUSQUEDA && hi - lo > 1 {
        // Math.round((lo + hi) / 2): mitades hacia arriba.
        let medio = (lo + hi + 1).div_euclid(2);
        let c = probar(r, codec, Some(medio as u8), control)?;
        probados.push(c.clone());
        if c.pasa {
            hi = medio;
            if c.buffer.len() < mejor.buffer.len() {
                mejor = c;
            }
        } else {
            lo = medio;
        }
        paso += 1;
    }
    Ok((Some(mejor), probados))
}

// --- Conservar el original ------------------------------------------------------------

/// Original sin metadatos y sin recodificar, o `None` si no se puede
/// (igual que `originalLimpio` de Node).
fn original_limpio(original: &[u8], o: &Original) -> Option<Vec<u8>> {
    let orientacion = o.meta.orientacion;
    match o.firma {
        Formato::Jpeg => limpiar_jpeg(original, orientacion),
        Formato::Png if orientacion == 1 => limpiar_png(original),
        Formato::Webp | Formato::Avif | Formato::Gif
            if !o.meta.exif && !o.meta.xmp && !o.meta.iptc && orientacion == 1 =>
        {
            Some(original.to_vec())
        }
        _ => None,
    }
}

// --- Veredicto en lenguaje llano ------------------------------------------------------

fn num(n: f64, d: usize) -> String {
    a_fijo(n, d).replace('.', ",")
}

fn veredicto(decision: &str, m: &Metricas, reducida: bool, porcentaje: f64) -> String {
    let nota = if reducida {
        format!(" Se redujo a {LADO_MAXIMO} px de lado largo, lo máximo que se sirve.")
    } else {
        String::new()
    };
    let ya_bien = if porcentaje < 5.0 {
        " Ya venía bien comprimida: apenas se gana espacio."
    } else {
        ""
    };
    match decision {
        "webp" | "avif" => format!(
            "Sin pérdida visible según nuestra medida: SSIM {} (peor zona {}) y PSNR {} dB, por encima del umbral. No es idéntica bit a bit.{nota}{ya_bien}",
            num(m.ssim, 4),
            num(m.ssim_peor_zona, 3),
            num(m.psnr, 1)
        ),
        "webp-sin-perdida" => format!(
            "Sin pérdida: los píxeles son idénticos (WebP sin pérdida).{nota}{ya_bien}"
        ),
        "original-limpio" => "Se conserva el archivo original, solo sin metadatos (EXIF, GPS): ningún formato lo hacía más pequeño sin perder calidad.".to_string(),
        _ => "Se conserva el archivo original tal cual: ninguna versión salía más pequeña.".to_string(),
    }
}

// --- Función principal ------------------------------------------------------------------

/// Comprime una imagen sin control de progreso ni cancelación.
pub fn comprimir(original: &[u8]) -> Result<Resultado, ErrorImagen> {
    comprimir_con(original, &Control::nuevo())
}

/// Prepara la referencia (sRGB, girada, ≤ 3840 px, alfa solo si se usa).
fn preparar(original: &[u8]) -> Result<(Original, Referencia, bool), ErrorImagen> {
    let (info, icc) = entrada::examinar(original)?;
    let mut px: Pixeles = entrada::decodificar(original, info.firma)?;
    entrada::a_srgb(&mut px, icc.as_deref());
    let px = entrada::orientar(px, info.meta.orientacion);
    let px = entrada::reducir(px)?;
    let (mut datos, mut canales) = (px.datos, px.canales);
    if canales == 4 && !usa_transparencia(&datos) {
        datos = ajustar_canales(datos, 4, 3);
        canales = 3;
    }
    let reducida = info.ancho_visto.max(info.alto_visto) > LADO_MAXIMO;
    let plana = contar_colores(&datos, canales, COLORES_PLANA) <= COLORES_PLANA;
    let r = Referencia {
        datos,
        ancho: px.ancho,
        alto: px.alto,
        canales,
        plana,
    };
    Ok((info, r, reducida))
}

/// Comprime con progreso y cancelación (para llamar desde un hilo de trabajo).
pub fn comprimir_con(original: &[u8], control: &Control) -> Result<Resultado, ErrorImagen> {
    let inicio = Instant::now();
    control.hechos.store(0, Ordering::SeqCst);
    control.avisar(Etapa::Leyendo);
    control.comprobar()?;

    // 1 y 2. Comprobar y preparar la referencia.
    let (info, r, reducida) = preparar(original)?;
    control.comprobar()?;

    // 3. Candidatos: las dos búsquedas (y el sin pérdida, si ya se sabe que hará
    // falta) a la vez. El resultado es el mismo que en serie.
    let sin_perdida_seguro = r.plana || r.canales == 4;
    let ((res_webp, res_avif), res_sp) = rayon::join(
        || {
            rayon::join(
                || buscar_calidad(&r, Codec::Webp, RANGO_WEBP, control),
                || buscar_calidad(&r, Codec::Avif, RANGO_AVIF, control),
            )
        },
        || {
            if sin_perdida_seguro {
                Some(probar(&r, Codec::WebpSinPerdida, None, control))
            } else {
                None
            }
        },
    );
    let (webp, mut probados) = res_webp?;
    let (avif, probados_avif) = res_avif?;
    probados.extend(probados_avif);
    let mut ganadores: Vec<Candidato> = [webp, avif].into_iter().flatten().collect();
    let sp = match res_sp {
        Some(r) => Some(r?),
        None if ganadores.is_empty() => Some(probar(&r, Codec::WebpSinPerdida, None, control)?),
        None => None,
    };
    if let Some(sp) = sp {
        probados.push(sp.clone());
        ganadores.push(sp);
    }
    control.comprobar()?;

    // 4. El más pequeño de los que pasan (orden estable, como Array.sort).
    ganadores.sort_by_key(|c| c.buffer.len());
    let elegido = ganadores
        .into_iter()
        .next()
        .ok_or_else(|| ErrorImagen::interno("sin candidatos"))?;
    let mut decision: &'static str = elegido.codec.nombre();
    let mut formato_final = if elegido.codec == Codec::Avif {
        "avif"
    } else {
        "webp"
    };
    let mut metricas = elegido.m;
    let (mut final_ancho, mut final_alto) = (r.ancho, r.alto);
    let mut buffer = elegido.buffer.clone();

    // 5. Nunca más grande que el original.
    if buffer.len() >= original.len() {
        match original_limpio(original, &info) {
            Some(limpio) if limpio.len() <= original.len() => {
                decision = "original-limpio";
                buffer = limpio;
            }
            _ => {
                decision = "original-sin-cambios";
                buffer = original.to_vec();
            }
        }
        formato_final = info.firma.nombre();
        metricas = Metricas {
            ssim: 1.0,
            ssim_peor_zona: 1.0,
            psnr: f64::INFINITY,
            psnr_alfa: (r.canales == 4).then_some(f64::INFINITY),
        };
        final_ancho = info.ancho_visto;
        final_alto = info.alto_visto;
    }

    let ahorro_bytes = original.len() as i64 - buffer.len() as i64;
    let porcentaje = if original.is_empty() {
        0.0
    } else {
        ahorro_bytes as f64 / original.len() as f64 * 100.0
    };
    let sin_perdida = decision != "webp" && decision != "avif";

    let (extension, mime) = if decision == "webp-sin-perdida" || formato_final == "webp" {
        ("webp", "image/webp")
    } else if formato_final == "avif" {
        ("avif", "image/avif")
    } else {
        (info.firma.extension(), info.firma.mime())
    };

    let informe = Informe {
        original: InformeOriginal {
            formato: info.firma.nombre(),
            bytes: original.len(),
            ancho: info.ancho_visto,
            alto: info.alto_visto,
        },
        final_: InformeFinal {
            formato: formato_final,
            bytes: buffer.len(),
            ancho: final_ancho,
            alto: final_alto,
            calidad_codec: if sin_perdida { None } else { elegido.calidad },
            sin_perdida,
        },
        ahorro: Ahorro {
            bytes: ahorro_bytes,
            porcentaje: redondear(porcentaje, 1),
        },
        metricas: MetricasInforme {
            ssim: redondear(metricas.ssim, 4),
            ssim_peor_zona: redondear(metricas.ssim_peor_zona, 4),
            psnr: redondear(metricas.psnr, 2),
            psnr_alfa: opt_redondear(metricas.psnr_alfa, 2),
        },
        umbral: UMBRAL,
        decision,
        reducida,
        transparencia: r.canales == 4,
        plana: r.plana,
        veredicto: veredicto(decision, &metricas, reducida, porcentaje),
        candidatos: probados
            .iter()
            .map(|c| CandidatoInforme {
                formato: c.codec.nombre(),
                calidad: c.calidad,
                bytes: c.buffer.len(),
                ssim: redondear(c.m.ssim, 4),
                ssim_peor_zona: redondear(c.m.ssim_peor_zona, 4),
                psnr: redondear(c.m.psnr, 2),
                pasa: c.pasa,
            })
            .collect(),
        milisegundos: inicio.elapsed().as_millis() as u64,
    };
    control.avisar(Etapa::Hecho);
    Ok(Resultado {
        buffer,
        extension,
        mime,
        informe,
    })
}
