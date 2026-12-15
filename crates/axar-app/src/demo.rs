//! MODO DEMO: ImageKit FALSO en memoria con una galería semilla (equivale a `npm run demo`
//! del panel Node). Nada sale del equipo; todo se pierde al cerrar.
//!
//! Las fotos de la semilla son las 12 muestras de `recursos/muestras` (SOLO pruebas: su
//! licencia no está confirmada y no se distribuyen). Se buscan en `AXAR_MUESTRAS` o en una
//! carpeta `recursos/muestras` por encima del ejecutable o de la carpeta actual. Si no están
//! (p. ej. en una instalación), se generan imágenes sintéticas: la demo funciona igual.

use axar_core::fecha::{iso_desde_ms, Reloj};
use axar_core::nombres::{nuevo_id, sanear_nombre};
use axar_core::{
    carpeta_para, Alt, Calidad, ElementoImagen, FormatoImagen, Imagen, Manifest, Opcional, Pieza,
    Seccion, Tipo, RUTA_MANIFEST,
};
use axar_imagekit::falso::ImagekitFalso;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

/// Reloj del sistema con un desfase ajustable (para sembrar archivos «de ayer»).
#[derive(Default)]
pub struct RelojDemo {
    desfase_ms: AtomicI64,
}

impl Reloj for RelojDemo {
    fn ahora_ms(&self) -> i64 {
        axar_core::RelojSistema.ahora_ms() + self.desfase_ms.load(Ordering::Relaxed)
    }
    fn dormir(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// (archivo de muestra, título, tipo, autor, destacada, alt ES, alt EN)
const PIEZAS: [(&str, &str, Tipo, &str, bool); 12] = [
    ("muestra-01", "Cañón", Tipo::Conceptos, "integrante-1", true),
    ("muestra-02", "Figura", Tipo::Arte, "integrante-2", true),
    ("muestra-03", "Ruta", Tipo::Edits, "integrante-1", false),
    (
        "muestra-04",
        "Volumen",
        Tipo::Modelos,
        "integrante-1",
        false,
    ),
    ("muestra-05", "Vertical", Tipo::Arte, "integrante-2", false),
    (
        "muestra-06",
        "Horizonte",
        Tipo::Conceptos,
        "integrante-2",
        false,
    ),
    (
        "muestra-07",
        "Criatura",
        Tipo::Modelos,
        "integrante-2",
        false,
    ),
    ("muestra-08", "Retrato", Tipo::Arte, "integrante-1", false),
    (
        "muestra-09",
        "Entorno",
        Tipo::Conceptos,
        "integrante-1",
        false,
    ),
    (
        "muestra-10",
        "Secuencia",
        Tipo::Edits,
        "integrante-1",
        false,
    ),
    ("muestra-11", "Objeto", Tipo::Modelos, "integrante-2", false),
    ("muestra-12", "Atmósfera", Tipo::Edits, "integrante-2", true),
];

/// Carpeta con las fotos de muestra, si está en este equipo.
pub fn carpeta_muestras() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("AXAR_MUESTRAS").map(PathBuf::from) {
        if p.join("muestra-01.jpg").exists() {
            return Some(p);
        }
    }
    let mut bases = Vec::new();
    if let Ok(e) = std::env::current_exe() {
        bases.push(e);
    }
    if let Ok(d) = std::env::current_dir() {
        bases.push(d.join("x"));
    }
    for b in bases {
        for a in b.ancestors().skip(1).take(6) {
            let p = a.join("recursos").join("muestras");
            if p.join("muestra-01.jpg").exists() {
                return Some(p);
            }
        }
    }
    None
}

/// Imagen sintética (JPEG): degradado del violeta AXAR a un tono distinto por semilla, con
/// franjas diagonales para que se distingan entre sí.
pub fn imagen_sintetica(ancho: u32, alto: u32, semilla: u32) -> Vec<u8> {
    let tonos = [
        (107, 53, 231),
        (40, 160, 150),
        (220, 120, 60),
        (60, 110, 220),
        (180, 60, 140),
        (90, 170, 80),
    ];
    let (a, b) = (
        tonos[semilla as usize % tonos.len()],
        tonos[(semilla as usize + 2) % tonos.len()],
    );
    let img = image::RgbImage::from_fn(ancho, alto, |x, y| {
        let t = (x as f32 / ancho as f32 * 0.6 + y as f32 / alto as f32 * 0.4).clamp(0.0, 1.0);
        let franja = if ((x + y * 2) / 60) % 2 == 0 {
            1.0
        } else {
            0.86
        };
        let c = |i: u8, j: u8| ((i as f32 * (1.0 - t) + j as f32 * t) * franja) as u8;
        image::Rgb([c(a.0, b.0), c(a.1, b.1), c(a.2, b.2)])
    });
    let mut v = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut v, 85);
    let _ = enc.encode_image(&img);
    v
}

/// Logo sintético (PNG con transparencia): dos paralelogramos violetas, como la marca.
pub fn logo_sintetico(lado: u32, tono: (u8, u8, u8)) -> Vec<u8> {
    let l = lado as f32;
    let dentro = |px: f32, py: f32, x0: f32, ancho: f32| {
        // paralelogramo inclinado 20 %
        let corte = (l - py) * 0.25;
        px >= x0 + corte && px <= x0 + corte + ancho && py >= l * 0.15 && py <= l * 0.85
    };
    let img = image::RgbaImage::from_fn(lado, lado, |x, y| {
        let mut a = 0u32;
        for sy in 0..4 {
            for sx in 0..4 {
                let (px, py) = (
                    x as f32 + (sx as f32 + 0.5) / 4.0,
                    y as f32 + (sy as f32 + 0.5) / 4.0,
                );
                if dentro(px, py, l * 0.05, l * 0.28) || dentro(px, py, l * 0.42, l * 0.28) {
                    a += 1;
                }
            }
        }
        image::Rgba([tono.0, tono.1, tono.2, (a * 255 / 16) as u8])
    });
    let mut v = Vec::new();
    let _ = image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png);
    v
}

fn medidas(bytes: &[u8]) -> (u64, u64) {
    axar_imaging::leer_imagen(bytes)
        .map(|l| (l.ancho as u64, l.alto as u64))
        .unwrap_or((1, 1))
}

fn alt_de(titulo: &str, n: usize) -> Alt {
    Alt::nuevo(
        &format!("Pieza de muestra {n} de la galería: {titulo}"),
        &format!("Gallery sample piece {n}: {titulo}"),
    )
}

/// Qué se sembró (para el registro).
pub struct Semilla {
    pub piezas: usize,
    pub con_fotos_de_muestra: bool,
    pub revision: u64,
}

/// Siembra la galería de demostración en el falso. `muestras` = carpeta con las fotos (o
/// `None` para imágenes sintéticas).
pub fn sembrar(
    falso: &ImagekitFalso,
    reloj: &RelojDemo,
    muestras: Option<&Path>,
) -> Result<Semilla, String> {
    // todo lo sembrado es «de ayer»: así el archivo suelto de muestra se puede borrar ya
    reloj.desfase_ms.store(-26 * 3600 * 1000, Ordering::Relaxed);
    let r = (|| {
        let ahora = iso_desde_ms(reloj.ahora_ms());
        let mut con_fotos = muestras.is_some();
        let leer = |n: usize| -> Vec<u8> {
            if let Some(c) = muestras {
                if let Ok(b) = std::fs::read(c.join(format!("muestra-{n:02}.jpg"))) {
                    return b;
                }
            }
            imagen_sintetica(
                1600,
                if n.is_multiple_of(3) { 2000 } else { 1000 },
                n as u32,
            )
        };
        let poner = |ruta: &str, bytes: Vec<u8>| falso.con_archivos(|a| a.poner(ruta, bytes));
        let imagen = |ruta: &str, bytes: Vec<u8>, formato: FormatoImagen| {
            let (ancho, alto) = medidas(&bytes);
            let n = bytes.len() as u64;
            let f = poner(ruta, bytes);
            Imagen {
                ruta: ruta.into(),
                file_id: f.file_id,
                ancho,
                alto,
                bytes: n,
                formato,
                calidad: Calidad::nueva("original-sin-cambios", Some(1.0), None),
                extra: Default::default(),
            }
        };
        let mut m = Manifest::vacio(&ahora);
        m.revision = 9;
        m.actualizado = Some(ahora.clone());
        for (i, (_, titulo, tipo, autor, destacada)) in PIEZAS.iter().enumerate() {
            let bytes = leer(i + 1);
            if muestras.is_some() && !bytes.starts_with(&[0xFF, 0xD8]) {
                con_fotos = false;
            }
            let ruta = format!(
                "{}/{}-{}.jpg",
                carpeta_para(Seccion::Piezas, Some(*tipo)),
                sanear_nombre(titulo),
                nuevo_id()
            );
            m.piezas.push(Pieza {
                id: nuevo_id(),
                titulo: titulo.to_string(),
                alt: alt_de(titulo, i + 1),
                imagen: imagen(&ruta, bytes, FormatoImagen::Jpeg),
                creado: ahora.clone(),
                actualizado: ahora.clone(),
                tipo: *tipo,
                autor: autor.to_string(),
                destacada: *destacada,
                orden: i as u64,
                extra: Default::default(),
            });
        }
        // logo del integrante 1 (el 2 queda sin logo para probar «Subir logo»)
        let ruta = format!(
            "{}/integrante-1-{}.png",
            carpeta_para(Seccion::Equipo, None),
            nuevo_id()
        );
        let logo = imagen(
            &ruta,
            logo_sintetico(512, (157, 116, 255)),
            FormatoImagen::Png,
        );
        if let Some(p) = m.equipo.iter_mut().find(|p| p.id == "integrante-1") {
            p.imagen = Some(logo);
            p.alt = Opcional::Valor(Alt::nuevo(
                "Logo del integrante 1: dos barras inclinadas violetas",
                "Member 1 logo: two slanted purple bars",
            ));
        }
        // portada: una imagen subida para el panel 3 (Edits)
        let ruta = format!(
            "{}/portada-edits-{}.jpg",
            carpeta_para(Seccion::Portada, None),
            nuevo_id()
        );
        m.portada.push(ElementoImagen {
            id: nuevo_id(),
            titulo: String::new(),
            alt: Alt::nuevo(
                "Imagen de portada del panel Edits",
                "Cover image for the Edits panel",
            ),
            imagen: imagen(&ruta, leer(12), FormatoImagen::Jpeg),
            creado: ahora.clone(),
            actualizado: ahora.clone(),
            orden: 2,
            extra: Default::default(),
        });
        // marca
        let ruta = format!(
            "{}/logo-axar-{}.png",
            carpeta_para(Seccion::Marca, None),
            nuevo_id()
        );
        m.marca.push(ElementoImagen {
            id: nuevo_id(),
            titulo: "Logo AXAR".into(),
            alt: Alt::nuevo(
                "Logo de AXAR: dos barras inclinadas",
                "AXAR logo: two slanted bars",
            ),
            imagen: imagen(
                &ruta,
                logo_sintetico(512, (107, 53, 231)),
                FormatoImagen::Png,
            ),
            creado: ahora.clone(),
            actualizado: ahora.clone(),
            orden: 0,
            extra: Default::default(),
        });
        // un archivo suelto (restos de un fallo antiguo) para probar «Archivos sueltos»
        poner(
            &format!(
                "{}/figura-1410818787.jpg",
                carpeta_para(Seccion::Piezas, Some(Tipo::Arte))
            ),
            leer(2),
        );

        let errores = axar_core::validar(&m);
        if !errores.is_empty() {
            return Err(format!(
                "la galería de demostración no es válida: {}",
                errores.join(" | ")
            ));
        }
        poner(RUTA_MANIFEST, m.a_texto().into_bytes());
        Ok(Semilla {
            piezas: m.piezas.len(),
            con_fotos_de_muestra: con_fotos,
            revision: m.revision,
        })
    })();
    reloj.desfase_ms.store(0, Ordering::Relaxed);
    r
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use axar_imagekit::Almacen;
    use std::sync::Arc;

    #[test]
    fn semilla_valida_con_y_sin_fotos() {
        for muestras in [carpeta_muestras(), None] {
            let reloj = Arc::new(RelojDemo::default());
            let falso = ImagekitFalso::con_reloj(reloj.clone());
            let s = sembrar(&falso, &reloj, muestras.as_deref()).unwrap();
            assert_eq!(s.piezas, 12);
            let texto = falso.leer_manifest().unwrap().unwrap();
            let m = Manifest::desde_texto(&texto).unwrap();
            assert_eq!(m.revision, 9);
            for ruta in m.rutas_usadas() {
                assert!(falso.existe(&ruta), "{ruta}");
                assert!(axar_core::ruta_permitida(&ruta), "{ruta}");
            }
            // el suelto existe y no está en el manifest
            assert_eq!(
                falso
                    .rutas()
                    .iter()
                    .filter(|r| r.ends_with(".jpg") || r.ends_with(".png"))
                    .count(),
                m.rutas_usadas().len() + 1
            );
        }
    }
}
