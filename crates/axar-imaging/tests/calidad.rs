//! Equivalencia con calidad.js: valores calculados en Node (AXAR-Admin, calidad.js
//! original, `toPrecision(17)`) para el mismo par de imágenes. Ver también el banco
//! (examples/banco-sharp.mjs), que lo comprueba con 58 pares reales.

use axar_imaging::medir_calidad;

/// El mismo par que genera el script de Node: LCG de ayudantes.js con semilla 12345.
fn par(w: usize, h: usize) -> (Vec<u8>, Vec<u8>) {
    let mut s: u32 = 12345;
    let mut rnd = || {
        s = s.wrapping_mul(1664525).wrapping_add(1013904223);
        s as f64 / 4294967296.0
    };
    let (mut a, mut b) = (vec![0u8; w * h * 4], vec![0u8; w * h * 4]);
    for i in 0..a.len() {
        a[i] = (rnd() * 256.0).floor() as u8;
        b[i] = (a[i] as f64 + (rnd() * 41.0).floor() - 20.0).clamp(0.0, 255.0) as u8;
    }
    (a, b)
}

#[test]
fn mismos_valores_que_calidad_js_rgba_y_rgb() {
    let (w, h) = (97, 71);
    let (a, b) = par(w, h);
    let m4 = medir_calidad(&a, &b, w, h, 4).unwrap();
    // SSIM medio: solo cambia el orden de la suma global (franjas en paralelo).
    assert!(
        (m4.ssim - 0.984_303_836_704_541_4).abs() < 1e-12,
        "{}",
        m4.ssim
    );
    // Peor zona y PSNR: mismas operaciones en el mismo orden → idénticos.
    assert_eq!(m4.ssim_peor_zona, 0.983_916_353_232_518_3);
    assert_eq!(m4.psnr, 30.644_365_229_205_377);
    assert_eq!(m4.psnr_alfa, Some(26.738_506_383_464_81));

    let n3 = w * h * 3;
    let m3 = medir_calidad(&a[..n3], &b[..n3], w, h, 3).unwrap();
    assert!(
        (m3.ssim - 0.987_385_142_215_060_4).abs() < 1e-12,
        "{}",
        m3.ssim
    );
    assert_eq!(m3.ssim_peor_zona, 0.987_181_443_954_236_9);
    assert_eq!(m3.psnr, 26.869_312_984_118_892);
    assert_eq!(m3.psnr_alfa, None);
}

#[test]
fn tamanos_distintos_no_se_comparan() {
    assert!(medir_calidad(&[0; 12], &[0; 9], 2, 2, 3).is_none());
    assert!(medir_calidad(&[0; 8], &[0; 8], 2, 2, 2).is_none());
}
