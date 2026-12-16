//! Capas flotantes: avisos (los errores se quedan hasta cerrarlos), aviso de
//! actualización arriba a la derecha, y diálogos (confirmar borrado, registro).

use eframe::egui::{self, pos2, vec2, Color32, Id, Order, Rect, Stroke, Ui};

use crate::app::{AxarApp, Dialogo};
use crate::componentes::{self as c, Chip, Estilo, Tam, Txt};
use crate::i18n::{decimal, Idioma, T};
use crate::modelo::{EstadoActualizacion, Gravedad, Orden};
use crate::tema::{marco, medidas};
use crate::tipografia;

fn color_gravedad(g: Gravedad) -> egui::Color32 {
    match g {
        Gravedad::Info => marco::ACENTO,
        Gravedad::Bien => marco::BIEN,
        Gravedad::Error => marco::PELIGRO,
    }
}

/// Caja de aviso: fondo, borde y franja izquierda de color. Sombra aproximada.
fn caja_aviso(ui: &Ui, r: Rect, color: egui::Color32) {
    ui.painter().add(
        egui::epaint::Shadow {
            offset: [0, 12],
            blur: 40,
            spread: 0,
            color: crate::tema::hex("#00000080"),
        }
        .as_shape(r, 0.0),
    );
    ui.painter().rect_filled(r, 0.0, marco::AVISO);
    ui.painter().rect_stroke(
        r,
        0.0,
        Stroke::new(1.0, marco::LINEA),
        egui::StrokeKind::Inside,
    );
    ui.painter().rect_filled(
        Rect::from_min_size(r.min, vec2(3.0, r.height())),
        0.0,
        color,
    );
}

impl AxarApp {
    pub(crate) fn pintar_avisos(&mut self, ctx: &egui::Context, pantalla: Rect, margen: f32) {
        if self.avisos.is_empty() {
            return;
        }
        let ancho = medidas::ANCHO_AVISOS.min(pantalla.width() - 2.0 * margen);
        let es = Idioma::Es;
        let mut cerrar = Vec::new();
        let mut reintentar = Vec::new();
        egui::Area::new(Id::unique("avisos"))
            .order(Order::Foreground)
            .fixed_pos(pantalla.min)
            .interactable(true)
            .show(ctx, |ui| {
                let mut y = pantalla.bottom() - 16.0;
                for a in self.avisos.iter().rev() {
                    let color = color_gravedad(a.gravedad);
                    let tipo = match a.gravedad {
                        Gravedad::Info => T::AvisoTipo,
                        Gravedad::Bien => T::BienTipo,
                        Gravedad::Error => T::ErrorTipo,
                    };
                    // acciones a la derecha
                    let t_acc = Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE);
                    let w_acc = c::ancho_texto(ui, T::Cerrar.en(es), t_acc)
                        + 16.0
                        + if a.reintentar.is_some() {
                            c::ancho_texto(ui, T::Reintentar.en(es), t_acc) + 18.0
                        } else {
                            0.0
                        };
                    let w_txt = ancho - 28.0 - w_acc - 14.0;
                    let gt = c::componer(
                        ui,
                        tipo.en(es),
                        Txt::new(tipografia::NORMAL, 0.72 * medidas::REM, color)
                            .esp(0.08)
                            .mayus(),
                        f32::INFINITY,
                    );
                    let gm = c::componer(
                        ui,
                        &a.texto,
                        Txt::new(tipografia::NORMAL, 0.93 * medidas::REM, marco::TEXTO),
                        w_txt,
                    );
                    let alto = 12.0 + gt.size().y + 2.0 + gm.size().y + 12.0;
                    y -= alto;
                    let r =
                        Rect::from_min_size(pos2(pantalla.left() + margen, y), vec2(ancho, alto));
                    caja_aviso(ui, r, color);
                    let ht = gt.size().y;
                    ui.painter()
                        .galley(pos2(r.left() + 14.0, r.top() + 12.0), gt, color);
                    ui.painter().galley(
                        pos2(r.left() + 14.0, r.top() + 12.0 + ht + 2.0),
                        gm,
                        marco::TEXTO,
                    );
                    let mut x = r.right() - 14.0 - w_acc;
                    if a.reintentar.is_some() {
                        let resp = c::enlace(
                            ui,
                            Id::unique(("aviso-re", a.id)),
                            pos2(x, r.top() + 8.0),
                            T::Reintentar.en(es),
                            true,
                        );
                        if resp.clicked() {
                            reintentar.push(a.id);
                        }
                        x = resp.rect.right() + 2.0;
                    }
                    if c::enlace(
                        ui,
                        Id::unique(("aviso-x", a.id)),
                        pos2(x, r.top() + 8.0),
                        T::Cerrar.en(es),
                        false,
                    )
                    .clicked()
                    {
                        cerrar.push(a.id);
                    }
                    // el aviso tapa lo que hay debajo
                    let _ = ui.interact(r, Id::unique(("aviso-fondo", a.id)), egui::Sense::hover());
                    y -= 8.0;
                }
            });
        for id in reintentar {
            if let Some(a) = self.avisos.iter().find(|a| a.id == id) {
                if let Some(o) = a.reintentar.clone() {
                    if let Orden::Publicar { borrador, .. } = &o {
                        // el borrador vuelve a «publicando»
                        let b = *borrador;
                        if let Some(bb) = self.borradores.iter_mut().find(|x| x.id == b) {
                            bb.estado = crate::app::EstadoBorrador::Publicando;
                            bb.error = None;
                        }
                    }
                    self.enviar(o);
                }
            }
            cerrar.push(id);
        }
        self.avisos.retain(|a| !cerrar.contains(&a.id));
    }

    /// Aviso de actualización integrado, arriba a la derecha (bajo la barra).
    pub(crate) fn aviso_actualizacion(
        &mut self,
        ctx: &egui::Context,
        pantalla: Rect,
        alto_barra: f32,
        margen: f32,
    ) {
        let Some(estado) = self.actualizacion.clone() else {
            return;
        };
        let es = Idioma::Es;
        let ancho = 400.0f32.min(pantalla.width() - 2.0 * margen);
        let derecha = if self.cajon_abierto && pantalla.width() >= 900.0 {
            pantalla.right() - medidas::ANCHO_CAJON - margen
        } else {
            pantalla.right() - margen
        };
        let mut accion: Option<Orden> = None;
        let mut cerrar = false;
        egui::Area::new(Id::unique("actualizacion"))
            .order(Order::Foreground)
            .fixed_pos(pantalla.min)
            .show(ctx, |ui| {
                let x = derecha - ancho;
                let y0 = alto_barra + 12.0;
                let w = ancho - 28.0;
                let (color, cuerpo, progreso, botones): (
                    Color32,
                    Vec<(String, Txt)>,
                    Option<Option<f32>>,
                    Vec<(&str, Estilo, u8)>,
                ) = match &estado {
                    EstadoActualizacion::Disponible {
                        instalada,
                        nueva,
                        notas_es,
                        ..
                    } => (
                        marco::ACENTO,
                        vec![
                            (
                                T::ActDisponible.con(es, &[("n", nueva)]),
                                Txt::new(450, medidas::REM, marco::TEXTO),
                            ),
                            (
                                T::ActInstalada.con(es, &[("n", instalada)]),
                                Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE),
                            ),
                            (
                                format!("{}: {}", T::ActNotas.en(es), notas_es),
                                Txt::new(tipografia::NORMAL, 0.88 * medidas::REM, marco::SUAVE),
                            ),
                        ],
                        None,
                        vec![
                            (T::ActAhora.en(es), Estilo::Boton, 0),
                            (T::ActLuego.en(es), Estilo::Chip, 1),
                        ],
                    ),
                    EstadoActualizacion::Descargando {
                        nueva,
                        hecho,
                        total,
                    } => (
                        marco::ACENTO,
                        vec![
                            (
                                T::ActDescargando.con(es, &[("n", nueva)]),
                                Txt::new(450, medidas::REM, marco::TEXTO),
                            ),
                            (
                                format!(
                                    "{} de {} · {} %",
                                    crate::i18n::tamano(es, *hecho),
                                    crate::i18n::tamano(es, *total),
                                    decimal(es, *hecho as f64 * 100.0 / (*total).max(1) as f64, 0)
                                ),
                                Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE),
                            ),
                        ],
                        Some(Some(*hecho as f32 / (*total).max(1) as f32)),
                        vec![],
                    ),
                    EstadoActualizacion::Verificando { nueva } => (
                        marco::ACENTO,
                        vec![
                            (
                                T::ActDescargando.con(es, &[("n", nueva)]),
                                Txt::new(450, medidas::REM, marco::TEXTO),
                            ),
                            (
                                T::ActVerificando.en(es).to_owned(),
                                Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE),
                            ),
                        ],
                        Some(None),
                        vec![],
                    ),
                    EstadoActualizacion::Instalando { nueva } => (
                        marco::ACENTO,
                        vec![
                            (nueva.to_string(), Txt::new(450, medidas::REM, marco::TEXTO)),
                            (
                                T::ActInstalando.en(es).to_owned(),
                                Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE),
                            ),
                        ],
                        Some(None),
                        vec![],
                    ),
                    EstadoActualizacion::Correcta { version } => (
                        marco::BIEN,
                        vec![(
                            T::ActCorrecta.con(es, &[("n", version)]),
                            Txt::new(tipografia::NORMAL, 0.93 * medidas::REM, marco::TEXTO),
                        )],
                        None,
                        vec![(T::ActCerrar.en(es), Estilo::Chip, 2)],
                    ),
                    EstadoActualizacion::Fallida { instalada, motivo } => (
                        marco::PELIGRO,
                        vec![(
                            T::ActFallida.con(es, &[("t", motivo), ("n", instalada)]),
                            Txt::new(tipografia::NORMAL, 0.93 * medidas::REM, marco::TEXTO),
                        )],
                        None,
                        vec![
                            (T::Reintentar.en(es), Estilo::Boton, 0),
                            (T::ActCerrar.en(es), Estilo::Chip, 2),
                        ],
                    ),
                };
                let gt = c::componer(
                    ui,
                    T::ActTipo.en(es),
                    Txt::new(tipografia::NORMAL, 0.72 * medidas::REM, color)
                        .esp(0.08)
                        .mayus(),
                    f32::INFINITY,
                );
                let gs: Vec<_> = cuerpo
                    .iter()
                    .map(|(s, t)| c::componer(ui, s, *t, w))
                    .collect();
                let mut alto =
                    12.0 + gt.size().y + 4.0 + gs.iter().map(|g| g.size().y + 2.0).sum::<f32>();
                if progreso.is_some() {
                    alto += 12.0;
                }
                if !botones.is_empty() {
                    alto += 12.0 + 32.0;
                }
                alto += 14.0;
                let r = Rect::from_min_size(pos2(x, y0), vec2(ancho, alto));
                caja_aviso(ui, r, color);
                let _ = ui.interact(r, Id::unique("act-fondo"), egui::Sense::hover());
                let mut y = r.top() + 12.0;
                let h = gt.size().y;
                ui.painter().galley(pos2(r.left() + 14.0, y), gt, color);
                y += h + 4.0;
                for g in gs {
                    let h = g.size().y;
                    ui.painter()
                        .galley(pos2(r.left() + 14.0, y), g, marco::TEXTO);
                    y += h + 2.0;
                }
                if let Some(p) = progreso {
                    y += 6.0;
                    c::barra_progreso(
                        ui,
                        &mut self.anim,
                        Rect::from_min_size(pos2(r.left() + 14.0, y), vec2(w, 3.0)),
                        p,
                        marco::ACENTO,
                    );
                    y += 6.0;
                }
                if !botones.is_empty() {
                    y += 12.0;
                    let mut xb = r.left() + 14.0;
                    for (k, (s, estilo, cod)) in botones.into_iter().enumerate() {
                        let ch = Chip::new(s, estilo, Tam::Pequeno);
                        let t = ch.tamano(ui);
                        let rb = Rect::from_min_size(pos2(xb, y), t);
                        if ch
                            .pintar(ui, &mut self.anim, Id::unique(("act", k)), rb, marco::TEXTO)
                            .clicked()
                        {
                            match cod {
                                0 => accion = Some(Orden::ActualizarAhora),
                                1 => accion = Some(Orden::PosponerActualizacion),
                                _ => cerrar = true,
                            }
                        }
                        xb += t.x + 4.0;
                    }
                }
            });
        if let Some(o) = accion {
            if o == Orden::PosponerActualizacion {
                self.actualizacion = None;
            }
            self.enviar(o);
        }
        if cerrar {
            self.actualizacion = None;
        }
    }

    pub(crate) fn pintar_dialogo(&mut self, ctx: &egui::Context) {
        let Some(d) = self.dialogo.clone() else {
            return;
        };
        let es = Idioma::Es;
        let pantalla = ctx.content_rect();
        let mut cerrar = false;
        let mut confirmar = None;
        let mut salir = false;
        let mut exportar = false;
        let mut guardar_hook = false;
        let mut diagnostico = false;
        let ancho = match d {
            Dialogo::Confirmar { .. } | Dialogo::Salir { .. } | Dialogo::CompartirAcceso | Dialogo::WebAutomatica => 560.0f32,
            Dialogo::Registro => 760.0,
        }
        .min(pantalla.width() - 32.0);
        let modal = egui::Modal::new(Id::unique("dialogo")).frame(egui::Frame::NONE).backdrop_color(marco::VELO).show(ctx, |ui| {
            let w = ancho - 48.0;
            let fondo = ui.painter().add(egui::Shape::Noop);
            let (_, r0) = ui.allocate_space(vec2(ancho, 0.0));
            let x = r0.left() + 24.0;
            let mut y = r0.top() + 24.0;
            let titulo = match &d {
                Dialogo::Confirmar { .. } => T::Seguro.en(es),
                Dialogo::Registro => T::RegistroTitulo.en(es),
                Dialogo::Salir { .. } => "¿Cerrar con borradores sin publicar?",
                Dialogo::CompartirAcceso => "Compartir acceso con tu equipo",
                Dialogo::WebAutomatica => "Actualizar la web al publicar",
            };
            let r = c::texto(ui, pos2(x, y), titulo, Txt::new(450, 1.3 * medidas::REM, marco::TEXTO).lh(1.3), w);
            y = r.bottom() + 12.0;
            match &d {
                Dialogo::Confirmar { objetivo, que } => {
                    let r = c::texto(ui, pos2(x, y), &T::ConfirmarBorrar.con(es, &[("t", que)]), Txt::new(tipografia::NORMAL, medidas::REM, marco::SUAVE), w);
                    y = r.bottom() + 20.0;
                    let si = Chip::new(T::BorrarDefinitivamente.en(es), Estilo::Peligro, Tam::Normal);
                    let no = Chip::new(T::Cancelar.en(es), Estilo::Chip, Tam::Normal);
                    let (ts, tn) = (si.tamano(ui), no.tamano(ui));
                    let rs = Rect::from_min_size(pos2(x + w - ts.x, y), ts);
                    let rn = Rect::from_min_size(pos2(rs.left() - 6.0 - tn.x, y), tn);
                    let resp_no = no.pintar(ui, &mut self.anim, Id::unique("dlg-no"), rn, marco::TEXTO);
                    if resp_no.clicked() {
                        cerrar = true;
                    }
                    // el foco empieza en «Cancelar» (lo seguro)
                    if ui.memory(|m| m.focused().is_none()) {
                        resp_no.request_focus();
                    }
                    if si.pintar(ui, &mut self.anim, Id::unique("dlg-si"), rs, Color32::WHITE).clicked() {
                        confirmar = Some(objetivo.clone());
                    }
                    y += ts.y;
                }
                Dialogo::Registro => {
                    let r = c::texto(ui, pos2(x, y), T::RegistroAyuda.en(es), Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::SUAVE), w);
                    y = r.bottom() + 14.0;
                    if self.registro.is_empty() {
                        let r = c::texto(ui, pos2(x, y), T::RegistroVacio.en(es), Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::SUAVE), w);
                        y = r.bottom() + 8.0;
                    }
                    let max_y = y + pantalla.height() * 0.55;
                    for e in self.registro.iter().rev() {
                        if y > max_y {
                            break;
                        }
                        let th = Txt::new(tipografia::NORMAL, 0.8 * medidas::REM, marco::SUAVE);
                        let (tipo, color) = match e.gravedad {
                            Gravedad::Info => (T::AvisoTipo, marco::ACENTO),
                            Gravedad::Bien => (T::BienTipo, marco::BIEN),
                            Gravedad::Error => (T::ErrorTipo, marco::PELIGRO),
                        };
                        let gh = c::componer(ui, &e.hora, th, f32::INFINITY);
                        let gt = c::componer(ui, tipo.en(es), Txt::new(tipografia::NORMAL, 0.72 * medidas::REM, color).esp(0.08).mayus(), f32::INFINITY);
                        let xm = x + gh.size().x + 10.0 + 80.0;
                        let gm = c::componer(ui, &e.texto, Txt::new(tipografia::NORMAL, 0.9 * medidas::REM, marco::TEXTO), x + w - xm);
                        let alto = gm.size().y.max(gh.size().y) + 16.0;
                        ui.painter().galley(pos2(x, y + 8.0 + 2.0), gh, marco::SUAVE);
                        ui.painter().galley(pos2(xm - 80.0, y + 8.0 + 3.0), gt, color);
                        ui.painter().galley(pos2(xm, y + 8.0), gm, marco::TEXTO);
                        y += alto;
                        ui.painter().hline(x..=x + w, y, Stroke::new(1.0, marco::LINEA));
                    }
                    y += 20.0;
                    let ch = Chip::new(T::Cerrar.en(es), Estilo::Chip, Tam::Normal);
                    let t = ch.tamano(ui);
                    if ch.pintar(ui, &mut self.anim, Id::unique("dlg-cerrar"), Rect::from_min_size(pos2(x + w - t.x, y), t), marco::TEXTO).clicked() {
                        cerrar = true;
                    }
                    let cd = Chip::new("Copiar diagnóstico", Estilo::Chip, Tam::Normal)
                        .etiqueta("Copiar al portapapeles un diagnóstico sin claves ni rutas de tu equipo (versión, sistema, renderizador y últimos errores)");
                    let tcd = cd.tamano(ui);
                    if cd.pintar(ui, &mut self.anim, Id::unique("dlg-diag"), Rect::from_min_size(pos2(x, y), tcd), marco::TEXTO).clicked() {
                        diagnostico = true;
                    }
                    y += t.y;
                }
                Dialogo::CompartirAcceso => {
                    let r = c::texto(ui, pos2(x, y), "Se crea un archivo cifrado (.axaraccess) con la dirección y la clave de ImageKit. Elige una contraseña de un solo uso, mándale el archivo a tu colega por un canal y la contraseña por OTRO. Quien tenga el archivo y la contraseña podrá administrar la galería.", Txt::new(tipografia::NORMAL, 0.95 * medidas::REM, marco::SUAVE).lh(1.5), w);
                    y = r.bottom() + 16.0;
                    let h = c::rotulo_campo(ui, pos2(x, y), "Contraseña del archivo (mínimo 8 caracteres)", true);
                    y += h + 4.0;
                    let rc = Rect::from_min_size(pos2(x, y), vec2(w, 38.0));
                    c::campo_oculto(ui, Id::unique("contrasena-compartir"), rc, &mut self.acceso_contrasena, "Una contraseña que no uses en otro sitio", "Contraseña del archivo de acceso", 0.95 * medidas::REM);
                    y += 38.0 + 20.0;
                    let listo = self.acceso_contrasena.chars().count() >= 8;
                    let crear = Chip::new("Crear archivo…", Estilo::Boton, Tam::Normal).habilitado(listo);
                    let no = Chip::new(T::Cancelar.en(es), Estilo::Chip, Tam::Normal);
                    let (ts, tn) = (crear.tamano(ui), no.tamano(ui));
                    let rs = Rect::from_min_size(pos2(x + w - ts.x, y), ts);
                    let rn = Rect::from_min_size(pos2(rs.left() - 6.0 - tn.x, y), tn);
                    if no.pintar(ui, &mut self.anim, Id::unique("dlg-compartir-no"), rn, marco::TEXTO).clicked() {
                        cerrar = true;
                    }
                    if crear.pintar(ui, &mut self.anim, Id::unique("dlg-compartir-si"), rs, marco::TEXTO).clicked() && listo {
                        exportar = true;
                    }
                    y += ts.y;
                }
                Dialogo::WebAutomatica => {
                    let r = c::texto(ui, pos2(x, y), "La web (Astro en Vercel) solo cambia cuando se vuelve a compilar. Pega aquí el Deploy Hook de Vercel (Proyecto → Settings → Git → Deploy Hooks) y la web se actualizará sola cada vez que publiques. Déjalo vacío para desactivarlo. Se guarda cifrado en Windows.", Txt::new(tipografia::NORMAL, 0.95 * medidas::REM, marco::SUAVE).lh(1.5), w);
                    y = r.bottom() + 16.0;
                    let rc = Rect::from_min_size(pos2(x, y), vec2(w, 38.0));
                    c::campo_oculto(ui, Id::unique("hook-web"), rc, &mut self.acceso_hook, "https://api.vercel.com/v1/integrations/deploy/…", "Deploy Hook de Vercel", 0.95 * medidas::REM);
                    y += 38.0 + 20.0;
                    let ok = Chip::new("Guardar", Estilo::Boton, Tam::Normal);
                    let no = Chip::new(T::Cancelar.en(es), Estilo::Chip, Tam::Normal);
                    let (ts, tn) = (ok.tamano(ui), no.tamano(ui));
                    let rs = Rect::from_min_size(pos2(x + w - ts.x, y), ts);
                    let rn = Rect::from_min_size(pos2(rs.left() - 6.0 - tn.x, y), tn);
                    if no.pintar(ui, &mut self.anim, Id::unique("dlg-hook-no"), rn, marco::TEXTO).clicked() {
                        cerrar = true;
                    }
                    if ok.pintar(ui, &mut self.anim, Id::unique("dlg-hook-si"), rs, marco::TEXTO).clicked() {
                        guardar_hook = true;
                    }
                    y += ts.y;
                }
                Dialogo::Salir { pendientes } => {
                    let texto = if *pendientes == 1 {
                        "Queda 1 imagen sin publicar. Los borradores solo viven mientras la aplicación está abierta: si cierras ahora, se pierde.".to_owned()
                    } else {
                        format!("Quedan {pendientes} imágenes sin publicar. Los borradores solo viven mientras la aplicación está abierta: si cierras ahora, se pierden.")
                    };
                    let r = c::texto(ui, pos2(x, y), &texto, Txt::new(tipografia::NORMAL, medidas::REM, marco::SUAVE), w);
                    y = r.bottom() + 20.0;
                    let si = Chip::new("Cerrar sin publicar", Estilo::Peligro, Tam::Normal);
                    let no = Chip::new("Volver", Estilo::Chip, Tam::Normal);
                    let (ts, tn) = (si.tamano(ui), no.tamano(ui));
                    let rs = Rect::from_min_size(pos2(x + w - ts.x, y), ts);
                    let rn = Rect::from_min_size(pos2(rs.left() - 6.0 - tn.x, y), tn);
                    let resp_no = no.pintar(ui, &mut self.anim, Id::unique("dlg-salir-no"), rn, marco::TEXTO);
                    if resp_no.clicked() {
                        cerrar = true;
                    }
                    if ui.memory(|m| m.focused().is_none()) {
                        resp_no.request_focus();
                    }
                    if si.pintar(ui, &mut self.anim, Id::unique("dlg-salir-si"), rs, Color32::WHITE).clicked() {
                        salir = true;
                    }
                    y += ts.y;
                }
            }
            y += 24.0;
            let caja = Rect::from_min_max(r0.min, pos2(r0.left() + ancho, y));
            ui.painter().set(fondo, egui::Shape::rect_filled(caja, 0.0, marco::DIALOGO));
            ui.painter().rect_stroke(caja, 0.0, Stroke::new(1.0, marco::LINEA), egui::StrokeKind::Inside);
            ui.allocate_space(vec2(ancho, y - r0.top()));
        });
        if modal.should_close() {
            cerrar = true;
        }
        if let Some(o) = confirmar {
            self.enviar(Orden::Borrar(o));
            cerrar = true;
        }
        if diagnostico {
            self.enviar(Orden::CopiarDiagnostico);
        }
        if exportar {
            let contrasena = std::mem::take(&mut self.acceso_contrasena);
            self.enviar(Orden::ExportarAcceso { contrasena: crate::modelo::Reservado::nuevo(contrasena) });
            cerrar = true;
        }
        if guardar_hook {
            let hook = std::mem::take(&mut self.acceso_hook);
            self.enviar(Orden::GuardarHook { hook: crate::modelo::Reservado::nuevo(hook) });
            cerrar = true;
        }
        if cerrar && matches!(self.dialogo, Some(Dialogo::CompartirAcceso | Dialogo::WebAutomatica)) {
            zeroize::Zeroize::zeroize(&mut self.acceso_contrasena);
            zeroize::Zeroize::zeroize(&mut self.acceso_hook);
        }
        if salir {
            self.cierre_confirmado = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            cerrar = true;
        }
        if cerrar {
            self.dialogo = None;
        }
    }
}

impl AxarApp {
    /// Pantalla de carga: mientras se sube, cambia u ordena algo, el fondo se atenúa y no se puede
    /// tocar nada; al terminar enseña «Listo» un instante. Las operaciones muy cortas (< 0,3 s) no
    /// parpadean. (egui no desenfoca: se usa un velo opaco que da el mismo efecto de «ocupado».)
    pub(crate) fn pantalla_carga(&mut self, ctx: &egui::Context, pantalla: Rect) {
        let ahora = ctx.input(|i| i.time);
        match self.trabajando.clone() {
            Some(t) => {
                self.carga_texto = t;
                self.carga_desde.get_or_insert(ahora);
                self.listo_hasta = None;
            }
            None => {
                if self.carga_desde.take().is_some() && self.carga_visible {
                    self.listo_hasta = Some(ahora + 1.0);
                }
                self.carga_visible = self.carga_visible && self.listo_hasta.is_some();
            }
        }
        let activa = self.trabajando.is_some() && self.carga_desde.is_some_and(|d| ahora - d > 0.3);
        let listo = self.listo_hasta.is_some_and(|h| ahora < h);
        if !activa && !listo {
            return;
        }
        if activa {
            self.carga_visible = true;
        }
        let aparicion = ctx.animate_bool_with_time(Id::new("carga-aparicion"), true, 0.2);
        let salida = if listo { ((self.listo_hasta.unwrap_or(0.0) - ahora) / 0.35).clamp(0.0, 1.0) as f32 } else { 1.0 };
        let a = aparicion * salida;
        egui::Area::new(Id::new("pantalla-carga"))
            .order(egui::Order::Tooltip)
            .fixed_pos(pantalla.min)
            .interactable(true)
            .show(ctx, |ui| {
                // bloquea clics y teclas sobre lo de debajo
                ui.allocate_rect(pantalla, egui::Sense::click_and_drag());
                let p = ui.painter();
                p.rect_filled(pantalla, 0.0, crate::tema::con_alfa(marco::MARCO, 0.78 * a));
                let c = pantalla.center();
                if activa {
                    let t = ahora as f32;
                    for i in 0..12 {
                        let ang = i as f32 / 12.0 * std::f32::consts::TAU - t * 5.0;
                        let k = 1.0 - i as f32 / 12.0;
                        p.circle_filled(pos2(c.x + ang.cos() * 22.0, c.y - 18.0 + ang.sin() * 22.0), 2.0 + 2.5 * k, crate::tema::con_alfa(marco::ACENTO, k * a));
                    }
                    ui.ctx().request_repaint();
                } else {
                    p.circle_stroke(pos2(c.x, c.y - 18.0), 24.0, Stroke::new(2.5, crate::tema::con_alfa(marco::BIEN, a)));
                    let (x, y) = (c.x, c.y - 18.0);
                    p.line_segment([pos2(x - 10.0, y), pos2(x - 3.0, y + 8.0)], Stroke::new(3.0, crate::tema::con_alfa(marco::BIEN, a)));
                    p.line_segment([pos2(x - 3.0, y + 8.0), pos2(x + 11.0, y - 8.0)], Stroke::new(3.0, crate::tema::con_alfa(marco::BIEN, a)));
                    ui.ctx().request_repaint();
                }
                let texto = if activa { self.carga_texto.clone() } else { "Listo".to_string() };
                let g = c::componer(ui, &texto, Txt::new(450, 1.1 * medidas::REM, crate::tema::con_alfa(marco::TEXTO, a)), 520.0);
                let w = g.size().x;
                ui.painter().galley(pos2(c.x - w * 0.5, c.y + 28.0), g, marco::TEXTO);
            });
        ctx.request_repaint();
    }
}

impl AxarApp {
    /// Pantalla de bienvenida al abrir la app: marca, saludo y una línea que carga. Se queda
    /// hasta que la galería está leída (mínimo ~2 s para que se aprecie) y se desvanece sola.
    pub(crate) fn pantalla_bienvenida(&mut self, ctx: &egui::Context, pantalla: Rect) {
        if self.bienvenida_hecha {
            return;
        }
        let ahora = ctx.input(|i| i.time);
        let t0 = *self.bienvenida_ini.get_or_insert(ahora);
        let t = (ahora - t0) as f32;
        let listo = (self.galeria.is_some() || self.acceso.is_some()) && t >= 2.2 || t > 12.0;
        if listo && self.bienvenida_fin.is_none() {
            self.bienvenida_fin = Some(ahora);
        }
        let alfa = match self.bienvenida_fin {
            Some(f) => 1.0 - ((ahora - f) / 0.6) as f32,
            None => 1.0,
        };
        if alfa <= 0.0 {
            self.bienvenida_hecha = true;
            return;
        }
        let a = alfa.clamp(0.0, 1.0);
        // aparición escalonada: cada elemento entra con su retraso
        let entra = |retraso: f32| ((t - retraso) / 0.6).clamp(0.0, 1.0);
        let suave = |x: f32| x * x * (3.0 - 2.0 * x);
        egui::Area::new(Id::new("bienvenida"))
            .order(egui::Order::Debug)
            .fixed_pos(pantalla.min)
            .interactable(true)
            .show(ctx, |ui| {
                ui.allocate_rect(pantalla, egui::Sense::click_and_drag());
                let p = ui.painter();
                p.rect_filled(pantalla, 0.0, crate::tema::con_alfa(marco::FONDO, a));
                let c = pantalla.center();
                // resplandor suave detrás de la marca
                for i in 0..10 {
                    let r = 40.0 + i as f32 * 26.0;
                    p.circle_filled(pos2(c.x, c.y - 20.0), r, crate::tema::con_alfa(marco::VIOLETA, 0.012 * a * suave(entra(0.0))));
                }
                // marca
                let e1 = suave(entra(0.15));
                let g = c::componer(ui, "AXAR", Txt::new(600, 3.0 * medidas::REM, crate::tema::con_alfa(marco::TEXTO, a * e1)).esp(0.5).lh(1.0), 600.0);
                let w = g.size().x;
                ui.painter().galley(pos2(c.x - w * 0.5, c.y - 48.0 + (1.0 - e1) * 14.0), g, marco::TEXTO);
                // subtítulo
                let e2 = suave(entra(0.5));
                let g = c::componer(ui, "GALLERY DESKTOP", Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, crate::tema::con_alfa(marco::SUAVE, a * e2)).esp(0.36).lh(1.0), 600.0);
                let w = g.size().x;
                ui.painter().galley(pos2(c.x - w * 0.5, c.y + 20.0), g, marco::SUAVE);
                // saludo
                let e3 = suave(entra(0.9));
                let g = c::componer(ui, "Bienvenido", Txt::new(tipografia::NORMAL, 1.0 * medidas::REM, crate::tema::con_alfa(marco::ACENTO, a * e3)).lh(1.0), 600.0);
                let w = g.size().x;
                ui.painter().galley(pos2(c.x - w * 0.5, c.y + 62.0), g, marco::ACENTO);
                // línea que carga: un destello violeta recorre un hilo fino
                let largo = 180.0;
                let y = c.y + 104.0;
                let x0 = c.x - largo * 0.5;
                ui.painter().hline(x0..=x0 + largo, y, Stroke::new(1.5, crate::tema::con_alfa(marco::LINEA, a * e3)));
                let fase = (t * 0.8).fract();
                let (ini, fin) = ((fase * 1.6 - 0.3).clamp(0.0, 1.0), (fase * 1.6).clamp(0.0, 1.0));
                if fin > ini {
                    ui.painter().hline(x0 + largo * ini..=x0 + largo * fin, y, Stroke::new(2.0, crate::tema::con_alfa(marco::ACENTO, a * e3)));
                }
            });
        ctx.request_repaint();
    }
}
