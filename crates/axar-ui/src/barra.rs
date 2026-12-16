//! Barra superior fija (`.barra`): marca, sello de modo, revisión, Registro, Recargar,
//! enlaces a las cinco secciones y opciones de la vista previa.

use eframe::egui::{pos2, vec2, Id, Rect, Stroke, Ui};

use crate::app::{rotulo_grupo, AxarApp, Dialogo, Seccion};
use crate::componentes::{self as c, Chip, Estilo, Tam, Txt};
use crate::geometria::Ancho;
use crate::i18n::{Idioma, T};
use crate::modelo::{EstadoConexion, Orden};
use crate::tema::{marco, medidas};
use crate::tipografia;

impl AxarApp {
    /// Pinta la barra y devuelve su alto.
    pub(crate) fn barra(&mut self, ui: &mut Ui, pantalla: Rect, margen: f32) -> f32 {
        let es = Idioma::Es;
        let estrecha = pantalla.width() < 1100.0;
        let alto = if estrecha { 140.0 } else { 96.0 };
        let r = Rect::from_min_size(pantalla.min, vec2(pantalla.width(), alto));
        ui.painter().rect_filled(r, 0.0, marco::MARCO);
        ui.painter().hline(
            r.x_range(),
            r.bottom() - 0.5,
            Stroke::new(1.0, marco::LINEA),
        );

        // --- fila 1: marca + estado ------------------------------------------------------
        let y1 = r.top() + 10.0;
        let fila1 = 32.0;
        let logo = Txt::new(600, 1.05 * medidas::REM, marco::TEXTO)
            .esp(0.32)
            .lh(1.0);
        let g = c::componer(ui, "AXAR", logo, f32::INFINITY);
        let base = y1 + fila1 * 0.5;
        let w_logo = g.size().x;
        ui.painter().galley(
            pos2(r.left() + margen, base - g.size().y * 0.5),
            g,
            marco::TEXTO,
        );
        if !estrecha || pantalla.width() > 760.0 {
            let t = Txt::new(tipografia::NORMAL, 0.95 * medidas::REM, marco::SUAVE).lh(1.0);
            let g = c::componer(ui, T::TituloApp.en(es), t, f32::INFINITY);
            ui.painter().galley(
                pos2(
                    r.left() + margen + w_logo + 14.0,
                    base - g.size().y * 0.5 + 1.0,
                ),
                g,
                marco::SUAVE,
            );
        }

        // derecha: sello, revisión, Registro, Recargar (de derecha a izquierda)
        let errores = self.errores_registro();
        let texto_registro = match errores {
            0 => T::Registro.en(es).to_owned(),
            1 => T::RegistroErrores.con(es, &[("n", "1")]),
            n => T::RegistroErroresVarios.con(es, &[("n", &n.to_string())]),
        };
        let mut x = r.right() - margen;
        let recargar = Chip::new(T::Recargar.en(es), Estilo::Chip, Tam::Pequeno);
        let tam = recargar.tamano(ui);
        x -= tam.x;
        let rr = Rect::from_min_size(pos2(x, base - tam.y * 0.5), tam);
        if recargar
            .pintar(ui, &mut self.anim, Id::unique("recargar"), rr, marco::TEXTO)
            .clicked()
        {
            self.enviar(Orden::Recargar);
        }
        let reg = Chip::new(
            &texto_registro,
            if errores > 0 {
                Estilo::Alarma
            } else {
                Estilo::Chip
            },
            Tam::Pequeno,
        )
        .etiqueta(format!("{texto_registro}: abrir el registro de la sesión"));
        let tam = reg.tamano(ui);
        x -= tam.x + 6.0;
        let rr = Rect::from_min_size(pos2(x, base - tam.y * 0.5), tam);
        if reg
            .pintar(ui, &mut self.anim, Id::unique("registro"), rr, marco::TEXTO)
            .clicked()
        {
            self.dialogo = Some(Dialogo::Registro);
        }
        if let Some(est) = &self.actualizacion {
            use crate::modelo::EstadoActualizacion as E;
            let (texto, activo) = match est {
                E::Disponible { nueva, .. } => (format!("Actualizar a {nueva}"), true),
                E::Descargando { hecho, total, .. } => (format!("Descargando {}%", hecho * 100 / (*total).max(1)), false),
                E::Verificando { .. } => ("Verificando…".to_string(), false),
                E::Instalando { .. } => ("Instalando…".to_string(), false),
                _ => (String::new(), false),
            };
            if !texto.is_empty() {
                let ch = Chip::new(texto, Estilo::Boton, Tam::Pequeno)
                    .habilitado(activo)
                    .etiqueta("Hay una versión nueva: descargar e instalar ahora");
                let tam = ch.tamano(ui);
                x -= tam.x + 10.0;
                let rr = Rect::from_min_size(pos2(x, base - tam.y * 0.5), tam);
                if ch.pintar(ui, &mut self.anim, Id::unique("actualizar-barra"), rr, marco::TEXTO).clicked() && activo {
                    self.enviar(Orden::ActualizarAhora);
                }
                // punto que pita y cambia de color (como el aviso de Discord)
                let t = ui.input(|i| i.time) as f32;
                let k = (t * 3.0).sin() * 0.5 + 0.5;
                let color = marco::ACENTO.lerp_to_gamma(marco::BIEN, k);
                let centro = pos2(rr.left() + 2.0, rr.top() + 2.0);
                ui.painter().circle_filled(centro, 4.0 + 3.0 * k, crate::tema::con_alfa(color, 0.35));
                ui.painter().circle_filled(centro, 4.0, color);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
            }
        }
        if !self.demo && self.acceso.is_none() {
            let ch = Chip::new("Web automática", Estilo::Chip, Tam::Pequeno)
                .etiqueta("Configurar la actualización automática de la web al publicar");
            let tam = ch.tamano(ui);
            x -= tam.x + 6.0;
            let rr = Rect::from_min_size(pos2(x, base - tam.y * 0.5), tam);
            if ch.pintar(ui, &mut self.anim, Id::unique("web-auto"), rr, marco::TEXTO).clicked() {
                self.dialogo = Some(Dialogo::WebAutomatica);
            }
        }
        if !self.demo && self.acceso.is_none() {
            let ch = Chip::new("Compartir acceso", Estilo::Chip, Tam::Pequeno).etiqueta(
                "Crear un archivo de acceso cifrado para que otra persona del equipo se conecte",
            );
            let tam = ch.tamano(ui);
            x -= tam.x + 6.0;
            let rr = Rect::from_min_size(pos2(x, base - tam.y * 0.5), tam);
            if ch
                .pintar(ui, &mut self.anim, Id::unique("compartir-acceso"), rr, marco::TEXTO)
                .clicked()
            {
                self.dialogo = Some(Dialogo::CompartirAcceso);
            }
        }
        // «Borradores (n)»: solo si hay alguno sin publicar; vuelve a abrir el cajón
        let pendientes = self.borradores_pendientes();
        if pendientes > 0 {
            let texto = T::BorradoresN.con(es, &[("n", &pendientes.to_string())]);
            let ch = Chip::new(texto, Estilo::Chip, Tam::Pequeno);
            let tam = ch.tamano(ui);
            x -= tam.x + 6.0;
            let rr = Rect::from_min_size(pos2(x, base - tam.y * 0.5), tam);
            if ch
                .pintar(
                    ui,
                    &mut self.anim,
                    Id::unique("borradores"),
                    rr,
                    marco::TEXTO,
                )
                .clicked()
            {
                self.cajon_abierto = true;
            }
        }
        // estado de la conexión y operación en curso (también en ventanas estrechas)
        let estado = match &self.conexion {
            EstadoConexion::SinConexion {
                reintento_s: Some(s),
                ..
            } => Some((
                format!("Sin conexión · se reintenta en {s} s"),
                marco::PELIGRO,
            )),
            EstadoConexion::SinConexion {
                reintento_s: None, ..
            } => Some(("Sin conexión".to_owned(), marco::PELIGRO)),
            EstadoConexion::Conectando => Some(("Conectando…".to_owned(), marco::SUAVE)),
            EstadoConexion::EnLinea => self.trabajando.clone().map(|t| (t, marco::ACENTO)),
        };
        if let Some((texto, color)) = estado {
            let t = Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, color).lh(1.0);
            let gg = c::componer(ui, &texto, t, 320.0);
            x -= gg.size().x + 14.0;
            ui.painter()
                .galley(pos2(x, base - gg.size().y * 0.5), gg, color);
        }
        if !estrecha {
            if let Some(g) = &self.galeria {
                let t = Txt::new(tipografia::NORMAL, 0.85 * medidas::REM, marco::SUAVE).lh(1.0);
                let gg = c::componer(
                    ui,
                    &T::Revision.con(es, &[("n", &g.revision.to_string())]),
                    t,
                    f32::INFINITY,
                );
                x -= gg.size().x + 14.0;
                ui.painter()
                    .galley(pos2(x, base - gg.size().y * 0.5), gg, marco::SUAVE);
            }
            let sello = Txt::new(
                tipografia::NORMAL,
                0.8 * medidas::REM,
                if self.demo {
                    marco::ACENTO
                } else {
                    marco::BIEN
                },
            )
            .esp(0.08)
            .mayus()
            .lh(1.0);
            let texto = if self.demo {
                T::SelloDemo.en(es)
            } else {
                "ImageKit"
            };
            let gg = c::componer(ui, texto, sello, f32::INFINITY);
            x -= gg.size().x + 10.0;
            ui.painter()
                .galley(pos2(x, base - gg.size().y * 0.5), gg, marco::ACENTO);
        }

        // --- fila 2: secciones + opciones de vista ------------------------------------------
        let y2 = y1 + fila1 + 10.0;
        let mut xn = r.left() + margen;
        for s in Seccion::TODAS {
            let actual = s == self.seccion_actual;
            let chip = Chip::new(
                s.texto().en(es),
                Estilo::Chip,
                Tam::Libre {
                    alto: 34.0,
                    relleno: 20.0,
                    letra: 0.95 * medidas::REM,
                },
            )
            .activo(actual)
            .etiqueta(format!("Ir a {}", s.texto().en(es)));
            let tam = chip.tamano(ui);
            let rr = Rect::from_min_size(pos2(xn, y2), tam);
            let color = if actual { marco::TEXTO } else { marco::SUAVE };
            let resp = chip.pintar(
                ui,
                &mut self.anim,
                Id::unique(("nav", s.indice())),
                rr,
                color,
            );
            if resp.clicked() {
                self.ir_a = Some(s);
                self.seccion_actual = s;
            }
            xn += tam.x + 2.0;
        }

        // opciones: en ventanas estrechas pasan a una tercera fila
        let (mut xo, yo) = if estrecha {
            (r.left() + margen, y2 + 44.0)
        } else {
            (0.0, y2 + 2.0)
        };
        let grupos: [(T, [(T, bool, u8); 2]); 3] = [
            (
                T::VerComo,
                [
                    (T::Pc, self.opciones.ancho == Ancho::Pc, 0),
                    (T::Telefono, self.opciones.ancho == Ancho::Telefono, 1),
                ],
            ),
            (
                T::Tema,
                [
                    (T::Oscuro, !self.opciones.claro, 2),
                    (T::Claro, self.opciones.claro, 3),
                ],
            ),
            (
                T::IdiomaEt,
                [
                    (T::Pc, self.opciones.idioma == Idioma::Es, 4),
                    (T::Pc, self.opciones.idioma == Idioma::En, 5),
                ],
            ),
        ];
        if !estrecha {
            // medir para alinear a la derecha
            let mut w = 0.0;
            for (et, ops) in &grupos {
                w += c::ancho_texto(
                    ui,
                    et.en(es),
                    Txt::new(tipografia::NORMAL, 0.8 * medidas::REM, marco::SUAVE),
                ) + 6.0;
                for (i, (t, _, _)) in ops.iter().enumerate() {
                    let s = if matches!(et, T::IdiomaEt) {
                        if i == 0 {
                            "ES"
                        } else {
                            "EN"
                        }
                    } else {
                        t.en(es)
                    };
                    w += c::ancho_texto(
                        ui,
                        s,
                        Txt::new(tipografia::NORMAL, 0.88 * medidas::REM, marco::SUAVE),
                    ) + 24.0
                        + 2.0;
                }
                w += 18.0;
            }
            xo = r.right() - margen - w + 18.0;
        }
        for (gi, (et, ops)) in grupos.iter().enumerate() {
            let w = rotulo_grupo(ui, pos2(xo, yo), et.en(es));
            xo += w + 6.0;
            for (i, (t, pulsado, codigo)) in ops.iter().enumerate() {
                let (s, etiqueta) = if matches!(et, T::IdiomaEt) {
                    if i == 0 {
                        ("ES".to_owned(), "Vista previa en español".to_owned())
                    } else {
                        ("EN".to_owned(), "Vista previa en inglés".to_owned())
                    }
                } else {
                    (t.en(es).to_owned(), format!("{}: {}", et.en(es), t.en(es)))
                };
                let resp = c::seg(
                    ui,
                    &mut self.anim,
                    Id::unique(("seg", gi, i)),
                    pos2(xo, yo),
                    &s,
                    *pulsado,
                    &etiqueta,
                );
                if resp.clicked() {
                    match codigo {
                        0 => self.opciones.ancho = Ancho::Pc,
                        1 => self.opciones.ancho = Ancho::Telefono,
                        2 => self.opciones.claro = false,
                        3 => self.opciones.claro = true,
                        4 => self.opciones.idioma = Idioma::Es,
                        _ => self.opciones.idioma = Idioma::En,
                    }
                }
                xo += resp.rect.width() + 2.0;
            }
            xo += 18.0;
        }
        alto
    }
}
