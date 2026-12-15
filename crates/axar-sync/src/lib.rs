//! axar-sync: persistencia y concurrencia de la galería.
//!
//! - [`galeria::Galeria`]: el servicio (equivale a `src/galeria.js`): una cola de operaciones
//!   en un hilo propio, revisión conocida, reintentos, publicar/editar/ordenar/borrar, equipo,
//!   archivos sueltos, purga de la CDN y las capas multiusuario (docs/CONCURRENCIA.md).
//! - [`turno`]: turno de edición cooperativo con `/axar-gallery/_control/turno.json`.
//! - [`borradores`]: imágenes pendientes en memoria (3 h, 60, 1,5 GB).
//! - [`registro`]: anillo de operaciones sin secretos.
//! - [`identidad`]: id aleatorio y nombre visible de la instalación.
//!
//! Diseño de hilos: la interfaz (síncrona) llama a métodos que ENCOLAN y devuelven una
//! [`galeria::Tarea`]; la consulta sin bloquear en cada repintado. Todo el trabajo con
//! ImageKit ocurre en el hilo de la cola, una operación cada vez.

#![cfg_attr(test, allow(linker_messages))]

pub mod borradores;
pub mod config;
pub mod error;
pub mod galeria;
pub mod identidad;
pub mod registro;
pub mod turno;

pub use borradores::{Borrador, Borradores, InformeImagen};
pub use config::{ConfigConcurrencia, ConfigGaleria, ConfigTurno, ModoTurno};
pub use error::{Codigo, ErrorGaleria};
pub use galeria::{
    CapasActivas, DatosPublicacion, EdicionPedida, Galeria, Resultado, Suelto, Tarea,
};
pub use identidad::Identidad;
pub use registro::{Registro, Severidad};

#[cfg(feature = "testkit")]
pub use axar_imagekit::falso;
