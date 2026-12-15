//! Nombres de archivo e identificadores seguros (equivale a `src/nombres.js`).
//!
//! Regla: en ImageKit solo se escriben nombres hechos por nosotros con `[a-z0-9-]`,
//! nunca el nombre que trae el archivo. Así no puede colarse una ruta (`../`), una barra,
//! un carácter raro ni una extensión engañosa.

use unicode_normalization::UnicodeNormalization;

/// Quita una extensión final `\.[a-z0-9]{1,5}$` (sin distinguir mayúsculas).
fn sin_extension(texto: &str) -> &str {
    if let Some(p) = texto.rfind('.') {
        let ext = &texto[p + 1..];
        if (1..=5).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return &texto[..p];
        }
    }
    texto
}

/// `"Atardecer en la Montaña!.jpg"` → `"atardecer-en-la-montana"` (máx. 48 caracteres).
pub fn sanear_nombre(texto: &str) -> String {
    let sin_ext = sin_extension(texto);
    // NFD y fuera las marcas combinantes U+0300–U+036F: "ñ" → "n", "á" → "a"
    let sin_tildes: String = sin_ext
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036F}').contains(c))
        .collect();
    let minusculas = sin_tildes.to_lowercase();
    // cualquier tramo que no sea [a-z0-9] → un guion
    let mut base = String::with_capacity(minusculas.len());
    let mut en_tramo = false;
    for c in minusculas.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            base.push(c);
            en_tramo = false;
        } else if !en_tramo {
            base.push('-');
            en_tramo = true;
        }
    }
    let recortado: String = base.trim_matches('-').chars().take(48).collect();
    let final_ = recortado.trim_end_matches('-');
    if final_.is_empty() {
        "imagen".into()
    } else {
        final_.into()
    }
}

/// Identificador corto aleatorio: 10 caracteres hexadecimales.
pub fn nuevo_id() -> String {
    hex_aleatorio(5)
}

/// `n` bytes aleatorios en hexadecimal (2n caracteres).
pub fn hex_aleatorio(n: usize) -> String {
    let mut b = vec![0u8; n];
    // getrandom solo falla si el sistema no tiene fuente de azar: no tiene arreglo posible.
    getrandom::fill(&mut b).expect("el sistema no ofrece números aleatorios");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// ¿Es un identificador de los nuestros? `^[a-z0-9-]{1,64}$`
pub fn es_id_valido(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn nombres_saneados_sin_rutas() {
        assert_eq!(
            sanear_nombre("Atardecer en la Montaña!.jpg"),
            "atardecer-en-la-montana"
        );
        assert_eq!(sanear_nombre("../../etc/passwd"), "etc-passwd");
        assert_eq!(sanear_nombre("..\\..\\win.ini"), "win");
        assert_eq!(sanear_nombre(""), "imagen");
        assert_eq!(sanear_nombre("...."), "imagen");
        let largo = sanear_nombre(&"a-".repeat(60));
        assert!(largo.len() <= 48 && !largo.ends_with('-'));
    }

    #[test]
    fn ids() {
        let id = nuevo_id();
        assert_eq!(id.len(), 10);
        assert!(es_id_valido(&id));
        assert!(!es_id_valido(""));
        assert!(!es_id_valido("A"));
        assert!(!es_id_valido("a/b"));
        assert!(!es_id_valido(&"a".repeat(65)));
    }
}
