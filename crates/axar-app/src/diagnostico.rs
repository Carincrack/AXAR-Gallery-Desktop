//! «Copiar diagnóstico»: texto para pegar en un mensaje cuando algo falla.
//!
//! Lleva versión, sistema, renderizador, modo, capas de concurrencia activas, estado de la
//! galería y los últimos errores. NO lleva: claves (ni nada con forma de clave), la dirección
//! de ImageKit, el nombre visible de la instalación ni rutas del perfil del usuario (todo pasa
//! por `registro_archivo::limpiar`).

use crate::registro_archivo::RegistroArchivo;
use crate::servicio::InfoApp;
use axar_core::Manifest;
use axar_sync::{CapasActivas, Identidad};

pub struct Datos<'a> {
    pub info: &'a InfoApp,
    pub demo: bool,
    pub identidad: &'a Identidad,
    pub manifest: Option<&'a Manifest>,
    pub capas: CapasActivas,
    pub borradores: usize,
    pub errores_sesion: u64,
    pub ultimos_errores: Vec<String>,
    pub actualizador: String,
    pub registro: Option<&'a RegistroArchivo>,
}

fn si_no(b: bool) -> &'static str {
    if b {
        "sí"
    } else {
        "no"
    }
}

pub fn componer(d: &Datos<'_>) -> String {
    let mut t = String::new();
    let mut l = |s: String| {
        t.push_str(&s);
        t.push('\n');
    };
    l(format!(
        "AXAR Gallery Desktop {} — diagnóstico",
        d.info.version
    ));
    l(format!("Fecha: {}", crate::sistema::ahora().completa()));
    l(format!("Sistema: {}", d.info.sistema));
    l(format!(
        "Renderizador: {}",
        d.info
            .renderizador
            .lock()
            .map(|r| r.clone())
            .unwrap_or_default()
    ));
    l(format!(
        "Modo: {}",
        if d.demo {
            "DEMO (ImageKit falso en memoria)"
        } else {
            "ImageKit real"
        }
    ));
    l(format!("Credenciales: {}", d.info.proveedor));
    l(format!("Datos locales: {}", d.info.datos));
    l(format!(
        "Instalación: {}…",
        d.identidad.id.get(..4).unwrap_or("?")
    ));
    l(format!("Actualizaciones: {}", d.actualizador));
    match d.manifest {
        Some(m) => l(format!(
            "Galería: revisión {}, {} piezas ({} destacadas), {} en la portada, {} en el equipo, {} logos de marca",
            m.revision,
            m.piezas.len(),
            m.piezas.iter().filter(|p| p.destacada).count(),
            m.portada.len(),
            m.equipo.len(),
            m.marca.len()
        )),
        None => l("Galería: sin leer".into()),
    }
    l(format!(
        "Concurrencia: revisión {} · turno {} ({}) · verificación {}",
        si_no(d.capas.revision),
        si_no(d.capas.turno),
        d.capas.detalle_turno,
        si_no(d.capas.verificacion)
    ));
    l(format!("Borradores sin publicar: {}", d.borradores));
    l(format!("Errores en esta sesión: {}", d.errores_sesion));
    if d.ultimos_errores.is_empty() {
        l("Últimos errores: ninguno".into());
    } else {
        l("Últimos errores:".into());
        for e in d.ultimos_errores.iter().rev().take(10) {
            l(format!("  - {e}"));
        }
    }
    // limpieza final (secretos registrados, forma de clave, rutas del perfil)
    let lineas: Vec<String> = t
        .lines()
        .map(|x| match d.registro {
            Some(r) => r.limpiar(x),
            None => crate::registro_archivo::limpiar(x, &[]),
        })
        .collect();
    lineas.join("\r\n")
}
