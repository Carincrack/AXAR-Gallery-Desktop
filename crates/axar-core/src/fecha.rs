//! Fechas y reloj.
//!
//! - [`iso_desde_ms`] produce exactamente lo mismo que `new Date(ms).toISOString()`
//!   (`2026-12-15T08:00:00.000Z`), que es lo que escribe el panel Node en el manifest.
//! - [`ms_desde_iso`] acepta el «Date Time String Format» de ECMAScript, que es lo que
//!   `Date.parse` (V8) acepta de forma estándar. Diferencia documentada: los formatos
//!   «heredados» de V8 en prosa (p. ej. `"December 15, 2026"` o `"2026-1-5"`) aquí se
//!   rechazan. El panel nunca los escribe; un manifest que los tuviera se trataría como roto.
//! - [`Reloj`]: reloj inyectable (sistema o manual para pruebas deterministas).

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Días desde 1970-01-01 para una fecha civil (algoritmo de H. Hinnant).
fn dias_desde_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Fecha civil de unos días desde 1970-01-01.
fn civil_desde_dias(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `new Date(ms).toISOString()`.
pub fn iso_desde_ms(ms: i64) -> String {
    let dias = ms.div_euclid(86_400_000);
    let resto = ms.rem_euclid(86_400_000);
    let (y, m, d) = civil_desde_dias(dias);
    let h = resto / 3_600_000;
    let mi = (resto / 60_000) % 60;
    let s = (resto / 1000) % 60;
    let mil = resto % 1000;
    let anio = if (0..=9999).contains(&y) {
        format!("{y:04}")
    } else if y < 0 {
        format!("-{:06}", -y)
    } else {
        format!("+{y:06}")
    };
    format!("{anio}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{mil:03}Z")
}

struct Lector<'a> {
    b: &'a [u8],
    i: usize,
}

impl Lector<'_> {
    fn digitos(&mut self, n: usize) -> Option<i64> {
        if self.i + n > self.b.len() {
            return None;
        }
        let mut v = 0i64;
        for k in 0..n {
            let c = self.b[self.i + k];
            if !c.is_ascii_digit() {
                return None;
            }
            v = v * 10 + (c - b'0') as i64;
        }
        self.i += n;
        Some(v)
    }
    fn ver(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }
    fn tomar(&mut self, c: u8) -> bool {
        if self.ver() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
}

/// `Date.parse(texto)` para el formato estándar de ECMAScript. `None` = NaN.
/// Las horas sin zona se toman como UTC (solo importa la validez, no la zona local).
pub fn ms_desde_iso(texto: &str) -> Option<i64> {
    let mut l = Lector {
        b: texto.as_bytes(),
        i: 0,
    };
    let anio = match l.ver()? {
        b'+' | b'-' => {
            let neg = l.ver() == Some(b'-');
            l.i += 1;
            let v = l.digitos(6)?;
            if neg && v == 0 {
                return None;
            }
            if neg {
                -v
            } else {
                v
            }
        }
        _ => l.digitos(4)?,
    };
    let mut mes = 1;
    let mut dia = 1;
    if l.tomar(b'-') {
        mes = l.digitos(2)?;
        if l.tomar(b'-') {
            dia = l.digitos(2)?;
        }
    }
    if !(1..=12).contains(&mes) || !(1..=31).contains(&dia) {
        return None;
    }
    let (mut h, mut mi, mut s, mut ms) = (0i64, 0i64, 0i64, 0i64);
    let mut desfase_min = 0i64;
    if matches!(l.ver(), Some(b'T') | Some(b't') | Some(b' ')) {
        l.i += 1;
        h = l.digitos(2)?;
        if !l.tomar(b':') {
            return None;
        }
        mi = l.digitos(2)?;
        if l.tomar(b':') {
            s = l.digitos(2)?;
            if l.tomar(b'.') {
                let inicio = l.i;
                let mut frac = String::new();
                while let Some(c) = l.ver() {
                    if !c.is_ascii_digit() {
                        break;
                    }
                    frac.push(c as char);
                    l.i += 1;
                }
                if l.i == inicio {
                    return None;
                }
                let tres: String = frac.chars().chain("000".chars()).take(3).collect();
                ms = tres.parse().ok()?;
            }
        }
        if h > 24 || mi > 59 || s > 59 || (h == 24 && (mi != 0 || s != 0 || ms != 0)) {
            return None;
        }
        match l.ver() {
            Some(b'Z') | Some(b'z') => l.i += 1,
            Some(b'+') | Some(b'-') => {
                let signo = if l.ver() == Some(b'-') { -1 } else { 1 };
                l.i += 1;
                let oh = l.digitos(2)?;
                l.tomar(b':');
                let om = l.digitos(2)?;
                if oh > 23 || om > 59 {
                    return None;
                }
                desfase_min = signo * (oh * 60 + om);
            }
            _ => {}
        }
    }
    if l.i != l.b.len() {
        return None;
    }
    let dias = dias_desde_civil(anio, mes as u32, 1) + (dia - 1);
    Some(dias * 86_400_000 + h * 3_600_000 + mi * 60_000 + s * 1000 + ms - desfase_min * 60_000)
}

/// `typeof v === 'string' && !Number.isNaN(Date.parse(v))`.
pub fn es_fecha(texto: &str) -> bool {
    ms_desde_iso(texto).is_some()
}

/// Reloj inyectable: la hora actual (ms desde 1970) y una espera.
pub trait Reloj: Send + Sync {
    fn ahora_ms(&self) -> i64;
    fn dormir(&self, d: Duration);
    fn ahora_iso(&self) -> String {
        iso_desde_ms(self.ahora_ms())
    }
}

/// Reloj del sistema.
#[derive(Debug, Default, Clone, Copy)]
pub struct RelojSistema;

impl Reloj for RelojSistema {
    fn ahora_ms(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }
    fn dormir(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// Reloj manual para pruebas: `dormir` no espera, solo adelanta la hora.
#[derive(Debug, Clone)]
pub struct RelojManual {
    ms: Arc<Mutex<i64>>,
}

impl RelojManual {
    pub fn nuevo(ms: i64) -> Self {
        Self {
            ms: Arc::new(Mutex::new(ms)),
        }
    }
    pub fn avanzar(&self, d: Duration) {
        *self.ms.lock().unwrap_or_else(|e| e.into_inner()) += d.as_millis() as i64;
    }
}

impl Reloj for RelojManual {
    fn ahora_ms(&self) -> i64 {
        *self.ms.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn dormir(&self, d: Duration) {
        self.avanzar(d);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn iso_ida_y_vuelta() {
        assert_eq!(iso_desde_ms(1_797_321_600_000), "2026-12-15T08:00:00.000Z");
        assert_eq!(iso_desde_ms(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(
            ms_desde_iso("2026-12-15T08:00:00.000Z"),
            Some(1_797_321_600_000)
        );
        for ms in [
            0i64,
            951_782_400_123,
            1_797_321_600_999,
            -62_198_755_200_000,
        ] {
            assert_eq!(ms_desde_iso(&iso_desde_ms(ms)), Some(ms), "{ms}");
        }
    }

    #[test]
    fn como_date_parse() {
        // valores obtenidos con Node 24 (Date.parse)
        let casos: &[(&str, Option<i64>)] = &[
            ("2026", Some(1_767_225_600_000)),
            ("2026-12", Some(1_796_083_200_000)),
            ("2026-12-15", Some(1_797_292_800_000)),
            ("2026-02-30", Some(1_772_409_600_000)),
            ("2026-13-01", None),
            ("2026-12-15T08:00:00.000Z", Some(1_797_321_600_000)),
            ("2026-12-15T08:00:00.1234567Z", Some(1_797_321_600_123)),
            ("2026-12-15t08:00:00Z", Some(1_797_321_600_000)),
            ("2026-12-15T24:00:00Z", Some(1_797_379_200_000)),
            ("2026-12-15T24:00:01Z", None),
            ("2026-12-15T08:00:00+02:00", Some(1_797_314_400_000)),
            ("2026-12-15T08:00:00+0200", Some(1_797_314_400_000)),
            ("+002026-12-15T00:00:00Z", Some(1_797_292_800_000)),
            ("-000001-01-01T00:00:00Z", Some(-62_198_755_200_000)),
            ("2026-12-15T08:60:00Z", None),
            ("2026-12-15T08:00Z", Some(1_797_321_600_000)),
            ("", None),
            ("hola", None),
            ("2026-12-15T8:00:00Z", None),
            ("2026-12-15T08:00:00.Z", None),
            ("20261215", None),
        ];
        for (t, esperado) in casos {
            assert_eq!(ms_desde_iso(t), *esperado, "{t}");
        }
    }
}
