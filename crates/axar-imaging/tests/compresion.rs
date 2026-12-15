//! Port de pruebas/compresion.test.js (12 pruebas) con imágenes sintéticas
//! generadas por código. Propiedades que se comprueban en TODAS: nunca más grande
//! que el original y, si hay pérdida, métricas por encima del umbral declarado.

mod ayudantes;

use axar_imaging::metadatos::{limpiar_jpeg, limpiar_png};
use axar_imaging::{
    comprimir, leer_imagen, medir_calidad, CodigoError, Resultado, LADO_MAXIMO, UMBRAL,
};
use ayudantes::*;

/// Comprobaciones comunes a cualquier resultado (comprobarPropiedades).
fn comprobar_propiedades(original: &[u8], r: &Resultado) {
    let i = &r.informe;
    assert!(
        r.buffer.len() <= original.len(),
        "nunca más grande: {} > {}",
        r.buffer.len(),
        original.len()
    );
    assert_eq!(i.final_.bytes, r.buffer.len());
    assert_eq!(i.original.bytes, original.len());
    if !i.final_.sin_perdida {
        let m = &i.metricas;
        assert!(m.ssim.unwrap() >= UMBRAL.ssim, "SSIM {:?}", m.ssim);
        assert!(
            m.ssim_peor_zona.unwrap() >= UMBRAL.ssim_peor_zona,
            "peor zona {:?}",
            m.ssim_peor_zona
        );
        assert!(m.psnr.unwrap() >= UMBRAL.psnr, "PSNR {:?}", m.psnr);
    }
    // El archivo resultante se puede abrir y mide lo que dice el informe
    // (leer_imagen ya aplica la orientación, como el [w, h] girado de Node).
    let m = leer_imagen(&r.buffer).expect("el resultado se puede abrir");
    assert_eq!(m.ancho, i.final_.ancho);
    assert_eq!(m.alto, i.final_.alto);
    assert!(!i.veredicto.is_empty());
    assert!(!i.candidatos.is_empty());
}

#[test]
fn calidad_identicas_ssim_1_psnr_infinito_y_con_ruido_baja() {
    let datos = leer_imagen(&degradado(64, 64)).unwrap().datos;
    let igual = medir_calidad(&datos, &datos.clone(), 64, 64, 3).unwrap();
    assert_eq!(igual.ssim, 1.0);
    assert_eq!(igual.psnr, f64::INFINITY);
    let ruidoso: Vec<u8> = datos
        .iter()
        .enumerate()
        .map(|(i, &v)| (v as i64 + ((i as i64 * 7919) % 41) - 20).clamp(0, 255) as u8)
        .collect();
    let distinto = medir_calidad(&datos, &ruidoso, 64, 64, 3).unwrap();
    assert!(distinto.ssim < 0.95, "SSIM con ruido {}", distinto.ssim);
    assert!(distinto.psnr < 35.0);
}

#[test]
fn degradado_suave_comprime_y_pasa_el_umbral() {
    let original = degradado(640, 400);
    let r = comprimir(&original).unwrap();
    comprobar_propiedades(&original, &r);
    let p = r.informe.ahorro.porcentaje.unwrap();
    assert!(p > 50.0, "ahorro {p} %");
}

#[test]
fn ruido_aleatorio_no_crece_y_no_hace_trampas_con_el_umbral() {
    let original = ruido(256, 256);
    let r = comprimir(&original).unwrap();
    comprobar_propiedades(&original, &r);
}

#[test]
fn texto_y_bordes_nitidos_pasa_el_umbral_tambien_en_la_peor_zona() {
    let original = texto_y_bordes();
    let r = comprimir(&original).unwrap();
    comprobar_propiedades(&original, &r);
}

#[test]
fn plano_con_transparencia_sin_perdida_conserva_el_alfa_exacto() {
    let original = plana_con_transparencia();
    let r = comprimir(&original).unwrap();
    comprobar_propiedades(&original, &r);
    assert!(r.informe.transparencia);
    assert!(r.informe.plana);
    assert!(
        r.informe.final_.sin_perdida,
        "decisión {}",
        r.informe.decision
    );
    let a = leer_imagen(&original).unwrap();
    let b = leer_imagen(&r.buffer).unwrap();
    let a = axar_imaging::ajustar_canales(a.datos, a.canales, 4);
    let b = axar_imaging::ajustar_canales(b.datos, b.canales, 4);
    for p in (3..a.len()).step_by(4) {
        assert_eq!(a[p], b[p], "alfa idéntico");
    }
}

#[test]
fn imagen_muy_grande_se_limita_a_3840_y_una_pequena_no_se_amplia() {
    let grande = imagen(5000, 2800, 3, Salida::Jpeg(95), |x, y| {
        [
            (x as f64 / 5000.0 * 255.0).round() as u8,
            (y as f64 / 2800.0 * 255.0).round() as u8,
            (128.0 + 60.0 * (x as f64 / 300.0).sin()).round() as u8,
            255,
        ]
    });
    let r = comprimir(&grande).unwrap();
    comprobar_propiedades(&grande, &r);
    assert_eq!(r.informe.final_.ancho, LADO_MAXIMO);
    assert_eq!(
        r.informe.final_.alto,
        (2800.0f64 * LADO_MAXIMO as f64 / 5000.0).round() as u32
    );
    assert!(r.informe.reducida);

    let pequena = foto_sintetica(300, 200, Salida::Jpeg(92));
    let r2 = comprimir(&pequena).unwrap();
    assert_eq!(r2.informe.final_.ancho, 300);
    assert_eq!(r2.informe.final_.alto, 200);
    assert!(!r2.informe.reducida);
}

#[test]
fn exif_rotado_se_aplica_el_giro_y_desaparece_el_exif() {
    let base = foto_sintetica(400, 200, Salida::Jpeg(95));
    let con_exif = jpeg_con_exif(
        &base,
        &exif_tiff(Some(6), Some("Camara"), Some("Prueba"), true),
    );
    let antes = leer_imagen(&con_exif).unwrap();
    assert_eq!(antes.orientacion, 6);
    assert!(antes.exif, "la prueba debe partir con EXIF");
    let r = comprimir(&con_exif).unwrap();
    comprobar_propiedades(&con_exif, &r);
    assert_eq!(
        r.informe.final_.ancho, 200,
        "girada: el ancho pasa a ser 200"
    );
    assert_eq!(r.informe.final_.alto, 400);
    let despues = leer_imagen(&r.buffer).unwrap();
    if r.informe.decision == "original-limpio" {
        // solo queda una etiqueta: la orientación (sin GPS ni autor)
        assert!(!contiene(&r.buffer, b"Camara"));
        assert_eq!(despues.orientacion, 6);
    } else {
        assert!(!despues.exif);
    }
    assert!(!contiene(&r.buffer, b"Prueba"), "sin el texto del EXIF");
}

#[test]
fn archivo_corrupto_falso_o_svg_error_claro_sin_fallo_del_proceso() {
    let jpeg = foto_sintetica(200, 200, Salida::Jpeg(92));
    let e = comprimir(&jpeg[..300]).unwrap_err();
    assert_eq!(e.codigo, CodigoError::Corrupta, "{e}");
    let e = comprimir(b"esto no es una imagen, solo texto con extension .jpg").unwrap_err();
    assert_eq!(e.codigo, CodigoError::Formato);
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><script>alert(1)</script></svg>"#;
    let e = comprimir(svg).unwrap_err();
    assert_eq!(e.codigo, CodigoError::Formato);
    // PNG con la firma de JPEG delante: la firma y el contenido no coinciden.
    let mut falso = vec![0xff, 0xd8, 0xff];
    falso.extend(degradado(50, 50));
    let e = comprimir(&falso).unwrap_err();
    assert!(
        matches!(e.codigo, CodigoError::Formato | CodigoError::Corrupta),
        "{e:?}"
    );
}

#[test]
fn grande_con_mucho_grano_si_nada_reducido_ocupa_menos_se_conserva_el_original() {
    let original = foto_sintetica(4200, 2400, Salida::Jpeg(80));
    let r = comprimir(&original).unwrap();
    comprobar_propiedades(&original, &r);
    if r.informe.decision.starts_with("original") {
        assert_eq!(r.informe.final_.ancho, 4200);
    } else {
        assert_eq!(r.informe.final_.ancho, LADO_MAXIMO);
    }
}

#[test]
fn jpeg_ya_muy_comprimido_nunca_devuelve_algo_mas_grande() {
    let original = foto_sintetica(500, 400, Salida::Jpeg(30));
    let r = comprimir(&original).unwrap();
    comprobar_propiedades(&original, &r);
}

#[test]
fn quitar_metadatos_sin_recodificar_jpeg_y_png_identicos_a_la_vista() {
    let base = foto_sintetica(120, 80, Salida::Jpeg(90));
    let jpeg = jpeg_con_exif(&base, &exif_tiff(None, Some("Secreto"), None, false));
    let limpio = limpiar_jpeg(&jpeg, 1).unwrap();
    assert!(limpio.len() < jpeg.len());
    assert!(!contiene(&limpio, b"Secreto"));
    assert_eq!(
        leer_imagen(&limpio).unwrap().datos,
        leer_imagen(&jpeg).unwrap().datos
    );
    let con_orientacion = limpiar_jpeg(&jpeg, 6).unwrap();
    assert_eq!(leer_imagen(&con_orientacion).unwrap().orientacion, 6);

    let png = foto_sintetica(120, 80, Salida::Png);
    let png = png_con_bloques(
        &png,
        &[
            bloque_png(b"tEXt", b"Author\0Secreto"),
            bloque_png(b"tIME", &[0x07, 0xea, 12, 15, 8, 0, 0]),
            bloque_png(b"eXIf", &exif_tiff(None, Some("Secreto"), None, false)),
        ],
    );
    let png_limpio = limpiar_png(&png).unwrap();
    assert!(png_limpio.len() < png.len());
    assert!(!contiene(&png_limpio, b"Secreto"));
    assert_eq!(
        leer_imagen(&png_limpio).unwrap().datos,
        leer_imagen(&png).unwrap().datos
    );
}

#[test]
fn pixel_art_pocos_colores_incluye_candidato_sin_perdida() {
    let original = imagen(64, 64, 3, Salida::Png, |x, y| {
        if ((x >> 3) + (y >> 3)) % 2 == 1 {
            [107, 53, 231, 255]
        } else {
            [13, 11, 18, 255]
        }
    });
    let r = comprimir(&original).unwrap();
    comprobar_propiedades(&original, &r);
    assert!(r
        .informe
        .candidatos
        .iter()
        .any(|c| c.formato == "webp-sin-perdida"));
}
