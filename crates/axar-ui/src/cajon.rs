//! Cajón lateral de subida (500 px): zona de soltar real, cola de borradores con el
//! informe de compresión, campos (texto alternativo ES/EN obligatorio) y publicación.

use eframe::egui::{self, pos2, vec2, Color32, Id, Rect, Stroke, Ui};

use crate::app::{AxarApp, Borrador, EstadoBorrador};
use crate::componentes::{self as c, Chip, Estilo, Tam, Txt};
use crate::i18n::{decimal, tamano, Idioma, T};
use crate::modelo::{Destino, Orden, Tipo};
use crate::tema::{hex, marco, medidas};
use crate::tipografia;

const PAD: f32 = 20.0;

impl AxarApp {
    pub(crate) fn cajon(&mut self, ui: &mut Ui, r: Rect) {
        let es = Idioma::Es;
        // sombra: box-shadow -20px 0 60px #00000066 (aproximada con un degradado)
        let sombra = Rect::from_min_max(pos2(r.left() - 50.0, r.top()), pos2(r.left(), r.bottom()));
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(sombra.left_top(), Color32::TRANSPARENT);
        mesh.colored_vertex(sombra.right_top(), hex("#00000055"));
        mesh.colored_vertex(sombra.right_bottom(), hex("#00000055"));
        mesh.colored_vertex(sombra.left_bottom(), Color32::TRANSPARENT);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().add(mesh);
        ui.painter().rect_filled(r, 0.0, marco::CAJON);
        ui.painter()
            .vline(r.left(), r.y_range(), Stroke::new(1.0, marco::LINEA));
        // el cajón tapa lo que hay debajo
        let _ = ui.interact(r, Id::unique("cajon-fondo"), egui::Sense::click());

        // --- cabecera --------------------------------------------------------------------
        let x = r.left() + PAD;
        let ancho = r.width() - 2.0 * PAD;
        let g = c::componer(
            ui,
            T::SubirImagenes.en(es),
            Txt::new(450, 1.25 * medidas::REM, marco::TEXTO).lh(1.3),
            f32::INFINITY,
        );
        let h1 = g.size().y;
        ui.painter()
            .galley(pos2(x, r.top() + 18.0), g, marco::TEXTO);
        let destino = self
            .cajon_destino
            .as_ref()
            .map(|d| self.texto_destino(d))
            .unwrap_or_default();
        let ts = Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::SUAVE);
        let ta = Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::ACENTO);
        let d = format!("{} ", T::Destino.en(es));
        let gd = c::componer_tramos(ui, &[(&d, ts), (&destino, ta)], ancho - 90.0);
        let hd = gd.size().y;
        ui.painter()
            .galley(pos2(x, r.top() + 18.0 + h1), gd, marco::SUAVE);
        let cerrar = Chip::new(T::Cerrar.en(es), Estilo::Chip, Tam::Pequeno)
            .etiqueta("Cerrar el cajón de subida");
        let tc = cerrar.tamano(ui);
        let rc = Rect::from_min_size(pos2(r.right() - PAD - tc.x, r.top() + 16.0), tc);
        if cerrar
            .pintar(
                ui,
                &mut self.anim,
                Id::unique("cajon-cerrar"),
                rc,
                marco::TEXTO,
            )
            .clicked()
            || (self.cajon_abierto
                && self.dialogo.is_none()
                && ui.input(|i| i.key_pressed(egui::Key::Escape)))
        {
            self.cerrar_cajon();
        }
        let y_cab = r.top() + 18.0 + h1 + hd + 12.0;
        ui.painter()
            .hline(r.x_range(), y_cab, Stroke::new(1.0, marco::LINEA));

        // --- pie -----------------------------------------------------------------------------
        let listas: Vec<u64> = self
            .borradores
            .iter()
            .filter(|b| {
                b.estado == EstadoBorrador::Listo && b.datos.publicable(b.necesita_titulo())
            })
            .map(|b| b.id)
            .collect();
        let boton = Chip::new(T::PublicarListas.en(es), Estilo::Boton, Tam::Normal)
            .habilitado(!listas.is_empty());
        let tb = boton.tamano(ui);
        let alto_pie = tb.y + 24.0;
        let y_pie = r.bottom() - alto_pie;
        ui.painter()
            .hline(r.x_range(), y_pie, Stroke::new(1.0, marco::LINEA));
        let rb = Rect::from_min_size(pos2(r.right() - PAD - tb.x, y_pie + 12.0), tb);
        if boton
            .pintar(
                ui,
                &mut self.anim,
                Id::unique("publicar-listas"),
                rb,
                Color32::WHITE,
            )
            .clicked()
        {
            for id in listas {
                self.publicar(id);
            }
        }

        // --- cuerpo con scroll -------------------------------------------------------------
        let cuerpo = Rect::from_min_max(pos2(r.left() + 1.0, y_cab + 1.0), pos2(r.right(), y_pie));
        let mut hijo = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(cuerpo)
                .id_salt("cajon-cuerpo"),
        );
        hijo.set_clip_rect(cuerpo);
        // La rueda y los gestos del panel táctil se aplican a mano sobre el cajón: así se puede
        // bajar siempre hasta el texto en inglés, aunque haya varias imágenes en la cola.
        let dy = if ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| cuerpo.contains(p)) {
            ui.input(|i| i.smooth_scroll_delta.y)
        } else {
            0.0
        };
        let mut area = egui::ScrollArea::vertical()
            .id_salt("scroll-cajon")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible);
        if dy != 0.0 {
            area = area.vertical_scroll_offset((self.cajon_scroll - dy).max(0.0));
        }
        let salida = area.show(&mut hijo, |ui| {
                let mut y = ui.max_rect().top() + 16.0;
                // zona de soltar
                let hay = !self.borradores.is_empty();
                let rz = Rect::from_min_size(pos2(x, y), vec2(ancho, 96.0));
                let id = Id::unique("suelta");
                let resp = ui.interact(rz, id, egui::Sense::click());
                let encima = resp.hovered() || self.arrastrando;
                if encima {
                    ui.painter().rect_filled(rz, 0.0, marco::CHIP);
                }
                c::discontinuo(
                    ui,
                    rz,
                    if encima {
                        marco::ACENTO
                    } else {
                        marco::SUELTA_BORDE
                    },
                    1.0,
                );
                let g1 = c::componer(
                    ui,
                    if hay {
                        T::SueltaMas.en(es)
                    } else {
                        T::SueltaAqui.en(es)
                    },
                    Txt::new(450, medidas::REM, marco::TEXTO),
                    ancho - 32.0,
                );
                let g2 = c::componer(
                    ui,
                    T::SueltaFormatos.en(es),
                    Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE),
                    ancho - 32.0,
                );
                let (s1, s2) = (g1.size(), g2.size());
                let yy = rz.center().y - (s1.y + 4.0 + s2.y) * 0.5;
                ui.painter()
                    .galley(pos2(rz.center().x - s1.x * 0.5, yy), g1, marco::TEXTO);
                ui.painter().galley(
                    pos2(rz.center().x - s2.x * 0.5, yy + s1.y + 4.0),
                    g2,
                    marco::SUAVE,
                );
                c::foco(ui, &resp);
                resp.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        "Elegir imágenes para subir",
                    )
                });
                if let Some(d) = self.cajon_destino.clone() {
                    self.zona(rz, d.clone());
                    if resp.clicked() {
                        let ctx = ui.ctx().clone();
                        self.elegir_archivos(&ctx, d);
                    }
                }
                y = rz.bottom() + 12.0;
                let ra = c::texto(
                    ui,
                    pos2(x, y),
                    T::AyudaCajon.en(es),
                    Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::SUAVE),
                    ancho,
                );
                y = ra.bottom() + 12.0;
                if !hay {
                    let rv = c::texto(
                        ui,
                        pos2(x, y),
                        T::CajonVacio.en(es),
                        Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::SUAVE),
                        ancho,
                    );
                    y = rv.bottom() + 12.0;
                }
                let ids: Vec<u64> = self.borradores.iter().map(|b| b.id).collect();
                for id in ids {
                    y = self.tarjeta_borrador(ui, id, pos2(x, y), ancho) + 14.0;
                }
                let usado = y - ui.max_rect().top() + 48.0;
                ui.allocate_space(vec2(ui.available_width(), usado));
            });
        self.cajon_scroll = salida.state.offset().y;
    }

    pub(crate) fn publicar(&mut self, id: u64) {
        if let Some(b) = self.borradores.iter_mut().find(|b| b.id == id) {
            if b.estado == EstadoBorrador::Listo && b.datos.publicable(b.necesita_titulo()) {
                b.estado = EstadoBorrador::Publicando;
                b.error = None;
                let datos = b.datos.clone();
                self.enviar(Orden::Publicar {
                    borrador: id,
                    datos,
                });
            }
        }
    }

    /// Una tarjeta de la cola. Devuelve dónde termina.
    fn tarjeta_borrador(&mut self, ui: &mut Ui, id: u64, origen: egui::Pos2, ancho: f32) -> f32 {
        let es = Idioma::Es;
        let Some(b) = self.borradores.iter().find(|b| b.id == id).cloned() else {
            return origen.y;
        };
        let fondo = ui.painter().add(egui::Shape::Noop);
        let x = origen.x + 14.0;
        let w = ancho - 28.0;
        let mut y = origen.y + 14.0;
        let publicada = b.estado == EstadoBorrador::Publicado;
        let mut hijo = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(ui.max_rect())
                .id_salt(("tarjeta", id)),
        );
        hijo.set_clip_rect(ui.clip_rect());
        if publicada {
            hijo.multiply_opacity(0.6);
        }
        let ui = &mut hijo;

        // arriba: vista 150 px + informe
        let w_vista = if w < 380.0 { w } else { 150.0 };
        let rv = Rect::from_min_size(pos2(x, y), vec2(w_vista, w_vista * 0.75));
        ui.painter().rect_filled(rv, 0.0, marco::CHIP);
        let x_inf = if w < 380.0 { x } else { x + 150.0 + 14.0 };
        let w_inf = if w < 380.0 { w } else { w - 164.0 };
        let mut y_inf = if w < 380.0 { rv.bottom() + 12.0 } else { y };
        match (&b.vista, &b.informe) {
            (Some(v), Some(inf)) => {
                self.imagen_contain(ui, rv, &v.id);
                let antes = tamano(es, inf.bytes_antes);
                let despues = tamano(es, inf.bytes_despues);
                let ahorro =
                    (inf.bytes_despues as f64 / inf.bytes_antes.max(1) as f64 - 1.0) * 100.0;
                let ahorro_s = format!(
                    "  {}{} %",
                    if ahorro < 0.0 { "−" } else { "+" },
                    decimal(es, ahorro.abs(), 1)
                );
                let tc = Txt::new(450, 1.15 * medidas::REM, marco::TEXTO).lh(1.2);
                let tb = Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::BIEN).lh(1.2);
                let s = format!("{antes} → {despues}");
                let g = c::componer_tramos(ui, &[(&s, tc), (&ahorro_s, tb)], w_inf);
                let h = g.size().y;
                ui.painter().galley(pos2(x_inf, y_inf), g, marco::TEXTO);
                y_inf += h + 8.0;
                let ssim = match (inf.ssim, inf.ssim_peor_zona) {
                    (Some(s), Some(p)) => format!(
                        "{} · {} {}",
                        decimal(es, s, 4),
                        T::PeorZona.en(es),
                        decimal(es, p, 3)
                    ),
                    (Some(s), None) => decimal(es, s, 4),
                    _ => "— (sin recodificar)".to_owned(),
                };
                let psnr = match (inf.psnr, inf.ssim) {
                    (Some(p), _) => format!("{} dB", decimal(es, p, 1)),
                    (None, Some(_)) => "∞ (idéntica)".to_owned(),
                    (None, None) => "—".to_owned(),
                };
                let filas = [
                    (T::Formato.en(es).to_owned(), inf.formato.clone()),
                    (
                        T::Medidas.en(es).to_owned(),
                        format!("{} × {} px", inf.ancho, inf.alto),
                    ),
                    (T::Ssim.en(es).to_owned(), ssim),
                    (T::Psnr.en(es).to_owned(), psnr),
                ];
                let tdt = Txt::new(tipografia::NORMAL, 0.86 * medidas::REM, marco::SUAVE);
                let tdd = Txt::new(tipografia::NORMAL, 0.86 * medidas::REM, marco::TEXTO);
                let w_dt = filas
                    .iter()
                    .map(|(a, _)| c::ancho_texto(ui, a, tdt))
                    .fold(0.0, f32::max)
                    + 12.0;
                for (dt, dd) in filas {
                    c::texto(ui, pos2(x_inf, y_inf), &dt, tdt, f32::INFINITY);
                    let r = c::texto(ui, pos2(x_inf + w_dt, y_inf), &dd, tdd, w_inf - w_dt);
                    y_inf = r.bottom() + 2.0;
                }
                y_inf += 6.0;
                let veredicto = format!(
                    "{} ({} s)",
                    inf.veredicto,
                    decimal(es, inf.milisegundos as f64 / 1000.0, 1)
                );
                let rv2 = c::texto(
                    ui,
                    pos2(x_inf + 12.0, y_inf),
                    &veredicto,
                    Txt::new(tipografia::NORMAL, 0.86 * medidas::REM, marco::SUAVE),
                    w_inf - 12.0,
                );
                ui.painter()
                    .vline(x_inf + 1.0, rv2.y_range(), Stroke::new(2.0, marco::VIOLETA));
                y_inf = rv2.bottom() + 8.0;
                let t = format!(
                    "{} {}",
                    if b.intentos_abiertos { "▼" } else { "▶" },
                    T::VerIntentos.con(es, &[("n", &inf.intentos.to_string())])
                );
                let g = c::componer(
                    ui,
                    &t,
                    Txt::new(tipografia::NORMAL, 0.86 * medidas::REM, marco::SUAVE),
                    w_inf,
                );
                let rr = Rect::from_min_size(pos2(x_inf, y_inf), g.size());
                let resp = ui.interact(rr, Id::unique(("intentos", id)), egui::Sense::click());
                ui.painter().galley(
                    rr.min,
                    g,
                    if resp.hovered() {
                        marco::TEXTO
                    } else {
                        marco::SUAVE
                    },
                );
                c::foco(ui, &resp);
                let ab = b.intentos_abiertos;
                resp.widget_info(move || {
                    egui::WidgetInfo::selected(
                        egui::Role::Button,
                        true,
                        ab,
                        "Ver los intentos de compresión",
                    )
                });
                if resp.clicked() {
                    if let Some(bb) = self.borradores.iter_mut().find(|bb| bb.id == id) {
                        bb.intentos_abiertos = !bb.intentos_abiertos;
                    }
                }
                y_inf = rr.bottom() + 4.0;
                if b.intentos_abiertos {
                    // tabla real de candidatos: formato y calidad · peso · SSIM (peor zona) · PSNR · pasa
                    let tt = Txt::new(tipografia::NORMAL, 0.78 * medidas::REM, marco::SUAVE);
                    let cols = [0.0, 0.34, 0.54, 0.84];
                    let cab = ["Candidato", "Peso", "SSIM (peor zona)", "PSNR"];
                    for (k, s) in cab.iter().enumerate() {
                        c::texto(ui, pos2(x_inf + w_inf * cols[k], y_inf), s, tt, w_inf * 0.3);
                    }
                    y_inf += 16.0;
                    ui.painter().hline(
                        x_inf..=x_inf + w_inf,
                        y_inf - 2.0,
                        Stroke::new(1.0, marco::LINEA),
                    );
                    for cand in &inf.candidatos {
                        let color = if cand.pasa {
                            marco::TEXTO
                        } else {
                            marco::SUAVE
                        };
                        let tc = Txt::new(tipografia::NORMAL, 0.78 * medidas::REM, color);
                        let nombre = match cand.calidad {
                            Some(q) => format!("{} {q}", cand.formato),
                            None => cand.formato.clone(),
                        };
                        let ss = match (cand.ssim, cand.ssim_peor_zona) {
                            (Some(s), Some(p)) => {
                                format!("{} ({})", decimal(es, s, 4), decimal(es, p, 3))
                            }
                            (Some(s), None) => decimal(es, s, 4),
                            _ => "—".to_owned(),
                        };
                        let ps = match (cand.psnr, cand.ssim) {
                            (Some(p), _) => decimal(es, p, 1),
                            (None, Some(_)) => "∞".to_owned(),
                            _ => "—".to_owned(),
                        };
                        let marca = if cand.pasa { "✓ " } else { "✗ " };
                        let celdas = [format!("{marca}{nombre}"), tamano(es, cand.bytes), ss, ps];
                        let mut alto: f32 = 0.0;
                        for (k, s) in celdas.iter().enumerate() {
                            let r = c::texto(
                                ui,
                                pos2(x_inf + w_inf * cols[k], y_inf),
                                s,
                                tc,
                                w_inf * (if k == 3 { 0.16 } else { 0.3 }),
                            );
                            alto = alto.max(r.height());
                        }
                        y_inf += alto + 2.0;
                    }
                    y_inf += 4.0;
                }
            }
            _ => {
                if let EstadoBorrador::Fallido(m) = &b.estado {
                    let r = c::texto(
                        ui,
                        pos2(x_inf, y_inf),
                        m,
                        Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::PELIGRO),
                        w_inf,
                    );
                    y_inf = r.bottom() + 6.0;
                } else {
                    let g = c::componer(
                        ui,
                        "…",
                        Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE),
                        f32::INFINITY,
                    );
                    let gs = g.size();
                    ui.painter().galley(rv.center() - gs * 0.5, g, marco::SUAVE);
                    let (fraccion, que) = match &b.progreso {
                        Some((f, t)) => (Some(*f), format!("{} {}", T::Comprimiendo.en(es), t)),
                        None => (None, T::Comprimiendo.en(es).to_owned()),
                    };
                    let r = c::texto(
                        ui,
                        pos2(x_inf, y_inf),
                        &que,
                        Txt::new(tipografia::NORMAL, 0.86 * medidas::REM, marco::SUAVE),
                        w_inf,
                    );
                    y_inf = r.bottom() + 8.0;
                    c::barra_progreso(
                        ui,
                        &mut self.anim,
                        Rect::from_min_size(pos2(x_inf, y_inf), vec2(w_inf, 2.0)),
                        fraccion,
                        marco::ACENTO,
                    );
                    y_inf += 10.0;
                    let ch = Chip::new(T::Cancelar.en(es), Estilo::Chip, Tam::Pequeno)
                        .etiqueta(format!("Cancelar la compresión de {}", b.nombre_archivo));
                    let tc = ch.tamano(ui);
                    if ch
                        .pintar(
                            ui,
                            &mut self.anim,
                            Id::unique(("cancelar", id)),
                            Rect::from_min_size(pos2(x_inf, y_inf), tc),
                            marco::TEXTO,
                        )
                        .clicked()
                    {
                        self.enviar(Orden::CancelarPreparacion { borrador: id });
                    }
                    y_inf += tc.y + 6.0;
                }
            }
        }
        y = y_inf.max(rv.bottom()) + 12.0;
        // pie: archivo y destino
        let r = c::texto(
            ui,
            pos2(x, y),
            &b.nombre_archivo,
            Txt::new(tipografia::NORMAL, 0.8 * medidas::REM, marco::SUAVE),
            w,
        );
        y = r.bottom() + 8.0;
        let r = c::texto(
            ui,
            pos2(x, y),
            &self.texto_destino(&b.destino),
            Txt::new(tipografia::NORMAL, 0.82 * medidas::REM, marco::ACENTO).esp(0.04),
            w,
        );
        y = r.bottom() + 10.0;

        // campos
        let mut datos = b.datos.clone();
        let es_pieza = matches!(b.destino, Destino::Piezas { .. });
        let alto_campo = 42.0;
        let h = c::rotulo_campo(
            ui,
            pos2(x, y),
            if es_pieza {
                T::Titulo.en(es)
            } else {
                T::TituloOpcional.en(es)
            },
            es_pieza,
        );
        y += h + 4.0;
        c::campo(
            ui,
            Id::unique(("titulo", id)),
            Rect::from_min_size(pos2(x, y), vec2(w, alto_campo)),
            &mut datos.titulo,
            false,
            "",
            "Título de la pieza",
            medidas::REM,
        );
        y += alto_campo + 10.0;
        if es_pieza {
            let wm = (w - 10.0) * 0.5;
            let h = c::rotulo_campo(ui, pos2(x, y), T::Autor.en(es), false);
            c::rotulo_campo(ui, pos2(x + wm + 10.0, y), T::Tipo.en(es), false);
            y += h + 4.0;
            let equipo: Vec<(String, String)> = self
                .galeria
                .as_ref()
                .map(|g| {
                    g.equipo
                        .iter()
                        .map(|a| (a.id.clone(), a.nombre.clone()))
                        .collect()
                })
                .unwrap_or_default();
            let nombres: Vec<String> = equipo.iter().map(|(_, n)| n.clone()).collect();
            let elegido = equipo
                .iter()
                .position(|(i, _)| *i == datos.autor)
                .unwrap_or(0);
            if let Some(n) = c::selector(
                ui,
                Id::unique(("autor", id)),
                Rect::from_min_size(pos2(x, y), vec2(wm, alto_campo)),
                &nombres,
                elegido,
                "Autor",
            ) {
                datos.autor = equipo[n].0.clone();
            }
            let tipos: Vec<String> = Tipo::TODOS
                .iter()
                .map(|t| t.texto().en(es).to_owned())
                .collect();
            let et = datos
                .tipo
                .and_then(|t| Tipo::TODOS.iter().position(|x| *x == t))
                .unwrap_or(0);
            if let Some(n) = c::selector(
                ui,
                Id::unique(("tipo", id)),
                Rect::from_min_size(pos2(x + wm + 10.0, y), vec2(wm, alto_campo)),
                &tipos,
                et,
                "Tipo",
            ) {
                datos.tipo = Some(Tipo::TODOS[n]);
            }
            y += alto_campo + 12.0;
            let r = c::casilla(
                ui,
                Id::unique(("destacada", id)),
                pos2(x, y),
                &mut datos.destacada,
                T::SaleEnDestacadas.en(es),
            );
            y = r.rect.bottom() + 10.0;
        }
        let (falta_es, falta_en) = datos.falta_alt();
        for (k, (rot, valor, falta, idioma)) in [
            (T::AltEs, &mut datos.alt_es, falta_es, T::Espanol),
            (T::AltEn, &mut datos.alt_en, falta_en, T::Ingles),
        ]
        .into_iter()
        .enumerate()
        {
            let h = c::rotulo_campo(ui, pos2(x, y), rot.en(es), true);
            y += h + 4.0;
            c::campo(
                ui,
                Id::unique(("alt", id, k)),
                Rect::from_min_size(pos2(x, y), vec2(w, 64.0)),
                valor,
                true,
                "",
                rot.en(es),
                medidas::REM,
            );
            y += 64.0 + 4.0;
            if falta && b.estado == EstadoBorrador::Listo {
                let r = c::texto(
                    ui,
                    pos2(x, y),
                    &T::FaltaAlt.con(es, &[("t", idioma.en(es))]),
                    Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE),
                    w,
                );
                y = r.bottom() + 4.0;
            }
            y += 6.0;
        }
        // error persistente de publicación (no se borra hasta reintentar o descartar)
        if let Some(err) = &b.error {
            let tn = Txt::new(500, 0.9 * medidas::REM, marco::PELIGRO);
            let tt = Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::TEXTO);
            let s = format!("{} ", T::NoSePublico.en(es));
            let g = c::componer_tramos(ui, &[(&s, tn), (err, tt)], w - 24.0);
            let re = Rect::from_min_size(pos2(x, y), vec2(w, g.size().y + 20.0));
            ui.painter().rect_filled(re, 0.0, hex("#ff7a8a14"));
            ui.painter().vline(
                re.left() + 1.5,
                re.y_range(),
                Stroke::new(3.0, marco::PELIGRO),
            );
            ui.painter()
                .galley(pos2(x + 12.0, y + 10.0), g, marco::TEXTO);
            if self.ir_a_error == Some(id) {
                self.ir_a_error = None;
                ui.scroll_to_rect(re.expand(60.0), Some(egui::Align::Center));
            }
            y = re.bottom() + 10.0;
        }
        // acciones
        match &b.estado {
            EstadoBorrador::Publicado => {
                let r = c::texto(
                    ui,
                    pos2(x, y),
                    T::Publicada.en(es),
                    Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::BIEN),
                    w,
                );
                y = r.bottom();
            }
            EstadoBorrador::Publicando => {
                let r = c::texto(
                    ui,
                    pos2(x, y),
                    T::Publicando.en(es),
                    Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::SUAVE),
                    w,
                );
                c::barra_progreso(
                    ui,
                    &mut self.anim,
                    Rect::from_min_size(pos2(x, r.bottom() + 6.0), vec2(w, 2.0)),
                    None,
                    marco::ACENTO,
                );
                y = r.bottom() + 10.0;
            }
            _ => {
                let pub_txt = if b.error.is_some() {
                    T::Reintentar
                } else {
                    T::Publicar
                };
                let puede =
                    b.estado == EstadoBorrador::Listo && datos.publicable(b.necesita_titulo());
                let ch = Chip::new(pub_txt.en(es), Estilo::Boton, Tam::Normal).habilitado(puede).etiqueta(if puede {
                    "Publicar esta imagen".to_owned()
                } else {
                    "Publicar (desactivado: falta el texto alternativo en español y en inglés o el título)".to_owned()
                });
                let t = ch.tamano(ui);
                let r1 = Rect::from_min_size(pos2(x, y), t);
                if ch
                    .pintar(
                        ui,
                        &mut self.anim,
                        Id::unique(("publicar", id)),
                        r1,
                        Color32::WHITE,
                    )
                    .clicked()
                {
                    self.guardar_datos(id, datos.clone());
                    self.publicar(id);
                }
                let ch2 = Chip::new(T::Descartar.en(es), Estilo::Chip, Tam::Normal);
                let t2 = ch2.tamano(ui);
                let r2 = Rect::from_min_size(pos2(r1.right() + 4.0, y), t2);
                if ch2
                    .pintar(
                        ui,
                        &mut self.anim,
                        Id::unique(("descartar", id)),
                        r2,
                        marco::TEXTO,
                    )
                    .clicked()
                {
                    self.enviar(Orden::Descartar { borrador: id });
                    self.borradores.retain(|x| x.id != id);
                    return y;
                }
                y += t.y;
            }
        }
        self.guardar_datos(id, datos);
        y += 14.0;
        let caja = Rect::from_min_max(origen, pos2(origen.x + ancho, y));
        ui.painter()
            .set(fondo, egui::Shape::rect_filled(caja, 0.0, marco::TARJETA));
        ui.painter().rect_stroke(
            caja,
            0.0,
            Stroke::new(1.0, marco::LINEA),
            egui::StrokeKind::Inside,
        );
        y
    }

    fn guardar_datos(&mut self, id: u64, datos: crate::modelo::DatosBorrador) {
        if let Some(b) = self.borradores.iter_mut().find(|b| b.id == id) {
            if b.datos != datos {
                b.datos = datos;
            }
        }
    }
}

#[allow(dead_code)]
fn _usa(_: &Borrador) {}
