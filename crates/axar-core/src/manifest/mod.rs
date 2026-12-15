//! El manifest: el único «índice» de la galería (`/axar-gallery/manifest.json`).
//!
//! Tipos EXACTOS del esquema `schemaVersion: 1` del panel Node (README, «Esquema del manifest»).
//! La galería pública depende de él: no se cambia ni estructura ni semántica.
//!
//! Fidelidad de la serialización (comprobada con fixtures generados por el propio Node):
//! - Mismo formato que `JSON.stringify(m, null, 2)`: sangría de 2 espacios, sin escapar
//!   caracteres no ASCII ni `/`, números enteros sin `.0` (`ssim: 1`, no `1.0`).
//! - Orden de claves CANÓNICO: el que produce el panel en su flujo normal
//!   (manifest: `schemaVersion, revision, actualizado, equipo, piezas, portada, marca`;
//!   pieza: `id, titulo, alt, imagen, creado, actualizado, tipo, autor, destacada, orden`;
//!   portada/marca: `id, titulo, alt, imagen, creado, actualizado, orden`;
//!   integrante: `id, nombre, orden, imagen, alt, creado, actualizado` (el de `manifestVacio`);
//!   imagen: `ruta, fileId, ancho, alto, bytes, formato, calidad`; calidad: `decision, ssim, psnr`).
//!   Node conserva el orden de inserción, así que un integrante añadido con «+ Integrante» lleva
//!   `orden` al final en Node y en tercera posición aquí. El JSON es semánticamente idéntico
//!   (la galería usa `JSON.parse`); los fixtures lo comprueban byte a byte donde el orden coincide
//!   y por valor en todos los casos.
//! - Campos desconocidos: se CONSERVAN (no se pierde nada que otra versión haya escrito), al final
//!   de su objeto y en orden alfabético.
//! - Ausente frente a `null` se distingue donde el esquema lo permite ([`Opcional`]).

mod cambios;
mod validacion;

pub use cambios::*;
pub use validacion::{validar, validar_alt, validar_valor};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

pub const VERSION_ESQUEMA: u64 = 1;
pub const CARPETA_RAIZ: &str = "/axar-gallery";
pub const RUTA_MANIFEST: &str = "/axar-gallery/manifest.json";
/// Carpeta de archivos de control (turno de edición). La galería pública no la lee.
pub const CARPETA_CONTROL: &str = "/axar-gallery/_control";
pub const RUTA_TURNO: &str = "/axar-gallery/_control/turno.json";
/// La portada tiene 4 paneles (Arte, Conceptos, Edits, Modelos); `orden` = número de panel.
pub const HUECOS_PORTADA: u64 = 4;
pub const NOMBRE_HUECO: [&str; 4] = ["Arte", "Conceptos", "Edits", "Modelos"];
pub const MAX_TITULO: usize = 120;
pub const MAX_ALT: usize = 300;
pub const MAX_NOMBRE: usize = 60;

/// Valor que puede faltar, ser `null` o tener contenido (se conserva tal cual al reescribir).
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Opcional<T> {
    #[default]
    Ausente,
    Nulo,
    Valor(T),
}

impl<T> Opcional<T> {
    pub fn es_ausente(&self) -> bool {
        matches!(self, Opcional::Ausente)
    }
    pub fn valor(&self) -> Option<&T> {
        match self {
            Opcional::Valor(v) => Some(v),
            _ => None,
        }
    }
    pub fn desde(o: Option<T>) -> Self {
        match o {
            Some(v) => Opcional::Valor(v),
            None => Opcional::Nulo,
        }
    }
}

impl<T: Serialize> Serialize for Opcional<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Opcional::Valor(v) => v.serialize(s),
            _ => s.serialize_none(),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Opcional<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Opcional::desde(Option::<T>::deserialize(d)?))
    }
}

/// Enteros como los acepta JavaScript (`Number.isInteger`): `3` y `3.0` valen lo mismo.
mod entero {
    use serde::de::{self, Visitor};
    use serde::{Deserializer, Serializer};
    use std::fmt;

    pub fn serialize<S: Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_u64(*v)
    }

    struct V;
    impl Visitor<'_> for V {
        type Value = u64;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("un entero ≥ 0")
        }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<u64, E> {
            Ok(v)
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<u64, E> {
            u64::try_from(v).map_err(|_| E::custom("entero negativo"))
        }
        fn visit_f64<E: de::Error>(self, v: f64) -> Result<u64, E> {
            if v.is_finite() && v.fract() == 0.0 && (0.0..1.8e19).contains(&v) {
                Ok(v as u64)
            } else {
                Err(E::custom("no es un entero ≥ 0"))
            }
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
        d.deserialize_any(V)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tipo {
    Arte,
    Conceptos,
    Edits,
    Modelos,
}

impl Tipo {
    pub const TODOS: [Tipo; 4] = [Tipo::Arte, Tipo::Conceptos, Tipo::Edits, Tipo::Modelos];
    pub fn como_texto(self) -> &'static str {
        match self {
            Tipo::Arte => "arte",
            Tipo::Conceptos => "conceptos",
            Tipo::Edits => "edits",
            Tipo::Modelos => "modelos",
        }
    }
    /// Nombre visible (`NOMBRE_TIPO`).
    pub fn nombre(self) -> &'static str {
        match self {
            Tipo::Arte => "Arte",
            Tipo::Conceptos => "Conceptos",
            Tipo::Edits => "Edits",
            Tipo::Modelos => "Modelos",
        }
    }
    pub fn desde_texto(t: &str) -> Option<Tipo> {
        Tipo::TODOS.into_iter().find(|x| x.como_texto() == t)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Seccion {
    Piezas,
    Portada,
    Marca,
    Equipo,
}

impl Seccion {
    /// Mismo orden que `SECCIONES` del panel.
    pub const TODAS: [Seccion; 4] = [
        Seccion::Piezas,
        Seccion::Portada,
        Seccion::Marca,
        Seccion::Equipo,
    ];
    pub fn como_texto(self) -> &'static str {
        match self {
            Seccion::Piezas => "piezas",
            Seccion::Portada => "portada",
            Seccion::Marca => "marca",
            Seccion::Equipo => "equipo",
        }
    }
    pub fn desde_texto(t: &str) -> Option<Seccion> {
        Seccion::TODAS.into_iter().find(|x| x.como_texto() == t)
    }
}

/// Formatos que pueden aparecer en `imagen.formato`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormatoImagen {
    Webp,
    Avif,
    Jpeg,
    Png,
    Gif,
}

impl FormatoImagen {
    pub fn como_texto(self) -> &'static str {
        match self {
            FormatoImagen::Webp => "webp",
            FormatoImagen::Avif => "avif",
            FormatoImagen::Jpeg => "jpeg",
            FormatoImagen::Png => "png",
            FormatoImagen::Gif => "gif",
        }
    }
    /// Extensión del archivo (`EXTENSIONES` del panel: jpeg → jpg).
    pub fn extension(self) -> &'static str {
        match self {
            FormatoImagen::Jpeg => "jpg",
            otro => otro.como_texto(),
        }
    }
    pub fn mime(self) -> &'static str {
        match self {
            FormatoImagen::Webp => "image/webp",
            FormatoImagen::Avif => "image/avif",
            FormatoImagen::Jpeg => "image/jpeg",
            FormatoImagen::Png => "image/png",
            FormatoImagen::Gif => "image/gif",
        }
    }
    pub fn desde_texto(t: &str) -> Option<FormatoImagen> {
        [
            FormatoImagen::Webp,
            FormatoImagen::Avif,
            FormatoImagen::Jpeg,
            FormatoImagen::Png,
            FormatoImagen::Gif,
        ]
        .into_iter()
        .find(|f| f.como_texto() == t)
    }
}

/// Texto alternativo en los dos idiomas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Alt {
    pub es: String,
    pub en: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Alt {
    pub fn nuevo(es: &str, en: &str) -> Self {
        Alt {
            es: es.into(),
            en: en.into(),
            extra: Map::new(),
        }
    }
}

/// Informe de calidad (`psnr: null` = idéntica). `ssim`/`psnr` se guardan como el número JSON
/// leído, para reescribirlos byte a byte igual.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Calidad {
    pub decision: String,
    #[serde(default, skip_serializing_if = "Opcional::es_ausente")]
    pub ssim: Opcional<Value>,
    #[serde(default, skip_serializing_if = "Opcional::es_ausente")]
    pub psnr: Opcional<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Calidad {
    /// Desde las métricas de compresión (`None` o infinito → `null`, como `redondear` del panel).
    pub fn nueva(decision: &str, ssim: Option<f64>, psnr: Option<f64>) -> Self {
        let num = |v: Option<f64>| match v {
            Some(n) => match crate::js::numero_json(n) {
                Value::Null => Opcional::Nulo,
                otro => Opcional::Valor(otro),
            },
            None => Opcional::Nulo,
        };
        Calidad {
            decision: decision.into(),
            ssim: num(ssim),
            psnr: num(psnr),
            extra: Map::new(),
        }
    }
    pub fn ssim(&self) -> Option<f64> {
        self.ssim.valor().and_then(Value::as_f64)
    }
    pub fn psnr(&self) -> Option<f64> {
        self.psnr.valor().and_then(Value::as_f64)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Imagen {
    pub ruta: String,
    #[serde(rename = "fileId")]
    pub file_id: String,
    #[serde(with = "entero")]
    pub ancho: u64,
    #[serde(with = "entero")]
    pub alto: u64,
    #[serde(with = "entero")]
    pub bytes: u64,
    pub formato: FormatoImagen,
    pub calidad: Calidad,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Imagen {
    /// Nombre del archivo («canon-3f9a1c2b7d.avif»).
    pub fn archivo(&self) -> &str {
        archivo_de(&self.ruta)
    }
}

/// Última parte de una ruta: `"/a/b/c.webp"` → `"c.webp"`.
pub fn archivo_de(ruta: &str) -> &str {
    ruta.rsplit('/').next().unwrap_or(ruta)
}

/// Carpeta que contiene una ruta: `"/a/b/c.webp"` → `"/a/b"`.
pub fn carpeta_de(ruta: &str) -> &str {
    match ruta.rfind('/') {
        Some(i) => &ruta[..i],
        None => "",
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Integrante {
    pub id: String,
    pub nombre: String,
    #[serde(with = "entero")]
    pub orden: u64,
    pub imagen: Option<Imagen>,
    #[serde(default, skip_serializing_if = "Opcional::es_ausente")]
    pub alt: Opcional<Alt>,
    pub creado: String,
    pub actualizado: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pieza {
    pub id: String,
    pub titulo: String,
    pub alt: Alt,
    pub imagen: Imagen,
    pub creado: String,
    pub actualizado: String,
    pub tipo: Tipo,
    pub autor: String,
    pub destacada: bool,
    #[serde(with = "entero")]
    pub orden: u64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Elemento de `portada` (orden = panel 0–3) o de `marca`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementoImagen {
    pub id: String,
    pub titulo: String,
    pub alt: Alt,
    pub imagen: Imagen,
    pub creado: String,
    pub actualizado: String,
    #[serde(with = "entero")]
    pub orden: u64,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    #[serde(rename = "schemaVersion", with = "entero")]
    pub schema_version: u64,
    #[serde(with = "entero")]
    pub revision: u64,
    pub actualizado: Option<String>,
    pub equipo: Vec<Integrante>,
    pub piezas: Vec<Pieza>,
    pub portada: Vec<ElementoImagen>,
    pub marca: Vec<ElementoImagen>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Por qué no se puede usar un texto como manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestNoValido {
    pub errores: Vec<String>,
}

impl std::fmt::Display for ManifestNoValido {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let primeros: Vec<&str> = self.errores.iter().take(5).map(String::as_str).collect();
        write!(f, "manifest no válido: {}", primeros.join(" | "))
    }
}

impl std::error::Error for ManifestNoValido {}

impl Manifest {
    /// `manifestVacio()`: el de partida cuando aún no existe ninguno.
    pub fn vacio(ahora: &str) -> Manifest {
        let integrante = |n: u64| Integrante {
            id: format!("integrante-{n}"),
            nombre: format!("Integrante {n}"),
            orden: n - 1,
            imagen: None,
            alt: Opcional::Nulo,
            creado: ahora.into(),
            actualizado: ahora.into(),
            extra: Map::new(),
        };
        Manifest {
            schema_version: VERSION_ESQUEMA,
            revision: 0,
            actualizado: None,
            equipo: vec![integrante(1), integrante(2)],
            piezas: vec![],
            portada: vec![],
            marca: vec![],
            extra: Map::new(),
        }
    }

    /// Lee un manifest remoto: JSON → validación (idéntica a Node) → tipos.
    /// Un JSON roto da `["El manifest no es un objeto"]`, como `validarManifest(null)`.
    pub fn desde_texto(texto: &str) -> Result<Manifest, ManifestNoValido> {
        let valor: Value = serde_json::from_str(texto).unwrap_or(Value::Null);
        Manifest::desde_valor(valor)
    }

    pub fn desde_valor(valor: Value) -> Result<Manifest, ManifestNoValido> {
        let errores = validar_valor(&valor);
        if !errores.is_empty() {
            return Err(ManifestNoValido { errores });
        }
        serde_json::from_value(valor).map_err(|e| ManifestNoValido {
            errores: vec![format!("el manifest tiene un formato inesperado ({e})")],
        })
    }

    /// `JSON.stringify(m, null, 2)`.
    pub fn a_texto(&self) -> String {
        serde_json::to_string_pretty(self).expect("el manifest siempre se puede serializar")
    }

    pub fn a_valor(&self) -> Value {
        serde_json::to_value(self).expect("el manifest siempre se puede serializar")
    }

    /// Todas las rutas de imagen que usa (para detectar archivos sueltos).
    pub fn rutas_usadas(&self) -> BTreeSet<String> {
        let mut r = BTreeSet::new();
        for p in &self.equipo {
            if let Some(i) = &p.imagen {
                r.insert(i.ruta.clone());
            }
        }
        for p in &self.piezas {
            r.insert(p.imagen.ruta.clone());
        }
        for p in self.portada.iter().chain(&self.marca) {
            r.insert(p.imagen.ruta.clone());
        }
        r
    }

    pub fn integrante(&self, id: &str) -> Option<&Integrante> {
        self.equipo.iter().find(|p| p.id == id)
    }
    pub fn pieza(&self, id: &str) -> Option<&Pieza> {
        self.piezas.iter().find(|p| p.id == id)
    }
    pub fn lista_imagenes(&self, s: Seccion) -> Option<&Vec<ElementoImagen>> {
        match s {
            Seccion::Portada => Some(&self.portada),
            Seccion::Marca => Some(&self.marca),
            _ => None,
        }
    }

    /// `buscar(m, seccion, id)`: ¿existe? y su imagen (si tiene).
    pub fn existe(&self, s: Seccion, id: &str) -> bool {
        self.ids(s).iter().any(|x| x == id)
    }

    /// Imagen del elemento `id` de una sección.
    pub fn imagen_de(&self, s: Seccion, id: &str) -> Option<&Imagen> {
        match s {
            Seccion::Equipo => self.integrante(id).and_then(|p| p.imagen.as_ref()),
            Seccion::Piezas => self.pieza(id).map(|p| &p.imagen),
            _ => self
                .lista_imagenes(s)?
                .iter()
                .find(|e| e.id == id)
                .map(|e| &e.imagen),
        }
    }

    /// Ids de una sección en el orden de la lista.
    pub fn ids(&self, s: Seccion) -> Vec<String> {
        match s {
            Seccion::Equipo => self.equipo.iter().map(|e| e.id.clone()).collect(),
            Seccion::Piezas => self.piezas.iter().map(|e| e.id.clone()).collect(),
            Seccion::Portada => self.portada.iter().map(|e| e.id.clone()).collect(),
            Seccion::Marca => self.marca.iter().map(|e| e.id.clone()).collect(),
        }
    }

    /// Ids ordenados por su campo `orden` (lo que se ve en pantalla).
    pub fn ids_por_orden(&self, s: Seccion) -> Vec<String> {
        let mut v: Vec<(u64, String)> = match s {
            Seccion::Equipo => self
                .equipo
                .iter()
                .map(|e| (e.orden, e.id.clone()))
                .collect(),
            Seccion::Piezas => self
                .piezas
                .iter()
                .map(|e| (e.orden, e.id.clone()))
                .collect(),
            Seccion::Portada => self
                .portada
                .iter()
                .map(|e| (e.orden, e.id.clone()))
                .collect(),
            Seccion::Marca => self.marca.iter().map(|e| (e.orden, e.id.clone())).collect(),
        };
        v.sort_by_key(|x| x.0);
        v.into_iter().map(|x| x.1).collect()
    }
}

/// `carpetaPara(seccion, tipo)`: carpeta de ImageKit de cada imagen.
pub fn carpeta_para(s: Seccion, tipo: Option<Tipo>) -> String {
    match (s, tipo) {
        (Seccion::Piezas, Some(t)) => format!("{CARPETA_RAIZ}/piezas/{}", t.como_texto()),
        (Seccion::Piezas, None) => format!("{CARPETA_RAIZ}/piezas/undefined"),
        (otra, _) => format!("{CARPETA_RAIZ}/{}", otra.como_texto()),
    }
}

/// Todas las carpetas que maneja el panel (se listan una a una: el listado no es recursivo).
pub fn carpetas_gestionadas() -> Vec<String> {
    let mut v = vec![
        CARPETA_RAIZ.to_string(),
        carpeta_para(Seccion::Portada, None),
        carpeta_para(Seccion::Marca, None),
        carpeta_para(Seccion::Equipo, None),
    ];
    v.extend(
        Tipo::TODOS
            .iter()
            .map(|t| carpeta_para(Seccion::Piezas, Some(*t))),
    );
    v
}

/// ¿Ruta de imagen permitida? (`RE_RUTA` del panel)
/// `^/axar-gallery/(piezas/(arte|conceptos|edits|modelos)|equipo|marca|portada)/[a-z0-9-]+\.(webp|avif|jpg|png|gif)$`
pub fn ruta_permitida(ruta: &str) -> bool {
    let Some(resto) = ruta.strip_prefix("/axar-gallery/") else {
        return false;
    };
    let carpetas = [
        "piezas/arte/",
        "piezas/conceptos/",
        "piezas/edits/",
        "piezas/modelos/",
        "equipo/",
        "marca/",
        "portada/",
    ];
    let Some(archivo) = carpetas.iter().find_map(|c| resto.strip_prefix(c)) else {
        return false;
    };
    let Some((base, ext)) = archivo.rsplit_once('.') else {
        return false;
    };
    !base.is_empty()
        && base
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && matches!(ext, "webp" | "avif" | "jpg" | "png" | "gif")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn vacio_es_valido_y_se_escribe_como_node() {
        let m = Manifest::vacio("2026-12-15T08:00:00.000Z");
        assert!(validar(&m).is_empty());
        let t = m.a_texto();
        assert!(t.starts_with("{\n  \"schemaVersion\": 1,\n  \"revision\": 0,\n  \"actualizado\": null,\n  \"equipo\": [\n    {\n      \"id\": \"integrante-1\""));
        assert!(t.contains("\"piezas\": [],"));
        assert_eq!(Manifest::desde_texto(&t).unwrap(), m);
    }

    #[test]
    fn rutas() {
        assert!(ruta_permitida("/axar-gallery/piezas/arte/t-abc.webp"));
        assert!(ruta_permitida("/axar-gallery/equipo/x-1.png"));
        assert!(!ruta_permitida("/axar-gallery/../secreto.webp"));
        assert!(!ruta_permitida("/axar-gallery/piezas/otros/x.webp"));
        assert!(!ruta_permitida("/axar-gallery/marca/X.webp"));
        assert!(!ruta_permitida("/axar-gallery/marca/x.jpeg"));
        assert!(!ruta_permitida("/axar-gallery/marca/a.b.webp"));
        assert!(!ruta_permitida("/axar-gallery/marca/.webp"));
        assert_eq!(carpetas_gestionadas().len(), 8);
    }

    #[test]
    fn json_roto_no_es_objeto() {
        assert_eq!(
            Manifest::desde_texto("{no json").unwrap_err().errores,
            vec!["El manifest no es un objeto".to_string()]
        );
    }
}
