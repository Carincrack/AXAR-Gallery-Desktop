//! Pruebas nuevas (no existían en Node): firmas, límites, animaciones,
//! no-pánico con entradas aleatorias, cancelación, progreso y forma del informe.

mod ayudantes;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axar_imaging::{
    a_fijo, comprimir, comprimir_con, detectar_firma, CodigoError, Control, Etapa, Formato,
    MAX_BYTES,
};
use ayudantes::*;
use proptest::prelude::*;

#[test]
fn firmas_de_cada_formato() {
    let relleno = |cabeza: &[u8]| {
        let mut v = cabeza.to_vec();
        v.resize(32, 0);
        v
    };
    assert_eq!(
        detectar_firma(&relleno(&[0xff, 0xd8, 0xff, 0xe0])),
        Some(Formato::Jpeg)
    );
    assert_eq!(
        detectar_firma(&relleno(b"\x89PNG\r\n\x1a\n")),
        Some(Formato::Png)
    );
    assert_eq!(
        detectar_firma(&relleno(b"RIFF\0\0\0\0WEBPVP8 ")),
        Some(Formato::Webp)
    );
    assert_eq!(detectar_firma(&relleno(b"GIF89a")), Some(Formato::Gif));
    assert_eq!(detectar_firma(&relleno(b"GIF87a")), Some(Formato::Gif));
    assert_eq!(detectar_firma(&relleno(b"II*\0")), Some(Formato::Tiff));
    assert_eq!(detectar_firma(&relleno(b"MM\0*")), Some(Formato::Tiff));
    assert_eq!(
        detectar_firma(&relleno(b"\0\0\0\x1cftypavif")),
        Some(Formato::Avif)
    );
    assert_eq!(
        detectar_firma(&relleno(b"\0\0\0\x1cftypmif1miafavis")),
        Some(Formato::Avif)
    );
    // HEIC no es AVIF; SVG, BMP, PDF y archivos cortos tampoco se aceptan.
    assert_eq!(detectar_firma(&relleno(b"\0\0\0\x1cftypheicmif1")), None);
    assert_eq!(detectar_firma(&relleno(b"<svg xmlns=")), None);
    assert_eq!(detectar_firma(&relleno(b"BM")), None);
    assert_eq!(detectar_firma(&relleno(b"%PDF-1.7")), None);
    assert_eq!(
        detectar_firma(&[0xff, 0xd8, 0xff, 0xe0, 0, 0]),
        None,
        "menos de 12 bytes"
    );
    assert_eq!(detectar_firma(&[]), None);
}

#[test]
fn los_resultados_de_cada_formato_se_releen() {
    // Un WebP y un AVIF producidos por la propia compresión se aceptan como entrada.
    let foto = foto_sintetica(320, 240, Salida::Png);
    let r = comprimir(&foto).unwrap();
    assert!(matches!(r.extension, "webp" | "avif"));
    let r2 = comprimir(&r.buffer).unwrap();
    assert!(r2.buffer.len() <= r.buffer.len());
}

#[test]
fn limite_de_60_mb() {
    let mut grande = degradado(16, 16);
    grande.resize(MAX_BYTES + 1, 0);
    let e = comprimir(&grande).unwrap_err();
    assert_eq!(e.codigo, CodigoError::DemasiadoGrande);
}

#[test]
fn limite_de_120_megapixeles_sin_decodificar() {
    // PNG pequeño con la cabecera cambiada a 20000 × 7000 (140 MP).
    let mut png = degradado(8, 8);
    png[16..20].copy_from_slice(&20000u32.to_be_bytes());
    png[20..24].copy_from_slice(&7000u32.to_be_bytes());
    let crc = crc32(&png[12..29]);
    png[29..33].copy_from_slice(&crc.to_be_bytes());
    let e = comprimir(&png).unwrap_err();
    assert_eq!(e.codigo, CodigoError::DemasiadoGrande, "{e}");
}

#[test]
fn gif_animado_rechazado_y_gif_de_un_fotograma_aceptado() {
    use image::codecs::gif::GifEncoder;
    use image::{Frame, RgbaImage};
    let fotograma = |c: u8| Frame::new(RgbaImage::from_pixel(16, 16, image::Rgba([c, 0, 0, 255])));
    let mut animado = Vec::new();
    GifEncoder::new(&mut animado)
        .encode_frames(vec![fotograma(10), fotograma(200)])
        .unwrap();
    let e = comprimir(&animado).unwrap_err();
    assert_eq!(e.codigo, CodigoError::Animada);

    let mut uno = Vec::new();
    GifEncoder::new(&mut uno)
        .encode_frames(vec![fotograma(10)])
        .unwrap();
    let r = comprimir(&uno).unwrap();
    assert!(r.buffer.len() <= uno.len());
}

#[test]
fn png_animado_y_webp_animado_rechazados() {
    let png = degradado(16, 16);
    let mut actl = 2u32.to_be_bytes().to_vec();
    actl.extend_from_slice(&0u32.to_be_bytes());
    let apng = png_con_bloques(&png, &[bloque_png(b"acTL", &actl)]);
    assert_eq!(comprimir(&apng).unwrap_err().codigo, CodigoError::Animada);

    // WebP con VP8X y la marca de animación (+ ANIM): basta la cabecera.
    let mut webp = b"RIFF\0\0\0\0WEBPVP8X".to_vec();
    webp.extend_from_slice(&10u32.to_le_bytes());
    webp.extend_from_slice(&[0x02, 0, 0, 0, 15, 0, 0, 15, 0, 0]);
    webp.extend_from_slice(b"ANIM");
    webp.extend_from_slice(&6u32.to_le_bytes());
    webp.extend_from_slice(&[0; 6]);
    let largo = (webp.len() - 8) as u32;
    webp[4..8].copy_from_slice(&largo.to_le_bytes());
    assert_eq!(comprimir(&webp).unwrap_err().codigo, CodigoError::Animada);
}

#[test]
fn svg_disfrazado_rechazado() {
    let mut svg = b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>".to_vec();
    svg.extend_from_slice(&[0; 32]);
    assert_eq!(comprimir(&svg).unwrap_err().codigo, CodigoError::Formato);
}

#[test]
fn cancelar_antes_de_empezar() {
    let control = Control::nuevo();
    control.cancelar();
    let e = comprimir_con(&degradado(64, 64), &control).unwrap_err();
    assert_eq!(e.codigo, CodigoError::Cancelada);
}

#[test]
fn cancelar_a_mitad_desde_otro_hilo_y_progreso() {
    let original = foto_sintetica(640, 480, Salida::Png);
    let candidatos = Arc::new(AtomicUsize::new(0));
    let c2 = candidatos.clone();
    let control = Control::nuevo();
    let para_cancelar = control.clone();
    let control = control.con_progreso(move |p| {
        if let Etapa::Candidato { .. } = p.etapa {
            // Al primer candidato, la «interfaz» pulsa Cancelar.
            if c2.fetch_add(1, Ordering::SeqCst) == 0 {
                para_cancelar.cancelar();
            }
        }
    });
    let h = std::thread::spawn(move || comprimir_con(&original, &control));
    let e = h.join().unwrap().unwrap_err();
    assert_eq!(e.codigo, CodigoError::Cancelada);
    // Se paró pronto: muchos menos de los ~10 candidatos de una compresión completa.
    assert!(candidatos.load(Ordering::SeqCst) <= 3);
}

#[test]
fn progreso_por_canal_llega_a_1() {
    let (tx, rx) = std::sync::mpsc::channel();
    let control = Control::nuevo().con_canal(tx);
    let r = comprimir_con(&degradado(200, 120), &control).unwrap();
    drop(control);
    let avisos: Vec<_> = rx.iter().collect();
    assert!(matches!(avisos.first().unwrap().etapa, Etapa::Leyendo));
    assert_eq!(avisos.last().unwrap().fraccion, 1.0);
    let candidatos = avisos
        .iter()
        .filter(|p| matches!(p.etapa, Etapa::Candidato { .. }))
        .count();
    assert_eq!(candidatos, r.informe.candidatos.len());
}

#[test]
fn informe_con_los_mismos_campos_que_node() {
    let r = comprimir(&plana_con_transparencia()).unwrap();
    let v = serde_json::to_value(&r.informe).unwrap();
    let claves = |o: &serde_json::Value| {
        let mut k: Vec<String> = o.as_object().unwrap().keys().cloned().collect();
        k.sort();
        k
    };
    assert_eq!(
        claves(&v),
        [
            "ahorro",
            "candidatos",
            "decision",
            "final",
            "metricas",
            "milisegundos",
            "original",
            "plana",
            "reducida",
            "transparencia",
            "umbral",
            "veredicto"
        ]
    );
    assert_eq!(
        claves(&v["original"]),
        ["alto", "ancho", "bytes", "formato"]
    );
    assert_eq!(
        claves(&v["final"]),
        [
            "alto",
            "ancho",
            "bytes",
            "calidadCodec",
            "formato",
            "sinPerdida"
        ]
    );
    assert_eq!(
        claves(&v["metricas"]),
        ["psnr", "psnrAlfa", "ssim", "ssimPeorZona"]
    );
    assert_eq!(
        claves(&v["umbral"]),
        ["psnr", "psnrAlfa", "ssim", "ssimPeorZona"]
    );
    assert_eq!(
        claves(&v["candidatos"][0]),
        [
            "bytes",
            "calidad",
            "formato",
            "pasa",
            "psnr",
            "ssim",
            "ssimPeorZona"
        ]
    );
    // Idéntica → PSNR null (infinito), como en Node.
    assert!(v["metricas"]["psnr"].is_null());
    assert_eq!(v["decision"], "webp-sin-perdida");
    assert_eq!(
        v["veredicto"],
        "Sin pérdida: los píxeles son idénticos (WebP sin pérdida). Ya venía bien comprimida: apenas se gana espacio."
            .replace(" Ya venía bien comprimida: apenas se gana espacio.", if r.informe.ahorro.porcentaje.unwrap() < 5.0 { " Ya venía bien comprimida: apenas se gana espacio." } else { "" })
    );
}

#[test]
fn a_fijo_igual_que_tofixed_de_javascript() {
    // Valores comprobados en Node: (x).toFixed(d)
    assert_eq!(a_fijo(0.125, 2), "0.13"); // empate exacto: hacia arriba
    assert_eq!(a_fijo(1.005, 2), "1.00"); // 1.005 es 1.00499999… en binario
    assert_eq!(a_fijo(2.5, 0), "3");
    assert_eq!(a_fijo(0.99999, 4), "1.0000");
    assert_eq!(a_fijo(41.275, 1), "41.3");
    assert_eq!(a_fijo(-1.5, 0), "-2");
    assert_eq!(a_fijo(99.95, 1), "100.0");
}

fn semillas() -> Vec<Vec<u8>> {
    vec![
        degradado(24, 16),
        foto_sintetica(24, 16, Salida::Jpeg(80)),
        plana_con_transparencia()[..].to_vec(),
        comprimir(&foto_sintetica(40, 30, Salida::Png))
            .unwrap()
            .buffer,
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, failure_persistence: None, ..ProptestConfig::default() })]

    /// Bytes al azar: nunca pánico (con panic = "abort" en release, un pánico tumbaría la app).
    #[test]
    fn bytes_al_azar_no_provocan_panico(datos in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let _ = comprimir(&datos);
    }

    /// Archivos válidos con bytes cambiados o cortados: error o resultado, nunca pánico.
    #[test]
    fn archivos_mutados_no_provocan_panico(
        cual in 0usize..4,
        cambios in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..12),
        corte in any::<prop::sample::Index>(),
        cortar in any::<bool>(),
    ) {
        let mut d = semillas().swap_remove(cual);
        for (i, b) in cambios {
            let i = i.index(d.len());
            d[i] = b;
        }
        if cortar {
            let c = corte.index(d.len());
            d.truncate(c.max(1));
        }
        if let Ok(r) = comprimir(&d) {
            prop_assert!(r.buffer.len() <= d.len());
        }
    }
}
