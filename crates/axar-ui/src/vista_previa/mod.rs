//! Vista previa: la galería pública reproducida en un lienzo virtual de 1440 (PC) o 390
//! (teléfono) unidades que se escala al espacio disponible (equivalente a `cqw` del CSS).
//!
//! Dos tipos de medida conviven, igual que en el panel web:
//! - lo que es **la web** se mide en unidades virtuales y se multiplica por la escala `k`;
//! - lo que es **el editor** dentro del lienzo (rótulos, notas, fichas, botones sobre las
//!   piezas) usa `zoom: var(--inverso)` en el CSS: se pinta a tamaño real, sin escalar.

mod destacadas;
mod equipo;
mod galeria;
mod marca;
mod portada;

use eframe::egui::{self, pos2, vec2, Align, Color32, Id, Pos2, Rect, Shape, Stroke, Ui};

use crate::app::{AxarApp, Borrador, Seccion};
use crate::componentes::{self as c, Chip, Estilo, Flujo, Tam, Txt};
use crate::geometria::{malla_convexa, margen_lienzo, uv_cover, Ancho};
use crate::i18n::{Idioma, T};
use crate::tema::{hex, marco, medidas, Paleta};
use crate::tipografia;

/// Geometría del lienzo en este fotograma.
#[derive(Clone, Copy)]
pub(crate) struct Lz {
    pub x0: f32,
    pub k: f32,
    pub ancho: Ancho,
    pub pal: Paleta,
    pub idioma: Idioma,
    /// Tamaño de un píxel físico en puntos (para el borde suavizado de las mallas).
    pub px: f32,
}

impl Lz {
    pub fn w(&self) -> f32 {
        self.ancho.unidades() * self.k
    }
    /// Unidades virtuales → puntos de pantalla.
    pub fn u(&self, v: f32) -> f32 {
        v * self.k
    }
    pub fn tel(&self) -> bool {
        self.ancho == Ancho::Telefono
    }
    /// `--margen` del lienzo, en pantalla.
    pub fn m(&self) -> f32 {
        margen_lienzo(self.ancho) * self.k
    }
    /// `cqw` del lienzo en unidades virtuales.
    pub fn cqw(&self, p: f32) -> f32 {
        self.ancho.unidades() * p / 100.0
    }
    /// Texto de la web (tamaño en unidades virtuales).
    pub fn t(&self, peso: u16, tam_v: f32, color: Color32) -> Txt {
        Txt::new(peso, tam_v * self.k, color)
    }
    pub fn s(&self, t: T) -> &'static str {
        t.en(self.idioma)
    }
    pub fn piezas(&self, n: usize) -> String {
        if n == 1 {
            self.s(T::WebPieza1).to_owned()
        } else {
            T::WebPiezas.con(self.idioma, &[("n", &n.to_string())])
        }
    }
    pub fn izq(&self) -> f32 {
        self.x0
    }
    pub fn der(&self) -> f32 {
        self.x0 + self.w()
    }
}

/// Un botón de los controles de una pieza.
pub(crate) struct Ctrl {
    pub texto: String,
    pub etiqueta: String,
    pub estilo: Estilo,
    pub habilitado: bool,
    pub accion: Accion,
}

/// Lo que hace un control (se resuelve fuera del préstamo de pintado).
#[derive(Clone, Debug)]
pub(crate) enum Accion {
    Orden(crate::modelo::Orden),
    Confirmar(crate::modelo::Objetivo, String),
    Elegir(crate::modelo::Destino),
    Editar(crate::modelo::Objetivo),
}

impl Ctrl {
    pub fn new(texto: impl Into<String>, etiqueta: impl Into<String>, accion: Accion) -> Self {
        Self {
            texto: texto.into(),
            etiqueta: etiqueta.into(),
            estilo: Estilo::Chip,
            habilitado: true,
            accion,
        }
    }
    pub fn peligro(mut self) -> Self {
        self.estilo = Estilo::ChipPeligro;
        self
    }
    pub fn habilitado(mut self, h: bool) -> Self {
        self.habilitado = h;
        self
    }
}

impl AxarApp {
    /// Pinta el lienzo completo empezando en `y` y devuelve dónde termina.
    pub(crate) fn lienzo(
        &mut self,
        ui: &mut Ui,
        x0: f32,
        y: f32,
        k: f32,
        ir_a: Option<Seccion>,
    ) -> f32 {
        let lz = Lz {
            x0,
            k,
            ancho: self.opciones.ancho,
            pal: self.opciones.paleta(),
            idioma: self.opciones.idioma,
            px: 1.0 / ui.ctx().pixels_per_point(),
        };
        let fondo = ui.painter().add(Shape::Noop);
        let top = y;
        let Some(_) = self.galeria.clone() else {
            let r = Rect::from_min_size(pos2(x0, y), vec2(lz.w(), 200.0));
            ui.painter()
                .set(fondo, Shape::rect_filled(r, 0.0, lz.pal.fondo));
            c::texto(
                ui,
                r.min + vec2(lz.m(), 80.0),
                "Cargando la galería…",
                Txt::new(tipografia::NORMAL, medidas::REM, lz.pal.suave),
                lz.w(),
            );
            return r.bottom();
        };
        let mut y = y;
        let mut tops = [0.0f32; 5];
        for s in Seccion::TODAS {
            tops[s.indice()] = y;
            if s != Seccion::Portada {
                c::linea_discontinua(
                    ui,
                    egui::Rangef::new(lz.izq(), lz.der()),
                    y,
                    marco::SEPARADOR,
                );
            }
            if ir_a == Some(s) {
                ui.scroll_to_rect(
                    Rect::from_min_size(pos2(x0, y - 8.0), vec2(lz.w(), 40.0)),
                    Some(Align::TOP),
                );
            }
            y = match s {
                Seccion::Portada => self.seccion_portada(ui, &lz, y),
                Seccion::Destacadas => self.seccion_destacadas(ui, &lz, y),
                Seccion::Galeria => self.seccion_galeria(ui, &lz, y),
                Seccion::Equipo => self.seccion_equipo(ui, &lz, y),
                Seccion::Marca => self.seccion_marca(ui, &lz, y),
            };
        }
        let r = Rect::from_min_max(pos2(x0, top), pos2(x0 + lz.w(), y));
        ui.painter()
            .set(fondo, Shape::rect_filled(r, 0.0, lz.pal.fondo));
        ui.painter().rect_stroke(
            r,
            0.0,
            Stroke::new(1.0, lz.pal.linea),
            egui::StrokeKind::Outside,
        );
        // sección actual (resalta su enlace en la barra)
        let arriba = ui.clip_rect().top() + 60.0;
        let mut actual = Seccion::Portada;
        for s in Seccion::TODAS {
            if tops[s.indice()] <= arriba {
                actual = s;
            }
        }
        if ir_a.is_none() {
            self.seccion_actual = actual;
        }
        y
    }

    // ---------------------------------------------------------------------------------
    // Piezas comunes del lienzo
    // ---------------------------------------------------------------------------------

    /// Rótulo del editor encima de cada sección (`.v-etiqueta`). Devuelve su alto.
    pub(crate) fn etiqueta(
        &mut self,
        ui: &mut Ui,
        lz: &Lz,
        y: f32,
        num: &str,
        nombre: &str,
        ayuda: &str,
        extra: Option<String>,
    ) -> f32 {
        let m = lz.m();
        let ancho = lz.w() - 2.0 * m;
        let tnum = Txt::new(450, 0.85 * medidas::REM, marco::ETIQUETA_NUM).esp(0.06);
        let tnom = Txt::new(500, 1.05 * medidas::REM, hex("#f8f7fb")).lh(1.3);
        let tay = Txt::new(
            tipografia::NORMAL,
            0.88 * medidas::REM,
            marco::ETIQUETA_AYUDA,
        );
        let tex = Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::ETIQUETA_NUM);
        let gnum = c::componer(ui, num, tnum, f32::INFINITY);
        let gnom = c::componer(ui, nombre, tnom, f32::INFINITY);
        let w_nombre = gnum.size().x + 10.0 + gnom.size().x;
        let gex = extra
            .as_ref()
            .map(|e| c::componer(ui, e, tex, f32::INFINITY));
        let w_ex = gex.as_ref().map(|g| g.size().x).unwrap_or(0.0);
        let (gay, pos_ay);
        let alto;
        let y0 = y + 12.0;
        if lz.tel() {
            gay = c::componer(ui, ayuda, tay, ancho);
            pos_ay = pos2(lz.izq() + m, y0 + gnom.size().y + 4.0);
            alto = 12.0 + gnom.size().y + 4.0 + gay.size().y + 12.0;
        } else {
            let w_ay =
                (ancho - w_nombre - w_ex - if gex.is_some() { 36.0 } else { 18.0 }).max(120.0);
            gay = c::componer(ui, ayuda, tay, w_ay);
            pos_ay = pos2(lz.izq() + m + w_nombre + 18.0, y0 + 2.0);
            alto = 12.0 + gnom.size().y.max(gay.size().y + 2.0) + 12.0;
        }
        let r = Rect::from_min_size(pos2(lz.izq(), y), vec2(lz.w(), alto));
        ui.painter().rect_filled(r, 0.0, marco::ETIQUETA);
        let base = y0 + gnom.size().y;
        ui.painter().galley(
            pos2(lz.izq() + m, base - gnum.size().y - 1.0),
            gnum.clone(),
            marco::ETIQUETA_NUM,
        );
        ui.painter().galley(
            pos2(lz.izq() + m + gnum.size().x + 10.0, y0),
            gnom,
            marco::TEXTO,
        );
        ui.painter().galley(pos_ay, gay, marco::ETIQUETA_AYUDA);
        if let Some(g) = gex {
            ui.painter().galley(
                pos2(lz.der() - m - w_ex, base - g.size().y),
                g,
                marco::ETIQUETA_NUM,
            );
        }
        alto
    }

    /// Nota ámbar (`.v-nota`). Devuelve su alto.
    pub(crate) fn nota(&self, ui: &Ui, lz: &Lz, y: f32, s: &str) -> f32 {
        let m = lz.m();
        let g = c::componer(
            ui,
            s,
            Txt::new(tipografia::NORMAL, 0.88 * medidas::REM, marco::NOTA_TEXTO),
            lz.w() - 2.0 * m,
        );
        let alto = g.size().y + 20.0;
        let r = Rect::from_min_size(pos2(lz.izq(), y), vec2(lz.w(), alto));
        ui.painter().rect_filled(r, 0.0, marco::NOTA);
        ui.painter().hline(
            r.x_range(),
            r.bottom() - 0.5,
            Stroke::new(1.0, hex("#ffffff14")),
        );
        ui.painter()
            .galley(pos2(lz.izq() + m, y + 10.0), g, marco::NOTA_TEXTO);
        alto
    }

    /// Título de sección como en la web (`.v-titulo`). Devuelve su alto.
    pub(crate) fn titulo_web(&self, ui: &Ui, lz: &Lz, y: f32, palabra: &str, sub: &str) -> f32 {
        let m = lz.m();
        let tam = if lz.tel() {
            30.0
        } else {
            crate::geometria::clamp_css(30.0, lz.cqw(3.6), 64.0)
        };
        let gp = c::componer(
            ui,
            palabra,
            lz.t(600, tam, lz.pal.texto).esp(0.06).lh(1.0),
            f32::INFINITY,
        );
        let ts = crate::geometria::clamp_css(16.0, lz.cqw(1.1), 20.0);
        let ancho = lz.w() - 2.0 * m;
        let gs = c::componer(ui, sub, lz.t(tipografia::NORMAL, ts, lz.pal.suave), ancho);
        let x = lz.izq() + m;
        if gp.size().x + lz.u(32.0) + gs.size().x <= ancho {
            let alto = gp.size().y.max(gs.size().y);
            ui.painter()
                .galley(pos2(x, y + alto - gp.size().y), gp, lz.pal.texto);
            ui.painter().galley(
                pos2(lz.der() - m - gs.size().x, y + alto - gs.size().y),
                gs,
                lz.pal.suave,
            );
            alto
        } else {
            let h = gp.size().y;
            ui.painter().galley(pos2(x, y), gp, lz.pal.texto);
            let gs_y = y + h + lz.u(16.0);
            let hs = gs.size().y;
            ui.painter().galley(pos2(x, gs_y), gs, lz.pal.suave);
            h + lz.u(16.0) + hs
        }
    }

    /// Pinta una imagen (o su hueco si aún no hay píxeles) recortada por `poli` (o el
    /// rectángulo), con `object-fit: cover` y la posición dada.
    pub(crate) fn imagen(
        &self,
        ui: &Ui,
        lz: &Lz,
        rect: Rect,
        id: &str,
        poli: Option<&[Pos2]>,
        posicion: (f32, f32),
        tinte: Color32,
    ) -> bool {
        let pts: Vec<Pos2> = match poli {
            Some(p) => p.to_vec(),
            None => vec![
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom(),
                rect.left_bottom(),
            ],
        };
        match self.texturas.get(id) {
            Some(t) => {
                let uv = uv_cover(
                    (rect.width(), rect.height()),
                    (t.ancho as f32, t.alto as f32),
                    posicion,
                );
                let uv_de = |p: Pos2| {
                    let fx = (p.x - rect.left()) / rect.width();
                    let fy = (p.y - rect.top()) / rect.height();
                    pos2(uv.min.x + fx * uv.width(), uv.min.y + fy * uv.height())
                };
                if poli.is_none() {
                    ui.painter().image(t.color.id(), rect, uv, tinte);
                } else {
                    ui.painter().add(malla_convexa(
                        &pts,
                        Some(t.color.id()),
                        uv_de,
                        |_| tinte,
                        lz.px,
                    ));
                }
                true
            }
            None => {
                ui.painter()
                    .add(Shape::convex_polygon(pts, lz.pal.chip, Stroke::NONE));
                false
            }
        }
    }

    /// Imagen `object-fit: contain` (logos).
    pub(crate) fn imagen_contain(&self, ui: &Ui, caja: Rect, id: &str) {
        if let Some(t) = self.texturas.get(id) {
            let r = crate::geometria::rect_contain(caja, (t.ancho as f32, t.alto as f32));
            ui.painter().image(
                t.color.id(),
                r,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    /// Controles sobre una pieza. En PC aparecen encima con degradado al pasar el ratón o
    /// al enfocar uno de ellos (`:focus-within`); en teléfono se ven siempre, debajo.
    /// Devuelve (acción pulsada, alto ocupado si van debajo).
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn controles(
        &mut self,
        ui: &mut Ui,
        lz: &Lz,
        id: Id,
        zona: Rect,
        ancla: Rect,
        encima_forzado: bool,
        lista: Vec<Ctrl>,
    ) -> (Option<Accion>, f32) {
        let mut accion = None;
        let debajo = lz.tel();
        let focus_dentro = ui
            .memory(|m| m.focused())
            .map(|f| (0..lista.len()).any(|i| f == id.with(i)))
            .unwrap_or(false);
        let encima = encima_forzado || ui.rect_contains_pointer(zona) || focus_dentro;
        let op = if debajo {
            1.0
        } else {
            self.anim.valor(
                id.with("op"),
                if encima { 1.0 } else { 0.0 },
                crate::tema::tiempos::COLOR,
            )
        };
        let (origen, ancho) = if debajo {
            (pos2(ancla.left(), ancla.bottom() + 8.0), ancla.width())
        } else {
            (ancla.min + vec2(8.0, 8.0), ancla.width() - 16.0)
        };
        let mut flujo = Flujo::new(origen, ancho, 2.0, 4.0);
        let chips: Vec<(Rect, Ctrl)> = lista
            .into_iter()
            .map(|ct| {
                let ch = Chip::new(&ct.texto, Estilo::Chip, Tam::Lienzo);
                let r = flujo.colocar(ch.tamano(ui));
                (r, ct)
            })
            .collect();
        let alto = if chips.is_empty() {
            0.0
        } else {
            flujo.fin() - origen.y + 8.0
        };
        if !debajo && op > 0.001 {
            // degradado linear-gradient(#0d0b12e6, #0d0b1200)
            let fondo = Rect::from_min_size(ancla.min, vec2(ancla.width(), alto + 8.0));
            let mut mesh = egui::Mesh::default();
            let arriba = crate::tema::con_alfa(hex("#0d0b12e6"), op);
            mesh.colored_vertex(fondo.left_top(), arriba);
            mesh.colored_vertex(fondo.right_top(), arriba);
            mesh.colored_vertex(fondo.right_bottom(), Color32::TRANSPARENT);
            mesh.colored_vertex(fondo.left_bottom(), Color32::TRANSPARENT);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            ui.painter().add(mesh);
        }
        let mut hijo = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()).id_salt(id));
        hijo.set_clip_rect(ui.clip_rect());
        hijo.multiply_opacity(op);
        for (i, (r, ct)) in chips.into_iter().enumerate() {
            let estilo = if debajo {
                ct.estilo
            } else if ct.estilo == Estilo::ChipPeligro {
                Estilo::ChipPeligro
            } else {
                Estilo::SobreImagen
            };
            let estilo = if !debajo && estilo == Estilo::ChipPeligro {
                Estilo::SobreImagen
            } else {
                estilo
            };
            let ch = Chip::new(&ct.texto, estilo, Tam::Lienzo)
                .habilitado(ct.habilitado)
                .etiqueta(ct.etiqueta.clone());
            let color = if debajo { lz.pal.texto } else { marco::TEXTO };
            if ch
                .pintar(&mut hijo, &mut self.anim, id.with(i), r, color)
                .clicked()
            {
                accion = Some(ct.accion);
            }
        }
        (accion, if debajo { alto } else { 0.0 })
    }

    /// Ejecuta la acción de un control.
    pub(crate) fn ejecutar(&mut self, ctx: &egui::Context, a: Accion) {
        match a {
            Accion::Orden(o) => self.enviar(o),
            Accion::Confirmar(objetivo, que) => {
                self.dialogo = Some(crate::app::Dialogo::Confirmar { objetivo, que })
            }
            Accion::Elegir(d) => self.elegir_archivos(ctx, d),
            Accion::Editar(objetivo) => self.abrir_edicion(&objetivo),
        }
    }

    /// Hueco «Soltar imagen o elegir» dentro del lienzo (`.v-hueco`), a escala del lienzo.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn hueco(
        &mut self,
        ui: &mut Ui,
        lz: &Lz,
        id: Id,
        r: Rect,
        texto: &str,
        ayuda: Option<&str>,
        destino: crate::modelo::Destino,
        con_chip: bool,
    ) {
        let resp = ui.interact(r, id, egui::Sense::click());
        let encima = self.anim.valor(
            id.with("e"),
            if resp.hovered() || resp.has_focus() {
                1.0
            } else {
                0.0
            },
            crate::tema::tiempos::COLOR,
        );
        c::hueco_fondo(ui, r, lz.pal.acento, encima);
        let signo = c::componer(
            ui,
            "+",
            lz.t(200, 1.8 * 16.0, lz.pal.acento).lh(1.0),
            f32::INFINITY,
        );
        let gt = c::componer(
            ui,
            texto,
            lz.t(450, 16.0, lz.pal.texto).lh(1.3),
            r.width() - lz.u(36.0),
        );
        let ga = ayuda.map(|a| {
            c::componer(
                ui,
                a,
                lz.t(tipografia::NORMAL, 0.85 * 16.0, lz.pal.suave),
                (r.width() - lz.u(36.0)).min(lz.u(30.0 * 7.5)),
            )
        });
        let chip_tam = Tam::Libre {
            alto: lz.u(30.0),
            relleno: lz.u(14.0),
            letra: lz.u(0.85 * 16.0),
        };
        let chip =
            Chip::new(T::SoltarOElegir.en(Idioma::Es), Estilo::Chip, chip_tam).corte(lz.u(13.0));
        let tc = chip.tamano(ui);
        let gap = lz.u(6.0);
        let alto = signo.size().y
            + gap
            + gt.size().y
            + ga.as_ref().map(|g| g.size().y + gap).unwrap_or(0.0)
            + if con_chip { tc.y + gap } else { 0.0 };
        let mut yy = r.center().y - alto * 0.5;
        let cx = r.center().x;
        let hs = signo.size();
        ui.painter()
            .galley(pos2(cx - hs.x * 0.5, yy), signo, lz.pal.acento);
        yy += hs.y + gap;
        let ht = gt.size();
        ui.painter()
            .galley(pos2(cx - ht.x * 0.5, yy), gt, lz.pal.texto);
        yy += ht.y + gap;
        if let Some(g) = ga {
            let hz = g.size();
            ui.painter()
                .galley(pos2(cx - hz.x * 0.5, yy), g, lz.pal.suave);
            yy += hz.y + gap;
        }
        let mut elegir = resp.clicked();
        if con_chip {
            let rc = Rect::from_min_size(pos2(cx - tc.x * 0.5, yy), tc);
            if chip
                .pintar(ui, &mut self.anim, id.with("chip"), rc, lz.pal.texto)
                .clicked()
            {
                elegir = true;
            }
        }
        c::foco(ui, &resp);
        let e = format!("{texto}: soltar imagen o elegir");
        resp.widget_info(move || egui::WidgetInfo::labeled(egui::Role::Button, true, &e));
        self.zona(r, destino.clone());
        if elegir {
            let ctx = ui.ctx().clone();
            self.elegir_archivos(&ctx, destino);
        }
    }

    /// Borradores vivos que cumplen `f` (copias para no retener el préstamo).
    pub(crate) fn borradores_vivos(&self, f: impl Fn(&Borrador) -> bool) -> Vec<Borrador> {
        self.borradores
            .iter()
            .filter(|b| b.vivo() && f(b))
            .cloned()
            .collect()
    }
}

/// Clave de textura de un borrador.
pub(crate) fn id_borrador(b: &Borrador) -> String {
    b.vista.as_ref().map(|v| v.id.clone()).unwrap_or_default()
}

/// Gradiente vertical de `desde` a `hasta` en un polígono convexo (el `::after` de las
/// tarjetas y paneles: `inset: 45% 0 0; linear-gradient(transparent, #0d0b12d9)`).
pub(crate) fn degradado(
    ui: &Ui,
    poli: &[Pos2],
    vertical: bool,
    a: f32,
    b: f32,
    ca: Color32,
    cb: Color32,
    px: f32,
) {
    let f = crate::geometria::recortar_franja(poli, vertical, a, b);
    if f.len() < 3 {
        return;
    }
    let color = |p: Pos2| {
        let v = if vertical { p.y } else { p.x };
        crate::tema::mezclar(ca, cb, (v - a) / (b - a))
    };
    ui.painter().add(malla_convexa(&f, None, |p| p, color, px));
}

pub(crate) fn rect_de(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
