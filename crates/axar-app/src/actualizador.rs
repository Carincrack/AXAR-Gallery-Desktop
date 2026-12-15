//! Aviso de actualización: la interfaz ya lo pinta; aquí solo el contrato.
//!
//! La implementación real (comprobar `latest.json` firmado en GitHub, descargar, verificar
//! `sha256`, instalar) es la **fase 9**. Hoy hay dos:
//! - [`SinActualizador`]: no comprueba nada (lo dice en el registro una vez).
//! - [`ActualizacionSimulada`]: SOLO en modo demo con `--simular-actualizacion`, recorre los
//!   estados (disponible → descargando → verificando → instalando → correcta) sin descargar
//!   ni instalar nada, para ver el componente.

use axar_ui::modelo::EstadoActualizacion;
use std::time::{Duration, Instant};

pub trait Actualizador: Send {
    /// Texto para el registro y el diagnóstico.
    fn descripcion(&self) -> String;
    /// Se llama al arrancar: `Some` = hay que enseñar el aviso.
    fn comprobar(&mut self) -> Option<EstadoActualizacion>;
    /// «Actualizar ahora».
    fn actualizar_ahora(&mut self);
    /// «Más tarde».
    fn posponer(&mut self);
    /// ¿Necesita que se le llame a [`Actualizador::avanzar`] con frecuencia?
    fn en_curso(&self) -> bool;
    /// Estado nuevo, si cambió.
    fn avanzar(&mut self) -> Option<EstadoActualizacion>;
}

/// Sin comprobación de actualizaciones (fase 9).
pub struct SinActualizador;

impl Actualizador for SinActualizador {
    fn descripcion(&self) -> String {
        "sin comprobación de actualizaciones (llega en la fase 9)".into()
    }
    fn comprobar(&mut self) -> Option<EstadoActualizacion> {
        None
    }
    fn actualizar_ahora(&mut self) {}
    fn posponer(&mut self) {}
    fn en_curso(&self) -> bool {
        false
    }
    fn avanzar(&mut self) -> Option<EstadoActualizacion> {
        None
    }
}

/// Actualización SIMULADA (modo demo): ningún archivo se descarga ni se instala.
pub struct ActualizacionSimulada {
    instalada: String,
    nueva: String,
    inicio: Option<Instant>,
    ultimo: Option<u8>,
    /// Duraciones: descargando, verificando, instalando.
    tiempos: [Duration; 3],
}

impl ActualizacionSimulada {
    pub fn nueva(instalada: &str) -> Self {
        // la «nueva» es la siguiente menor (solo para enseñar números distintos)
        let mut p: Vec<u64> = instalada
            .split('.')
            .filter_map(|x| x.parse().ok())
            .collect();
        p.resize(3, 0);
        p[1] += 1;
        p[2] = 0;
        Self {
            instalada: instalada.into(),
            nueva: format!("{}.{}.{}", p[0], p[1], p[2]),
            inicio: None,
            ultimo: None,
            tiempos: [
                Duration::from_secs(3),
                Duration::from_millis(800),
                Duration::from_millis(1200),
            ],
        }
    }
    pub fn con_tiempos(mut self, t: [Duration; 3]) -> Self {
        self.tiempos = t;
        self
    }
}

impl Actualizador for ActualizacionSimulada {
    fn descripcion(&self) -> String {
        format!(
            "actualización SIMULADA {} → {} (modo demo, no descarga ni instala nada)",
            self.instalada, self.nueva
        )
    }
    fn comprobar(&mut self) -> Option<EstadoActualizacion> {
        Some(EstadoActualizacion::Disponible {
            instalada: self.instalada.clone(),
            nueva: self.nueva.clone(),
            notas_es:
                "(Simulado) publicar con compresión real, ventana de edición y registro a archivo."
                    .into(),
            notas_en: "(Simulated) publishing with real compression, edit window and file log."
                .into(),
        })
    }
    fn actualizar_ahora(&mut self) {
        self.inicio = Some(Instant::now());
        self.ultimo = None;
    }
    fn posponer(&mut self) {
        self.inicio = None;
    }
    fn en_curso(&self) -> bool {
        self.inicio.is_some()
    }
    fn avanzar(&mut self) -> Option<EstadoActualizacion> {
        let t0 = self.inicio?;
        let t = t0.elapsed();
        let [d, v, i] = self.tiempos;
        let total = 18_874_368u64;
        let (fase, estado) = if t < d {
            let hecho = (total as f64 * t.as_secs_f64() / d.as_secs_f64().max(0.001)) as u64;
            // en descarga se manda cada vez (la barra avanza)
            (
                0,
                EstadoActualizacion::Descargando {
                    nueva: self.nueva.clone(),
                    hecho,
                    total,
                },
            )
        } else if t < d + v {
            (
                1,
                EstadoActualizacion::Verificando {
                    nueva: self.nueva.clone(),
                },
            )
        } else if t < d + v + i {
            (
                2,
                EstadoActualizacion::Instalando {
                    nueva: self.nueva.clone(),
                },
            )
        } else {
            self.inicio = None;
            (
                3,
                EstadoActualizacion::Correcta {
                    version: format!("{} (simulado)", self.nueva),
                },
            )
        };
        if fase > 0 && self.ultimo == Some(fase) {
            return None;
        }
        self.ultimo = Some(fase);
        Some(estado)
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn simulada_recorre_los_estados() {
        let mut a = ActualizacionSimulada::nueva("0.1.0").con_tiempos([
            Duration::from_millis(30),
            Duration::from_millis(30),
            Duration::from_millis(30),
        ]);
        assert!(
            matches!(a.comprobar(), Some(EstadoActualizacion::Disponible { ref nueva, .. }) if nueva == "0.2.0")
        );
        assert!(!a.en_curso());
        a.actualizar_ahora();
        let mut vistos = Vec::new();
        let fin = Instant::now() + Duration::from_secs(2);
        while a.en_curso() && Instant::now() < fin {
            if let Some(e) = a.avanzar() {
                let n = match e {
                    EstadoActualizacion::Descargando { .. } => "d",
                    EstadoActualizacion::Verificando { .. } => "v",
                    EstadoActualizacion::Instalando { .. } => "i",
                    EstadoActualizacion::Correcta { .. } => "c",
                    _ => "?",
                };
                if vistos.last() != Some(&n) {
                    vistos.push(n);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(vistos, ["d", "v", "i", "c"]);
        let mut s = SinActualizador;
        assert!(s.comprobar().is_none() && !s.en_curso());
    }
}
