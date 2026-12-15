//! 03 · Galería: filtros Todo/Arte/Conceptos/Edits/Modelos y filas justificadas que
//! respetan la proporción real de cada imagen (`flex: r·100 1 r·alto` + `::after`).

use eframe::egui::{pos2, vec2, Color32, Id, Rect, Stroke, Ui};

use super::{id_borrador, rect_de, Accion, Ctrl, Lz};
use crate::app::{AxarApp, Borrador, Filtro};
use crate::componentes::{self as c, Chip, Estilo, Tam};
use crate::geometria::{clamp_css, filas_justificadas, ItemFila};
use crate::i18n::{Idioma, T};
use crate::modelo::{Destino, Lista, Objetivo, Orden, Tipo};
use crate::tema::marco;
use crate::tipografia;

enum Item {
    Pieza(usize),
    Borrador(Borrador),
    Anadir,
}

impl AxarApp {
    pub(crate) fn seccion_galeria(&mut self, ui: &mut Ui, lz: &Lz, y0: f32) -> f32 {
        let g = self.galeria.clone().unwrap();
        let es = Idioma::Es;
        let filtro = self.opciones.filtro;
        let pasa = |t: Tipo| filtro == Filtro::Todo || filtro == Filtro::Tipo(t);
        let lista: Vec<usize> = g
            .piezas
            .iter()
            .enumerate()
            .filter(|(_, p)| pasa(p.tipo))
            .map(|(i, _)| i)
            .collect();
        let ids_visibles: Vec<String> = lista.iter().map(|&i| g.piezas[i].id.clone()).collect();
        let total = g.piezas.len();
        let mut y = y0
            + self.etiqueta(
                ui,
                lz,
                y0,
                "03",
                T::Galeria.en(es),
                T::AyudaGaleria.en(es),
                Some(T::CuentaTotal.con(es, &[("n", &total.to_string())])),
            );
        if total == 0 {
            y += self.nota(ui, lz, y, "Aún no hay piezas publicadas: ahora mismo la web enseña sus 12 piezas de muestra. En cuanto publiques la primera, la web mostrará solo las tuyas.");
        }
        let tel = lz.tel();
        let m = lz.m();
        y += lz.u(if tel { 48.0 } else { 72.0 });
        y += self.titulo_web(ui, lz, y, lz.s(T::WebGaleria), &lz.piezas(lista.len()));

        // --- filtros ---------------------------------------------------------------------
        y += lz.u(if tel { 12.0 } else { 20.0 });
        let tam = if tel {
            Tam::Libre {
                alto: lz.u(38.0),
                relleno: lz.u(20.0),
                letra: lz.u(16.0),
            }
        } else {
            Tam::Libre {
                alto: lz.u(44.0),
                relleno: lz.u(26.0),
                letra: lz.u(16.0),
            }
        };
        let mut flujo = c::Flujo::new(
            pos2(lz.izq() + m, y),
            lz.w() - 2.0 * m,
            lz.u(2.0),
            lz.u(6.0),
        );
        let opciones: Vec<(Filtro, String)> =
            std::iter::once((Filtro::Todo, lz.s(T::WebTodo).to_owned()))
                .chain(
                    Tipo::TODOS
                        .iter()
                        .map(|t| (Filtro::Tipo(*t), lz.s(t.texto()).to_owned())),
                )
                .collect();
        for (k, (f, s)) in opciones.iter().enumerate() {
            let ch = Chip::new(s, Estilo::Chip, tam)
                .activo(*f == filtro)
                .corte(lz.u(13.0))
                .etiqueta(format!("Filtrar la vista previa: {s}"));
            let r = flujo.colocar(ch.tamano(ui));
            let color = if *f == filtro {
                lz.pal.papel
            } else {
                lz.pal.texto
            };
            if ch
                .pintar(ui, &mut self.anim, Id::unique(("filtro", k)), r, color)
                .clicked()
            {
                self.opciones.filtro = *f;
            }
        }
        // «+ Añadir piezas» (botón del editor, sin escalar): a la derecha en PC
        let tipo_nuevo = match filtro {
            Filtro::Todo => Tipo::Arte,
            Filtro::Tipo(t) => t,
        };
        let texto_anadir = match filtro {
            Filtro::Todo => T::AnadirPiezas.en(es).to_owned(),
            Filtro::Tipo(t) => T::AnadirATipo.con(es, &[("t", t.texto().en(es))]),
        };
        let ch = Chip::new(&texto_anadir, Estilo::Boton, Tam::Pequeno);
        let tc = ch.tamano(ui);
        let r = if tel {
            flujo.colocar(tc)
        } else {
            let fila = flujo.y;
            Rect::from_min_size(
                pos2(lz.der() - m - tc.x, fila + (flujo.alto_linea - tc.y) * 0.5),
                tc,
            )
        };
        if ch
            .pintar(
                ui,
                &mut self.anim,
                Id::unique("anadir-piezas"),
                r,
                marco::TEXTO,
            )
            .clicked()
        {
            let ctx = ui.ctx().clone();
            self.elegir_archivos(
                &ctx,
                Destino::Piezas {
                    tipo: tipo_nuevo,
                    destacada: false,
                },
            );
        }
        y = flujo.fin().max(r.bottom()) + lz.u(if tel { 12.0 } else { 20.0 });

        // --- filas -------------------------------------------------------------------------
        y += lz.u(8.0);
        let alto = clamp_css(220.0, lz.cqw(24.0), 520.0);
        let mut items: Vec<(Item, f32)> = lista
            .iter()
            .map(|&i| (Item::Pieza(i), g.piezas[i].imagen.proporcion()))
            .collect();
        for b in self.borradores_vivos(|b| {
            matches!(b.destino, Destino::Piezas { .. }) && b.datos.tipo.map(pasa).unwrap_or(true)
        }) {
            let r = b.vista.as_ref().map(|v| v.proporcion()).unwrap_or(1.0);
            items.push((Item::Borrador(b), r));
        }
        items.push((Item::Anadir, 1.2));
        let entradas: Vec<ItemFila> = items
            .iter()
            .map(|(it, r)| ItemFila {
                base: r * alto,
                crecer: if matches!(it, Item::Anadir) {
                    r * 60.0
                } else {
                    r * 100.0
                },
            })
            .collect();
        let ancho = lz.w() / lz.k - 2.0 * crate::geometria::margen_lienzo(lz.ancho);
        let colocados = filas_justificadas(&entradas, ancho, 14.0);
        let mut accion = None;
        let mut fila_actual = 0;
        let mut y_fila = y;
        let mut alto_fila: f32 = 0.0;
        let n = lista.len();
        let mut visibles = 0usize;
        for (k, ((it, r), col)) in items.into_iter().zip(colocados).enumerate() {
            if col.fila != fila_actual {
                y_fila += alto_fila + lz.u(36.0);
                alto_fila = 0.0;
                fila_actual = col.fila;
            }
            let x = lz.izq() + m + lz.u(col.x);
            let w = lz.u(col.ancho);
            let h_img = w / r;
            let marco_r = rect_de(x, y_fila, w, h_img);
            let mut h = h_img;
            match it {
                Item::Pieza(i) => {
                    let p = &g.piezas[i];
                    self.imagen(
                        ui,
                        lz,
                        marco_r,
                        &p.imagen.id,
                        None,
                        (0.5, 0.5),
                        Color32::WHITE,
                    );
                    h += self.textos_pieza(
                        ui,
                        lz,
                        marco_r,
                        &p.titulo,
                        p.tipo,
                        &g.nombre_autor(&p.autor),
                    );
                    let pos = visibles;
                    visibles += 1;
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
                    let (txt, et) = if p.destacada {
                        (
                            T::QuitarDeDestacadas,
                            format!("Quitar «{}» de Destacadas", p.titulo),
                        )
                    } else {
                        (T::Destacar, format!("Destacar «{}»", p.titulo))
                    };
                    ctrls.push(Ctrl::new(
                        txt.en(es),
                        et,
                        Accion::Orden(Orden::CambiarDestacada {
                            pieza: p.id.clone(),
                        }),
                    ));
                    ctrls.push(Ctrl::new(
                        T::Editar.en(es),
                        format!("Editar «{}»", p.titulo),
                        Accion::Editar(Objetivo::Pieza(p.id.clone())),
                    ));
                    ctrls.push(
                        Ctrl::new(
                            T::Borrar.en(es),
                            format!("Borrar «{}»", p.titulo),
                            Accion::Confirmar(
                                Objetivo::Pieza(p.id.clone()),
                                format!("«{}»", p.titulo),
                            ),
                        )
                        .peligro(),
                    );
                    let zona = rect_de(x, y_fila, w, h);
                    let forzado = self.pieza_resaltada == Some(k);
                    let anc = if tel {
                        rect_de(x, y_fila, w, h)
                    } else {
                        marco_r
                    };
                    let (a, hc) = self.controles(
                        ui,
                        lz,
                        Id::unique(("pieza", &p.id)),
                        zona,
                        anc,
                        forzado,
                        ctrls,
                    );
                    h += hc;
                    if a.is_some() {
                        accion = a;
                    }
                    // En el CSS el sello (z-index: 3) tapa los primeros botones; aquí se oculta
                    // mientras se ven los controles para que «← →» se puedan leer.
                    if p.destacada && !(forzado || ui.rect_contains_pointer(zona)) {
                        c::sello(
                            ui,
                            marco_r.min + vec2(8.0, 8.0),
                            true,
                            T::SelloDestacada.en(es),
                            false,
                        );
                    }
                }
                Item::Borrador(b) => {
                    self.imagen(
                        ui,
                        lz,
                        marco_r,
                        &id_borrador(&b),
                        None,
                        (0.5, 0.5),
                        Color32::WHITE,
                    );
                    c::sello(
                        ui,
                        marco_r.right_bottom() - vec2(8.0, 8.0),
                        false,
                        T::SelloBorrador.en(es),
                        true,
                    );
                    let titulo = if b.datos.titulo.trim().is_empty() {
                        T::SinTitulo.en(es).to_owned()
                    } else {
                        b.datos.titulo.clone()
                    };
                    h += self.textos_pieza(
                        ui,
                        lz,
                        marco_r,
                        &titulo,
                        b.datos.tipo.unwrap_or(Tipo::Arte),
                        &g.nombre_autor(&b.datos.autor),
                    );
                    // .v-fantasma: contorno discontinuo a 4–6 px
                    c::discontinuo(ui, rect_de(x, y_fila, w, h).expand(6.0), marco::ACENTO, 2.0);
                }
                Item::Anadir => {
                    let (texto, ayuda) = match filtro {
                        Filtro::Todo => (
                            T::AnadirPiezasGaleria.en(es).to_owned(),
                            T::VariasALaVez.en(es),
                        ),
                        Filtro::Tipo(t) => (
                            T::AnadirTipoHueco.con(es, &[("t", t.texto().en(es))]),
                            T::VariasALaVez.en(es),
                        ),
                    };
                    self.hueco(
                        ui,
                        lz,
                        Id::unique("hueco-galeria"),
                        marco_r,
                        &texto,
                        Some(ayuda),
                        Destino::Piezas {
                            tipo: tipo_nuevo,
                            destacada: false,
                        },
                        true,
                    );
                }
            }
            alto_fila = alto_fila.max(h);
        }
        y = y_fila + alto_fila;
        y += lz.u(if tel { 32.0 } else { 40.0 });
        if let Some(a) = accion {
            let ctx = ui.ctx().clone();
            self.ejecutar(&ctx, a);
        }
        let _ = Stroke::NONE;
        y
    }

    /// Nombre y ficha bajo la imagen. Devuelve el alto añadido.
    fn textos_pieza(
        &self,
        ui: &Ui,
        lz: &Lz,
        marco_r: Rect,
        titulo: &str,
        tipo: Tipo,
        autor: &str,
    ) -> f32 {
        let w = marco_r.width();
        let gn = c::componer(ui, titulo, lz.t(450, 1.15 * 16.0, lz.pal.texto).lh(1.45), w);
        let sub = format!("{}{}{}", lz.s(tipo.texto()), lz.s(T::WebPor), autor);
        let gf = c::componer(
            ui,
            &sub,
            lz.t(tipografia::NORMAL, 0.95 * 16.0, lz.pal.suave).lh(1.45),
            w,
        );
        let y = marco_r.bottom() + lz.u(12.0);
        let hn = gn.size().y;
        let hf = gf.size().y;
        ui.painter()
            .galley(pos2(marco_r.left(), y), gn, lz.pal.texto);
        ui.painter()
            .galley(pos2(marco_r.left(), y + hn), gf, lz.pal.suave);
        lz.u(12.0) + hn + hf
    }
}
