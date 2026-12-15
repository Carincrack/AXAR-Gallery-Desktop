//! Identidad de la instalación: un id aleatorio y un nombre visible elegido por la persona.
//! NO es seguridad (cualquiera puede escribir cualquier nombre): sirve para el registro y
//! para saber quién tiene el turno de edición (docs/ARQUITECTURA.md §3).
//! La app la guarda en `%APPDATA%\AXAR Gallery Desktop\` (aquí no hay E/S).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Identidad {
    /// 16 caracteres hexadecimales aleatorios.
    pub id: String,
    /// Nombre visible (máx. 60 caracteres).
    pub nombre: String,
}

impl Identidad {
    pub fn nueva(nombre: &str) -> Self {
        Self {
            id: axar_core::nombres::hex_aleatorio(8),
            nombre: Self::limpiar(nombre),
        }
    }

    /// Nombre visible saneado: sin saltos de línea ni caracteres de control, recortado.
    pub fn limpiar(nombre: &str) -> String {
        let limpio: String = nombre
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let t: String = axar_core::js::trim_js(&limpio).chars().take(60).collect();
        if t.is_empty() {
            "Sin nombre".into()
        } else {
            t
        }
    }

    pub fn renombrar(&mut self, nombre: &str) {
        self.nombre = Self::limpiar(nombre);
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn id_aleatorio_y_nombre_limpio() {
        let a = Identidad::nueva("  Ana\nRuiz ");
        let b = Identidad::nueva("");
        assert_eq!(a.id.len(), 16);
        assert_ne!(a.id, b.id);
        assert_eq!(a.nombre, "Ana Ruiz");
        assert_eq!(b.nombre, "Sin nombre");
    }
}
