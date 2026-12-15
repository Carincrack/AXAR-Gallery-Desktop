//! Ayudantes de las pruebas de axar-sync (equivalen a `pruebas/ayudantes.js`): una galería
//! completa contra el ImageKit FALSO. Todas las pruebas que los usan son SIMULADAS.
#![allow(dead_code)]

use axar_core::fecha::RelojManual;
use axar_core::{Alt, Manifest, Seccion, Tipo};
use axar_imagekit::falso::ImagekitFalso;
use axar_sync::*;
use std::sync::Arc;
use std::time::Duration;

/// 2026-12-15T08:00:00.000Z
pub const INICIO_MS: i64 = 1_797_321_600_000;

pub fn alt() -> Alt {
    Alt::nuevo("Degradado de violeta a verde", "Purple to green gradient")
}

/// Cómo se configura la galería de la prueba.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    /// Solo la capa 1, exactamente como el panel Node.
    Node,
    /// Las capas 1–4 (turno por sondeo de capacidades, verificación, sin vigilancia automática
    /// para que las pruebas sean deterministas: se llama a `vigilar()` a mano).
    Multiusuario,
}

pub const MODOS: [Modo; 2] = [Modo::Node, Modo::Multiusuario];

pub fn config(modo: Modo) -> ConfigGaleria {
    let mut c = ConfigGaleria {
        esperas_lectura: vec![Duration::from_millis(20), Duration::from_millis(20)],
        gracia_sueltos: Duration::ZERO,
        ..ConfigGaleria::default()
    };
    c.concurrencia = match modo {
        Modo::Node => ConfigConcurrencia::panel_node(),
        Modo::Multiusuario => {
            let mut m = ConfigConcurrencia::multiusuario();
            m.vigilancia_automatica = false;
            m.turno.latido = false;
            m.turno.liberar_tras = Duration::from_secs(3600);
            m
        }
    };
    c
}

pub struct Panel {
    pub falso: ImagekitFalso,
    pub galeria: Galeria,
    pub reloj: RelojManual,
    pub modo: Modo,
}

pub fn panel(modo: Modo) -> Panel {
    let reloj = RelojManual::nuevo(INICIO_MS);
    let falso = ImagekitFalso::con_reloj(Arc::new(reloj.clone()));
    let galeria = otro_cliente(&falso, &reloj, config(modo), "Ana");
    galeria.cargar().esperar().expect("carga inicial");
    Panel {
        falso,
        galeria,
        reloj,
        modo,
    }
}

/// Otra persona (otra instalación) administrando la MISMA galería.
pub fn otro_cliente(
    falso: &ImagekitFalso,
    reloj: &RelojManual,
    c: ConfigGaleria,
    nombre: &str,
) -> Galeria {
    Galeria::iniciar(
        Arc::new(falso.clone()),
        Arc::new(reloj.clone()),
        Identidad::nueva(nombre),
        c,
    )
}

/// Imagen ya «comprimida» (bytes WebP sintéticos; la compresión es de axar-imaging).
pub fn borrador(nombre_original: &str, semilla: u8) -> Borrador {
    let mut datos = b"RIFF\x24\x00\x00\x00WEBPVP8L".to_vec();
    datos.extend((0..200u32).map(|i| (i as u8).wrapping_mul(semilla | 1)));
    Borrador {
        datos: Arc::new(datos),
        extension: "webp".into(),
        mime: "image/webp".into(),
        informe: InformeImagen {
            formato: "webp".into(),
            ancho: 320,
            alto: 200,
            decision: "webp".into(),
            ssim: Some(0.9931),
            psnr: Some(42.5),
        },
        nombre_original: nombre_original.into(),
    }
}

pub fn pieza(titulo: &str) -> DatosPublicacion {
    DatosPublicacion {
        seccion: Some(Seccion::Piezas),
        titulo: titulo.into(),
        alt: Some(alt()),
        tipo: Some(Tipo::Arte),
        autor: Some("integrante-1".into()),
        destacada: false,
        hueco: None,
        integrante: None,
    }
}

impl Panel {
    pub fn revision(&self) -> u64 {
        self.galeria.manifest().map(|m| m.revision).unwrap_or(0)
    }

    pub fn publicar(&self, d: DatosPublicacion) -> Result<Resultado, ErrorGaleria> {
        self.publicar_con(d, borrador("prueba.png", 7), self.revision())
    }

    pub fn publicar_con(
        &self,
        d: DatosPublicacion,
        b: Borrador,
        base: u64,
    ) -> Result<Resultado, ErrorGaleria> {
        self.galeria.publicar(b, d, base).esperar()
    }

    pub fn guardado(&self) -> Option<Manifest> {
        manifest_guardado(&self.falso)
    }

    pub fn imagenes(&self) -> Vec<String> {
        imagenes(&self.falso)
    }
}

/// Manifest tal como quedó guardado en el ImageKit falso.
pub fn manifest_guardado(f: &ImagekitFalso) -> Option<Manifest> {
    f.texto(axar_core::RUTA_MANIFEST)
        .map(|t| Manifest::desde_texto(&t).expect("manifest guardado válido"))
}

/// Archivos de imagen en el falso (sin el manifest ni los de control).
pub fn imagenes(f: &ImagekitFalso) -> Vec<String> {
    f.rutas()
        .into_iter()
        .filter(|r| !r.ends_with("manifest.json") && !r.starts_with(axar_core::CARPETA_CONTROL))
        .collect()
}

/// INVARIANTE: el manifest guardado nunca apunta a un archivo inexistente.
pub fn sin_enlaces_rotos(f: &ImagekitFalso) {
    if let Some(m) = manifest_guardado(f) {
        for r in m.rutas_usadas() {
            assert!(
                f.existe(&r),
                "el manifest apunta a un archivo inexistente: {r}"
            );
        }
        assert!(axar_core::validar(&m).is_empty());
    }
}

/// `<prefijo><base>-<10 hex>.webp`
pub fn ruta_publicada(ruta: &str, prefijo: &str, base: &str) -> bool {
    let Some(resto) = ruta.strip_prefix(&format!("{prefijo}{base}-")) else {
        return false;
    };
    let Some(id) = resto.strip_suffix(".webp") else {
        return false;
    };
    id.len() == 10
        && id
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// ¿Contiene «<base>-<10 hex>.webp»?
pub fn nombra_imagen(texto: &str, base: &str) -> bool {
    texto.match_indices(&format!("{base}-")).any(|(i, _)| {
        let tras = &texto[i + base.len() + 1..];
        tras.len() >= 15
            && tras[..10].bytes().all(|b| b.is_ascii_hexdigit())
            && tras[10..].starts_with(".webp")
    })
}
