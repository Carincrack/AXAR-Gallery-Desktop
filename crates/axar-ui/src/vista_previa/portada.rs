//! 01 · Portada: cuatro paneles inclinados con la imagen recortada por el paralelogramo
//! exacto, en gris y atenuados salvo el activo, que se despliega con `flex-grow`
//! (0,7 s, `cubic-bezier(0.7, 0, 0.2, 1)`); rótulo AXAR GALLERY y fichas de cada panel.

use eframe::egui::{self, pos2, vec2, Color32, Id, Rect, Shape, Stroke, Ui};

use super::{degradado, id_borrador, rect_de, Accion, Lz};
use crate::app::{fuente_panel, AxarApp, OrigenPanel};
use crate::componentes::{self as c, Chip, Estilo, Flujo, Tam, Txt};
use crate::geometria::{
    clamp_css, dentro_convexo, paralelogramo, paralelogramo_vertical, reparto_paneles,
};
use crate::i18n::{Idioma, T};
use crate::modelo::{Destino, Objetivo, Tipo};
use crate::tema::{con_alfa, hex, marco, medidas, tiempos};
use crate::tipografia;

impl AxarApp {
    pub(crate) fn seccion_portada(&mut self, ui: &mut Ui, lz: &Lz, y0: f32) -> f32 {
        let g = self.galeria.clone().unwrap();
        let es = Idioma::Es;
        let mut y = y0;
        y += self.etiqueta(
            ui,
            lz,
            y,
            "01",
            T::Portada.en(es),
            T::AyudaPortada.en(es),
            None,
        );
        let mut subidas: Vec<_> = g.portada.iter().collect();
        subidas.sort_by_key(|p| p.orden);
        if subidas.iter().enumerate().any(|(i, s)| s.orden != i) {
            y += self.nota(ui, lz, y, T::NotaPortada.en(es));
        }

        // --- hero ---------------------------------------------------------------------
        let tel = lz.tel();
        let alto_hero = lz.u(if tel { 700.0 } else { 820.0 });
        let pad = lz.u(if tel { 14.0 } else { 22.0 });
        let m = lz.m();
        let hero = rect_de(lz.izq(), y, lz.w(), alto_hero);
        let dentro = hero.shrink2(vec2(m, pad));

        // arriba: sello «AX» y navegación
        let letra_nav = if tel { 0.85 * 16.0 } else { 16.0 };
        let em = lz.u(letra_nav);
        let alto_nav = 2.9 * em;
        let gs = c::componer(
            ui,
            "AX",
            lz.t(600, if tel { 1.1 * 16.0 } else { 1.4 * 16.0 }, lz.pal.texto)
                .esp(0.1)
                .lh(1.0),
            f32::INFINITY,
        );
        let gsz = gs.size();
        ui.painter().galley(
            pos2(dentro.left(), dentro.top() + alto_nav * 0.5 - gsz.y * 0.5),
            gs,
            lz.pal.texto,
        );
        let items = [
            (self.opciones.idioma.codigo().to_owned(), false),
            ("◐".to_owned(), false),
            (lz.s(T::WebVerTodo).to_owned(), true),
        ];
        let mut anchos = Vec::new();
        for (s, ir) in &items {
            let t = lz.t(
                if *ir { 450 } else { tipografia::NORMAL },
                letra_nav,
                lz.pal.texto,
            );
            let w = c::ancho_texto(ui, s, t) + if *ir { 3.8 * em } else { 2.0 * em };
            anchos.push(w.max(3.6 * em));
        }
        let mut x = dentro.right() - anchos.iter().sum::<f32>() - lz.u(2.0) * 2.0;
        for ((s, ir), w) in items.iter().zip(anchos) {
            let r = rect_de(x, dentro.top(), w, alto_nav);
            let fondo = if *ir { lz.pal.violeta } else { lz.pal.chip };
            ui.painter().add(Shape::convex_polygon(
                paralelogramo(r, 0.85 * em).to_vec(),
                fondo,
                Stroke::NONE,
            ));
            let color = if *ir { Color32::WHITE } else { lz.pal.texto };
            let gg = c::componer(
                ui,
                s,
                lz.t(if *ir { 450 } else { tipografia::NORMAL }, letra_nav, color)
                    .lh(1.0),
                f32::INFINITY,
            );
            let sz = gg.size();
            ui.painter().galley(r.center() - sz * 0.5, gg, color);
            x += w + lz.u(2.0);
        }

        // abajo: AXAR / GALLERY
        let t_axar = clamp_css(64.0, lz.cqw(13.5), 210.0);
        let t_gal = clamp_css(16.0, lz.cqw(2.4), 38.0);
        let ga = c::componer(
            ui,
            "AXAR",
            lz.t(600, t_axar, lz.pal.letras_axar).esp(0.04).lh(0.82),
            f32::INFINITY,
        );
        let gg = c::componer(
            ui,
            "GALLERY",
            lz.t(500, t_gal, lz.pal.acento).esp(0.7).lh(0.82),
            f32::INFINITY,
        );
        let alto_axar = ga.size().y + lz.u(10.0) + gg.size().y;
        let ya = dentro.bottom() - alto_axar;
        // letter-spacing añade espacio tras la última letra: se compensa como el padding-left 0.7em
        let sa = ga.size();
        ui.painter().galley(
            pos2(dentro.center().x - (sa.x - 0.04 * lz.u(t_axar)) * 0.5, ya),
            ga,
            lz.pal.letras_axar,
        );
        let sg = gg.size();
        ui.painter().galley(
            pos2(
                dentro.center().x - (sg.x - 0.7 * lz.u(t_gal)) * 0.5 + 0.35 * lz.u(t_gal),
                ya + sa.y + lz.u(10.0),
            ),
            gg,
            lz.pal.acento,
        );

        // paneles
        let gap = pad;
        let caja = Rect::from_min_max(
            pos2(dentro.left(), dentro.top() + alto_nav + gap),
            pos2(dentro.right(), ya - gap),
        );
        self.paneles(ui, lz, caja, &g);
        y += alto_hero;

        // --- fichas (editor, sin escalar) -------------------------------------------------------
        y += self.fichas(ui, lz, y, &g);
        y
    }

    fn paneles(&mut self, ui: &mut Ui, lz: &Lz, caja: Rect, g: &crate::modelo::VistaGaleria) {
        let tel = lz.tel();
        let activo = self.opciones.panel_activo;
        let crece_activo = if tel { 3.2 } else { 3.4 };
        let crec: Vec<f32> = (0..4)
            .map(|i| {
                self.anim.valor(
                    Id::unique(("panel", i)),
                    if i == activo { crece_activo } else { 1.0 },
                    tiempos::PANELES,
                )
            })
            .collect();
        let (s, eje) = if tel {
            (0.05 * caja.width(), caja.height())
        } else {
            (
                (0.34 * caja.height()).min(0.09 * caja.width()),
                caja.width(),
            )
        };
        let solape = lz.u(if tel { 8.0 } else { 10.0 }) - s;
        let reparto = reparto_paneles(eje, &crec, solape);
        let puntero = ui.input(|i| i.pointer.hover_pos());
        let clic = ui.input(|i| i.pointer.primary_clicked());
        let contiene_puntero = ui.rect_contains_pointer(caja);
        let piezas_reales = !g.piezas.is_empty();
        let mut nuevo_activo = None;
        let mut elegir = None;
        for (i, (ini, largo)) in reparto.iter().enumerate() {
            let r = if tel {
                rect_de(caja.left(), caja.top() + ini, caja.width(), *largo)
            } else {
                rect_de(caja.left() + ini, caja.top(), *largo, caja.height())
            };
            let poli = if tel {
                paralelogramo_vertical(r, s)
            } else {
                paralelogramo(r, s)
            };
            let es_activo = i == activo;
            // imagen: borrador para este panel > regla de la galería
            let borrador = self
                .borradores_vivos(|b| b.destino == Destino::Portada { panel: i })
                .pop();
            let id_img = borrador
                .as_ref()
                .map(id_borrador)
                .or_else(|| fuente_panel(g, i).map(|(img, _)| img.id.clone()));
            ui.painter().add(Shape::convex_polygon(
                poli.to_vec(),
                lz.pal.chip,
                Stroke::NONE,
            ));
            let gris = self.anim.valor(
                Id::unique(("panel-gris", i)),
                if es_activo { 0.0 } else { 1.0 },
                tiempos::FILTRO,
            );
            let brillo_inactivo = if tel { 0.55 } else { lz.pal.brillo_inactivo };
            let brillo = 1.0 + (brillo_inactivo - 1.0) * gris;
            let mut hay_imagen = false;
            if let Some(id) = &id_img {
                let b8 = (brillo * 255.0).round() as u8;
                hay_imagen = self.imagen(
                    ui,
                    lz,
                    r,
                    id,
                    Some(&poli),
                    (0.5, 0.5),
                    Color32::from_gray(b8),
                );
                if hay_imagen && gris > 0.001 {
                    if let Some(t) = self
                        .texturas
                        .get(id)
                        .and_then(|t| t.gris.as_ref().map(|g| (g.id(), t.ancho, t.alto)))
                    {
                        let uv = crate::geometria::uv_cover(
                            (r.width(), r.height()),
                            (t.1 as f32, t.2 as f32),
                            (0.5, 0.5),
                        );
                        let uv_de = |p: egui::Pos2| {
                            pos2(
                                uv.min.x + (p.x - r.left()) / r.width() * uv.width(),
                                uv.min.y + (p.y - r.top()) / r.height() * uv.height(),
                            )
                        };
                        let a = gris;
                        let tinte = Color32::from_rgba_premultiplied(
                            (brillo * a * 255.0) as u8,
                            (brillo * a * 255.0) as u8,
                            (brillo * a * 255.0) as u8,
                            (a * 255.0) as u8,
                        );
                        ui.painter().add(crate::geometria::malla_convexa(
                            &poli,
                            Some(t.0),
                            uv_de,
                            |_| tinte,
                            lz.px,
                        ));
                    }
                }
            }
            if !hay_imagen {
                // panel vacío: rayas a -62° y «+ Soltar imagen o elegir» si está activo
                c::rayado(ui, &poli, con_alfa(lz.pal.acento, 0.10), lz.k);
                if !(tel && !es_activo) {
                    let signo = c::componer(
                        ui,
                        "+",
                        lz.t(200, 1.8 * 16.0, lz.pal.acento).lh(1.0),
                        f32::INFINITY,
                    );
                    let ancho_txt = (r.width() - 2.0 * s).max(lz.u(60.0));
                    let txt = if es_activo {
                        Some(c::componer(
                            ui,
                            T::SoltarOElegir.en(Idioma::Es),
                            lz.t(tipografia::NORMAL, 0.95 * 16.0, lz.pal.texto).lh(1.45),
                            ancho_txt,
                        ))
                    } else {
                        None
                    };
                    let h = signo.size().y
                        + txt.as_ref().map(|t| t.size().y + lz.u(6.0)).unwrap_or(0.0);
                    let mut yy = r.center().y - h * 0.5;
                    let ss = signo.size();
                    ui.painter()
                        .galley(pos2(r.center().x - ss.x * 0.5, yy), signo, lz.pal.acento);
                    yy += ss.y + lz.u(6.0);
                    if let Some(t) = txt {
                        let ts = t.size();
                        ui.painter().with_clip_rect(r).galley(
                            pos2(r.center().x - ts.x * 0.5, yy),
                            t,
                            lz.pal.texto,
                        );
                    }
                }
            }
            // ::after
            if tel {
                degradado(
                    ui,
                    &poli,
                    false,
                    r.left(),
                    r.left() + r.width() * 0.6,
                    hex("#0d0b12b3"),
                    Color32::TRANSPARENT,
                    lz.px,
                );
            } else {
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
            }
            if borrador.is_some() {
                c::sello(
                    ui,
                    pos2(r.right() - s - 8.0, r.top() + 12.0),
                    false,
                    T::SelloBorrador.en(Idioma::Es),
                    true,
                );
            }
            // rótulo: tipo + número de piezas
            let tipo = Tipo::TODOS[i];
            let total = if piezas_reales {
                g.piezas.iter().filter(|p| p.tipo == tipo).count()
            } else {
                3
            };
            let (op, desp) = if tel {
                (1.0, 0.0)
            } else {
                let o = self.anim.valor_con_retardo(
                    Id::unique(("rotulo-op", i)),
                    if es_activo { 1.0 } else { 0.0 },
                    tiempos::ROTULO_OPACIDAD,
                    if es_activo {
                        tiempos::ROTULO_RETARDO
                    } else {
                        0.0
                    },
                );
                let d = self.anim.valor_con_retardo(
                    Id::unique(("rotulo-y", i)),
                    if es_activo { 0.0 } else { 24.0 },
                    tiempos::ROTULO_DESPLAZAMIENTO,
                    if es_activo {
                        tiempos::ROTULO_RETARDO
                    } else {
                        0.0
                    },
                );
                (o, lz.u(d))
            };
            if op > 0.001 {
                let (t_fuerte, t_sub) = if tel {
                    (clamp_css(17.6, 0.05 * caja.width() / lz.k, 38.4), 14.4)
                } else {
                    (
                        clamp_css(24.0, 0.034 * caja.width() / lz.k, 88.0),
                        clamp_css(14.4, 0.008 * caja.width() / lz.k, 24.0),
                    )
                };
                let gf = c::componer(
                    ui,
                    lz.s(tipo.texto()),
                    lz.t(450, t_fuerte, lz.pal.papel).lh(1.1),
                    f32::INFINITY,
                );
                let mostrar_sub = !tel || es_activo;
                let gsub = c::componer(
                    ui,
                    &lz.piezas(total),
                    lz.t(tipografia::NORMAL, t_sub, hex("#ffffffb3")),
                    f32::INFINITY,
                );
                let h = gf.size().y + if mostrar_sub { gsub.size().y } else { 0.0 };
                let (x, fondo) = if tel {
                    (r.left() + lz.u(16.0), r.bottom() - s - lz.u(6.0))
                } else {
                    (r.left() + s * 0.35 + lz.u(12.0), r.bottom() - lz.u(18.0))
                };
                let yy = fondo - h + desp;
                let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                let alfa = |c: Color32| c.gamma_multiply(op);
                let hf = gf.size().y;
                p.galley(pos2(x, yy), gf, alfa(lz.pal.papel));
                if mostrar_sub {
                    p.galley(pos2(x, yy + hf), gsub, alfa(hex("#ffffffb3")));
                }
            }
            // ratón: pointerenter activa; clic en el activo abre la subida
            if let Some(p) = puntero {
                if contiene_puntero && dentro_convexo(&poli, p) {
                    if !es_activo {
                        nuevo_activo = Some(i);
                    } else if clic {
                        elegir = Some(i);
                    }
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
            self.zona(r, Destino::Portada { panel: i });
        }
        if let Some(i) = nuevo_activo {
            self.opciones.panel_activo = i;
        }
        if let Some(i) = elegir {
            let ctx = ui.ctx().clone();
            self.elegir_archivos(&ctx, Destino::Portada { panel: i });
        }
    }

    /// Fichas de los cuatro paneles (`.v-fichas-hueco`). Devuelve su alto.
    fn fichas(&mut self, ui: &mut Ui, lz: &Lz, y: f32, g: &crate::modelo::VistaGaleria) -> f32 {
        let es = Idioma::Es;
        let cols = if lz.tel() { 2 } else { 4 };
        let w_col = lz.w() / cols as f32;
        let fondo = ui.painter().add(Shape::Noop);
        let mut alto_fila = [0.0f32; 2];
        let mut cajas = Vec::new();
        let mut accion = None;
        let mut activar = None;
        for i in 0..4 {
            let (col, fila) = (i % cols, i / cols);
            let x = lz.izq() + col as f32 * w_col;
            let y_f = y + if fila == 1 { alto_fila[0] } else { 0.0 };
            let tipo = Tipo::TODOS[i];
            let borrador = self
                .borradores_vivos(|b| b.destino == Destino::Portada { panel: i })
                .pop();
            let del_hueco = g.portada.iter().find(|p| p.orden == i).cloned();
            let origen = if borrador.is_some() {
                T::OrigenBorrador.en(es).to_owned()
            } else {
                match fuente_panel(g, i) {
                    Some((_, OrigenPanel::Subida)) => T::OrigenSubida.en(es).to_owned(),
                    Some((_, OrigenPanel::OtraSubida(o))) => {
                        T::OrigenOtra.con(es, &[("t", Tipo::TODOS[o].texto().en(es))])
                    }
                    Some((_, OrigenPanel::Pieza(t))) => T::OrigenPieza.con(es, &[("t", &t)]),
                    None => T::OrigenVacio.en(es).to_owned(),
                }
            };
            let mut yy = y_f + 12.0;
            let x_txt = x + 14.0;
            let ancho = w_col - 28.0;
            // «Panel N» + tipo
            let gn = c::componer(
                ui,
                &T::PanelN.con(es, &[("n", &(i + 1).to_string())]),
                Txt::new(450, 0.85 * medidas::REM, lz.pal.acento).esp(0.06),
                f32::INFINITY,
            );
            let gt = c::componer(
                ui,
                tipo.texto().en(es),
                Txt::new(450, medidas::REM, marco::TEXTO),
                f32::INFINITY,
            );
            let base = yy + gt.size().y;
            let wn = gn.size().x;
            ui.painter()
                .galley(pos2(x_txt, base - gn.size().y - 1.0), gn, lz.pal.acento);
            let ht = gt.size().y;
            ui.painter()
                .galley(pos2(x_txt + wn + 8.0, yy), gt, marco::TEXTO);
            yy += ht + 6.0;
            let r = c::texto(
                ui,
                pos2(x_txt, yy),
                &origen,
                Txt::new(
                    tipografia::NORMAL,
                    0.85 * medidas::REM,
                    marco::ETIQUETA_AYUDA,
                ),
                ancho,
            );
            yy = r.bottom() + 6.0;
            // botones
            let mut flujo = Flujo::new(pos2(x_txt, yy), ancho, 2.0, 4.0);
            let mut botones: Vec<(String, Estilo, String, Accion)> = vec![(
                if del_hueco.is_some() {
                    T::CambiarImagen.en(es)
                } else {
                    T::SoltarOElegir.en(es)
                }
                .to_owned(),
                Estilo::Chip,
                format!(
                    "{} del panel {} de la portada",
                    if del_hueco.is_some() {
                        "Cambiar la imagen"
                    } else {
                        "Poner imagen"
                    },
                    tipo.texto().en(es)
                ),
                Accion::Elegir(Destino::Portada { panel: i }),
            )];
            if let Some(p) = &del_hueco {
                botones.push((
                    T::Editar.en(es).into(),
                    Estilo::Chip,
                    format!("Editar la imagen del panel {}", tipo.texto().en(es)),
                    Accion::Editar(Objetivo::Portada(p.id.clone())),
                ));
                botones.push((
                    T::Quitar.en(es).into(),
                    Estilo::ChipPeligro,
                    format!("Quitar la imagen del panel {}", tipo.texto().en(es)),
                    Accion::Confirmar(
                        Objetivo::Portada(p.id.clone()),
                        format!("la imagen del panel {}", tipo.texto().en(es)),
                    ),
                ));
            }
            let mut foco_aqui = false;
            for (j, (texto, estilo, etiqueta, acc)) in botones.into_iter().enumerate() {
                let ch = Chip::new(&texto, estilo, Tam::Lienzo).etiqueta(etiqueta);
                let rc = flujo.colocar(ch.tamano(ui));
                let resp = ch.pintar(
                    ui,
                    &mut self.anim,
                    Id::unique(("ficha", i, j)),
                    rc,
                    marco::TEXTO,
                );
                if resp.has_focus() {
                    foco_aqui = true;
                }
                if resp.clicked() {
                    accion = Some(acc);
                }
            }
            let alto = flujo.fin() - y_f + 14.0;
            alto_fila[fila] = alto_fila[fila].max(alto);
            let caja = Rect::from_min_size(pos2(x, y_f), vec2(w_col, alto));
            cajas.push((i, col, fila, x));
            // pasar el ratón o enfocar una ficha despliega su panel
            if ui.rect_contains_pointer(caja) || foco_aqui {
                activar = Some(i);
            }
            self.zona(caja, Destino::Portada { panel: i });
        }
        let alto = alto_fila[0] + if cols == 2 { alto_fila[1] } else { 0.0 };
        let r = Rect::from_min_size(pos2(lz.izq(), y), vec2(lz.w(), alto));
        ui.painter()
            .set(fondo, Shape::rect_filled(r, 0.0, marco::FICHAS));
        ui.painter().hline(
            r.x_range(),
            r.top() + 0.5,
            Stroke::new(1.0, marco::FICHAS_LINEA),
        );
        for (i, col, fila, x) in cajas {
            if col > 0 {
                let y_f = y + if fila == 1 { alto_fila[0] } else { 0.0 };
                ui.painter().vline(
                    x,
                    y_f..=y_f + alto_fila[fila],
                    Stroke::new(1.0, marco::FICHAS_LINEA),
                );
            }
            if fila == 1 && col == 0 && i == 2 {
                ui.painter().hline(
                    r.x_range(),
                    y + alto_fila[0],
                    Stroke::new(1.0, marco::FICHAS_LINEA),
                );
            }
        }
        if let Some(i) = activar {
            self.opciones.panel_activo = i;
        }
        if let Some(a) = accion {
            let ctx = ui.ctx().clone();
            self.ejecutar(&ctx, a);
        }
        alto
    }
}
