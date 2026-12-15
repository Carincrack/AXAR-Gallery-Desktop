//! Texturas de las imágenes. La interfaz recibe píxeles ya decodificados ([`Pixeles`]) y
//! solo los sube a la GPU. Para los paneles de la portada guarda además una copia en
//! grises: `filter: grayscale(g)` es lineal en `g`, así que pintar la versión en color y
//! encima la gris con opacidad `g` da el mismo resultado que el CSS (ver PROTOTIPO-UI.md).

use std::collections::HashMap;

use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};

use crate::modelo::Pixeles;

pub struct Textura {
    pub color: TextureHandle,
    pub gris: Option<TextureHandle>,
    pub ancho: u32,
    pub alto: u32,
    /// Copia de los píxeles solo mientras pueda hacer falta la versión gris.
    pixeles: Option<Pixeles>,
}

#[derive(Default)]
pub struct Texturas {
    mapa: HashMap<String, Textura>,
    /// Bytes de textura subidos (color + gris), para el informe de memoria.
    pub bytes_gpu: u64,
}

fn opciones() -> TextureOptions {
    TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..TextureOptions::LINEAR
    }
}

/// Luminancia de `grayscale(1)` (matriz de Filter Effects: 0,2126 / 0,7152 / 0,0722).
pub fn a_gris(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len());
    for p in rgba.as_chunks::<4>().0 {
        let l = (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32)
            .round()
            .clamp(0.0, 255.0) as u8;
        out.extend_from_slice(&[l, l, l, p[3]]);
    }
    out
}

impl Texturas {
    pub fn insertar(&mut self, ctx: &egui::Context, id: &str, px: Pixeles, con_gris: bool) {
        let tam = [px.ancho as usize, px.alto as usize];
        let img = ColorImage::from_rgba_unmultiplied(tam, &px.rgba);
        let color = ctx.load_texture(format!("img:{id}"), img, opciones());
        let mut t = Textura {
            color,
            gris: None,
            ancho: px.ancho,
            alto: px.alto,
            pixeles: Some(px),
        };
        self.bytes_gpu += (tam[0] * tam[1] * 4) as u64;
        if con_gris {
            self.hacer_gris(ctx, id, &mut t);
        }
        if let Some(vieja) = self.mapa.insert(id.to_owned(), t) {
            self.bytes_gpu -= (vieja.ancho as u64 * vieja.alto as u64 * 4)
                * if vieja.gris.is_some() { 2 } else { 1 };
        }
    }

    fn hacer_gris(&mut self, ctx: &egui::Context, id: &str, t: &mut Textura) {
        if t.gris.is_some() {
            return;
        }
        if let Some(px) = &t.pixeles {
            let g = a_gris(&px.rgba);
            let img = ColorImage::from_rgba_unmultiplied([px.ancho as usize, px.alto as usize], &g);
            t.gris = Some(ctx.load_texture(format!("gris:{id}"), img, opciones()));
            self.bytes_gpu += px.ancho as u64 * px.alto as u64 * 4;
        }
    }

    /// Asegura la versión gris (paneles de la portada).
    pub fn con_gris(&mut self, ctx: &egui::Context, id: &str) {
        if let Some(mut t) = self.mapa.remove(id) {
            self.hacer_gris(ctx, id, &mut t);
            self.mapa.insert(id.to_owned(), t);
        }
    }

    /// Suelta la copia en CPU de las imágenes que no son de la portada.
    pub fn soltar_pixeles_salvo(&mut self, conservar: &[String]) {
        for (id, t) in self.mapa.iter_mut() {
            if !conservar.iter().any(|c| c == id) {
                t.pixeles = None;
            }
        }
    }

    pub fn get(&self, id: &str) -> Option<&Textura> {
        self.mapa.get(id)
    }

    pub fn len(&self) -> usize {
        self.mapa.len()
    }

    pub fn is_empty(&self) -> bool {
        self.mapa.is_empty()
    }
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn gris_conserva_alfa_y_blanco() {
        let g = super::a_gris(&[255, 255, 255, 10, 255, 0, 0, 255]);
        assert_eq!(&g[..4], &[255, 255, 255, 10]);
        assert_eq!(g[4], 54); // 0,2126 · 255
    }
}
