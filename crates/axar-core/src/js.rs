//! Reproducción de detalles de JavaScript que afectan a la validación y a la serialización.
//!
//! El panel Node valida con `String.prototype.trim`, `.length` (unidades UTF-16) y
//! convierte valores a texto con `${valor}` en los mensajes. Para que los mensajes y
//! los límites coincidan exactamente, aquí se imitan esas reglas.

use serde_json::Value;

/// ¿Es espacio en blanco para `String.prototype.trim` de JavaScript?
/// (WhiteSpace + LineTerminator de ECMAScript; distinto de `char::is_whitespace` de Rust:
/// JS incluye U+FEFF y NO incluye U+0085).
pub fn es_blanco_js(c: char) -> bool {
    matches!(
        c,
        '\u{0009}'
            | '\u{000A}'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{000D}'
            | '\u{0020}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// `String.prototype.trim` de JavaScript.
pub fn trim_js(s: &str) -> &str {
    s.trim_matches(es_blanco_js)
}

/// `.length` de un texto en JavaScript (unidades UTF-16).
pub fn longitud_js(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Valor numérico de un `Value` si es número.
pub fn numero(v: &Value) -> Option<f64> {
    v.as_f64()
}

/// `Number.isInteger(v) && v >= 0`.
pub fn es_entero_no_negativo(v: Option<&Value>) -> bool {
    match v.and_then(numero) {
        Some(n) => n.is_finite() && n.fract() == 0.0 && n >= 0.0,
        None => false,
    }
}

/// `Number.isInteger(v) && v > 0`.
pub fn es_entero_positivo(v: Option<&Value>) -> bool {
    match v.and_then(numero) {
        Some(n) => n.is_finite() && n.fract() == 0.0 && n > 0.0,
        None => false,
    }
}

/// Convierte un f64 al texto que produciría JavaScript (`String(n)`) en los rangos habituales.
pub fn numero_a_texto_js(n: f64) -> String {
    if n.is_nan() {
        return "NaN".into();
    }
    if n.is_infinite() {
        return if n > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    if n.fract() == 0.0 && n.abs() < 1e21 {
        return format!("{}", n as i128);
    }
    // Rust usa la representación más corta que ida y vuelta, como JS, en notación decimal
    // para el rango normal de magnitudes.
    format!("{n}")
}

/// Interpolación `${valor}` de JavaScript para valores JSON (`undefined` = `None`).
pub fn a_texto_js(v: Option<&Value>) -> String {
    match v {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(Value::Number(n)) => match n.as_i64() {
            Some(i) => i.to_string(),
            None => match n.as_u64() {
                Some(u) => u.to_string(),
                None => numero_a_texto_js(n.as_f64().unwrap_or(f64::NAN)),
            },
        },
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| match x {
                Value::Null => String::new(),
                otro => a_texto_js(Some(otro)),
            })
            .collect::<Vec<_>>()
            .join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
    }
}

/// Número JSON como lo escribiría `JSON.stringify`: entero si no tiene decimales,
/// `null` si no es finito (Infinity/NaN).
pub fn numero_json(n: f64) -> Value {
    if !n.is_finite() {
        return Value::Null;
    }
    if n.fract() == 0.0 && n.abs() < 9.007_199_254_740_992e15 {
        return Value::from(n as i64);
    }
    serde_json::Number::from_f64(n)
        .map(Value::Number)
        .unwrap_or(Value::Null)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn trim_como_js() {
        assert_eq!(trim_js("\u{FEFF} hola \u{3000}"), "hola");
        assert_eq!(trim_js("\u{0085}x"), "\u{0085}x");
        assert_eq!(longitud_js("ñ😀"), 3);
    }

    #[test]
    fn numeros_como_js() {
        assert_eq!(numero_json(1.0).to_string(), "1");
        assert_eq!(numero_json(0.9927).to_string(), "0.9927");
        assert_eq!(numero_json(f64::INFINITY), Value::Null);
        assert_eq!(a_texto_js(Some(&serde_json::json!(2))), "2");
        assert_eq!(a_texto_js(Some(&serde_json::json!(1.5))), "1.5");
        assert_eq!(a_texto_js(None), "undefined");
    }
}
