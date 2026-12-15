//! Registro de operaciones: anillo en memoria con fecha y hora, severidad y contador de
//! errores. Jamás contiene secretos: los mensajes se componen aquí con datos no secretos y,
//! además, cualquier cosa con forma de clave privada de ImageKit (`private_…`) se oculta.
//! La app (axar-app) lo vuelca a un archivo rotativo.

use axar_core::fecha::Reloj;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severidad {
    Info,
    Aviso,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entrada {
    /// ISO 8601 UTC.
    pub fecha: String,
    pub severidad: Severidad,
    pub mensaje: String,
}

struct Interior {
    entradas: VecDeque<Entrada>,
    capacidad: usize,
    errores: u64,
    avisos: u64,
}

/// Registro compartible (clonar = mismo registro).
#[derive(Clone)]
pub struct Registro {
    interior: Arc<Mutex<Interior>>,
    reloj: Arc<dyn Reloj>,
    /// Prefijo con la identidad visible de la instalación.
    origen: String,
}

/// Oculta todo lo que parezca una clave privada de ImageKit.
pub fn ocultar_secretos(t: &str) -> String {
    let mut r = String::with_capacity(t.len());
    let mut resto = t;
    while let Some(i) = resto.find("private_") {
        r.push_str(&resto[..i]);
        r.push_str("[clave oculta]");
        let tras = &resto[i + "private_".len()..];
        let fin = tras
            .find(|c: char| {
                !(c.is_ascii_alphanumeric() || c == '_' || c == '=' || c == '+' || c == '/')
            })
            .unwrap_or(tras.len());
        resto = &tras[fin..];
    }
    r.push_str(resto);
    r
}

impl Registro {
    pub fn nuevo(capacidad: usize, reloj: Arc<dyn Reloj>, origen: &str) -> Self {
        Self {
            interior: Arc::new(Mutex::new(Interior {
                entradas: VecDeque::with_capacity(capacidad.min(4096)),
                capacidad: capacidad.max(1),
                errores: 0,
                avisos: 0,
            })),
            reloj,
            origen: origen.to_string(),
        }
    }

    pub fn anotar(&self, severidad: Severidad, mensaje: &str) {
        let e = Entrada {
            fecha: self.reloj.ahora_iso(),
            severidad,
            mensaje: ocultar_secretos(&format!("[{}] {mensaje}", self.origen)),
        };
        let mut g = self.interior.lock().unwrap_or_else(|e| e.into_inner());
        match severidad {
            Severidad::Error => g.errores += 1,
            Severidad::Aviso => g.avisos += 1,
            Severidad::Info => {}
        }
        if g.entradas.len() == g.capacidad {
            g.entradas.pop_front();
        }
        g.entradas.push_back(e);
    }

    pub fn info(&self, m: &str) {
        self.anotar(Severidad::Info, m);
    }
    pub fn aviso(&self, m: &str) {
        self.anotar(Severidad::Aviso, m);
    }
    pub fn error(&self, m: &str) {
        self.anotar(Severidad::Error, m);
    }

    /// Copia de las entradas (de la más antigua a la más reciente).
    pub fn entradas(&self) -> Vec<Entrada> {
        self.interior
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entradas
            .iter()
            .cloned()
            .collect()
    }

    /// Errores anotados desde el inicio (aunque ya hayan salido del anillo).
    pub fn errores(&self) -> u64 {
        self.interior
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .errores
    }
    pub fn avisos(&self) -> u64 {
        self.interior
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .avisos
    }

    /// ¿Alguna entrada contiene `t`? (para las pruebas)
    pub fn contiene(&self, t: &str) -> bool {
        self.entradas().iter().any(|e| e.mensaje.contains(t))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use axar_core::fecha::RelojManual;

    #[test]
    fn anillo_contador_y_sin_secretos() {
        let r = Registro::nuevo(3, Arc::new(RelojManual::nuevo(0)), "Ana");
        for i in 0..5 {
            r.error(&format!("fallo {i}"));
        }
        r.aviso("clave private_ABC123=xyz en un mensaje");
        assert_eq!(r.entradas().len(), 3);
        assert_eq!(r.errores(), 5);
        assert_eq!(r.avisos(), 1);
        let ultima = r.entradas().pop().unwrap();
        assert_eq!(ultima.fecha, "1970-01-01T00:00:00.000Z");
        assert_eq!(ultima.mensaje, "[Ana] clave [clave oculta] en un mensaje");
        assert!(!r.contiene("ABC123"));
    }
}
