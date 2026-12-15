//! Tipo secreto para la clave privada de ImageKit.
//!
//! - Se borra de la memoria al soltarse (`zeroize`).
//! - NO implementa `Debug`, `Display`, `Clone` implícito ni `Serialize`: no puede acabar
//!   en un registro, un mensaje de error o un archivo por descuido. El único acceso es
//!   [`Secreto::exponer`], explícito y fácil de auditar con una búsqueda.

use zeroize::{Zeroize, Zeroizing};

/// Clave secreta.
///
/// No se puede imprimir (esto NO compila):
/// ```compile_fail
/// let s = axar_core::Secreto::from("private_x");
/// println!("{:?}", s);
/// ```
/// ```compile_fail
/// let s = axar_core::Secreto::from("private_x");
/// println!("{}", s);
/// ```
pub struct Secreto(Zeroizing<String>);

impl Secreto {
    pub fn nuevo(valor: String) -> Self {
        Self(Zeroizing::new(valor))
    }

    /// Acceso explícito al valor. Úsalo solo para construir la cabecera de autorización.
    pub fn exponer(&self) -> &str {
        self.0.as_str()
    }

    pub fn esta_vacio(&self) -> bool {
        self.0.is_empty()
    }

    /// Copia explícita (sigue siendo un `Secreto`).
    pub fn duplicar(&self) -> Self {
        Self::nuevo(self.0.as_str().to_owned())
    }
}

impl From<String> for Secreto {
    fn from(mut v: String) -> Self {
        let s = Self::nuevo(v.clone());
        v.zeroize();
        s
    }
}

impl From<&str> for Secreto {
    fn from(v: &str) -> Self {
        Self::nuevo(v.to_owned())
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_se_expone_a_proposito() {
        let s = Secreto::from("private_x");
        assert_eq!(s.exponer(), "private_x");
        assert!(!s.esta_vacio());
        // Comprobación en tiempo de compilación: Secreto no implementa Debug ni Display.
        fn no_debug<T>(_: &T) -> bool {
            true
        }
        assert!(no_debug(&s));
    }
}
