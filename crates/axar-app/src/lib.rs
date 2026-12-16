//! axar-app: AXAR Gallery Desktop, la aplicación.
//!
//! El binario (`src/main.rs`) arranca la ventana; esta biblioteca contiene todo lo demás para
//! poder probarlo sin ventana:
//! - [`servicio`]: `Orden` → `axar_sync::Galeria` / `axar_imaging` → `Evento` (hilos y canales).
//! - [`demo`]: ImageKit FALSO con una galería semilla (modo demo).
//! - [`credenciales`]: proveedor de credenciales del modo real (solo entorno; fase 7 = Credential Manager).
//! - [`actualizador`]: contrato del aviso de actualización (fase 9 = real).
//! - [`datos`], [`registro_archivo`], [`diagnostico`]: persistencia local, registro rotativo y diagnóstico.
//! - [`imagenes`], [`vista`]: vistas previas y traducción a los modelos de la interfaz.
//! - [`sistema`], [`args`]: Windows (instancia única, hora local, diálogos) y línea de órdenes.
//!
//! Ver docs/FASE5-APP.md.

pub mod actualizador;
pub mod args;
pub mod credenciales;
pub mod despliegue;
pub mod datos;
pub mod demo;
pub mod diagnostico;
pub mod imagenes;
pub mod registro_archivo;
pub mod servicio;
pub mod sistema;
pub mod vista;

/// Nombre del producto (título de la ventana, carpeta de datos, diálogos).
pub const NOMBRE_APP: &str = "AXAR Gallery Desktop";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Carpeta para archivos de PRUEBA: `AXAR_TMP_PRUEBAS`, o `<CARGO_TARGET_DIR>\tmp-pruebas`
/// (en este equipo, en F:), o la temporal del sistema. Cada llamada da una subcarpeta nueva.
#[doc(hidden)]
pub fn carpeta_pruebas(nombre: &str) -> std::path::PathBuf {
    let base = std::env::var_os("AXAR_TMP_PRUEBAS")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("CARGO_TARGET_DIR")
                .map(|d| std::path::PathBuf::from(d).join("tmp-pruebas"))
        })
        .unwrap_or_else(std::env::temp_dir);
    let p = base.join(format!(
        "axar-{nombre}-{}",
        axar_core::nombres::hex_aleatorio(4)
    ));
    let _ = std::fs::remove_dir_all(&p);
    p
}
