//! Validación del manifest, port literal de `validarManifest` (`src/manifest.js`).
//!
//! Trabaja sobre el JSON genérico (`serde_json::Value`) para reproducir la semántica de
//! JavaScript (un `3.0` es entero, un campo que falta es `undefined`, etc.) y devuelve los
//! MISMOS mensajes, en el mismo orden. Lista vacía = válido. Los fixtures dorados generados
//! con Node lo comprueban caso a caso.
//!
//! Diferencias deliberadas (casos que Node no maneja bien):
//! - Un elemento `null` dentro de una lista hacía fallar a Node con un `TypeError`
//!   (error 500); aquí se informa `«sección[i]: no es un objeto»`.
//! - Un `id` que no es texto (p. ej. un número) Node lo convertía a texto para el patrón;
//!   aquí es «id no válido».
//! - Fechas: se acepta el formato estándar de ECMAScript (ver [`crate::fecha`]).

use super::{
    carpeta_para, ruta_permitida, Manifest, Seccion, Tipo, HUECOS_PORTADA, MAX_ALT, MAX_NOMBRE,
    MAX_TITULO, VERSION_ESQUEMA,
};
use crate::fecha::es_fecha;
use crate::js::{a_texto_js, es_entero_no_negativo, es_entero_positivo, longitud_js, trim_js};
use crate::nombres::es_id_valido;
use serde_json::{Map, Value};
use std::collections::HashSet;

/// `esTexto(v, max)`: texto no vacío tras `trim` y de longitud ≤ max (unidades UTF-16).
fn es_texto(v: Option<&Value>, max: usize) -> bool {
    match v {
        Some(Value::String(s)) => !trim_js(s).is_empty() && longitud_js(s) <= max,
        _ => false,
    }
}

fn es_fecha_valor(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::String(s)) if es_fecha(s))
}

/// Propiedad de un valor como la leería JS (`undefined` si no es objeto o no existe).
fn prop<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(k),
        _ => None,
    }
}

/// «Verdadero» en JS (`!!v`).
fn verdadero(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `validarAlt(alt)`.
pub fn validar_alt(alt: Option<&Value>) -> bool {
    verdadero(alt) && {
        let a = alt.expect("verdadero implica Some");
        es_texto(prop(a, "es"), MAX_ALT) && es_texto(prop(a, "en"), MAX_ALT)
    }
}

fn validar_imagen(
    img: Option<&Value>,
    carpeta_esperada: Option<&str>,
    donde: &str,
    errores: &mut Vec<String>,
) {
    let img = match img {
        Some(v @ (Value::Object(_) | Value::Array(_))) => v,
        _ => {
            errores.push(format!("{donde}: falta la imagen"));
            return;
        }
    };
    match prop(img, "ruta") {
        Some(Value::String(r)) if ruta_permitida(r) => {
            if let Some(c) = carpeta_esperada {
                if !r.starts_with(&format!("{c}/")) {
                    errores.push(format!("{donde}: la imagen no está en su carpeta ({c})"));
                }
            }
        }
        _ => errores.push(format!("{donde}: ruta de imagen no válida")),
    }
    if !matches!(prop(img, "fileId"), Some(Value::String(s)) if !s.is_empty()) {
        errores.push(format!("{donde}: falta fileId"));
    }
    for campo in ["ancho", "alto", "bytes"] {
        if !es_entero_positivo(prop(img, campo)) {
            errores.push(format!("{donde}: {campo} debe ser un entero positivo"));
        }
    }
    if !matches!(prop(img, "formato"), Some(Value::String(f)) if ["webp", "avif", "jpeg", "png", "gif"].contains(&f.as_str()))
    {
        errores.push(format!("{donde}: formato no válido"));
    }
    let calidad_ok = match prop(img, "calidad") {
        Some(c) if verdadero(Some(c)) => matches!(prop(c, "decision"), Some(Value::String(_))),
        _ => false,
    };
    if !calidad_ok {
        errores.push(format!("{donde}: falta el informe de calidad"));
    }
}

/// Clave de igualdad «SameValueZero» para conjuntos (ids y huecos).
fn clave(v: Option<&Value>) -> String {
    match v {
        None => "u:".into(),
        Some(Value::Number(n)) => {
            let x = n.as_f64().unwrap_or(f64::NAN);
            format!("n:{}", if x == 0.0 { 0.0 } else { x })
        }
        Some(Value::String(s)) => format!("s:{s}"),
        Some(otro) => format!("o:{otro}"),
    }
}

fn validar_comunes(el: &Value, donde: &str, errores: &mut Vec<String>, ids: &mut HashSet<String>) {
    let id = prop(el, "id");
    match id {
        Some(Value::String(s)) if es_id_valido(s) => {
            if ids.contains(&clave(id)) {
                errores.push(format!("{donde}: id repetido ({s})"));
            }
        }
        _ => errores.push(format!("{donde}: id no válido")),
    }
    ids.insert(clave(id));
    if !es_entero_no_negativo(prop(el, "orden")) {
        errores.push(format!("{donde}: orden debe ser un entero ≥ 0"));
    }
    if !es_fecha_valor(prop(el, "creado")) || !es_fecha_valor(prop(el, "actualizado")) {
        errores.push(format!("{donde}: fechas no válidas"));
    }
}

fn lista<'a>(m: &'a Value, s: &str) -> Option<&'a Vec<Value>> {
    prop(m, s).and_then(Value::as_array)
}

/// `validarManifest(m)` sobre JSON genérico.
pub fn validar_valor(m: &Value) -> Vec<String> {
    let vacio = Value::Object(Map::new());
    let m = match m {
        Value::Object(_) => m,
        Value::Array(_) => &vacio, // en JS un array es un objeto sin esas propiedades
        _ => return vec!["El manifest no es un objeto".into()],
    };
    let mut errores = Vec::new();
    let sv = prop(m, "schemaVersion").and_then(Value::as_f64);
    if sv != Some(VERSION_ESQUEMA as f64) {
        errores.push(format!("schemaVersion debe ser {VERSION_ESQUEMA}"));
    }
    if !es_entero_no_negativo(prop(m, "revision")) {
        errores.push("revision debe ser un entero ≥ 0".into());
    }
    let act = prop(m, "actualizado");
    if act != Some(&Value::Null) && !es_fecha_valor(act) {
        errores.push("actualizado debe ser una fecha o null".into());
    }
    for s in ["piezas", "portada", "marca", "equipo"] {
        if lista(m, s).is_none() {
            errores.push(format!("{s} debe ser una lista"));
        }
    }
    if !errores.is_empty() {
        return errores;
    }

    let mut ids = HashSet::new();
    let mut ids_equipo = HashSet::new();
    let comprobar_objeto = |p: &Value, donde: &str, errores: &mut Vec<String>| -> bool {
        if p.is_null() {
            errores.push(format!("{donde}: no es un objeto"));
            false
        } else {
            true
        }
    };

    for (i, p) in lista(m, "equipo").expect("comprobado").iter().enumerate() {
        let donde = format!("equipo[{i}]");
        if !comprobar_objeto(p, &donde, &mut errores) {
            continue;
        }
        validar_comunes(p, &donde, &mut errores, &mut ids);
        ids_equipo.insert(clave(prop(p, "id")));
        if !es_texto(prop(p, "nombre"), MAX_NOMBRE) {
            errores.push(format!("{donde}: falta el nombre"));
        }
        if prop(p, "imagen") != Some(&Value::Null) {
            let carpeta = carpeta_para(Seccion::Equipo, None);
            validar_imagen(prop(p, "imagen"), Some(&carpeta), &donde, &mut errores);
            if !validar_alt(prop(p, "alt")) {
                errores.push(format!(
                    "{donde}: falta el texto alternativo en español e inglés"
                ));
            }
        }
    }
    for (i, p) in lista(m, "piezas").expect("comprobado").iter().enumerate() {
        let donde = format!("piezas[{i}]");
        if !comprobar_objeto(p, &donde, &mut errores) {
            continue;
        }
        validar_comunes(p, &donde, &mut errores, &mut ids);
        if !es_texto(prop(p, "titulo"), MAX_TITULO) {
            errores.push(format!("{donde}: falta el título"));
        }
        let tipo = match prop(p, "tipo") {
            Some(Value::String(t)) => Tipo::desde_texto(t),
            _ => None,
        };
        if tipo.is_none() {
            errores.push(format!("{donde}: tipo no válido"));
        }
        if !ids_equipo.contains(&clave(prop(p, "autor"))) {
            errores.push(format!("{donde}: el autor no está en el equipo"));
        }
        if !matches!(prop(p, "destacada"), Some(Value::Bool(_))) {
            errores.push(format!("{donde}: destacada debe ser sí/no"));
        }
        if !validar_alt(prop(p, "alt")) {
            errores.push(format!(
                "{donde}: falta el texto alternativo en español e inglés"
            ));
        }
        let carpeta = tipo.map(|t| carpeta_para(Seccion::Piezas, Some(t)));
        validar_imagen(prop(p, "imagen"), carpeta.as_deref(), &donde, &mut errores);
    }
    let mut huecos = HashSet::new();
    for (i, p) in lista(m, "portada").expect("comprobado").iter().enumerate() {
        if p.is_null() {
            continue; // se informa abajo, en los comunes
        }
        let orden = prop(p, "orden");
        let en_rango = orden
            .and_then(Value::as_f64)
            .is_some_and(|o| o.fract() == 0.0 && o >= 0.0 && o < HUECOS_PORTADA as f64);
        if !en_rango {
            errores.push(format!("portada[{i}]: el panel debe ser 0, 1, 2 o 3"));
        }
        if huecos.contains(&clave(orden)) {
            errores.push(format!(
                "portada[{i}]: dos imágenes en el mismo panel ({})",
                a_texto_js(orden)
            ));
        }
        huecos.insert(clave(orden));
    }
    for s in ["portada", "marca"] {
        for (i, p) in lista(m, s).expect("comprobado").iter().enumerate() {
            let donde = format!("{s}[{i}]");
            if !comprobar_objeto(p, &donde, &mut errores) {
                continue;
            }
            validar_comunes(p, &donde, &mut errores, &mut ids);
            let titulo = prop(p, "titulo");
            if titulo != Some(&Value::String(String::new())) && !es_texto(titulo, MAX_TITULO) {
                errores.push(format!("{donde}: título demasiado largo"));
            }
            if !validar_alt(prop(p, "alt")) {
                errores.push(format!(
                    "{donde}: falta el texto alternativo en español e inglés"
                ));
            }
            let carpeta = carpeta_para(Seccion::desde_texto(s).expect("sección fija"), None);
            validar_imagen(prop(p, "imagen"), Some(&carpeta), &donde, &mut errores);
        }
    }
    errores
}

/// Valida un manifest ya tipado (p. ej. antes de subirlo).
pub fn validar(m: &Manifest) -> Vec<String> {
    validar_valor(&m.a_valor())
}
