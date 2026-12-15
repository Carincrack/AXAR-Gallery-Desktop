//! 05 · Marca: logos del estudio en rejilla `repeat(auto-fill, minmax(220px, 1fr))`.

use eframe::egui::{pos2, Id, Ui};

use super::{id_borrador, rect_de, Accion, Ctrl, Lz};
use crate::app::AxarApp;
use crate::componentes as c;
use crate::i18n::{tamano, Idioma, T};
use crate::modelo::{Destino, Lista, Objetivo, Orden};
use crate::tema::marco;
use crate::tipografia;

enum Item {
    Logo(usize),
    Borrador(crate::app::Borrador),
    Anadir,
}

impl AxarApp {
    pub(crate) fn seccion_marca(&mut self, ui: &mut Ui, lz: &Lz, y0: f32) -> f32 {
        let g = self.galeria.clone().unwrap();
        let es = Idioma::Es;
        let mut y = y0
            + self.etiqueta(
                ui,
                lz,
                y0,
                "05",
                T::Marca.en(es),
                T::AyudaMarca.en(es),
                None,
            );
        let tel = lz.tel();
        let m = lz.m();
        y += lz.u(if tel { 48.0 } else { 64.0 });
        y += self.titulo_web(ui, lz, y, lz.s(T::WebMarca), lz.s(T::WebMarcaSub));
        y += lz.u(32.0);
        let ancho_v = lz.w() / lz.k - 2.0 * crate::geometria::margen_lienzo(lz.ancho);
        let (gap_x, gap_y) = (16.0, 24.0);
        let cols = if tel {
            2
        } else {
            (((ancho_v + gap_x) / (220.0 + gap_x)).floor() as usize).max(1)
        };
        let w_col = (ancho_v - gap_x * (cols as f32 - 1.0)) / cols as f32;
        let mut items: Vec<Item> = (0..g.marca.len()).map(Item::Logo).collect();
        for b in self.borradores_vivos(|b| b.destino == Destino::Marca) {
            items.push(Item::Borrador(b));
        }
        items.push(Item::Anadir);
        let n = g.marca.len();
        let mut accion = None;
        let mut y_fila = y;
        let mut alto_fila: f32 = 0.0;
        for (k, it) in items.into_iter().enumerate() {
            let col = k % cols;
            if col == 0 && k > 0 {
                y_fila += alto_fila + lz.u(gap_y);
                alto_fila = 0.0;
            }
            let x = lz.izq() + m + lz.u(col as f32 * (w_col + gap_x));
            let w = lz.u(w_col);
            let marco_r = rect_de(x, y_fila, w, w * 0.75);
            let mut h = marco_r.height();
            match it {
                Item::Logo(i) => {
                    let l = &g.marca[i];
                    ui.painter().rect_filled(marco_r, 0.0, lz.pal.chip);
                    self.imagen_contain(ui, marco_r.shrink(lz.u(18.0)), &l.imagen.id);
                    let ficha = format!(
                        "{} · {}",
                        if l.titulo.is_empty() {
                            T::SinTitulo.en(es)
                        } else {
                            &l.titulo
                        },
                        tamano(es, l.imagen.bytes)
                    );
                    let r = c::texto(
                        ui,
                        pos2(x, marco_r.bottom() + lz.u(8.0)),
                        &ficha,
                        lz.t(tipografia::NORMAL, 0.95 * 16.0, lz.pal.suave),
                        w,
                    );
                    h = r.bottom() - y_fila;
                    let mut ctrls = Vec::new();
                    if n > 1 {
                        ctrls.push(
                            Ctrl::new(
                                "←",
                                "Mover antes",
                                Accion::Orden(Orden::Mover {
                                    lista: Lista::Marca,
                                    id: l.id.clone(),
                                    antes: true,
                                    visibles: Vec::new(),
                                }),
                            )
                            .habilitado(i > 0),
                        );
                        ctrls.push(
                            Ctrl::new(
                                "→",
                                "Mover después",
                                Accion::Orden(Orden::Mover {
                                    lista: Lista::Marca,
                                    id: l.id.clone(),
                                    antes: false,
                                    visibles: Vec::new(),
                                }),
                            )
                            .habilitado(i + 1 < n),
                        );
                    }
                    ctrls.push(Ctrl::new(
                        T::Editar.en(es),
                        format!("Editar «{}»", l.titulo),
                        Accion::Editar(Objetivo::Marca(l.id.clone())),
                    ));
                    let que = if l.titulo.is_empty() {
                        "este logo".to_owned()
                    } else {
                        format!("«{}»", l.titulo)
                    };
                    ctrls.push(
                        Ctrl::new(
                            T::Borrar.en(es),
                            format!("Borrar {que}"),
                            Accion::Confirmar(Objetivo::Marca(l.id.clone()), que),
                        )
                        .peligro(),
                    );
                    let zona = rect_de(x, y_fila, w, h);
                    let anc = if tel { zona } else { marco_r };
                    let (a, hc) = self.controles(
                        ui,
                        lz,
                        Id::unique(("logo", &l.id)),
                        zona,
                        anc,
                        false,
                        ctrls,
                    );
                    h += hc;
                    if a.is_some() {
                        accion = a;
                    }
                }
                Item::Borrador(b) => {
                    ui.painter().rect_filled(marco_r, 0.0, lz.pal.chip);
                    self.imagen_contain(ui, marco_r.shrink(lz.u(18.0)), &id_borrador(&b));
                    c::sello(
                        ui,
                        marco_r.right_bottom() - eframe::egui::vec2(8.0, 8.0),
                        false,
                        T::SelloBorrador.en(es),
                        true,
                    );
                    c::discontinuo(ui, marco_r.expand(4.0), marco::ACENTO, 2.0);
                }
                Item::Anadir => {
                    self.hueco(
                        ui,
                        lz,
                        Id::unique("hueco-marca"),
                        marco_r,
                        T::AnadirLogo.en(es),
                        None,
                        Destino::Marca,
                        true,
                    );
                }
            }
            alto_fila = alto_fila.max(h);
        }
        y = y_fila + alto_fila + lz.u(if tel { 32.0 } else { 80.0 });
        if let Some(a) = accion {
            let ctx = ui.ctx().clone();
            self.ejecutar(&ctx, a);
        }
        y
    }
}
