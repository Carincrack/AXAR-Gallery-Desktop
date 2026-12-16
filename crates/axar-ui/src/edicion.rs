//! Ventana «Editar» (título, autor, destacada, nombre y texto alternativo ES/EN) y la
//! pantalla «Configurar acceso» (modo real sin credenciales).

use eframe::egui::{self, pos2, vec2, Color32, Id, Rect, Stroke, Ui};

use crate::app::{AxarApp, ClaseEdicion};
use crate::componentes::{self as c, Chip, Estilo, Tam, Txt};
use crate::i18n::{Idioma, T};
use crate::modelo::{AccesoPendiente, EstadoAcceso, Orden, Reservado};
use crate::tema::{marco, medidas};
use crate::tipografia;

impl AxarApp {
    /// Ventana modal «Editar». Solo envía los campos que cambiaron.
    pub(crate) fn pintar_edicion(&mut self, ctx: &egui::Context) {
        let Some(mut e) = self.edicion.clone() else {
            return;
        };
        let es = Idioma::Es;
        let pantalla = ctx.content_rect();
        let ancho = 600.0f32.min(pantalla.width() - 32.0);
        let mut cerrar = false;
        let mut guardar = false;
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
        let modal = egui::Modal::new(Id::unique("dialogo-editar")).frame(egui::Frame::NONE).backdrop_color(marco::VELO).show(ctx, |ui| {
            let w = ancho - 48.0;
            let fondo = ui.painter().add(egui::Shape::Noop);
            let (_, r0) = ui.allocate_space(vec2(ancho, 0.0));
            let x = r0.left() + 24.0;
            let mut y = r0.top() + 24.0;
            let r = c::texto(ui, pos2(x, y), &format!("Editar {}", e.que), Txt::new(450, 1.3 * medidas::REM, marco::TEXTO).lh(1.3), w);
            y = r.bottom() + 6.0;
            let ayuda = match e.clase {
                ClaseEdicion::Pieza => "El tipo decide la carpeta de la imagen en ImageKit: para cambiarlo, vuelve a publicar la imagen con el tipo nuevo y borra esta.",
                ClaseEdicion::Portada => "La imagen sigue en su panel. Para cambiarla, usa «Cambiar imagen».",
                ClaseEdicion::Marca => "Para cambiar el logo, súbelo de nuevo y borra este.",
                ClaseEdicion::Integrante => "El nombre se ve en la web y como autor de sus piezas.",
            };
            let r = c::texto(ui, pos2(x, y), ayuda, Txt::new(tipografia::NORMAL, 0.88 * medidas::REM, marco::SUAVE), w);
            y = r.bottom() + 14.0;
            let alto_campo = 42.0;
            match e.clase {
                ClaseEdicion::Pieza | ClaseEdicion::Portada | ClaseEdicion::Marca => {
                    let obligatorio = e.clase == ClaseEdicion::Pieza;
                    let h = c::rotulo_campo(ui, pos2(x, y), if obligatorio { T::Titulo.en(es) } else { T::TituloOpcional.en(es) }, obligatorio);
                    y += h + 4.0;
                    c::campo(ui, Id::unique("ed-titulo"), Rect::from_min_size(pos2(x, y), vec2(w, alto_campo)), &mut e.titulo, false, "", "Título", medidas::REM);
                    y += alto_campo + 10.0;
                }
                ClaseEdicion::Integrante => {
                    let h = c::rotulo_campo(ui, pos2(x, y), "Nombre", true);
                    y += h + 4.0;
                    c::campo(ui, Id::unique("ed-nombre"), Rect::from_min_size(pos2(x, y), vec2(w, alto_campo)), &mut e.nombre, false, "", "Nombre del integrante", medidas::REM);
                    y += alto_campo + 10.0;
                }
            }
            if e.clase == ClaseEdicion::Pieza {
                let wm = (w - 10.0) * 0.5;
                let h = c::rotulo_campo(ui, pos2(x, y), T::Autor.en(es), false);
                c::rotulo_campo(ui, pos2(x + wm + 10.0, y), T::Tipo.en(es), false);
                y += h + 4.0;
                let nombres: Vec<String> = equipo.iter().map(|(_, n)| n.clone()).collect();
                let elegido = equipo.iter().position(|(i, _)| *i == e.autor).unwrap_or(0);
                if let Some(n) = c::selector(ui, Id::unique("ed-autor"), Rect::from_min_size(pos2(x, y), vec2(wm, alto_campo)), &nombres, elegido, "Autor") {
                    e.autor = equipo[n].0.clone();
                }
                let rt = Rect::from_min_size(pos2(x + wm + 10.0, y), vec2(wm, alto_campo));
                ui.painter().rect_filled(rt, 0.0, marco::CAMPO);
                ui.painter().rect_stroke(rt, 0.0, Stroke::new(1.0, marco::LINEA), egui::StrokeKind::Inside);
                let tipo = e.tipo.map(|t| t.texto().en(es)).unwrap_or("—");
                let g = c::componer(ui, &format!("{tipo} (no se cambia aquí)"), Txt::new(tipografia::NORMAL, 0.95 * medidas::REM, marco::SUAVE), wm - 20.0);
                let gy = rt.center().y - g.size().y * 0.5;
                ui.painter().galley(pos2(rt.left() + 12.0, gy), g, marco::SUAVE);
                y += alto_campo + 12.0;
                let r = c::casilla(ui, Id::unique("ed-destacada"), pos2(x, y), &mut e.destacada, T::SaleEnDestacadas.en(es));
                y = r.rect.bottom() + 10.0;
            }
            if e.con_imagen {
                let faltas = [e.alt_es.trim().is_empty(), e.alt_en.trim().is_empty()];
                for (k, (rot, idioma)) in [(T::AltEs, T::Espanol), (T::AltEn, T::Ingles)].into_iter().enumerate() {
                    let h = c::rotulo_campo(ui, pos2(x, y), rot.en(es), true);
                    y += h + 4.0;
                    let valor = if k == 0 { &mut e.alt_es } else { &mut e.alt_en };
                    c::campo(ui, Id::unique(("ed-alt", k)), Rect::from_min_size(pos2(x, y), vec2(w, 64.0)), valor, true, "", rot.en(es), medidas::REM);
                    y += 64.0 + 4.0;
                    if faltas[k] {
                        let r = c::texto(ui, pos2(x, y), &T::FaltaAlt.con(es, &[("t", idioma.en(es))]), Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE), w);
                        y = r.bottom() + 4.0;
                    }
                    y += 6.0;
                }
            }
            y += 10.0;
            let cambios = e.cambios();
            let puede = e.valida() && !cambios.esta_vacia();
            let si = Chip::new("Guardar", Estilo::Boton, Tam::Normal).habilitado(puede).etiqueta(if puede {
                "Guardar los cambios".to_owned()
            } else {
                "Guardar (desactivado: no hay cambios, o falta el texto alternativo o el título)".to_owned()
            });
            let no = Chip::new(T::Cancelar.en(es), Estilo::Chip, Tam::Normal);
            let (ts, tn) = (si.tamano(ui), no.tamano(ui));
            let rs = Rect::from_min_size(pos2(x + w - ts.x, y), ts);
            let rn = Rect::from_min_size(pos2(rs.left() - 6.0 - tn.x, y), tn);
            if no.pintar(ui, &mut self.anim, Id::unique("ed-no"), rn, marco::TEXTO).clicked() {
                cerrar = true;
            }
            if si.pintar(ui, &mut self.anim, Id::unique("ed-si"), rs, Color32::WHITE).clicked() {
                guardar = true;
            }
            y += ts.y + 24.0;
            let caja = Rect::from_min_max(r0.min, pos2(r0.left() + ancho, y));
            ui.painter().set(fondo, egui::Shape::rect_filled(caja, 0.0, marco::DIALOGO));
            ui.painter().rect_stroke(caja, 0.0, Stroke::new(1.0, marco::LINEA), egui::StrokeKind::Inside);
            ui.allocate_space(vec2(ancho, y - r0.top()));
        });
        if modal.should_close() {
            cerrar = true;
        }
        if guardar {
            let edicion = e.cambios();
            self.enviar(Orden::Editar {
                objetivo: e.objetivo.clone(),
                edicion,
            });
            self.edicion = None;
        } else if cerrar {
            self.edicion = None;
        } else {
            self.edicion = Some(e);
        }
    }

    /// Pantalla «Configurar acceso»: no hay credenciales para la galería real.
    pub(crate) fn pantalla_acceso(
        &mut self,
        ui: &mut Ui,
        pantalla: Rect,
        margen: f32,
        a: &AccesoPendiente,
    ) {
        let ancho = 680.0f32.min(pantalla.width() - 2.0 * margen);
        let x = pantalla.center().x - ancho * 0.5;
        let mut y = pantalla.top() + (pantalla.height() * 0.16).max(40.0);
        let logo = Txt::new(600, 1.05 * medidas::REM, marco::TEXTO)
            .esp(0.32)
            .lh(1.0);
        let r = c::texto(ui, pos2(x, y), "AXAR", logo, f32::INFINITY);
        let t = Txt::new(tipografia::NORMAL, 0.95 * medidas::REM, marco::SUAVE).lh(1.0);
        c::texto(
            ui,
            pos2(r.right() + 14.0, y + 1.0),
            T::TituloApp.en(Idioma::Es),
            t,
            f32::INFINITY,
        );
        y = r.bottom() + 28.0;
        let r = c::texto(
            ui,
            pos2(x, y),
            &a.titulo,
            Txt::new(450, 1.6 * medidas::REM, marco::TEXTO).lh(1.25),
            ancho,
        );
        y = r.bottom() + 16.0;
        ui.painter()
            .hline(x..=x + ancho, y, Stroke::new(1.0, marco::LINEA));
        y += 16.0;
        for p in &a.explicacion {
            let r = c::texto(
                ui,
                pos2(x + 14.0, y),
                p,
                Txt::new(tipografia::NORMAL, 0.98 * medidas::REM, marco::SUAVE).lh(1.5),
                ancho - 14.0,
            );
            ui.painter()
                .vline(x + 1.0, r.y_range(), Stroke::new(2.0, marco::VIOLETA));
            y = r.bottom() + 14.0;
        }
        if a.formulario {
            self.formulario_acceso(ui, x, y + 6.0, ancho);
        }
    }

    /// Dirección y clave de ImageKit. La clave va enmascarada, no se puede copiar, no se
    /// registra y se borra de la memoria de la pantalla al enviarla.
    fn formulario_acceso(&mut self, ui: &mut Ui, x: f32, mut y: f32, ancho: f32) {
        let comprobando = self.acceso_estado == Some(EstadoAcceso::Comprobando);
        let letra = 0.95 * medidas::REM;
        let alto = 38.0;
        let h = c::rotulo_campo(ui, pos2(x, y), "Dirección de ImageKit (URL endpoint)", true);
        y += h + 4.0;
        let r = Rect::from_min_size(pos2(x, y), vec2(ancho, alto));
        c::campo(
            ui,
            Id::new("acceso-endpoint"),
            r,
            &mut self.acceso_endpoint,
            false,
            "https://ik.imagekit.io/tu-cuenta",
            "Dirección de ImageKit",
            letra,
        );
        y += alto + 14.0;
        let h = c::rotulo_campo(ui, pos2(x, y), "Clave privada de ImageKit", true);
        y += h + 4.0;
        let r = Rect::from_min_size(pos2(x, y), vec2(ancho, alto));
        c::campo_oculto(
            ui,
            Id::new("acceso-clave"),
            r,
            &mut self.acceso_clave,
            "Se guarda cifrada en Windows y nunca se muestra",
            "Clave privada de ImageKit",
            letra,
        );
        y += alto + 14.0;
        let h = c::rotulo_campo(ui, pos2(x, y), "Deploy Hook de Vercel (opcional: actualiza la web al publicar)", false);
        y += h + 4.0;
        let r = Rect::from_min_size(pos2(x, y), vec2(ancho, alto));
        c::campo_oculto(ui, Id::new("acceso-hook"), r, &mut self.acceso_hook, "https://api.vercel.com/v1/integrations/deploy/…", "Deploy Hook de Vercel", letra);
        y += alto + 14.0;
        if let Some(EstadoAcceso::Fallo(m)) = &self.acceso_estado {
            let r = c::texto(
                ui,
                pos2(x, y),
                m,
                Txt::new(tipografia::NORMAL, 0.95 * medidas::REM, marco::PELIGRO).lh(1.45),
                ancho,
            );
            y = r.bottom() + 12.0;
        } else if comprobando {
            let r = c::texto(
                ui,
                pos2(x, y),
                "Comprobando el acceso con ImageKit…",
                Txt::new(tipografia::NORMAL, 0.95 * medidas::REM, marco::SUAVE).lh(1.45),
                ancho,
            );
            y = r.bottom() + 12.0;
        }
        let listo = !comprobando
            && !self.acceso_endpoint.trim().is_empty()
            && !self.acceso_clave.trim().is_empty();
        let guardar = Chip::new("Comprobar y guardar", Estilo::Boton, Tam::Normal)
            .habilitado(listo)
            .etiqueta("Comprobar el acceso y guardarlo");
        let tg = guardar.tamano(ui);
        let enviar = guardar
            .pintar(
                ui,
                &mut self.anim,
                Id::new("acceso-guardar"),
                Rect::from_min_size(pos2(x, y), tg),
                marco::TEXTO,
            )
            .clicked();
        let demo = Chip::new("Probar en modo demo", Estilo::Chip, Tam::Normal)
            .habilitado(!comprobando)
            .etiqueta("Abrir la app en modo demo con un ImageKit de prueba");
        let td = demo.tamano(ui);
        let usar_demo = demo
            .pintar(
                ui,
                &mut self.anim,
                Id::new("acceso-demo"),
                Rect::from_min_size(pos2(x + tg.x + 12.0, y), td),
                marco::TEXTO,
            )
            .clicked();
        let intro = ui.input(|i| i.key_pressed(egui::Key::Enter))
            && ui.memory(|m| m.has_focus(Id::new("acceso-clave")));
        if (enviar || intro) && listo {
            let clave = std::mem::take(&mut self.acceso_clave);
            let endpoint = self.acceso_endpoint.trim().to_string();
            // la caja de texto de egui guarda copias (historial): se borra su estado
            ui.memory_mut(|m| {
                m.data
                    .remove::<egui::text_edit::TextEditState>(Id::new("acceso-clave"))
            });
            self.acceso_estado = Some(EstadoAcceso::Comprobando);
            let hook = std::mem::take(&mut self.acceso_hook);
            self.enviar(Orden::GuardarAcceso {
                endpoint,
                clave: Reservado::nuevo(clave),
                hook: Reservado::nuevo(hook),
            });
        }
        if usar_demo {
            self.enviar(Orden::UsarDemo);
        }
        // ¿Te pasaron un archivo de acceso?
        y += tg.y + 34.0;
        ui.painter().hline(x..=x + ancho, y, Stroke::new(1.0, marco::LINEA));
        y += 18.0;
        let r = c::texto(
            ui,
            pos2(x, y),
            "¿Te pasaron un archivo de acceso (.axaraccess)? Escribe su contraseña y elige el archivo: no necesitas ver ni copiar ninguna clave.",
            Txt::new(tipografia::NORMAL, 0.95 * medidas::REM, marco::SUAVE).lh(1.45),
            ancho,
        );
        y = r.bottom() + 12.0;
        let h = c::rotulo_campo(ui, pos2(x, y), "Contraseña del archivo", false);
        y += h + 4.0;
        let rc = Rect::from_min_size(pos2(x, y), vec2(ancho, alto));
        c::campo_oculto(
            ui,
            Id::new("acceso-contrasena"),
            rc,
            &mut self.acceso_contrasena,
            "La que te dio quien te mandó el archivo",
            "Contraseña del archivo de acceso",
            letra,
        );
        y += alto + 14.0;
        let listo_imp = !comprobando && self.acceso_contrasena.chars().count() >= 8;
        let imp = Chip::new("Importar archivo de acceso…", Estilo::Chip, Tam::Normal)
            .habilitado(listo_imp)
            .etiqueta("Elegir el archivo de acceso e importarlo");
        let ti = imp.tamano(ui);
        if imp
            .pintar(
                ui,
                &mut self.anim,
                Id::new("acceso-importar"),
                Rect::from_min_size(pos2(x, y), ti),
                marco::TEXTO,
            )
            .clicked()
            && listo_imp
        {
            let contrasena = std::mem::take(&mut self.acceso_contrasena);
            ui.memory_mut(|m| {
                m.data
                    .remove::<egui::text_edit::TextEditState>(Id::new("acceso-contrasena"))
            });
            self.acceso_estado = Some(EstadoAcceso::Comprobando);
            self.enviar(Orden::ImportarAcceso {
                contrasena: Reservado::nuevo(contrasena),
            });
        }
    }
}
