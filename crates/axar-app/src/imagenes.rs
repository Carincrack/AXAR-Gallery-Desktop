//! Imágenes para la vista previa: de dónde se leen los bytes publicados y cómo se pasan a
//! píxeles (RGBA, sRGB, girados) con un lado máximo, en hilos de trabajo.

use axar_imagekit::falso::ImagekitFalso;
use axar_ui::modelo::{Evento, Pixeles};
use std::collections::HashSet;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

/// Lado máximo de las texturas de la vista previa (igual que el prototipo).
pub const LADO_VISTA: u32 = 1600;

/// De dónde salen los bytes de una imagen ya publicada.
pub trait FuenteImagenes: Send + Sync {
    fn leer(&self, ruta: &str) -> Result<Vec<u8>, String>;
}

/// Modo demo: los bytes están en el ImageKit falso.
pub struct FuenteFalsa(pub ImagekitFalso);

impl FuenteImagenes for FuenteFalsa {
    fn leer(&self, ruta: &str) -> Result<Vec<u8>, String> {
        self.0
            .con_archivos(|a| a.leer(ruta).map(|f| f.datos.clone()))
            .ok_or_else(|| format!("«{ruta}» no está en ImageKit (demo)"))
    }
}

/// Modo real: lectura PÚBLICA por la CDN (sin clave), ya reducida por ImageKit (`tr=w-1600`).
/// Preparado; en esta fase no se ejecuta (no hay credenciales).
pub struct FuenteCdn {
    endpoint: String,
    agente: ureq::Agent,
}

impl FuenteCdn {
    pub fn nueva(endpoint: &str) -> Self {
        let config = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(60)))
            .build();
        Self {
            endpoint: endpoint.trim_end_matches('/').to_string(),
            agente: config.into(),
        }
    }
}

impl FuenteImagenes for FuenteCdn {
    fn leer(&self, ruta: &str) -> Result<Vec<u8>, String> {
        let url = format!("{}{}?tr=w-{LADO_VISTA},c-at_max", self.endpoint, ruta);
        let mut r = self
            .agente
            .get(&url)
            .call()
            .map_err(|e| format!("no se pudo leer «{ruta}» de la CDN ({e})"))?;
        r.body_mut()
            .with_config()
            .limit(64 * 1024 * 1024)
            .read_to_vec()
            .map_err(|e| format!("no se pudo leer «{ruta}» de la CDN ({e})"))
    }
}

/// Decodifica cualquier formato admitido (JPEG, PNG, WebP, AVIF, TIFF, GIF) con la orientación
/// EXIF y el perfil de color aplicados, y lo reduce a `max` px de lado.
pub fn a_pixeles(bytes: &[u8], max: u32) -> Result<Pixeles, String> {
    let l = axar_imaging::leer_imagen(bytes).map_err(|e| e.mensaje)?;
    let rgba = axar_imaging::ajustar_canales(l.datos, l.canales, 4);
    let img = image::RgbaImage::from_raw(l.ancho, l.alto, rgba)
        .ok_or("medidas de imagen incoherentes")?;
    let img = if l.ancho.max(l.alto) > max {
        let k = max as f64 / l.ancho.max(l.alto) as f64;
        let (w, h) = (
            ((l.ancho as f64 * k).round() as u32).max(1),
            ((l.alto as f64 * k).round() as u32).max(1),
        );
        image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    Ok(Pixeles {
        ancho: img.width(),
        alto: img.height(),
        rgba: Arc::from(img.into_raw().into_boxed_slice()),
    })
}

/// Cargador de imágenes publicadas: 3 hilos que leen y decodifican, y no repiten una ruta ya
/// cargada (o en carga).
#[derive(Clone)]
pub struct Cargador {
    tx: Sender<String>,
    pedidas: Arc<Mutex<HashSet<String>>>,
}

impl Cargador {
    pub fn iniciar(
        fuente: Arc<dyn FuenteImagenes>,
        eventos: Sender<Evento>,
        despertar: crate::servicio::Despertar,
        anotar: impl Fn(String) + Send + Sync + 'static,
    ) -> Self {
        let (tx, rx) = channel::<String>();
        let rx = Arc::new(Mutex::new(rx));
        let anotar = Arc::new(anotar);
        let pedidas = Arc::new(Mutex::new(HashSet::new()));
        for n in 0..3 {
            let (rx, fuente, eventos, despertar, anotar, pedidas) = (
                rx.clone(),
                fuente.clone(),
                eventos.clone(),
                despertar.clone(),
                anotar.clone(),
                pedidas.clone(),
            );
            let _ = std::thread::Builder::new()
                .name(format!("axar-imagenes-{n}"))
                .spawn(move || loop {
                    let ruta = match rx.lock().unwrap_or_else(|e| e.into_inner()).recv() {
                        Ok(r) => r,
                        Err(_) => break,
                    };
                    match fuente.leer(&ruta).and_then(|b| a_pixeles(&b, LADO_VISTA)) {
                        Ok(px) => {
                            let _ = eventos.send(Evento::Imagen {
                                id: ruta,
                                pixeles: px,
                            });
                            despertar();
                        }
                        Err(e) => {
                            // se podrá volver a pedir (p. ej. tras recargar)
                            pedidas
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .remove(&ruta);
                            anotar(format!(
                                "No se pudo cargar la vista previa de «{ruta}»: {e}"
                            ));
                        }
                    }
                });
        }
        Self { tx, pedidas }
    }

    /// Pide las rutas que aún no se han pedido.
    pub fn pedir(&self, rutas: impl IntoIterator<Item = String>) {
        let mut p = self.pedidas.lock().unwrap_or_else(|e| e.into_inner());
        for r in rutas {
            if p.insert(r.clone()) {
                let _ = self.tx.send(r);
            }
        }
    }

    /// Marca una ruta como ya cargada (sus píxeles se enviaron por otro camino).
    pub fn marcar(&self, ruta: &str) {
        self.pedidas
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(ruta.to_string());
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn reduce_y_conserva_proporcion() {
        let img = image::RgbImage::from_fn(400, 200, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 90])
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let px = a_pixeles(&png, 100).unwrap();
        assert_eq!((px.ancho, px.alto), (100, 50));
        assert_eq!(px.rgba.len(), 100 * 50 * 4);
        let px = a_pixeles(&png, 1600).unwrap();
        assert_eq!((px.ancho, px.alto), (400, 200), "nunca amplía");
        assert!(a_pixeles(b"no es una imagen", 100).is_err());
    }
}
