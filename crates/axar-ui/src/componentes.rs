//! Componentes propios con el tema AXAR (nada del aspecto por defecto de egui):
//! chips y botones en paralelogramo, botones segmentados, campos, casillas, selector,
//! huecos de «soltar aquí», sellos, barra de progreso y foco visible.
//!
//! Todos registran su rol y su etiqueta en AccessKit (`widget_info`) y se pueden usar con
//! el teclado (Tab para llegar, Espacio/Intro para pulsar).

use std::sync::Arc;

use eframe::egui::{
    self, pos2, text::LayoutJob, vec2, Align, Color32, CursorIcon, FontId, Galley, Id, Pos2, Rect,
    Response, Role, Sense, Shape, Stroke, TextFormat, Ui, WidgetInfo,
};

use crate::animacion::Animador;
use crate::geometria::{paralelogramo, rayas};
use crate::tema::{con_alfa, marco, medidas, mezclar, tiempos};
use crate::tipografia::jost;

// ------------------------------------------------------------------------------------
// Texto
// ------------------------------------------------------------------------------------

/// Opciones de un bloque de texto.
#[derive(Clone, Copy)]
pub struct Txt {
    pub peso: u16,
    pub tamano: f32,
    pub color: Color32,
    /// `letter-spacing` en em.
    pub espaciado: f32,
    /// `line-height` relativo (1.45 en el cuerpo del panel).
    pub interlineado: f32,
    pub mayusculas: bool,
}

impl Txt {
    pub fn new(peso: u16, tamano: f32, color: Color32) -> Self {
        Self {
            peso,
            tamano,
            color,
            espaciado: 0.0,
            interlineado: 1.45,
            mayusculas: false,
        }
    }
    pub fn esp(mut self, em: f32) -> Self {
        self.espaciado = em;
        self
    }
    pub fn lh(mut self, lh: f32) -> Self {
        self.interlineado = lh;
        self
    }
    pub fn mayus(mut self) -> Self {
        self.mayusculas = true;
        self
    }
    pub fn color(mut self, c: Color32) -> Self {
        self.color = c;
        self
    }
    pub fn fuente(&self) -> FontId {
        jost(self.peso, self.tamano)
    }
    fn formato(&self) -> TextFormat {
        let f = self.fuente();
        TextFormat {
            extra_letter_spacing: self.espaciado * f.size,
            line_height: Some((f.size * self.interlineado).max(1.0)),
            color: self.color,
            font_id: f,
            valign: Align::Center,
            ..Default::default()
        }
    }
}

/// Compone un texto (con ajuste de línea a `ancho` si es finito).
pub fn componer(ui: &Ui, texto: &str, t: Txt, ancho: f32) -> Arc<Galley> {
    let s = if t.mayusculas {
        texto.to_uppercase()
    } else {
        texto.to_owned()
    };
    let mut job = LayoutJob::single_section(s, t.formato());
    job.wrap.max_width = if ancho.is_finite() {
        ancho.max(1.0)
    } else {
        f32::INFINITY
    };
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Compone un texto con varios tramos (p. ej. **negrita** + normal), ajustado a `ancho`.
pub fn componer_tramos(ui: &Ui, tramos: &[(&str, Txt)], ancho: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    for (s, t) in tramos {
        job.append(s, 0.0, t.formato());
    }
    job.wrap.max_width = ancho.max(1.0);
    ui.fonts_mut(|f| f.layout_job(job))
}

/// Pinta un texto y devuelve su rectángulo.
pub fn texto(ui: &Ui, pos: Pos2, s: &str, t: Txt, ancho: f32) -> Rect {
    let g = componer(ui, s, t, ancho);
    let r = Rect::from_min_size(pos, g.size());
    ui.painter().galley(pos, g, t.color);
    r
}

/// Ancho de una línea de texto sin ajustar.
pub fn ancho_texto(ui: &Ui, s: &str, t: Txt) -> f32 {
    componer(ui, s, t, f32::INFINITY).size().x
}

// ------------------------------------------------------------------------------------
// Foco visible y accesibilidad
// ------------------------------------------------------------------------------------

/// `:focus-visible { outline: 2px solid var(--acento); outline-offset: 3px }`.
pub fn foco(ui: &Ui, resp: &Response) {
    if resp.has_focus() {
        ui.painter().rect_stroke(
            resp.rect.expand(3.0),
            0.0,
            Stroke::new(2.0, marco::ACENTO),
            egui::StrokeKind::Outside,
        );
    }
}

/// Foco con la forma del paralelogramo.
pub fn foco_paralelogramo(ui: &Ui, resp: &Response, corte: f32) {
    if resp.has_focus() {
        let p = paralelogramo(resp.rect.expand(3.0), corte);
        ui.painter().add(Shape::closed_line(
            p.to_vec(),
            Stroke::new(2.0, marco::ACENTO),
        ));
    }
}

pub fn boton_accesible(resp: &Response, etiqueta: &str, activo: bool) {
    let e = etiqueta.to_owned();
    resp.widget_info(move || WidgetInfo::labeled(Role::Button, activo, &e));
}

// ------------------------------------------------------------------------------------
// Chips y botones (paralelogramo)
// ------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Estilo {
    /// `.chip`: fondo translúcido.
    Chip,
    /// `.boton`: violeta.
    Boton,
    /// `.boton.peligro`
    Peligro,
    /// `.chip.peligro`: translúcido; rojo al pasar el ratón.
    ChipPeligro,
    /// Chip sobre una imagen (`.v-controles .chip`): fondo oscuro; violeta al pasar.
    SobreImagen,
    /// Registro con errores: rojo apagado.
    Alarma,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tam {
    /// 40 px de alto, 24 de relleno.
    Normal,
    /// `.pequeno`: 32 px, 16 de relleno, 0,88rem.
    Pequeno,
    /// `.lienzo .chip.pequeno`: 30 px, 14 de relleno, 0,85rem.
    Lienzo,
    /// Escalado (filtros y chips dentro del lienzo): alto, relleno, tamaño de letra.
    Libre { alto: f32, relleno: f32, letra: f32 },
}

impl Tam {
    pub fn medidas(self) -> (f32, f32, f32) {
        match self {
            Tam::Normal => (40.0, 24.0, 16.0),
            Tam::Pequeno => (32.0, 16.0, 0.88 * medidas::REM),
            Tam::Lienzo => (30.0, 14.0, 0.85 * medidas::REM),
            Tam::Libre {
                alto,
                relleno,
                letra,
            } => (alto, relleno, letra),
        }
    }
}

/// Datos de un chip para medirlo antes de colocarlo.
pub struct Chip<'a> {
    pub texto: std::borrow::Cow<'a, str>,
    pub estilo: Estilo,
    pub tam: Tam,
    pub activo: bool,
    pub habilitado: bool,
    pub corte: f32,
    /// Texto para lectores de pantalla, si es distinto del visible.
    pub etiqueta: Option<String>,
    pub peso: u16,
}

impl<'a> Chip<'a> {
    pub fn new(texto: impl Into<std::borrow::Cow<'a, str>>, estilo: Estilo, tam: Tam) -> Self {
        let texto = texto.into();
        let peso = if matches!(estilo, Estilo::Boton | Estilo::Peligro) {
            450
        } else {
            crate::tipografia::NORMAL
        };
        Self {
            texto,
            estilo,
            tam,
            activo: false,
            habilitado: true,
            corte: medidas::CORTE,
            etiqueta: None,
            peso,
        }
    }
    pub fn activo(mut self, a: bool) -> Self {
        self.activo = a;
        self
    }
    pub fn habilitado(mut self, h: bool) -> Self {
        self.habilitado = h;
        self
    }
    pub fn corte(mut self, c: f32) -> Self {
        self.corte = c;
        self
    }
    pub fn etiqueta(mut self, e: impl Into<String>) -> Self {
        self.etiqueta = Some(e.into());
        self
    }
    pub fn peso(mut self, p: u16) -> Self {
        self.peso = p;
        self
    }

    pub fn tamano(&self, ui: &Ui) -> egui::Vec2 {
        let (alto, relleno, letra) = self.tam.medidas();
        vec2(
            ancho_texto(ui, &self.texto, Txt::new(self.peso, letra, marco::TEXTO)) + 2.0 * relleno,
            alto,
        )
    }

    /// Pinta el chip en `rect` y devuelve la respuesta (clic, foco…).
    pub fn pintar(
        self,
        ui: &mut Ui,
        anim: &mut Animador,
        id: Id,
        rect: Rect,
        paleta_texto: Color32,
    ) -> Response {
        let sense = if self.habilitado {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(rect, id, sense);
        let encima = self.habilitado && (resp.hovered() || resp.has_focus());
        let t = anim.valor(
            id.with("encima"),
            if encima { 1.0 } else { 0.0 },
            tiempos::COLOR,
        );
        let (fondo, color_texto) = match self.estilo {
            Estilo::Chip if self.activo => (marco::VIOLETA, Color32::WHITE),
            Estilo::Chip => (mezclar(marco::CHIP, marco::CHIP_ACTIVO, t), paleta_texto),
            Estilo::Boton => (
                mezclar(marco::VIOLETA, marco::VIOLETA_ENCIMA, t),
                Color32::WHITE,
            ),
            Estilo::Peligro => (
                mezclar(marco::PELIGRO_FONDO, marco::PELIGRO_ENCIMA, t),
                Color32::WHITE,
            ),
            Estilo::ChipPeligro => (mezclar(marco::CHIP, marco::PELIGRO_FONDO, t), paleta_texto),
            Estilo::SobreImagen => (
                mezclar(crate::tema::hex("#0d0b12b3"), marco::VIOLETA, t),
                marco::TEXTO,
            ),
            Estilo::Alarma => (
                mezclar(marco::REGISTRO_ERROR, crate::tema::hex("#a52a40"), t),
                Color32::WHITE,
            ),
        };
        let opacidad = if self.habilitado { 1.0 } else { 0.45 };
        let p = paralelogramo(rect, self.corte);
        ui.painter().add(Shape::convex_polygon(
            p.to_vec(),
            fondo.gamma_multiply(opacidad),
            Stroke::NONE,
        ));
        let (_, _, letra) = self.tam.medidas();
        let g = componer(
            ui,
            &self.texto,
            Txt::new(self.peso, letra, color_texto),
            f32::INFINITY,
        );
        let pos = rect.center() - g.size() * 0.5;
        ui.painter()
            .galley(pos, g, color_texto.gamma_multiply(opacidad));
        foco_paralelogramo(ui, &resp, self.corte);
        let etiqueta = self.etiqueta.unwrap_or_else(|| self.texto.to_string());
        let (habil, activo) = (self.habilitado, self.activo);
        resp.widget_info(move || {
            if activo {
                WidgetInfo::selected(Role::Button, habil, true, &etiqueta)
            } else {
                WidgetInfo::labeled(Role::Button, habil, &etiqueta)
            }
        });
        if self.habilitado {
            resp.clone().on_hover_cursor(CursorIcon::PointingHand)
        } else {
            resp
        }
    }
}

/// Coloca elementos de izquierda a derecha y salta de línea si no caben.
pub struct Flujo {
    pub x0: f32,
    pub x: f32,
    pub y: f32,
    pub max_x: f32,
    pub alto_linea: f32,
    pub gap_x: f32,
    pub gap_y: f32,
}

impl Flujo {
    pub fn new(origen: Pos2, ancho: f32, gap_x: f32, gap_y: f32) -> Self {
        Self {
            x0: origen.x,
            x: origen.x,
            y: origen.y,
            max_x: origen.x + ancho,
            alto_linea: 0.0,
            gap_x,
            gap_y,
        }
    }
    pub fn colocar(&mut self, tam: egui::Vec2) -> Rect {
        if self.x > self.x0 && self.x + tam.x > self.max_x {
            self.x = self.x0;
            self.y += self.alto_linea + self.gap_y;
            self.alto_linea = 0.0;
        }
        let r = Rect::from_min_size(pos2(self.x, self.y), tam);
        self.x += tam.x + self.gap_x;
        self.alto_linea = self.alto_linea.max(tam.y);
        r
    }
    /// Alto total usado.
    pub fn fin(&self) -> f32 {
        self.y + self.alto_linea
    }
}

/// Ancho total de una fila de chips (para alinearlos a la derecha).
pub fn ancho_fila(ui: &Ui, chips: &[Chip<'_>], gap: f32) -> f32 {
    chips.iter().map(|c| c.tamano(ui).x).sum::<f32>() + gap * (chips.len().saturating_sub(1)) as f32
}

// ------------------------------------------------------------------------------------
// Botón segmentado (`.seg`) y enlace de texto
// ------------------------------------------------------------------------------------

pub fn seg(
    ui: &mut Ui,
    anim: &mut Animador,
    id: Id,
    pos: Pos2,
    texto: &str,
    pulsado: bool,
    etiqueta: &str,
) -> Response {
    let t = Txt::new(crate::tipografia::NORMAL, 0.88 * medidas::REM, marco::SUAVE);
    let g = componer(ui, texto, t, f32::INFINITY);
    let rect = Rect::from_min_size(pos, vec2(g.size().x + 24.0, 30.0));
    let resp = ui.interact(rect, id, Sense::click());
    let encima = anim.valor(
        id.with("e"),
        if resp.hovered() || pulsado { 1.0 } else { 0.0 },
        tiempos::COLOR,
    );
    let color = mezclar(marco::SUAVE, marco::TEXTO, encima);
    ui.painter()
        .galley(rect.center() - g.size() * 0.5, g, color);
    if pulsado {
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 1.0,
            Stroke::new(2.0, marco::ACENTO),
        );
    }
    foco(ui, &resp);
    let e = etiqueta.to_owned();
    resp.widget_info(move || WidgetInfo::selected(Role::Button, true, pulsado, &e));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Botón de solo texto (acciones de los avisos: «Reintentar», «Cerrar»).
pub fn enlace(ui: &mut Ui, id: Id, pos: Pos2, s: &str, subrayado: bool) -> Response {
    let g = componer(
        ui,
        s,
        Txt::new(crate::tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE),
        f32::INFINITY,
    );
    let rect = Rect::from_min_size(pos, g.size() + vec2(16.0, 8.0));
    let resp = ui.interact(rect, id, Sense::click());
    let color = if resp.hovered() || subrayado {
        marco::TEXTO
    } else {
        marco::SUAVE
    };
    let p = rect.min + vec2(8.0, 4.0);
    let tam = g.size();
    ui.painter().galley(p, g, color);
    if subrayado {
        ui.painter().hline(
            p.x..=p.x + tam.x,
            p.y + tam.y + 1.0,
            Stroke::new(1.0, color),
        );
    }
    foco(ui, &resp);
    boton_accesible(&resp, s, true);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

// ------------------------------------------------------------------------------------
// Campos
// ------------------------------------------------------------------------------------

/// Campo de texto con el estilo del panel: fondo `#ffffff0a`, línea inferior que se vuelve
/// acento al enfocar. Por dentro es un `TextEdit` de egui (cursor, selección, IME,
/// portapapeles y accesibilidad nativos).
pub fn campo(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    valor: &mut String,
    varias_lineas: bool,
    pista: &str,
    etiqueta: &str,
    letra: f32,
) -> Response {
    let foco_previo = ui.memory(|m| m.has_focus(id));
    ui.painter().rect_filled(
        rect,
        0.0,
        if foco_previo {
            marco::CAMPO_FOCO
        } else {
            marco::CAMPO
        },
    );
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(
            1.0,
            if foco_previo {
                marco::ACENTO
            } else {
                marco::CAMPO_BORDE
            },
        ),
    );
    let fuente = jost(crate::tipografia::NORMAL, letra);
    let te = if varias_lineas {
        egui::TextEdit::multiline(valor)
    } else {
        egui::TextEdit::singleline(valor)
    };
    let te = te
        .id(id)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::symmetric(12, 9))
        .font(fuente)
        .text_color(marco::TEXTO)
        .hint_text(
            egui::RichText::new(pista)
                .font(jost(crate::tipografia::NORMAL, letra))
                .color(con_alfa(marco::SUAVE, 0.8)),
        )
        .desired_width(rect.width())
        .min_size(rect.size());
    let resp = ui.put(rect, te);
    let e = etiqueta.to_owned();
    resp.widget_info(move || WidgetInfo::labeled(Role::TextInput, true, &e));
    resp
}

/// Igual que [`campo`] pero enmascarado (puntos) y sin copiar al portapapeles: para la clave.
pub fn campo_oculto(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    valor: &mut String,
    pista: &str,
    etiqueta: &str,
    letra: f32,
) -> Response {
    let foco_previo = ui.memory(|m| m.has_focus(id));
    ui.painter().rect_filled(
        rect,
        0.0,
        if foco_previo { marco::CAMPO_FOCO } else { marco::CAMPO },
    );
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(
            1.0,
            if foco_previo { marco::ACENTO } else { marco::CAMPO_BORDE },
        ),
    );
    let te = egui::TextEdit::singleline(valor)
        .id(id)
        .password(true)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::symmetric(12, 9))
        .font(jost(crate::tipografia::NORMAL, letra))
        .text_color(marco::TEXTO)
        .hint_text(
            egui::RichText::new(pista)
                .font(jost(crate::tipografia::NORMAL, letra))
                .color(con_alfa(marco::SUAVE, 0.8)),
        )
        .desired_width(rect.width())
        .min_size(rect.size());
    let resp = ui.put(rect, te);
    let e = etiqueta.to_owned();
    resp.widget_info(move || WidgetInfo::labeled(Role::PasswordInput, true, &e));
    resp
}

/// Rótulo de campo: «Título *» con el asterisco en acento.
pub fn rotulo_campo(ui: &Ui, pos: Pos2, s: &str, obligatorio: bool) -> f32 {
    let t = Txt::new(crate::tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE);
    let a = Txt::new(450, 0.85 * medidas::REM, marco::ACENTO);
    let tramos: Vec<(&str, Txt)> = if obligatorio {
        vec![(s, t), (" *", a)]
    } else {
        vec![(s, t)]
    };
    let g = componer_tramos(ui, &tramos, 1000.0);
    let h = g.size().y;
    ui.painter().galley(pos, g, marco::SUAVE);
    h
}

/// Casilla (`accent-color: var(--violeta)`).
pub fn casilla(ui: &mut Ui, id: Id, pos: Pos2, marcada: &mut bool, s: &str) -> Response {
    let g = componer(
        ui,
        s,
        Txt::new(crate::tipografia::NORMAL, 0.95 * medidas::REM, marco::TEXTO),
        f32::INFINITY,
    );
    let rect = Rect::from_min_size(pos, vec2(18.0 + 10.0 + g.size().x, g.size().y.max(18.0)));
    let resp = ui.interact(rect, id, Sense::click());
    if resp.clicked() {
        *marcada = !*marcada;
    }
    let caja = Rect::from_min_size(pos2(rect.left(), rect.center().y - 9.0), vec2(18.0, 18.0));
    if *marcada {
        ui.painter().rect_filled(caja, 3.0, marco::VIOLETA);
        let c = caja.center();
        ui.painter().line(
            vec![
                c + vec2(-4.5, 0.0),
                c + vec2(-1.2, 3.5),
                c + vec2(5.0, -4.0),
            ],
            Stroke::new(2.0, Color32::WHITE),
        );
    } else {
        ui.painter().rect_stroke(
            caja,
            3.0,
            Stroke::new(1.0, marco::CAMPO_BORDE),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().galley(
        pos2(caja.right() + 10.0, rect.center().y - g.size().y * 0.5),
        g,
        marco::TEXTO,
    );
    foco(ui, &resp);
    let (e, m) = (s.to_owned(), *marcada);
    resp.widget_info(move || WidgetInfo::selected(Role::CheckBox, true, m, &e));
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// Selector desplegable propio. Devuelve el índice elegido si cambió.
pub fn selector(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    opciones: &[String],
    elegido: usize,
    etiqueta: &str,
) -> Option<usize> {
    let resp = ui.interact(rect, id, Sense::click());
    let abierto_id = id.with("abierto");
    let mut abierto = ui.data(|d| d.get_temp::<bool>(abierto_id).unwrap_or(false));
    if resp.clicked() {
        abierto = !abierto;
    }
    let fondo = if abierto || resp.has_focus() {
        marco::CAMPO_FOCO
    } else {
        marco::CAMPO
    };
    ui.painter().rect_filled(rect, 0.0, fondo);
    ui.painter().hline(
        rect.x_range(),
        rect.bottom() - 0.5,
        Stroke::new(
            1.0,
            if abierto {
                marco::ACENTO
            } else {
                marco::CAMPO_BORDE
            },
        ),
    );
    let actual = opciones.get(elegido).cloned().unwrap_or_default();
    let t = Txt::new(crate::tipografia::NORMAL, medidas::REM, marco::TEXTO);
    let g = componer(ui, &actual, t, rect.width() - 40.0);
    ui.painter().galley(
        pos2(rect.left() + 16.0, rect.center().y - g.size().y * 0.5),
        g,
        marco::TEXTO,
    );
    // chevron
    let c = pos2(rect.right() - 18.0, rect.center().y);
    ui.painter().line(
        vec![
            c + vec2(-4.0, -2.0),
            c + vec2(0.0, 2.0),
            c + vec2(4.0, -2.0),
        ],
        Stroke::new(1.5, marco::TEXTO),
    );
    foco(ui, &resp);
    let mut nuevo = None;
    // teclado: flechas cambian la opción sin abrir
    if resp.has_focus() && !opciones.is_empty() {
        let (abajo, arriba) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::ArrowUp),
            )
        });
        if abajo && elegido + 1 < opciones.len() {
            nuevo = Some(elegido + 1);
        }
        if arriba && elegido > 0 {
            nuevo = Some(elegido - 1);
        }
    }
    if abierto {
        let alto = 34.0;
        let lista = Rect::from_min_size(
            rect.left_bottom() + vec2(0.0, 2.0),
            vec2(rect.width(), alto * opciones.len() as f32),
        );
        let area = egui::Area::new(id.with("lista"))
            .order(egui::Order::Foreground)
            .fixed_pos(lista.min);
        area.show(ui.ctx(), |ui| {
            ui.painter().rect_filled(lista, 0.0, marco::DIALOGO);
            ui.painter().rect_stroke(
                lista,
                0.0,
                Stroke::new(1.0, marco::LINEA),
                egui::StrokeKind::Inside,
            );
            for (i, o) in opciones.iter().enumerate() {
                let r = Rect::from_min_size(
                    lista.min + vec2(0.0, i as f32 * alto),
                    vec2(lista.width(), alto),
                );
                let ri = ui.interact(r, id.with(("op", i)), Sense::click());
                if ri.hovered() || i == elegido {
                    ui.painter().rect_filled(
                        r,
                        0.0,
                        if ri.hovered() {
                            marco::CHIP_ACTIVO
                        } else {
                            marco::CHIP
                        },
                    );
                }
                let g = componer(ui, o, t, r.width() - 24.0);
                ui.painter().galley(
                    pos2(r.left() + 16.0, r.center().y - g.size().y * 0.5),
                    g,
                    marco::TEXTO,
                );
                let oo = o.clone();
                ri.widget_info(move || {
                    WidgetInfo::selected(Role::ListBoxOption, true, i == elegido, &oo)
                });
                if ri.clicked() {
                    nuevo = Some(i);
                    abierto = false;
                }
            }
            ui.allocate_rect(lista, Sense::hover());
        });
        if ui.input(|i| i.key_pressed(egui::Key::Escape))
            || (ui.input(|i| i.pointer.any_click())
                && !resp.clicked()
                && nuevo.is_none()
                && !ui.rect_contains_pointer(lista))
        {
            abierto = false;
        }
    }
    ui.data_mut(|d| d.insert_temp(abierto_id, abierto));
    let (e, v) = (etiqueta.to_owned(), actual);
    resp.widget_info(move || {
        let mut w = WidgetInfo::labeled(Role::ComboBox, true, &e);
        w.current_text_value = Some(v.clone());
        w
    });
    nuevo
}

// ------------------------------------------------------------------------------------
// Piezas del lienzo
// ------------------------------------------------------------------------------------

/// Marcador de hueco vacío (`.v-hueco`): borde discontinuo y velo de acento.
pub fn hueco_fondo(ui: &Ui, rect: Rect, acento: Color32, encima: f32) {
    let fondo = mezclar(con_alfa(acento, 0.06), con_alfa(acento, 0.16), encima);
    ui.painter().rect_filled(rect, 0.0, fondo);
    let borde = mezclar(con_alfa(acento, 0.55), acento, encima);
    discontinuo(ui, rect, borde, 1.0);
}

/// Rectángulo con borde discontinuo (`border: 1px dashed`).
pub fn discontinuo(ui: &Ui, rect: Rect, color: Color32, grosor: f32) {
    let r = rect.shrink(grosor * 0.5);
    let pts = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    for w in pts.windows(2) {
        ui.painter().extend(Shape::dashed_line(
            &[w[0], w[1]],
            Stroke::new(grosor, color),
            3.0,
            3.0,
        ));
    }
}

/// Fondo rayado de los huecos de la portada y de «Añadir a Destacadas».
pub fn rayado(ui: &Ui, poli: &[Pos2], color: Color32, escala: f32) {
    ui.painter()
        .extend(rayas(poli, 15.0 * escala, (1.0 * escala).max(0.6), color));
}

/// Sello pequeño en mayúsculas (`.v-sello-borrador`, `.v-sello-destacada`).
pub fn sello(ui: &Ui, ancla: Pos2, arriba_izq: bool, s: &str, borrador: bool) -> Rect {
    let t = Txt::new(crate::tipografia::NORMAL, 0.72 * medidas::REM, marco::TEXTO)
        .esp(0.08)
        .mayus()
        .lh(1.2);
    let g = componer(ui, s, t, f32::INFINITY);
    let tam = g.size() + vec2(18.0, 6.0);
    let r = if arriba_izq {
        Rect::from_min_size(ancla, tam)
    } else {
        Rect::from_min_size(ancla - tam, tam)
    };
    let (fondo, borde) = if borrador {
        (marco::VIOLETA, marco::SELLO_BORDE)
    } else {
        (crate::tema::hex("#0d0b12cc"), crate::tema::hex("#ffffff33"))
    };
    ui.painter().rect_filled(r, 0.0, fondo);
    ui.painter()
        .rect_stroke(r, 0.0, Stroke::new(1.0, borde), egui::StrokeKind::Inside);
    ui.painter().galley(r.min + vec2(9.0, 3.0), g, marco::TEXTO);
    r
}

/// Barra de progreso de 2 px: determinada (`Some(0..1)`) o indeterminada (`None`).
pub fn barra_progreso(
    ui: &Ui,
    anim: &mut Animador,
    rect: Rect,
    progreso: Option<f32>,
    color: Color32,
) {
    ui.painter().rect_filled(rect, 0.0, marco::CHIP);
    let w = rect.width();
    let franja = match progreso {
        Some(p) => Rect::from_min_size(rect.min, vec2(w * p.clamp(0.0, 1.0), rect.height())),
        None => {
            // @keyframes avance { from translateX(-100%) to translateX(250%) } sobre un 40 %
            let (periodo, curva) = tiempos::AVANCE;
            let t = curva.valor(anim.ciclo(periodo));
            let ancho = 0.4 * w;
            let x = rect.left() + (-ancho) + t * (3.5 * ancho);
            Rect::from_min_max(
                pos2(x.max(rect.left()), rect.top()),
                pos2((x + ancho).min(rect.right()), rect.bottom()),
            )
        }
    };
    if franja.width() > 0.0 {
        ui.painter().rect_filled(franja, 0.0, color);
    }
}

/// Línea horizontal discontinua (separador `border-top: 1px dashed #a585ff59`).
pub fn linea_discontinua(ui: &Ui, x: egui::Rangef, y: f32, color: Color32) {
    ui.painter().extend(Shape::dashed_line(
        &[pos2(x.min, y), pos2(x.max, y)],
        Stroke::new(1.0, color),
        3.0,
        3.0,
    ));
}
