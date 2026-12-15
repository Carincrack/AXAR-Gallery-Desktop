//! Intenciones: cada operación del panel expresada como «qué quiere conseguir la persona»,
//! independiente de la revisión sobre la que se calculó.
//!
//! Sirven para la capa 3 de concurrencia (docs/CONCURRENCIA.md): si tras guardar se descubre
//! que otra persona escribió en medio, la intención se REAPLICA sobre la versión nueva, sin
//! duplicar si ya estaba ([`Intencion::presente`]) y sin pisar cambios ajenos: cada intención
//! recuerda lo que había en la versión base y, si otra persona cambió eso mismo, se rechaza
//! ([`Rechazo::Conflicto`]) en vez de sobrescribirlo.

use crate::manifest::{
    agregar, colocar_en_hueco, editar, ordenar, quitar, Alt, Cambios, ElementoImagen, Imagen,
    Integrante, Manifest, NuevoElemento, Opcional, Pieza, Seccion, NOMBRE_HUECO,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Intencion {
    /// Publicar una pieza nueva (Galería / Destacadas).
    AgregarPieza(Pieza),
    /// Publicar una imagen de marca.
    AgregarMarca(ElementoImagen),
    /// Poner una imagen en un panel de la portada. `ocupante_previo`: id que había en ese
    /// panel en la versión base (para no sustituir algo que otra persona puso después).
    ColocarPortada {
        hueco: u64,
        elemento: ElementoImagen,
        ocupante_previo: Option<String>,
    },
    /// Poner o reemplazar la foto/logo de un integrante. `ruta_previa`: la que tenía en la base.
    PonerImagenIntegrante {
        integrante: String,
        imagen: Imagen,
        alt: Alt,
        ruta_previa: Option<String>,
    },
    /// Cambiar campos. `antes` guarda los valores de esos campos en la versión base.
    Editar {
        seccion: Seccion,
        id: String,
        cambios: Box<Cambios>,
        antes: Box<Cambios>,
    },
    /// Orden completo de una sección (no la portada).
    Ordenar { seccion: Seccion, ids: Vec<String> },
    /// Borrar un elemento (y luego su archivo).
    Quitar { seccion: Seccion, id: String },
    /// Quitar la imagen `ruta` de un integrante (se queda en el equipo, sin logo).
    QuitarImagenIntegrante { integrante: String, ruta: String },
    /// Añadir un integrante sin imagen.
    AgregarIntegrante { id: String, nombre: String },
}

/// Resultado de aplicar una intención sobre una versión concreta.
#[derive(Debug, Clone, PartialEq)]
pub struct Aplicada {
    pub manifest: Manifest,
    /// Imagen que deja de usarse (sustituida o borrada): se borrará DESPUÉS de confirmar
    /// el manifest, y siempre con aviso.
    pub imagen_retirada: Option<Imagen>,
    /// Motivo para el aviso del borrado («Imagen anterior de Ana», «Borrado»…).
    pub motivo: String,
}

/// Por qué no se puede aplicar una intención sobre una versión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rechazo {
    /// El elemento ya no existe.
    NoExiste(String),
    /// Otra persona cambió eso mismo: no se pisa.
    Conflicto(String),
    /// Los datos no son aplicables (autor inexistente, equipo vacío…).
    Datos(String),
}

impl Rechazo {
    pub fn mensaje(&self) -> &str {
        match self {
            Rechazo::NoExiste(m) | Rechazo::Conflicto(m) | Rechazo::Datos(m) => m,
        }
    }
}

const NO_EXISTE: &str = "Ese elemento ya no existe. Pulsa «Recargar».";

fn mismo_alt(a: &Alt, b: &Alt) -> bool {
    a.es == b.es && a.en == b.en
}

fn mismo_alt_opc(a: &Option<Alt>, b: &Option<Alt>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => mismo_alt(x, y),
        _ => false,
    }
}

/// Valores actuales de los campos editables de un elemento (todos `Some`).
pub fn valores_editables(m: &Manifest, s: Seccion, id: &str) -> Option<Cambios> {
    match s {
        Seccion::Piezas => m.pieza(id).map(|p| Cambios {
            titulo: Some(p.titulo.clone()),
            tipo: Some(p.tipo),
            autor: Some(p.autor.clone()),
            alt: Some(Some(p.alt.clone())),
            destacada: Some(p.destacada),
            ..Default::default()
        }),
        Seccion::Portada | Seccion::Marca => {
            m.lista_imagenes(s)?
                .iter()
                .find(|e| e.id == id)
                .map(|e| Cambios {
                    titulo: Some(e.titulo.clone()),
                    alt: Some(Some(e.alt.clone())),
                    ..Default::default()
                })
        }
        Seccion::Equipo => m.integrante(id).map(|p| Cambios {
            nombre: Some(p.nombre.clone()),
            alt: Some(p.alt.valor().cloned()),
            imagen: Some(p.imagen.clone()),
            ..Default::default()
        }),
    }
}

/// Recorta `todos` a los campos presentes en `forma` (para guardar `antes`).
pub fn recortar(todos: &Cambios, forma: &Cambios) -> Cambios {
    Cambios {
        titulo: forma.titulo.as_ref().and(todos.titulo.clone()),
        tipo: forma.tipo.and(todos.tipo),
        autor: forma.autor.as_ref().and(todos.autor.clone()),
        alt: forma.alt.as_ref().and(todos.alt.clone()),
        destacada: forma.destacada.and(todos.destacada),
        nombre: forma.nombre.as_ref().and(todos.nombre.clone()),
        imagen: forma.imagen.as_ref().and(todos.imagen.clone()),
    }
}

/// ¿Cada campo pedido en `quiero` tiene en `actual` el mismo valor?
fn coincide(actual: &Cambios, quiero: &Cambios) -> bool {
    fn campo<T: PartialEq>(a: &Option<T>, q: &Option<T>) -> bool {
        match q {
            None => true,
            Some(v) => a.as_ref() == Some(v),
        }
    }
    let alt_ok = match &quiero.alt {
        None => true,
        Some(q) => matches!(&actual.alt, Some(a) if mismo_alt_opc(a, q)),
    };
    let img_ok = match &quiero.imagen {
        None => true,
        Some(q) => match &actual.imagen {
            Some(a) => a.as_ref().map(|i| &i.ruta) == q.as_ref().map(|i| &i.ruta),
            None => false,
        },
    };
    campo(&actual.titulo, &quiero.titulo)
        && campo(&actual.tipo, &quiero.tipo)
        && campo(&actual.autor, &quiero.autor)
        && campo(&actual.destacada, &quiero.destacada)
        && campo(&actual.nombre, &quiero.nombre)
        && alt_ok
        && img_ok
}

impl Intencion {
    /// Descripción corta para el registro (sin datos personales más allá del id).
    pub fn descripcion(&self) -> String {
        match self {
            Intencion::AgregarPieza(p) => format!("añadir pieza {}", p.id),
            Intencion::AgregarMarca(e) => format!("añadir marca {}", e.id),
            Intencion::ColocarPortada {
                hueco, elemento, ..
            } => {
                format!("portada: panel {hueco} ← {}", elemento.id)
            }
            Intencion::PonerImagenIntegrante { integrante, .. } => {
                format!("imagen del integrante {integrante}")
            }
            Intencion::Editar { seccion, id, .. } => {
                format!("editar {} {id}", seccion.como_texto())
            }
            Intencion::Ordenar { seccion, .. } => format!("ordenar {}", seccion.como_texto()),
            Intencion::Quitar { seccion, id } => format!("borrar {} {id}", seccion.como_texto()),
            Intencion::QuitarImagenIntegrante { integrante, .. } => {
                format!("quitar imagen del integrante {integrante}")
            }
            Intencion::AgregarIntegrante { id, .. } => format!("añadir integrante {id}"),
        }
    }

    /// Imagen nueva que esta intención publica (subida antes del manifest), si la hay.
    pub fn imagen_nueva(&self) -> Option<&Imagen> {
        match self {
            Intencion::AgregarPieza(p) => Some(&p.imagen),
            Intencion::AgregarMarca(e) => Some(&e.imagen),
            Intencion::ColocarPortada { elemento, .. } => Some(&elemento.imagen),
            Intencion::PonerImagenIntegrante { imagen, .. } => Some(imagen),
            _ => None,
        }
    }

    /// ¿La versión `m` ya refleja esta intención? (para no duplicar ni repetir).
    pub fn presente(&self, m: &Manifest) -> bool {
        match self {
            Intencion::AgregarPieza(p) => m
                .pieza(&p.id)
                .is_some_and(|x| x.imagen.ruta == p.imagen.ruta),
            Intencion::AgregarMarca(e) => m
                .marca
                .iter()
                .any(|x| x.id == e.id && x.imagen.ruta == e.imagen.ruta),
            Intencion::ColocarPortada {
                hueco, elemento, ..
            } => m
                .portada
                .iter()
                .any(|x| x.id == elemento.id && x.orden == *hueco),
            Intencion::PonerImagenIntegrante {
                integrante, imagen, ..
            } => m
                .integrante(integrante)
                .and_then(|p| p.imagen.as_ref())
                .is_some_and(|i| i.ruta == imagen.ruta),
            Intencion::Editar {
                seccion,
                id,
                cambios,
                ..
            } => valores_editables(m, *seccion, id).is_some_and(|v| coincide(&v, cambios)),
            Intencion::Ordenar { seccion, ids } => &m.ids_por_orden(*seccion) == ids,
            Intencion::Quitar { seccion, id } => !m.existe(*seccion, id),
            Intencion::QuitarImagenIntegrante { integrante, ruta } => {
                match m.integrante(integrante) {
                    None => true,
                    Some(p) => !p.imagen.as_ref().is_some_and(|i| &i.ruta == ruta),
                }
            }
            Intencion::AgregarIntegrante { id, nombre } => {
                m.integrante(id).is_some_and(|p| &p.nombre == nombre)
            }
        }
    }

    /// Aplica la intención sobre la versión `m` (sin sellar).
    pub fn aplicar(&self, m: &Manifest, ahora: &str) -> Result<Aplicada, Rechazo> {
        let sin_retirada = |manifest| Aplicada {
            manifest,
            imagen_retirada: None,
            motivo: String::new(),
        };
        match self {
            Intencion::AgregarPieza(p) => {
                if m.pieza(&p.id).is_some() {
                    return Err(Rechazo::Conflicto(
                        "Ya existe una pieza con ese identificador. Pulsa «Recargar».".into(),
                    ));
                }
                if m.integrante(&p.autor).is_none() {
                    return Err(Rechazo::Datos(
                        "El autor ya no está en el equipo (otra persona lo quitó). Elige otro autor."
                            .into(),
                    ));
                }
                Ok(sin_retirada(agregar(m, NuevoElemento::Pieza(p.clone()))))
            }
            Intencion::AgregarMarca(e) => {
                Ok(sin_retirada(agregar(m, NuevoElemento::Marca(e.clone()))))
            }
            Intencion::ColocarPortada {
                hueco,
                elemento,
                ocupante_previo,
            } => {
                let ocupante = m
                    .portada
                    .iter()
                    .find(|x| x.orden == *hueco)
                    .map(|x| x.id.clone());
                if &ocupante != ocupante_previo {
                    return Err(Rechazo::Conflicto(format!(
                        "Otra persona cambió el panel {} de la portada mientras tanto; no se sustituye su imagen.",
                        NOMBRE_HUECO.get(*hueco as usize).copied().unwrap_or("?")
                    )));
                }
                let (manifest, sustituido) = colocar_en_hueco(m, *hueco, elemento.clone());
                Ok(Aplicada {
                    manifest,
                    imagen_retirada: sustituido.map(|s| s.imagen),
                    motivo: format!(
                        "Imagen anterior del panel {} de la portada",
                        NOMBRE_HUECO.get(*hueco as usize).copied().unwrap_or("?")
                    ),
                })
            }
            Intencion::PonerImagenIntegrante {
                integrante,
                imagen,
                alt,
                ruta_previa,
            } => {
                let persona = m
                    .integrante(integrante)
                    .ok_or_else(|| Rechazo::NoExiste(NO_EXISTE.into()))?;
                let actual = persona.imagen.as_ref().map(|i| i.ruta.clone());
                if &actual != ruta_previa {
                    return Err(Rechazo::Conflicto(format!(
                        "Otra persona cambió la imagen de {} mientras tanto; no se sustituye.",
                        persona.nombre
                    )));
                }
                let anterior = persona.imagen.clone();
                let motivo = format!("Imagen anterior de {}", persona.nombre);
                let c = Cambios {
                    imagen: Some(Some(imagen.clone())),
                    alt: Some(Some(alt.clone())),
                    ..Default::default()
                };
                let manifest = editar(m, Seccion::Equipo, integrante, &c, ahora)
                    .ok_or_else(|| Rechazo::NoExiste(NO_EXISTE.into()))?;
                Ok(Aplicada {
                    manifest,
                    imagen_retirada: anterior,
                    motivo,
                })
            }
            Intencion::Editar {
                seccion,
                id,
                cambios,
                antes,
            } => {
                let actuales = valores_editables(m, *seccion, id)
                    .ok_or_else(|| Rechazo::NoExiste(NO_EXISTE.into()))?;
                if !coincide(&actuales, antes) && !coincide(&actuales, cambios) {
                    return Err(Rechazo::Conflicto(
                        "Otra persona cambió esos mismos datos mientras tanto; para no pisarlos no se aplicó tu cambio. Pulsa «Recargar»."
                            .into(),
                    ));
                }
                // (un autor inexistente lo detecta la validación del manifest, como en Node)
                editar(m, *seccion, id, cambios, ahora)
                    .map(sin_retirada)
                    .ok_or_else(|| Rechazo::NoExiste(NO_EXISTE.into()))
            }
            Intencion::Ordenar { seccion, ids } => {
                if *seccion == Seccion::Portada {
                    return Err(Rechazo::Conflicto(
                        "El orden no coincide con lo publicado. Pulsa «Recargar».".into(),
                    ));
                }
                ordenar(m, *seccion, ids).map(sin_retirada).ok_or_else(|| {
                    Rechazo::Conflicto(
                        "El orden no coincide con lo publicado. Pulsa «Recargar».".into(),
                    )
                })
            }
            Intencion::Quitar { seccion, id } => {
                if *seccion == Seccion::Equipo {
                    if m.piezas.iter().any(|p| &p.autor == id) {
                        return Err(Rechazo::Datos("Este integrante es autor de alguna pieza. Cambia el autor de esas piezas o bórralas antes de quitarlo.".into()));
                    }
                    if m.equipo.len() <= 1 {
                        return Err(Rechazo::Datos(
                            "El equipo necesita al menos un integrante.".into(),
                        ));
                    }
                }
                let (manifest, q) =
                    quitar(m, *seccion, id).ok_or_else(|| Rechazo::NoExiste(NO_EXISTE.into()))?;
                Ok(Aplicada {
                    manifest,
                    imagen_retirada: q.imagen,
                    motivo: "Borrado".into(),
                })
            }
            Intencion::QuitarImagenIntegrante { integrante, ruta } => {
                let persona = m.integrante(integrante).ok_or_else(|| {
                    Rechazo::NoExiste("Ese integrante ya no tiene imagen. Pulsa «Recargar».".into())
                })?;
                match &persona.imagen {
                    Some(i) if &i.ruta == ruta => {
                        let motivo = format!("Logo de {}", persona.nombre);
                        let anterior = persona.imagen.clone();
                        let c = Cambios {
                            imagen: Some(None),
                            alt: Some(None),
                            ..Default::default()
                        };
                        let manifest = editar(m, Seccion::Equipo, integrante, &c, ahora)
                            .ok_or_else(|| Rechazo::NoExiste(NO_EXISTE.into()))?;
                        Ok(Aplicada {
                            manifest,
                            imagen_retirada: anterior,
                            motivo,
                        })
                    }
                    _ => Err(Rechazo::NoExiste(
                        "Ese integrante ya no tiene imagen. Pulsa «Recargar».".into(),
                    )),
                }
            }
            Intencion::AgregarIntegrante { id, nombre } => {
                if m.integrante(id).is_some() {
                    return Err(Rechazo::Conflicto(
                        "Otra persona añadió un integrante con ese mismo nombre mientras tanto. Pulsa «Recargar».".into(),
                    ));
                }
                let i = Integrante {
                    id: id.clone(),
                    nombre: nombre.clone(),
                    orden: 0,
                    imagen: None,
                    alt: Opcional::Nulo,
                    creado: ahora.into(),
                    actualizado: ahora.into(),
                    extra: Default::default(),
                };
                Ok(sin_retirada(agregar(m, NuevoElemento::Integrante(i))))
            }
        }
    }
}
