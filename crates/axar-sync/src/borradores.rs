//! Borradores: imágenes ya comprimidas que esperan a que se pulse «Publicar»
//! (equivale a `src/borradores.js`). Viven SOLO en memoria y caducan solas:
//! 3 horas, como mucho 60 y 1,5 GB entre todos.

use axar_core::fecha::Reloj;
use axar_core::FormatoImagen;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const CADUCIDAD_MS: i64 = 3 * 60 * 60 * 1000;
pub const MAX_BORRADORES: usize = 60;
pub const MAX_BYTES: u64 = 1536 * 1024 * 1024; // 1,5 GB

/// Informe mínimo de la compresión que necesita la publicación (lo rellena axar-imaging).
#[derive(Debug, Clone, PartialEq)]
pub struct InformeImagen {
    /// Formato final (`informe.final.formato`): webp, avif, jpeg, png, gif… (texto libre:
    /// si no es uno de los admitidos, publicar lo rechaza con un mensaje claro).
    pub formato: String,
    pub ancho: u64,
    pub alto: u64,
    /// `informe.decision`: webp, avif, webp-sin-perdida, original-limpio…
    pub decision: String,
    pub ssim: Option<f64>,
    /// `None` = idéntica (infinito).
    pub psnr: Option<f64>,
}

impl InformeImagen {
    pub fn formato_web(&self) -> Option<FormatoImagen> {
        FormatoImagen::desde_texto(&self.formato)
    }
}

/// Imagen lista para publicar.
#[derive(Debug, Clone, PartialEq)]
pub struct Borrador {
    pub datos: Arc<Vec<u8>>,
    /// Extensión final (webp, avif, jpg, png, gif).
    pub extension: String,
    pub mime: String,
    pub informe: InformeImagen,
    /// Nombre con el que llegó (solo para proponer un nombre; nunca se usa como ruta).
    pub nombre_original: String,
}

struct Guardado {
    borrador: Borrador,
    creado_ms: i64,
}

/// Almacén de borradores, compartible entre hilos.
#[derive(Clone)]
pub struct Borradores {
    mapa: Arc<Mutex<HashMap<String, Guardado>>>,
    reloj: Arc<dyn Reloj>,
    max_bytes: u64,
}

impl Borradores {
    pub fn nuevo(reloj: Arc<dyn Reloj>) -> Self {
        Self::con_limite_bytes(reloj, MAX_BYTES)
    }

    /// Con otro límite de bytes (para probar el de 1,5 GB sin reservar 1,5 GB).
    pub fn con_limite_bytes(reloj: Arc<dyn Reloj>, max_bytes: u64) -> Self {
        Self {
            mapa: Arc::new(Mutex::new(HashMap::new())),
            reloj,
            max_bytes,
        }
    }

    fn limpiar_caducados(&self, mapa: &mut HashMap<String, Guardado>) {
        let ahora = self.reloj.ahora_ms();
        mapa.retain(|_, g| ahora - g.creado_ms <= CADUCIDAD_MS);
    }

    /// Guarda un borrador. Devuelve su id, o `None` si no cabe (demasiados pendientes).
    pub fn guardar(&self, b: Borrador) -> Option<String> {
        let mut m = self.mapa.lock().unwrap_or_else(|e| e.into_inner());
        self.limpiar_caducados(&mut m);
        let total: u64 = m.values().map(|g| g.borrador.datos.len() as u64).sum();
        if m.len() >= MAX_BORRADORES || total + b.datos.len() as u64 > self.max_bytes {
            return None;
        }
        let id = axar_core::nombres::nuevo_id();
        m.insert(
            id.clone(),
            Guardado {
                borrador: b,
                creado_ms: self.reloj.ahora_ms(),
            },
        );
        Some(id)
    }

    pub fn obtener(&self, id: &str) -> Option<Borrador> {
        let mut m = self.mapa.lock().unwrap_or_else(|e| e.into_inner());
        self.limpiar_caducados(&mut m);
        m.get(id).map(|g| g.borrador.clone())
    }

    pub fn quitar(&self, id: &str) -> bool {
        self.mapa
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(id)
            .is_some()
    }

    pub fn cantidad(&self) -> usize {
        self.mapa.lock().unwrap_or_else(|e| e.into_inner()).len()
    }
}

/// Mensaje cuando no cabe (como el 507 del panel).
pub const MENSAJE_LLENO: &str =
    "Hay demasiadas imágenes pendientes. Publica o descarta algunas antes de añadir más.";
/// Mensaje cuando el borrador ya no está (como el 404 del panel).
pub const MENSAJE_PERDIDO: &str = "Esta imagen ya no está en memoria (la app se reinició o pasó mucho tiempo). Suéltala otra vez.";

#[cfg(test)]
mod pruebas {
    use super::*;
    use axar_core::fecha::RelojManual;
    use std::time::Duration;

    fn b(bytes: usize) -> Borrador {
        Borrador {
            datos: Arc::new(vec![0; bytes]),
            extension: "webp".into(),
            mime: "image/webp".into(),
            informe: InformeImagen {
                formato: "webp".into(),
                ancho: 1,
                alto: 1,
                decision: "webp".into(),
                ssim: Some(1.0),
                psnr: None,
            },
            nombre_original: "x.png".into(),
        }
    }

    #[test]
    fn caducan_y_tienen_limites() {
        let reloj = RelojManual::nuevo(0);
        let s = Borradores::nuevo(Arc::new(reloj.clone()));
        let id = s.guardar(b(10)).unwrap();
        assert!(s.obtener(&id).is_some());
        reloj.avanzar(Duration::from_millis(CADUCIDAD_MS as u64 + 1));
        assert!(s.obtener(&id).is_none(), "caducó a las 3 h");
        for _ in 0..MAX_BORRADORES {
            assert!(s.guardar(b(1)).is_some());
        }
        assert!(s.guardar(b(1)).is_none(), "máximo 60");
        let s2 = Borradores::con_limite_bytes(Arc::new(reloj), 100);
        assert!(s2.guardar(b(60)).is_some());
        assert!(s2.guardar(b(41)).is_none(), "superaría el límite de bytes");
        assert!(s2.guardar(b(40)).is_some());
        assert!(s2.quitar(&s2.guardar(b(0)).unwrap()));
        assert_eq!(s2.cantidad(), 2);
        assert_eq!(MAX_BYTES, 1_610_612_736);
    }
}
