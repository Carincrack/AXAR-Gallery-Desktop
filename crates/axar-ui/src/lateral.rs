//! Barra lateral izquierda (sidebar): una columna de iconos siempre visible que, al pasar el
//! ratón, se despliega con los nombres de las opciones y, al quitarlo, se recoge.
//! Opciones: revisión, actualizar (si hay), recargar, registro, web automática, compartir acceso.
use eframe::egui::{self, pos2, vec2, Color32, Id, Painter, Pos2, Rect, Sense, Shape, Stroke};

use crate::app::{AxarApp, Dialogo};
use crate::componentes as c;
use crate::componentes::Txt;
use crate::i18n::{Idioma, T};
use crate::modelo::{EstadoActualizacion, Orden};
use crate::tema::{con_alfa, marco, medidas};
use crate::tipografia;

/// Ancho de la columna de iconos (siempre reservado a la izquierda).
pub(crate) const RIEL: f32 = 56.0;
const ANCHO: f32 = 270.0;
const FILA: f32 = 46.0;

#[derive(Clone, Copy)]
enum Accion {
    Recargar,
    Registro,
    Web,
    Compartir,
    Actualizar,
}

#[derive(Clone, Copy)]
enum Icono {
    Revision,
    Recargar,
    Registro,
    Web,
    Compartir,
    Actualizar,
}

fn linea(p: &Painter, puntos: Vec<Pos2>, st: Stroke) {
    p.add(Shape::line(puntos, st));
}

fn dibujar_icono(p: &Painter, i: Icono, c: Pos2, col: Color32) {
    let st = Stroke::new(1.7, col);
    let (x, y) = (c.x, c.y);
    match i {
        Icono::Revision => {
            // dos corchetes de «versión»
            linea(p, vec![pos2(x - 4.0, y - 8.0), pos2(x - 9.0, y), pos2(x - 4.0, y + 8.0)], st);
            linea(p, vec![pos2(x + 4.0, y - 8.0), pos2(x + 9.0, y), pos2(x + 4.0, y + 8.0)], st);
        }
        Icono::Recargar => {
            let pts: Vec<Pos2> = (0..=22)
                .map(|k| {
                    let a = (40.0 + k as f32 * 13.0).to_radians();
                    pos2(x + a.cos() * 9.0, y - a.sin() * 9.0)
                })
                .collect();
            let fin = *pts.last().unwrap();
            linea(p, pts, st);
            p.add(Shape::convex_polygon(vec![pos2(fin.x - 4.0, fin.y - 5.0), pos2(fin.x + 4.0, fin.y - 3.0), pos2(fin.x - 1.0, fin.y + 4.0)], col, Stroke::NONE));
        }
        Icono::Registro => {
            for (k, w) in [(-6.0, 9.0), (0.0, 9.0), (6.0, 5.0)] {
                linea(p, vec![pos2(x - 9.0, y + k), pos2(x - 9.0 + w * 2.0, y + k)], st);
            }
        }
        Icono::Web => {
            p.circle_stroke(c, 9.0, st);
            linea(p, vec![pos2(x - 9.0, y), pos2(x + 9.0, y)], st);
            let elipse: Vec<Pos2> = (0..=24).map(|k| {
                let a = k as f32 / 24.0 * std::f32::consts::TAU;
                pos2(x + a.cos() * 4.0, y + a.sin() * 9.0)
            }).collect();
            linea(p, elipse, st);
        }
        Icono::Compartir => {
            linea(p, vec![pos2(x, y + 3.0), pos2(x, y - 9.0)], st);
            linea(p, vec![pos2(x - 4.5, y - 4.5), pos2(x, y - 9.0), pos2(x + 4.5, y - 4.5)], st);
            linea(p, vec![pos2(x - 8.0, y), pos2(x - 8.0, y + 8.0), pos2(x + 8.0, y + 8.0), pos2(x + 8.0, y)], st);
        }
        Icono::Actualizar => {
            linea(p, vec![pos2(x, y - 9.0), pos2(x, y + 3.0)], st);
            linea(p, vec![pos2(x - 4.5, y - 1.5), pos2(x, y + 3.0), pos2(x + 4.5, y - 1.5)], st);
            linea(p, vec![pos2(x - 8.0, y + 8.0), pos2(x + 8.0, y + 8.0)], st);
        }
    }
}

impl AxarApp {
    pub(crate) fn barra_lateral(&mut self, ctx: &egui::Context, pantalla: Rect, alto_barra: f32) {
        if self.acceso.is_some() {
            return;
        }
        let es = Idioma::Es;
        let arriba = pantalla.top() + alto_barra;
        let riel = Rect::from_min_max(pos2(pantalla.left(), arriba), pos2(pantalla.left() + RIEL, pantalla.bottom()));
        let panel_max = Rect::from_min_max(pos2(pantalla.left(), arriba), pos2(pantalla.left() + ANCHO, pantalla.bottom()));
        let puntero = ctx.input(|i| i.pointer.hover_pos());
        let dentro = puntero.is_some_and(|p| if self.lateral_abierta { panel_max.contains(p) } else { riel.contains(p) });
        self.lateral_abierta = dentro && self.dialogo.is_none() && self.edicion.is_none() && !self.arrastrando;
        let k = ctx.animate_bool_with_time(Id::new("lateral-k"), self.lateral_abierta, 0.18);

        let errores = self.errores_registro();
        let nueva = match &self.actualizacion {
            Some(EstadoActualizacion::Disponible { nueva, .. }) => Some(nueva.clone()),
            _ => None,
        };
        let revision = self.galeria.as_ref().map(|g| g.revision);
        let mut filas: Vec<(String, Option<Accion>, Icono, Option<Color32>)> = Vec::new();
        if let Some(r) = revision {
            filas.push((T::Revision.con(es, &[("n", &r.to_string())]), None, Icono::Revision, None));
        }
        if let Some(n) = &nueva {
            filas.push((format!("Actualizar a {n}"), Some(Accion::Actualizar), Icono::Actualizar, Some(marco::ACENTO)));
        }
        filas.push((T::Recargar.en(es).to_string(), Some(Accion::Recargar), Icono::Recargar, None));
        filas.push((
            match errores {
                0 => T::Registro.en(es).to_string(),
                1 => T::RegistroErrores.con(es, &[("n", "1")]),
                n => T::RegistroErroresVarios.con(es, &[("n", &n.to_string())]),
            },
            Some(Accion::Registro),
            Icono::Registro,
            (errores > 0).then_some(marco::PELIGRO),
        ));
        if !self.demo {
            filas.push(("Web automática".into(), Some(Accion::Web), Icono::Web, None));
            filas.push(("Compartir acceso".into(), Some(Accion::Compartir), Icono::Compartir, None));
        }

        let mut accion = None;
        let t = ctx.input(|i| i.time) as f32;
        egui::Area::new(Id::new("barra-lateral"))
            .order(egui::Order::Foreground)
            .fixed_pos(pantalla.min)
            .interactable(true)
            .show(ctx, |ui| {
                let w = RIEL + (ANCHO - RIEL) * k;
                let panel = Rect::from_min_max(pos2(pantalla.left(), arriba), pos2(pantalla.left() + w, pantalla.bottom()));
                // tapa lo que hay debajo: no deja pasar clics ni la rueda
                ui.allocate_rect(panel, Sense::click());
                ui.painter().rect_filled(panel, 0.0, marco::DIALOGO);
                ui.painter().vline(panel.right(), panel.y_range(), Stroke::new(1.0, marco::LINEA));
                let cx = pantalla.left() + RIEL * 0.5;
                let mut y = arriba + 12.0;
                for (i, (texto, acc, icono, color)) in filas.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(panel.left() + 6.0, y), vec2(w - 12.0, FILA));
                    let clicable = acc.is_some();
                    let resp = ui.interact(r, Id::new(("lateral-fila", i)), if clicable { Sense::click() } else { Sense::hover() });
                    if resp.hovered() && clicable {
                        ui.painter().rect_filled(r, 6.0, marco::CHIP);
                    }
                    let col = color.unwrap_or(if resp.hovered() && clicable { marco::TEXTO } else { marco::SUAVE });
                    dibujar_icono(ui.painter(), *icono, pos2(cx, r.center().y), col);
                    // punto de aviso sobre el icono
                    if let Some(cl) = color {
                        let pulso = if matches!(icono, Icono::Actualizar) { (t * 3.0).sin() * 0.5 + 0.5 } else { 0.0 };
                        ui.painter().circle_filled(pos2(cx + 10.0, r.center().y - 10.0), 3.5 + 2.0 * pulso, *cl);
                    }
                    if k > 0.55 {
                        let a = ((k - 0.55) / 0.45).clamp(0.0, 1.0);
                        let g = c::componer(ui, texto, Txt::new(tipografia::NORMAL, 0.98 * medidas::REM, con_alfa(col, a)), ANCHO - RIEL - 28.0);
                        ui.painter().galley(pos2(pantalla.left() + RIEL + 12.0, r.center().y - g.size().y * 0.5), g, col);
                    }
                    c::boton_accesible(&resp, texto, clicable);
                    if resp.clicked() {
                        accion = *acc;
                    }
                    y += FILA;
                }
            });

        match accion {
            Some(Accion::Recargar) => self.enviar(Orden::Recargar),
            Some(Accion::Registro) => self.dialogo = Some(Dialogo::Registro),
            Some(Accion::Web) => self.dialogo = Some(Dialogo::WebAutomatica),
            Some(Accion::Compartir) => self.dialogo = Some(Dialogo::CompartirAcceso),
            Some(Accion::Actualizar) => self.enviar(Orden::ActualizarAhora),
            None => {}
        }
        if (k > 0.0 && k < 1.0) || nueva.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }
}
