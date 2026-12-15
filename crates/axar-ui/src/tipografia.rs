//! Jost (SIL OFL 1.1, ver recursos/fuentes/OFL-Jost.txt).
//!
//! egui 0.38 aplica los ejes de las fuentes variables (`FontTweak::coords`), así que se
//! usa la misma Jost variable de la web (convertida de WOFF2 a TTF, sin tocar sus contornos)
//! y se registran los pesos EXACTOS que usa el CSS: 200, 300, 350, 400, 450, 500 y 600.
//! Cada peso es una familia (`FontFamily::Name("jost-450")`) que comparte los mismos bytes.

use std::sync::Arc;

use eframe::egui::{self, FontData, FontDefinitions, FontFamily, FontId, FontTweak};

static JOST_LATIN: &[u8] = include_bytes!("../../../recursos/fuentes/Jost-Latin-Variable.ttf");
static JOST_LATIN_EXT: &[u8] =
    include_bytes!("../../../recursos/fuentes/Jost-LatinExt-Variable.ttf");

/// Pesos registrados (los del CSS).
pub const PESOS: [u16; 7] = [200, 300, 350, 400, 450, 500, 600];

/// Peso del texto normal del panel (`body { font-weight: 350 }`).
pub const NORMAL: u16 = 350;

fn nombre(peso: u16) -> String {
    format!("jost-{peso}")
}

/// El peso registrado más cercano.
pub fn peso_cercano(peso: u16) -> u16 {
    *PESOS
        .iter()
        .min_by_key(|p| (**p as i32 - peso as i32).abs())
        .unwrap()
}

/// Fuente Jost de `peso` y `tamano` (puntos lógicos). El tamaño se redondea a medio punto
/// para no llenar el atlas de glifos con tamaños casi iguales al cambiar la escala.
pub fn jost(peso: u16, tamano: f32) -> FontId {
    let t = (tamano * 2.0).round().max(2.0) / 2.0;
    FontId::new(t, FontFamily::Name(nombre(peso_cercano(peso)).into()))
}

/// Instala Jost como fuente de toda la interfaz (también la proporcional por defecto,
/// para que los campos de texto de egui la usen).
pub fn instalar(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();
    // respaldo para flechas y símbolos que Jost no trae (←, ↓, ◐…)
    let mut respaldo: Vec<String> = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    // Las flechas y símbolos de la web (← → ↑ ↓ ◐ ▶) no están en Jost ni en la fuente de
    // respaldo de egui; en el navegador salen de Segoe UI Symbol. Se lee la del sistema
    // (no se distribuye); si no existe, esos signos se ven con la de egui o no se ven.
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    if let Ok(bytes) = std::fs::read(
        std::path::Path::new(&windir)
            .join("Fonts")
            .join("seguisym.ttf"),
    ) {
        defs.font_data
            .insert("simbolos".into(), Arc::new(FontData::from_owned(bytes)));
        respaldo.insert(0, "simbolos".into());
    }
    for peso in PESOS {
        let tweak = FontTweak {
            coords: egui::epaint::text::VariationCoords::new([("wght", peso as f32)]),
            ..Default::default()
        };
        let a = format!("{}-latin", nombre(peso));
        let b = format!("{}-ext", nombre(peso));
        defs.font_data.insert(
            a.clone(),
            Arc::new(FontData::from_static(JOST_LATIN).tweak(tweak.clone())),
        );
        defs.font_data.insert(
            b.clone(),
            Arc::new(FontData::from_static(JOST_LATIN_EXT).tweak(tweak)),
        );
        let mut familia = vec![a, b];
        familia.extend(respaldo.iter().cloned());
        defs.families
            .insert(FontFamily::Name(nombre(peso).into()), familia);
    }
    // la proporcional por defecto = Jost 350 (texto de los campos)
    let mut prop = vec![
        format!("{}-latin", nombre(NORMAL)),
        format!("{}-ext", nombre(NORMAL)),
    ];
    prop.extend(respaldo);
    defs.families.insert(FontFamily::Proportional, prop);
    ctx.set_fonts(defs);
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn pesos_y_tamanos() {
        assert_eq!(peso_cercano(350), 350);
        assert_eq!(peso_cercano(460), 450);
        assert_eq!(peso_cercano(900), 600);
        assert_eq!(jost(450, 13.63).size, 13.5);
        // las fuentes son TTF válidas (empiezan por la versión sfnt 0x00010000)
        assert_eq!(&JOST_LATIN[..4], &[0, 1, 0, 0]);
        assert_eq!(&JOST_LATIN_EXT[..4], &[0, 1, 0, 0]);
    }
}
