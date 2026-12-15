//! 04 · Equipo: lista grande de nombres con lo que hacen y cuántas piezas firman. En la
//! web el logo aparece al pasar el ratón por el nombre; aquí se ve siempre (atenuado, y
//! a color al pasar el ratón o enfocar) para poder cambiarlo.

use eframe::egui::{self, pos2, vec2, Color32, Id, Key, Rect, Shape, Stroke, Ui};

use super::{id_borrador, rect_de, Accion, Ctrl, Lz};
use crate::app::AxarApp;
use crate::componentes::{self as c, Chip, Estilo, Tam, Txt};
use crate::geometria::{clamp_css, poligono_pct};
use crate::i18n::{Idioma, T};
use crate::modelo::{Destino, Lista, Objetivo, Orden};
use crate::tema::{marco, medidas, tiempos};
use crate::tipografia;

impl AxarApp {
    pub(crate) fn seccion_equipo(&mut self, ui: &mut Ui, lz: &Lz, y0: f32) -> f32 {
        let g = self.galeria.clone().unwrap();
        let es = Idioma::Es;
        let n = g.equipo.len();
        let cuenta = if n == 1 {
            T::CuentaIntegrante1.en(es).to_owned()
        } else {
            T::CuentaIntegrantes.con(es, &[("n", &n.to_string())])
        };
        let mut y = y0
            + self.etiqueta(
                ui,
                lz,
                y0,
                "04",
                T::Equipo.en(es),
                T::AyudaEquipo.en(es),
                Some(cuenta),
            );
        let tel = lz.tel();
        let m = lz.m();
        y += lz.u(if tel { 48.0 } else { 72.0 });
        y += self.titulo_web(ui, lz, y, lz.s(T::WebEquipo), lz.s(T::WebEquipoSub));
        y += lz.u(40.0);
        let mut accion = None;
        let gap = lz.u(clamp_css(16.0, lz.cqw(4.0), 64.0));
        for (i, a) in g.equipo.iter().enumerate() {
            ui.painter()
                .hline(lz.izq()..=lz.der(), y, Stroke::new(1.0, lz.pal.linea));
            let suyas: Vec<_> = g.piezas.iter().filter(|p| p.autor == a.id).collect();
            let mut tipos: Vec<_> = Vec::new();
            for p in &suyas {
                if !tipos.contains(&p.tipo) {
                    tipos.push(p.tipo);
                }
            }
            let hace = if tipos.is_empty() {
                "—".to_owned()
            } else {
                tipos
                    .iter()
                    .map(|t| lz.s(t.texto()))
                    .collect::<Vec<_>>()
                    .join(" · ")
            };
            let total = lz.piezas(suyas.len());
            let borrador = self
                .borradores_vivos(|b| {
                    b.destino
                        == Destino::Logo {
                            integrante: a.id.clone(),
                        }
                })
                .pop();
            // imagen: borrador > logo > primera pieza > hueco
            let (img, es_logo, nota) = if let Some(b) = &borrador {
                (Some(id_borrador(b)), true, None)
            } else if let Some(l) = &a.logo {
                (Some(l.id.clone()), true, Some(T::LogoSubido.en(es)))
            } else if let Some(p) = suyas.first() {
                (
                    Some(p.imagen.id.clone()),
                    false,
                    Some(T::SinLogoPrimeraPieza.en(es)),
                )
            } else {
                (None, false, None)
            };
            let pad_top = lz.u(clamp_css(20.0, lz.cqw(3.0), 44.0));
            let w_img = if tel {
                lz.u(96.0)
            } else {
                lz.u(clamp_css(120.0, lz.cqw(12.0), 200.0))
            };
            let h_img = w_img * 0.75;
            let t_nombre = lz
                .t(300, clamp_css(28.8, lz.cqw(4.6), 80.0), lz.pal.texto)
                .lh(1.05);
            let t_suave = lz.t(
                tipografia::NORMAL,
                if tel { 0.9 * 16.0 } else { 16.0 },
                lz.pal.suave,
            );
            let gh = c::componer(ui, &hace, t_suave, f32::INFINITY);
            let gt = c::componer(ui, &total, t_suave, f32::INFINITY);
            let fila_top = y + pad_top;
            let ancho = lz.w() - 2.0 * m;
            let (r_img, alto_fila);
            if tel {
                let w_nombre = ancho - gap - w_img;
                let gn = c::componer(ui, &a.nombre, t_nombre, w_nombre);
                let hn = gn.size().y;
                ui.painter()
                    .galley(pos2(lz.izq() + m, fila_top), gn, lz.pal.texto);
                let hh = gh.size().y;
                ui.painter().galley(
                    pos2(lz.izq() + m, fila_top + hn + lz.u(6.0)),
                    gh,
                    lz.pal.suave,
                );
                ui.painter().galley(
                    pos2(lz.izq() + m, fila_top + hn + hh + lz.u(12.0)),
                    gt.clone(),
                    lz.pal.suave,
                );
                let alto_txt = hn + hh + gt.size().y + lz.u(12.0);
                alto_fila = alto_txt.max(h_img);
                r_img = rect_de(
                    lz.der() - m - w_img,
                    fila_top + (hn + hh + lz.u(6.0) - h_img).max(0.0) * 0.5,
                    w_img,
                    h_img,
                );
            } else {
                let w_nombre = ancho - w_img - gh.size().x - gt.size().x - 3.0 * gap;
                let gn = c::componer(ui, &a.nombre, t_nombre, w_nombre);
                alto_fila = gn.size().y.max(h_img);
                let cy = fila_top + alto_fila * 0.5;
                let hn = gn.size().y;
                ui.painter()
                    .galley(pos2(lz.izq() + m, cy - hn * 0.5), gn, lz.pal.texto);
                let xt = lz.der() - m - gt.size().x;
                let xh = xt - gap - gh.size().x;
                let xi = xh - gap - w_img;
                let (hh, ht) = (gh.size().y, gt.size().y);
                ui.painter()
                    .galley(pos2(xh, cy - hh * 0.5), gh, lz.pal.suave);
                ui.painter()
                    .galley(pos2(xt, cy - ht * 0.5), gt, lz.pal.suave);
                r_img = rect_de(xi, cy - h_img * 0.5, w_img, h_img);
            }
            let fila = Rect::from_min_max(pos2(lz.izq(), y), pos2(lz.der(), fila_top + alto_fila));
            // logo: atenuado; a color al pasar por la fila (como el «aparece al pasar» de la web)
            let encima = ui.rect_contains_pointer(fila);
            let op = self.anim.valor(
                Id::unique(("logo-op", &a.id)),
                if encima || tel { 1.0 } else { 0.55 },
                tiempos::COLOR,
            );
            let poli = poligono_pct(r_img, &[(0.18, 0.0), (1.0, 0.0), (0.82, 1.0), (0.0, 1.0)]);
            let destino = Destino::Logo {
                integrante: a.id.clone(),
            };
            match &img {
                Some(id) if es_logo => {
                    ui.painter().add(Shape::convex_polygon(
                        poli.clone(),
                        lz.pal.chip,
                        Stroke::NONE,
                    ));
                    let mut p = ui.new_child(egui::UiBuilder::new().max_rect(ui.max_rect()));
                    p.set_clip_rect(r_img.shrink(lz.u(14.0)).intersect(ui.clip_rect()));
                    p.multiply_opacity(op);
                    self.imagen_contain(&p, r_img.shrink(lz.u(14.0)), id);
                }
                Some(id) => {
                    let b = (op * 255.0) as u8;
                    self.imagen(
                        ui,
                        lz,
                        r_img,
                        id,
                        Some(&poli),
                        (0.5, 0.5),
                        Color32::from_rgba_premultiplied(b, b, b, b),
                    );
                }
                None => {
                    self.hueco(
                        ui,
                        lz,
                        Id::unique(("hueco-logo", &a.id)),
                        r_img,
                        T::SinLogo.en(es),
                        None,
                        destino.clone(),
                        false,
                    );
                }
            }
            if borrador.is_some() {
                c::sello(
                    ui,
                    r_img.right_bottom(),
                    false,
                    T::SelloBorrador.en(es),
                    true,
                );
            }
            self.zona(r_img, destino.clone());
            y = fila_top + alto_fila + lz.u(8.0);

            // editor: nota de origen + controles (sin escalar)
            let mut ctrls = Vec::new();
            if n > 1 {
                ctrls.push(
                    Ctrl::new(
                        "↑",
                        format!("Mover a {} arriba", a.nombre),
                        Accion::Orden(Orden::Mover {
                            lista: Lista::Equipo,
                            id: a.id.clone(),
                            antes: true,
                            visibles: Vec::new(),
                        }),
                    )
                    .habilitado(i > 0),
                );
                ctrls.push(
                    Ctrl::new(
                        "↓",
                        format!("Mover a {} abajo", a.nombre),
                        Accion::Orden(Orden::Mover {
                            lista: Lista::Equipo,
                            id: a.id.clone(),
                            antes: false,
                            visibles: Vec::new(),
                        }),
                    )
                    .habilitado(i + 1 < n),
                );
            }
            let (t_logo, et_logo) = if a.logo.is_some() {
                (T::CambiarLogo, "Cambiar")
            } else {
                (T::SubirLogo, "Subir")
            };
            ctrls.push(Ctrl::new(
                t_logo.en(es),
                format!("{et_logo} el logo de {}", a.nombre),
                Accion::Elegir(destino.clone()),
            ));
            if let Some(l) = &a.logo {
                ctrls.push(Ctrl::new(
                    "Quitar logo",
                    format!("Quitar el logo de {}", a.nombre),
                    Accion::Confirmar(
                        Objetivo::LogoDe(a.id.clone()),
                        format!("el logo de {}", a.nombre),
                    ),
                ));
                let _ = l;
            }
            ctrls.push(Ctrl::new(
                T::Editar.en(es),
                format!("Editar a {}", a.nombre),
                Accion::Editar(Objetivo::Integrante(a.id.clone())),
            ));
            ctrls.push(
                Ctrl::new(
                    T::QuitarDelEquipo.en(es),
                    format!("Quitar a {} del equipo", a.nombre),
                    Accion::Confirmar(Objetivo::Integrante(a.id.clone()), a.nombre.clone()),
                )
                .peligro(),
            );
            let mut x = lz.izq() + m;
            if let Some(nt) = nota {
                let g = c::componer(
                    ui,
                    nt,
                    Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, lz.pal.suave),
                    f32::INFINITY,
                );
                let gs = g.size();
                ui.painter()
                    .galley(pos2(x, y + 15.0 - gs.y * 0.5), g, lz.pal.suave);
                x += gs.x + 16.0;
            }
            // en PC los controles van a la derecha (justify-content: space-between)
            let chips: Vec<(Chip, Accion, Id)> = ctrls
                .into_iter()
                .enumerate()
                .map(|(j, ct)| {
                    (
                        Chip::new(ct.texto, ct.estilo, Tam::Lienzo)
                            .habilitado(ct.habilitado)
                            .etiqueta(ct.etiqueta),
                        ct.accion,
                        Id::unique(("persona", &a.id, j)),
                    )
                })
                .collect();
            let w_total: f32 = chips.iter().map(|(ch, _, _)| ch.tamano(ui).x).sum::<f32>()
                + 2.0 * (chips.len() as f32 - 1.0);
            let mut xc = if nota.is_some() && x + w_total <= lz.der() - m {
                lz.der() - m - w_total
            } else {
                x
            };
            let mut yc = y;
            if xc + w_total > lz.der() - m {
                xc = lz.izq() + m;
                yc += 34.0;
            }
            let x_ini = xc;
            for (ch, acc, id) in chips {
                let tam = ch.tamano(ui);
                if xc + tam.x > lz.der() - m && xc > x_ini {
                    xc = x_ini;
                    yc += 34.0;
                }
                let r = Rect::from_min_size(pos2(xc, yc), tam);
                if ch.pintar(ui, &mut self.anim, id, r, lz.pal.texto).clicked() {
                    accion = Some(acc);
                }
                xc += tam.x + 2.0;
            }
            y = yc + 30.0 + 14.0;
        }
        // añadir integrante (formulario del editor)
        ui.painter()
            .hline(lz.izq()..=lz.der(), y, Stroke::new(1.0, lz.pal.linea));
        let yf = y + 22.0;
        let tl = Txt::new(tipografia::NORMAL, 1.3 * medidas::REM, lz.pal.suave);
        let gl = c::componer(ui, T::AnadirIntegrante.en(es), tl, f32::INFINITY);
        let alto_campo = 38.0;
        let gls = gl.size();
        ui.painter().galley(
            pos2(lz.izq() + m, yf + alto_campo * 0.5 - gls.y * 0.5),
            gl,
            lz.pal.suave,
        );
        let mut x = lz.izq() + m + gls.x + 8.0;
        let boton = Chip::new(T::Anadir.en(es), Estilo::Boton, Tam::Pequeno);
        let tb = boton.tamano(ui);
        let mut yb = yf;
        let mut w_campo = (lz.der() - m - x - 8.0 - tb.x).min(340.0);
        if w_campo < 160.0 {
            x = lz.izq() + m;
            yb = yf + gls.y + 8.0;
            w_campo = (lz.w() - 2.0 * m - 8.0 - tb.x).min(340.0);
        }
        let rc = Rect::from_min_size(pos2(x, yb), vec2(w_campo, alto_campo));
        let id_campo = Id::unique("nuevo-integrante");
        let mut nombre = std::mem::take(&mut self.nuevo_integrante);
        let resp = c::campo(
            ui,
            id_campo,
            rc,
            &mut nombre,
            false,
            T::Nombre.en(es),
            "Nombre del integrante nuevo",
            0.95 * medidas::REM,
        );
        let intro = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let rb = Rect::from_min_size(pos2(rc.right() + 8.0, yb + (alto_campo - tb.y) * 0.5), tb);
        let pulsado = boton
            .pintar(
                ui,
                &mut self.anim,
                Id::unique("anadir-integrante"),
                rb,
                Color32::WHITE,
            )
            .clicked();
        if (pulsado || intro) && !nombre.trim().is_empty() {
            self.enviar(Orden::AnadirIntegrante {
                nombre: nombre.trim().to_owned(),
            });
            nombre.clear();
        }
        self.nuevo_integrante = nombre;
        y = yb + alto_campo + 22.0;
        ui.painter()
            .hline(lz.izq()..=lz.der(), y, Stroke::new(1.0, lz.pal.linea));
        y += lz.u(if tel { 32.0 } else { 72.0 });
        if let Some(a) = accion {
            let ctx = ui.ctx().clone();
            self.ejecutar(&ctx, a);
        }
        let _ = marco::TEXTO;
        y
    }
}
