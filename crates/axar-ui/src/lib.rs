//! axar-ui: capa de interfaz de AXAR Gallery Desktop (egui + eframe).
//!
//! Módulos:
//! - [`tema`]: colores, medidas y tiempos del CSS de AXAR.
//! - [`tipografia`]: Jost (variable, pesos exactos del CSS).
//! - [`animacion`]: curvas `cubic-bezier` y animador que solo repinta si hay transición.
//! - [`geometria`]: lienzo virtual, paralelogramos, `object-fit`, flex y filas justificadas.
//! - [`componentes`]: chips, botones, campos, selector, huecos, sellos, progreso, foco.
//! - [`i18n`]: textos ES/EN.
//! - [`modelo`]: la frontera con el resto de la app (`Orden` → / ← `Evento`).
//! - `vista_previa`, `barra`, `cajon`, `avisos`: las partes de la pantalla.
//! - [`app`]: `AxarApp`, el `eframe::App` que lo une todo.
//!
//! Ver docs/PROTOTIPO-UI.md.
#![allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::large_enum_variant,
    clippy::field_reassign_with_default
)] // estilo heredado del prototipo (fase 4)

pub mod animacion;
pub mod app;
mod avisos;
mod barra;
mod cajon;
pub mod componentes;
mod edicion;
pub(crate) mod lateral;
pub mod geometria;
pub mod i18n;
pub mod modelo;
pub mod sistema;
pub mod tema;
pub mod texturas;
pub mod tipografia;
mod vista_previa;

pub use app::{AxarApp, ClaseEdicion, EstadoBorrador, EstadoEdicion, OpcionesVista, Seccion};
pub use eframe;
pub use modelo::{conectar, Conexion, ConexionApp, Evento, Orden};
