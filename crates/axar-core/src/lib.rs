//! axar-core: núcleo de AXAR Gallery Desktop, SIN E/S ni red.
//!
//! - [`manifest`]: tipos serde del manifest `schemaVersion: 1` (idénticos a los del panel Node),
//!   validación equivalente a `src/manifest.js`, consultas y funciones PURAS de cambio.
//! - [`intencion`]: cada operación expresada como intención («añadir pieza X», «destacar Y»…),
//!   aplicable y comprobable sobre cualquier versión del manifest (reconciliación multiusuario).
//! - [`nombres`]: nombres saneados `[a-z0-9-]` e identificadores (equivale a `nombres.js`).
//! - [`firma`]: formato real por firma de bytes, SVG y animaciones rechazados, límites.
//! - [`fecha`]: fechas ISO como `Date.prototype.toISOString` y validación como `Date.parse`;
//!   reloj inyectable.
//! - [`secreto`]: tipo secreto con zeroize y sin `Debug`/`Display`.
//! - [`js`]: utilidades que reproducen la semántica de JavaScript donde importa (trim, longitud).

pub mod fecha;
pub mod firma;
pub mod intencion;
pub mod js;
pub mod manifest;
pub mod nombres;
pub mod secreto;

pub use fecha::{Reloj, RelojManual, RelojSistema};
pub use manifest::*;
pub use secreto::Secreto;
