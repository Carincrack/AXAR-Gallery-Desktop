//! Funciones de cambio PURAS (equivalen a las de `src/manifest.js`): reciben un manifest y
//! devuelven uno nuevo, sin tocar el original. Si la subida falla, el que estaba sigue intacto.

use super::{Alt, ElementoImagen, Imagen, Integrante, Manifest, Pieza, Seccion, Tipo};

/// Acceso común a los elementos de las cuatro secciones.
pub trait Elemento: Clone {
    fn id(&self) -> &str;
    fn orden(&self) -> u64;
    fn poner_orden(&mut self, o: u64);
    fn imagen(&self) -> Option<&Imagen>;
    fn poner_actualizado(&mut self, ahora: &str);
}

macro_rules! elemento {
    ($t:ty, $e:ident => $img:expr) => {
        impl Elemento for $t {
            fn id(&self) -> &str {
                &self.id
            }
            fn orden(&self) -> u64 {
                self.orden
            }
            fn poner_orden(&mut self, o: u64) {
                self.orden = o;
            }
            fn imagen(&self) -> Option<&Imagen> {
                let $e = self;
                $img
            }
            fn poner_actualizado(&mut self, ahora: &str) {
                self.actualizado = ahora.to_string();
            }
        }
    };
}

elemento!(Pieza, e => Some(&e.imagen));
elemento!(ElementoImagen, e => Some(&e.imagen));
elemento!(Integrante, e => e.imagen.as_ref());

/// Renumera el orden 0..n-1 respetando el orden actual (orden estable, como `Array.sort`).
fn renumerar<T: Elemento>(lista: &mut [T]) {
    lista.sort_by_key(|e| e.orden());
    for (i, e) in lista.iter_mut().enumerate() {
        e.poner_orden(i as u64);
    }
}

fn agregar_en<T: Elemento>(lista: &mut Vec<T>, mut e: T) {
    let orden = lista.iter().map(|x| x.orden() + 1).max().unwrap_or(0);
    e.poner_orden(orden);
    lista.push(e);
    renumerar(lista);
}

/// Elemento nuevo para [`agregar`].
#[derive(Debug, Clone, PartialEq)]
pub enum NuevoElemento {
    Pieza(Pieza),
    Portada(ElementoImagen),
    Marca(ElementoImagen),
    Integrante(Integrante),
}

impl NuevoElemento {
    pub fn seccion(&self) -> Seccion {
        match self {
            NuevoElemento::Pieza(_) => Seccion::Piezas,
            NuevoElemento::Portada(_) => Seccion::Portada,
            NuevoElemento::Marca(_) => Seccion::Marca,
            NuevoElemento::Integrante(_) => Seccion::Equipo,
        }
    }
}

/// `agregar(m, seccion, elemento)`: añade al final de su sección.
pub fn agregar(m: &Manifest, e: NuevoElemento) -> Manifest {
    let mut n = m.clone();
    match e {
        NuevoElemento::Pieza(p) => agregar_en(&mut n.piezas, p),
        NuevoElemento::Portada(p) => agregar_en(&mut n.portada, p),
        NuevoElemento::Marca(p) => agregar_en(&mut n.marca, p),
        NuevoElemento::Integrante(p) => agregar_en(&mut n.equipo, p),
    }
    n
}

/// Cambios de [`editar`]. `None` = no se toca (como `undefined` en JS).
/// Solo se aplican los permitidos en cada sección:
/// piezas: titulo, tipo, autor, alt, destacada · portada/marca: titulo, alt · equipo: nombre, alt, imagen.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cambios {
    pub titulo: Option<String>,
    pub tipo: Option<Tipo>,
    pub autor: Option<String>,
    /// `Some(None)` = poner `null` (solo tiene sentido en equipo).
    pub alt: Option<Option<Alt>>,
    pub destacada: Option<bool>,
    pub nombre: Option<String>,
    /// `Some(None)` = quitar la imagen (equipo).
    pub imagen: Option<Option<Imagen>>,
}

impl Cambios {
    pub fn esta_vacio(&self) -> bool {
        *self == Cambios::default()
    }
}

/// `editar(m, seccion, id, cambios, ahora)`: `None` si el elemento no existe.
pub fn editar(m: &Manifest, s: Seccion, id: &str, c: &Cambios, ahora: &str) -> Option<Manifest> {
    let mut n = m.clone();
    match s {
        Seccion::Piezas => {
            let el = n.piezas.iter_mut().find(|e| e.id == id)?;
            if let Some(v) = &c.titulo {
                el.titulo = v.clone();
            }
            if let Some(v) = c.tipo {
                el.tipo = v;
            }
            if let Some(v) = &c.autor {
                el.autor = v.clone();
            }
            if let Some(Some(v)) = &c.alt {
                el.alt = v.clone();
            }
            if let Some(v) = c.destacada {
                el.destacada = v;
            }
            el.actualizado = ahora.into();
        }
        Seccion::Portada | Seccion::Marca => {
            let lista = if s == Seccion::Portada {
                &mut n.portada
            } else {
                &mut n.marca
            };
            let el = lista.iter_mut().find(|e| e.id == id)?;
            if let Some(v) = &c.titulo {
                el.titulo = v.clone();
            }
            if let Some(Some(v)) = &c.alt {
                el.alt = v.clone();
            }
            el.actualizado = ahora.into();
        }
        Seccion::Equipo => {
            let el = n.equipo.iter_mut().find(|e| e.id == id)?;
            if let Some(v) = &c.nombre {
                el.nombre = v.clone();
            }
            if let Some(v) = &c.alt {
                el.alt = super::Opcional::desde(v.clone());
            }
            if let Some(v) = &c.imagen {
                el.imagen = v.clone();
            }
            el.actualizado = ahora.into();
        }
    }
    Some(n)
}

/// Lo que se quitó con [`quitar`].
#[derive(Debug, Clone, PartialEq)]
pub struct Quitado {
    pub id: String,
    pub imagen: Option<Imagen>,
}

fn quitar_de<T: Elemento>(lista: &mut Vec<T>, id: &str, renumera: bool) -> Option<Quitado> {
    let i = lista.iter().position(|e| e.id() == id)?;
    let e = lista.remove(i);
    if renumera {
        renumerar(lista);
    }
    Some(Quitado {
        id: e.id().to_string(),
        imagen: e.imagen().cloned(),
    })
}

/// `quitar(m, seccion, id)`. En la portada el orden es el panel: los demás no se mueven.
pub fn quitar(m: &Manifest, s: Seccion, id: &str) -> Option<(Manifest, Quitado)> {
    let mut n = m.clone();
    let q = match s {
        Seccion::Piezas => quitar_de(&mut n.piezas, id, true),
        Seccion::Portada => quitar_de(&mut n.portada, id, false),
        Seccion::Marca => quitar_de(&mut n.marca, id, true),
        Seccion::Equipo => quitar_de(&mut n.equipo, id, true),
    }?;
    Some((n, q))
}

/// `colocarEnHueco(m, hueco, elemento)`: pone una imagen en un panel de la portada (0–3),
/// sustituyendo la que hubiera. Devuelve el manifest y el elemento sustituido.
pub fn colocar_en_hueco(
    m: &Manifest,
    hueco: u64,
    mut e: ElementoImagen,
) -> (Manifest, Option<ElementoImagen>) {
    let mut n = m.clone();
    let sustituido = n
        .portada
        .iter()
        .position(|x| x.orden == hueco)
        .map(|i| n.portada.remove(i));
    e.orden = hueco;
    n.portada.push(e);
    n.portada.sort_by_key(|x| x.orden);
    (n, sustituido)
}

fn ordenar_en<T: Elemento>(lista: &mut [T], ids: &[String]) -> bool {
    let mut actuales: Vec<&str> = lista.iter().map(|e| e.id()).collect();
    actuales.sort_unstable();
    let mut pedidos: Vec<&str> = ids.iter().map(String::as_str).collect();
    pedidos.sort_unstable();
    if actuales != pedidos {
        return false;
    }
    for e in lista.iter_mut() {
        let pos = ids.iter().position(|x| x == e.id()).expect("comprobado");
        e.poner_orden(pos as u64);
    }
    renumerar(lista);
    true
}

/// `ordenar(m, seccion, ids)`: `ids` debe contener exactamente los de la sección.
pub fn ordenar(m: &Manifest, s: Seccion, ids: &[String]) -> Option<Manifest> {
    let mut n = m.clone();
    let ok = match s {
        Seccion::Piezas => ordenar_en(&mut n.piezas, ids),
        Seccion::Portada => ordenar_en(&mut n.portada, ids),
        Seccion::Marca => ordenar_en(&mut n.marca, ids),
        Seccion::Equipo => ordenar_en(&mut n.equipo, ids),
    };
    ok.then_some(n)
}

/// `sellar(m, revisionAnterior)`: revisión siguiente y fecha.
pub fn sellar(m: &Manifest, revision_anterior: u64, ahora: &str) -> Manifest {
    let mut n = m.clone();
    n.revision = revision_anterior + 1;
    n.actualizado = Some(ahora.into());
    n
}
