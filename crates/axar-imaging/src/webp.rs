//! WebP con libwebp 1.6.0 (la misma versión que trae sharp 0.35.6).
//!
//! Se usa libwebp en C (compilada estática por `libwebp-sys`) para codificar Y
//! decodificar: así la configuración es la misma que fija libvips/sharp y la
//! decodificación de los candidatos (muestreo «fancy» del croma) también, de modo
//! que las métricas salen sobre los mismos píxeles que en el panel Node.

use libwebp_sys as w;

use crate::metadatos::bloques_riff;

/// Opciones de codificación, con los mismos nombres que `sharp().webp({...})`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct OpcionesWebp {
    pub calidad: f32,
    pub esfuerzo: i32,
    pub sin_perdida: bool,
    pub submuestreo_inteligente: bool,
    pub calidad_alfa: i32,
}

/// Codifica píxeles RGB/RGBA. Devuelve `None` si libwebp falla (memoria).
pub(crate) fn codificar(
    pixeles: &[u8],
    ancho: u32,
    alto: u32,
    canales: usize,
    o: OpcionesWebp,
) -> Option<Vec<u8>> {
    if pixeles.len() != ancho as usize * alto as usize * canales || ancho > 16383 || alto > 16383 {
        return None;
    }
    // SAFETY: estructuras inicializadas por las funciones de libwebp antes de
    // usarlas; los punteros apuntan a `pixeles`, que vive toda la llamada; la
    // memoria de salida se copia a un Vec y se libera con WebPMemoryWriterClear.
    unsafe {
        let mut config = std::mem::MaybeUninit::<w::WebPConfig>::uninit();
        // Como libvips: WebPConfigPreset(DEFAULT, Q) y después los ajustes.
        if w::WebPConfigInitInternal(
            config.as_mut_ptr(),
            w::WebPPreset::WEBP_PRESET_DEFAULT,
            o.calidad,
            w::WEBP_ENCODER_ABI_VERSION as i32,
        ) == 0
        {
            return None;
        }
        let mut config = config.assume_init();
        config.lossless = o.sin_perdida as i32;
        config.method = o.esfuerzo;
        config.alpha_quality = o.calidad_alfa;
        config.use_sharp_yuv = o.submuestreo_inteligente as i32;
        if w::WebPValidateConfig(&config) == 0 {
            return None;
        }

        let mut pic = std::mem::MaybeUninit::<w::WebPPicture>::uninit();
        if w::WebPPictureInitInternal(pic.as_mut_ptr(), w::WEBP_ENCODER_ABI_VERSION as i32) == 0 {
            return None;
        }
        let mut pic = pic.assume_init();
        pic.width = ancho as i32;
        pic.height = alto as i32;
        // Siempre ARGB al importar: así la conversión a YUV la hace WebPEncode y
        // respeta `use_sharp_yuv` (con use_argb = 0 la importación convierte ya a
        // YUV sin «sharp YUV» y los bytes no coinciden con los de sharp).
        pic.use_argb = 1;
        let paso = (ancho as usize * canales) as i32;
        let ok = if canales == 4 {
            w::WebPPictureImportRGBA(&mut pic, pixeles.as_ptr(), paso)
        } else {
            w::WebPPictureImportRGB(&mut pic, pixeles.as_ptr(), paso)
        };
        if ok == 0 {
            w::WebPPictureFree(&mut pic);
            return None;
        }
        let mut escritor = std::mem::MaybeUninit::<w::WebPMemoryWriter>::uninit();
        w::WebPMemoryWriterInit(escritor.as_mut_ptr());
        let mut escritor = escritor.assume_init();
        pic.writer = Some(w::WebPMemoryWrite);
        pic.custom_ptr = &mut escritor as *mut _ as *mut std::ffi::c_void;
        let ok = w::WebPEncode(&config, &mut pic);
        w::WebPPictureFree(&mut pic);
        let salida = if ok != 0 && !escritor.mem.is_null() {
            Some(std::slice::from_raw_parts(escritor.mem, escritor.size).to_vec())
        } else {
            None
        };
        w::WebPMemoryWriterClear(&mut escritor);
        salida
    }
}

/// Lo que dice la cabecera de un WebP.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rasgos {
    pub ancho: u32,
    pub alto: u32,
    pub alfa: bool,
    pub animada: bool,
}

pub(crate) fn rasgos(datos: &[u8]) -> Option<Rasgos> {
    // SAFETY: WebPGetFeaturesInternal solo lee `datos` dentro de su longitud.
    unsafe {
        let mut f = std::mem::MaybeUninit::<w::WebPBitstreamFeatures>::zeroed();
        let r = w::WebPGetFeaturesInternal(
            datos.as_ptr(),
            datos.len(),
            f.as_mut_ptr(),
            w::WEBP_DECODER_ABI_VERSION as i32,
        );
        if r != w::VP8StatusCode::VP8_STATUS_OK {
            return None;
        }
        let f = f.assume_init();
        Some(Rasgos {
            ancho: f.width.max(0) as u32,
            alto: f.height.max(0) as u32,
            alfa: f.has_alpha != 0,
            animada: f.has_animation != 0 || bloques_riff(datos).iter().any(|(t, _)| t == b"ANMF"),
        })
    }
}

/// Decodifica a RGB (3) o RGBA (4) con la configuración por defecto de libwebp.
pub(crate) fn decodificar(datos: &[u8], canales: usize) -> Option<(Vec<u8>, u32, u32)> {
    // SAFETY: libwebp devuelve un búfer propio de ancho*alto*canales bytes (o
    // nulo); se copia y se libera con WebPFree.
    unsafe {
        let (mut ancho, mut alto) = (0i32, 0i32);
        let p = if canales == 4 {
            w::WebPDecodeRGBA(datos.as_ptr(), datos.len(), &mut ancho, &mut alto)
        } else {
            w::WebPDecodeRGB(datos.as_ptr(), datos.len(), &mut ancho, &mut alto)
        };
        if p.is_null() || ancho <= 0 || alto <= 0 {
            if !p.is_null() {
                w::WebPFree(p as *mut std::ffi::c_void);
            }
            return None;
        }
        let n = ancho as usize * alto as usize * canales;
        let v = std::slice::from_raw_parts(p, n).to_vec();
        w::WebPFree(p as *mut std::ffi::c_void);
        Some((v, ancho as u32, alto as u32))
    }
}
