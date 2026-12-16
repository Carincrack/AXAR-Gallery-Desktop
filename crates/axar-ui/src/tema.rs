//! Tema AXAR: colores copiados de `AXAR-Admin/public/estilos.css` y de la galería pública.
//!
//! Dos paletas distintas, igual que en el panel web:
//! - `Marco`: el editor (barra, cajón, avisos, ventanas). Siempre oscuro.
//! - `Paleta`: el lienzo que reproduce la galería. Oscuro o claro según «Tema».

use eframe::egui::Color32;

/// `#rrggbb` o `#rrggbbaa` → color (sin premultiplicar), en tiempo de compilación.
pub const fn hex(s: &str) -> Color32 {
    let b = s.as_bytes();
    const fn d(c: u8) -> u8 {
        match c {
            b'0'..=b'9' => c - b'0',
            b'a'..=b'f' => c - b'a' + 10,
            b'A'..=b'F' => c - b'A' + 10,
            _ => panic!("dígito hexadecimal no válido"),
        }
    }
    const fn par(b: &[u8], i: usize) -> u8 {
        d(b[i]) * 16 + d(b[i + 1])
    }
    assert!(b[0] == b'#');
    let r = par(b, 1);
    let g = par(b, 3);
    let bl = par(b, 5);
    if b.len() == 9 {
        Color32::from_rgba_unmultiplied_const(r, g, bl, par(b, 7))
    } else {
        Color32::from_rgb(r, g, bl)
    }
}

/// `color-mix(in srgb, c p%, transparent)`: el mismo color con opacidad `p`.
pub fn con_alfa(c: Color32, p: f32) -> Color32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * p).round().clamp(0.0, 255.0) as u8)
}

/// Interpolación lineal entre dos colores (para transiciones de color de 0,2 s).
pub fn mezclar(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let [ar, ag, ab, aa] = a.to_srgba_unmultiplied();
    let [br, bg, bb, ba] = b.to_srgba_unmultiplied();
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_unmultiplied(l(ar, br), l(ag, bg), l(ab, bb), l(aa, ba))
}

/// Colores del editor (`:root` de estilos.css). No cambian con el tema de la vista previa.
pub mod marco {
    use super::hex;
    use eframe::egui::Color32;
    pub const FONDO: Color32 = hex("#08070d");
    pub const MARCO: Color32 = hex("#0b0912");
    pub const TEXTO: Color32 = hex("#f8f7fb");
    pub const SUAVE: Color32 = hex("#9c97ad");
    pub const VIOLETA: Color32 = hex("#7040f0");
    pub const VIOLETA_ENCIMA: Color32 = hex("#8458f5");
    pub const ACENTO: Color32 = hex("#b39bff");
    pub const LINEA: Color32 = hex("#ffffff14");
    pub const CHIP: Color32 = hex("#ffffff10");
    pub const CHIP_ACTIVO: Color32 = hex("#ffffff2e");
    pub const PELIGRO: Color32 = hex("#ff7a8a");
    pub const PELIGRO_FONDO: Color32 = hex("#b3263a");
    pub const PELIGRO_ENCIMA: Color32 = hex("#c92f45");
    pub const REGISTRO_ERROR: Color32 = hex("#8f2236");
    pub const BIEN: Color32 = hex("#7fe0b0");
    pub const CAJON: Color32 = hex("#100d18");
    pub const AVISO: Color32 = hex("#171320");
    pub const DIALOGO: Color32 = hex("#120f1a");
    pub const VELO: Color32 = hex("#05040899");
    pub const CAMPO: Color32 = hex("#ffffff0a");
    pub const CAMPO_FOCO: Color32 = hex("#ffffff12");
    pub const CAMPO_BORDE: Color32 = hex("#ffffff30");
    pub const SUELTA_BORDE: Color32 = hex("#ffffff47");
    pub const TARJETA: Color32 = hex("#ffffff0a");
    pub const AVISO_COMPILAR: Color32 = hex("#ffffff08");
    // Rótulos del editor dentro del lienzo (.v-etiqueta, .v-nota, .v-fichas-hueco)
    pub const ETIQUETA: Color32 = hex("#1d1830");
    pub const ETIQUETA_NUM: Color32 = hex("#b9a0ff");
    pub const ETIQUETA_AYUDA: Color32 = hex("#c4bfd2");
    pub const NOTA: Color32 = hex("#3a2a0f");
    pub const NOTA_TEXTO: Color32 = hex("#ffe2a8");
    pub const FICHAS: Color32 = hex("#15111f");
    pub const FICHAS_LINEA: Color32 = hex("#ffffff1a");
    pub const SEPARADOR: Color32 = hex("#a585ff59");
    pub const SELLO_BORDE: Color32 = hex("#ffffff55");
}

/// Paleta del lienzo (`.lienzo` y `.lienzo[data-tema='claro']`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paleta {
    pub fondo: Color32,
    pub texto: Color32,
    pub suave: Color32,
    pub linea: Color32,
    pub chip: Color32,
    pub chip_activo: Color32,
    pub acento: Color32,
    pub papel: Color32,
    pub violeta: Color32,
    /// Brillo de los paneles inactivos de la portada (`brightness(0.45)` / `0.9` en claro).
    pub brillo_inactivo: f32,
    pub letras_axar: Color32,
    pub claro: bool,
}

impl Paleta {
    pub const OSCURA: Paleta = Paleta {
        fondo: hex("#0d0b12"),
        texto: hex("#f8f7fb"),
        suave: hex("#9a95a8"),
        linea: hex("#ffffff1f"),
        chip: hex("#ffffff14"),
        chip_activo: hex("#ffffff2e"),
        acento: hex("#a585ff"),
        papel: hex("#f8f7fb"),
        violeta: hex("#6b35e7"),
        brillo_inactivo: 0.45,
        letras_axar: hex("#f8f7fb"),
        claro: false,
    };
    pub const CLARA: Paleta = Paleta {
        fondo: hex("#ecebf1"),
        texto: hex("#0d0b12"),
        suave: hex("#625e6e"),
        linea: hex("#0d0b1224"),
        chip: hex("#0d0b1212"),
        chip_activo: hex("#0d0b1226"),
        acento: hex("#5a2db8"),
        papel: hex("#f8f7fb"),
        violeta: hex("#6b35e7"),
        brillo_inactivo: 0.9,
        letras_axar: hex("#0d0b12"),
        claro: true,
    };
}

/// Medidas fijas del editor, en puntos lógicos (px del CSS).
pub mod medidas {
    pub const REM: f32 = 16.0;
    /// `--paralelogramo: polygon(13px 0, 100% 0, calc(100% - 13px) 100%, 0 100%)`
    pub const CORTE: f32 = 13.0;
    pub const ANCHO_CAJON: f32 = 500.0;
    pub const ANCHO_AVISOS: f32 = 480.0;
    /// `--margen: clamp(16px, 3.2vw, 56px)` del editor.
    pub fn margen(ancho_ventana: f32) -> f32 {
        (ancho_ventana * 0.032).clamp(16.0, 56.0)
    }
}

/// Duraciones y curvas del CSS (segundos).
pub mod tiempos {
    use crate::animacion::Curva;
    /// `transition: flex-grow 0.7s cubic-bezier(0.7, 0, 0.2, 1)` de los paneles de la portada.
    pub const PANELES: (f32, Curva) = (0.7, Curva::AXAR);
    /// `transition: filter 0.5s` (curva `ease` por defecto).
    pub const FILTRO: (f32, Curva) = (0.5, Curva::EASE);
    /// Rótulo del panel: `opacity 0.3s, translate 0.5s` con `transition-delay: 0.25s`.
    pub const ROTULO_OPACIDAD: (f32, Curva) = (0.3, Curva::EASE);
    pub const ROTULO_DESPLAZAMIENTO: (f32, Curva) = (0.5, Curva::EASE);
    pub const ROTULO_RETARDO: f32 = 0.25;
    /// `transition: color 0.2s, background-color 0.2s` de chips y botones.
    pub const COLOR: (f32, Curva) = (0.2, Curva::EASE);
    /// `transition: padding-right 0.25s` del cuerpo al abrir el cajón.
    pub const CAJON: (f32, Curva) = (0.25, Curva::EASE);
    /// Barra de progreso indeterminada: `animation: avance 1.2s ease-in-out infinite`.
    pub const AVANCE: (f32, Curva) = (1.2, Curva::EASE_IN_OUT);
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn hex_lee_rgb_y_rgba() {
        assert_eq!(hex("#0d0b12"), Color32::from_rgb(0x0d, 0x0b, 0x12));
        let c = hex("#ffffff1f").to_srgba_unmultiplied();
        assert_eq!(c, [255, 255, 255, 0x1f]);
    }

    #[test]
    fn con_alfa_y_mezcla() {
        assert_eq!(con_alfa(marco::ACENTO, 0.0).a(), 0);
        assert_eq!(mezclar(marco::CHIP, marco::CHIP_ACTIVO, 0.0), marco::CHIP);
        assert_eq!(
            mezclar(marco::CHIP, marco::CHIP_ACTIVO, 1.0),
            marco::CHIP_ACTIVO
        );
    }
}
