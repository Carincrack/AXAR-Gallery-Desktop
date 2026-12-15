//! 02 · Destacadas: tira de tarjetas inclinadas (3 por fila en PC, 1 en teléfono) y la
//! tarjeta «+ Añadir a Destacadas».

use eframe::egui::{pos2, vec2, Color32, Id, Rect, Shape, Stroke, Ui};

use super::{degradado, id_borrador, rect_de, Accion, Ctrl, Lz};
use crate::app::AxarApp;
use crate::componentes as c;
use crate::geometria::{clamp_css, paralelogramo};
use crate::i18n::{Idioma, T};
use crate::modelo::{Destino, Lista, Objetivo, Orden, Tipo};
use crate::tema::{con_alfa, hex, mezclar, tiempos};
use crate::tipografia;

enum Tarjeta {
    Pieza(usize),
    Borrador(crate::app::Borrador),
    Anadir,
}

impl AxarApp {
    pub(crate) fn seccion_destacadas(&mut self, ui: &mut Ui, lz: &Lz, y0: f32) -> f32 {
        let g = self.galeria.clone().unwrap();
        let es = Idioma::Es;
        let lista: Vec<usize> = g
            .piezas
            .iter()
            .enumerate()
            .filter(|(_, p)| p.destacada)
            .map(|(i, _)| i)
            .collect();
        let ids_visibles: Vec<String> = lista.iter().map(|&i| g.piezas[i].id.clone()).collect();
        let n = lista.len();
        let cuenta = if n == 1 {
            T::CuentaDestacada1.en(es).to_owned()
        } else {
            T::CuentaDestacadas.con(es, &[("n", &n.to_string())])
        };
        let mut y = y0
            + self.etiqueta(
                ui,
                lz,
                y0,
                "02",
                T::Destacadas.en(es),
                T::AyudaDestacadas.en(es),
                Some(cuenta),
            );
        let tel = lz.tel();
        y += lz.u(if tel { 48.0 } else { 72.0 });
        y += self.titulo_web(ui, lz, y, lz.s(T::WebDestacadas), lz.s(T::WebDestacadasSub));
        y += lz.u(36.0);

        let mut tarjetas: Vec<Tarjeta> = lista.iter().map(|&i| Tarjeta::Pieza(i)).collect();
        for b in self
            .borradores_vivos(|b| matches!(b.destino, Destino::Piezas { .. }) && b.datos.destacada)
        {
            tarjetas.push(Tarjeta::Borrador(b));
        }
        tarjetas.push(Tarjeta::Anadir);

        let m = lz.m();
        let cols = if tel { 1 } else { 3 };
        let corte = if tel {
            lz.u(16.0)
        } else {
            lz.u(clamp_css(18.0, lz.cqw(2.4), 44.0))
        };
        let w_col = (lz.w() - 2.0 * m) / cols as f32;
        let alto = lz.u(if tel { 132.0 } else { 260.0 });
        let gap_fila = lz.u(if tel { 8.0 } else { 14.0 });
        let mut accion = None;
        let mut y_fila = y;
        let mut alto_fila: f32 = 0.0;
        for (k, t) in tarjetas.into_iter().enumerate() {
            let col = k % cols;
            if col == 0 && k > 0 {
                y_fila += alto_fila + gap_fila;
                alto_fila = 0.0;
            }
            let desplaza = if col == 0 { 0.0 } else { lz.u(8.0) - corte };
            let x = lz.izq() + m + col as f32 * w_col + desplaza;
            let r = rect_de(x, y_fila, w_col - desplaza, alto);
            let poli = paralelogramo(r, corte);
            let mut extra = 0.0;
            match t {
                Tarjeta::Pieza(i) => {
                    let p = &g.piezas[i];
                    self.imagen(
                        ui,
                        lz,
                        r,
                        &p.imagen.id,
                        Some(&poli),
                        (0.5, 0.22),
                        Color32::WHITE,
                    );
                    degradado(
                        ui,
                        &poli,
                        true,
                        r.top() + r.height() * 0.45,
                        r.bottom(),
                        Color32::TRANSPARENT,
                        hex("#0d0b12d9"),
                        lz.px,
                    );
                    self.texto_tarjeta(
                        ui,
                        lz,
                        r,
                        corte,
                        &p.titulo,
                        p.tipo,
                        &g.nombre_autor(&p.autor),
                    );
                    let pos = lista.iter().position(|&j| j == i).unwrap();
                    let mut ctrls = Vec::new();
                    if n > 1 {
                        ctrls.push(
                            Ctrl::new(
                                "←",
                                format!("Mover «{}» antes", p.titulo),
                                Accion::Orden(Orden::Mover {
                                    lista: Lista::Piezas,
                                    id: p.id.clone(),
                                    antes: true,
                                    visibles: ids_visibles.clone(),
                                }),
                            )
                            .habilitado(pos > 0),
                        );
                        ctrls.push(
                            Ctrl::new(
                                "→",
                                format!("Mover «{}» después", p.titulo),
                                Accion::Orden(Orden::Mover {
                                    lista: Lista::Piezas,
                                    id: p.id.clone(),
                                    antes: false,
                                    visibles: ids_visibles.clone(),
                                }),
                            )
                            .habilitado(pos + 1 < n),
                        );
                    }
                    ctrls.push(Ctrl::new(
                        T::QuitarDeDestacadas.en(es),
                        format!("Quitar «{}» de Destacadas", p.titulo),
                        Accion::Orden(Orden::CambiarDestacada {
                            pieza: p.id.clone(),
                        }),
                    ));
                    ctrls.push(Ctrl::new(
                        T::Editar.en(es),
                        format!("Editar «{}»", p.titulo),
                        Accion::Editar(Objetivo::Pieza(p.id.clone())),
                    ));
                    let ancla = Rect::from_min_max(
                        pos2(r.left() + corte, r.top()),
                        pos2(r.right() - corte, r.bottom()),
                    );
                    let (a, h) = self.controles(
                        ui,
                        lz,
                        Id::unique(("dest", &p.id)),
                        r,
                        if tel { r } else { ancla },
                        false,
                        ctrls,
                    );
                    extra = h;
                    if a.is_some() {
                        accion = a;
                    }
                }
                Tarjeta::Borrador(b) => {
                    self.imagen(
                        ui,
                        lz,
                        r,
                        &id_borrador(&b),
                        Some(&poli),
                        (0.5, 0.22),
                        Color32::WHITE,
                    );
                    degradado(
                        ui,
                        &poli,
                        true,
                        r.top() + r.height() * 0.45,
                        r.bottom(),
                        Color32::TRANSPARENT,
                        hex("#0d0b12d9"),
                        lz.px,
                    );
                    let titulo = if b.datos.titulo.trim().is_empty() {
                        T::SinTitulo.en(es).to_owned()
                    } else {
                        b.datos.titulo.clone()
                    };
                    self.texto_tarjeta(
                        ui,
                        lz,
                        r,
                        corte,
                        &titulo,
                        b.datos.tipo.unwrap_or(Tipo::Arte),
                        &g.nombre_autor(&b.datos.autor),
                    );
                    c::sello(
                        ui,
                        pos2(r.right() - 8.0, r.bottom() - 8.0),
                        false,
                        T::SelloBorrador.en(es),
                        true,
                    );
                }
                Tarjeta::Anadir => {
                    let id = Id::unique("anadir-destacadas");
                    let resp = ui.interact(r, id, eframe::egui::Sense::click());
                    let encima = self.anim.valor(
                        id.with("e"),
                        if resp.hovered() || resp.has_focus() {
                            1.0
                        } else {
                            0.0
                        },
                        tiempos::COLOR,
                    );
                    let fondo = mezclar(
                        con_alfa(lz.pal.acento, 0.09),
                        con_alfa(lz.pal.acento, 0.22),
                        encima,
                    );
                    ui.painter()
                        .add(Shape::convex_polygon(poli.to_vec(), fondo, Stroke::NONE));
                    c::rayado(ui, &poli, con_alfa(lz.pal.acento, 0.12), lz.k);
                    let ancho_txt = r.width() - 2.0 * (corte + lz.u(12.0));
                    let gs = c::componer(
                        ui,
                        "+",
                        lz.t(200, 1.8 * 16.0, lz.pal.acento).lh(1.0),
                        f32::INFINITY,
                    );
                    let gt = c::componer(
                        ui,
                        T::AnadirADestacadas.en(es),
                        lz.t(450, 1.1 * 16.0, lz.pal.texto).lh(1.3),
                        ancho_txt,
                    );
                    let ga = c::componer(
                        ui,
                        T::AyudaAnadirDestacadas.en(es),
                        lz.t(tipografia::NORMAL, 0.85 * 16.0, lz.pal.suave),
                        ancho_txt.min(lz.u(30.0 * 7.5)),
                    );
                    let gap = lz.u(6.0);
                    let h = gs.size().y + gt.size().y + ga.size().y + 2.0 * gap;
                    let mut yy = r.center().y - h * 0.5;
                    for (gg, col) in [(gs, lz.pal.acento), (gt, lz.pal.texto), (ga, lz.pal.suave)] {
                        let sz = gg.size();
                        ui.painter().with_clip_rect(r).galley(
                            pos2(r.center().x - sz.x * 0.5, yy),
                            gg,
                            col,
                        );
                        yy += sz.y + gap;
                    }
                    c::foco_paralelogramo(ui, &resp, corte);
                    resp.widget_info(|| {
                        eframe::egui::WidgetInfo::labeled(
                            eframe::egui::Role::Button,
                            true,
                            "Añadir a Destacadas: soltar imagen o elegir",
                        )
                    });
                    let destino = Destino::Piezas {
                        tipo: Tipo::Arte,
                        destacada: true,
                    };
                    self.zona(r, destino.clone());
                    if resp.clicked() {
                        accion = Some(Accion::Elegir(destino));
                    }
                }
            }
            alto_fila = alto_fila.max(alto + extra);
        }
        y = y_fila + alto_fila;
        y += lz.u(if tel { 32.0 } else { 24.0 });
        if let Some(a) = accion {
            let ctx = ui.ctx().clone();
            self.ejecutar(&ctx, a);
        }
        y
    }

    #[allow(clippy::too_many_arguments)]
    fn texto_tarjeta(
        &self,
        ui: &Ui,
        lz: &Lz,
        r: Rect,
        corte: f32,
        titulo: &str,
        tipo: Tipo,
        autor: &str,
    ) {
        let ancho = r.width() - (corte + lz.u(12.0)) - corte;
        let gt = c::componer(
            ui,
            titulo,
            lz.t(450, clamp_css(17.6, lz.cqw(1.6), 28.8), lz.pal.papel)
                .lh(1.3),
            ancho,
        );
        let sub = format!("{}{}{}", lz.s(tipo.texto()), lz.s(T::WebPor), autor);
        let gs = c::componer(
            ui,
            &sub,
            lz.t(
                tipografia::NORMAL,
                clamp_css(13.6, lz.cqw(0.9), 16.8),
                hex("#ffffffb3"),
            ),
            ancho,
        );
        let x = r.left() + corte + lz.u(12.0);
        let yb = r.bottom() - lz.u(14.0);
        let hs = gs.size().y;
        let ht = gt.size().y;
        let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
        p.galley(pos2(x, yb - hs - ht), gt, lz.pal.papel);
        p.galley(pos2(x, yb - hs), gs, hex("#ffffffb3"));
        let _ = vec2(0.0, 0.0);
    }
}
