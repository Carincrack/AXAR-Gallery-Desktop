//! Argumentos de línea de órdenes.
//!
//! ```text
//! axar-gallery-desktop [--demo | --real] [--datos <carpeta>] [--nombre <texto>]
//!                      [--simular-actualizacion] [--ayuda]
//! ```

use std::path::PathBuf;

/// Qué almacén se pidió.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoPedido {
    /// Sin `--demo` ni `--real`: real si hay credenciales guardadas (Credential Manager,
    /// fase 7); si no, demo.
    PorDefecto,
    Demo,
    Real,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub modo: ModoPedido,
    pub datos: Option<PathBuf>,
    pub nombre: Option<String>,
    pub simular_actualizacion: bool,
    pub ayuda: bool,
}

pub const AYUDA: &str = "AXAR Gallery Desktop

Uso: axar-gallery-desktop [opciones]

  --demo                    Modo demo: ImageKit FALSO en memoria con una galería de muestra.
                            Es el modo por defecto mientras no haya credenciales guardadas.
  --real                    ImageKit real con las credenciales del proveedor configurado.
                            Si no hay, se muestra «Configurar acceso».
  --datos <carpeta>         Carpeta de datos (preferencias, registro, identidad) en lugar de
                            %APPDATA%\\AXAR Gallery Desktop. Para pruebas.
  --nombre <texto>          Nombre visible de esta instalación (registro y turno de edición).
  --simular-actualizacion   Solo en modo demo: muestra el aviso de actualización simulado.
  --ayuda                   Esta ayuda.

Variables de entorno: AXAR_RENDER=glow|wgpu fuerza el renderizador.";

pub fn analizar(argumentos: impl IntoIterator<Item = String>) -> Result<Args, String> {
    let mut a = Args {
        modo: ModoPedido::PorDefecto,
        datos: None,
        nombre: None,
        simular_actualizacion: false,
        ayuda: false,
    };
    let mut it = argumentos.into_iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--demo" => {
                if a.modo == ModoPedido::Real {
                    return Err("--demo y --real no se pueden usar a la vez.".into());
                }
                a.modo = ModoPedido::Demo;
            }
            "--real" => {
                if a.modo == ModoPedido::Demo {
                    return Err("--demo y --real no se pueden usar a la vez.".into());
                }
                a.modo = ModoPedido::Real;
            }
            "--datos" => {
                let v = it
                    .next()
                    .filter(|v| !v.trim().is_empty() && !v.starts_with("--"))
                    .ok_or("Falta la carpeta después de --datos.")?;
                a.datos = Some(PathBuf::from(v));
            }
            "--nombre" => {
                let v = it
                    .next()
                    .filter(|v| !v.starts_with("--"))
                    .ok_or("Falta el texto después de --nombre.")?;
                a.nombre = Some(v);
            }
            "--simular-actualizacion" => a.simular_actualizacion = true,
            "--ayuda" | "--help" | "-h" | "/?" => a.ayuda = true,
            otro => {
                return Err(format!(
                    "Opción desconocida: «{otro}». Usa --ayuda para ver las opciones."
                ))
            }
        }
    }
    Ok(a)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn a(v: &[&str]) -> Result<Args, String> {
        analizar(v.iter().map(|s| s.to_string()))
    }

    #[test]
    fn opciones() {
        let x = a(&[]).unwrap();
        assert_eq!(x.modo, ModoPedido::PorDefecto);
        let x = a(&[
            "--demo",
            "--datos",
            "F:\\d",
            "--simular-actualizacion",
            "--nombre",
            "Ana",
        ])
        .unwrap();
        assert_eq!(x.modo, ModoPedido::Demo);
        assert_eq!(x.datos, Some(PathBuf::from("F:\\d")));
        assert_eq!(x.nombre.as_deref(), Some("Ana"));
        assert!(x.simular_actualizacion);
        assert_eq!(a(&["--real"]).unwrap().modo, ModoPedido::Real);
        assert!(a(&["--demo", "--real"]).is_err());
        assert!(a(&["--datos"]).is_err());
        assert!(a(&["--datos", "--demo"]).is_err());
        assert!(a(&["--clave", "x"]).unwrap_err().contains("desconocida"));
        assert!(a(&["--ayuda"]).unwrap().ayuda);
    }
}
