//! Configuración del servicio de galería y de las capas de concurrencia (docs/CONCURRENCIA.md).

use std::time::Duration;

/// Capa 2: turno de edición cooperativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoTurno {
    /// Sin turno (como el panel Node).
    Desactivado,
    /// Al iniciar se comprueba si el almacén rechaza subidas duplicadas con
    /// `overwriteFile=false`; solo si lo demuestra se activa el turno. Si no, se desactiva y se
    /// anota en el registro.
    Automatico,
    /// Se activa sin comprobar (solo pruebas).
    Forzado,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigTurno {
    pub modo: ModoTurno,
    /// Cuánto dura el turno sin renovarlo.
    pub duracion: Duration,
    /// Margen de seguridad: no se escribe si quedan menos de esto, y un turno ajeno solo se
    /// considera caducado pasado este margen (tolera relojes algo desajustados).
    pub margen: Duration,
    /// Cuánto se espera a que otra persona suelte el turno antes de rendirse.
    pub espera_max: Duration,
    /// Pausa entre intentos de tomar el turno.
    pub reintento: Duration,
    /// Hilo de latido que renueva el turno cada `duracion / 3` mientras se tiene.
    pub latido: bool,
    /// Se suelta el turno tras este tiempo sin operaciones en la cola.
    pub liberar_tras: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigConcurrencia {
    pub turno: ConfigTurno,
    /// Capa 3: releer tras escribir y reconciliar por intención.
    pub verificar_tras_escribir: bool,
    /// Esperas antes de cada relectura de verificación.
    pub esperas_verificacion: Vec<Duration>,
    /// Máximo de veces que se reaplica una intención pisada.
    pub max_reaplicaciones: u32,
    /// Vigilancia posterior: durante este tiempo tras escribir, se comprueba que lo escrito
    /// sigue ahí (detecta escrituras ajenas que llegan tarde).
    pub ventana_vigilancia: Duration,
    /// Vigilancia automática cuando la cola está en reposo (si no, solo con `vigilar()`).
    pub vigilancia_automatica: bool,
    pub intervalo_vigilancia: Duration,
    /// Una revisión MENOR que la escrita que persiste más de esto se trata como «vuelta atrás»
    /// (otra escritura con una base vieja) y no como caché vieja.
    pub tolerancia_lectura_vieja: Duration,
}

impl ConfigConcurrencia {
    /// Exactamente el comportamiento del panel Node: solo la capa 1 (revisión optimista).
    pub fn panel_node() -> Self {
        Self {
            turno: ConfigTurno {
                modo: ModoTurno::Desactivado,
                ..ConfigTurno::defecto()
            },
            verificar_tras_escribir: false,
            esperas_verificacion: vec![],
            max_reaplicaciones: 0,
            ventana_vigilancia: Duration::ZERO,
            vigilancia_automatica: false,
            intervalo_vigilancia: Duration::from_secs(2),
            tolerancia_lectura_vieja: Duration::from_secs(10),
        }
    }

    /// Por defecto en la app: las cuatro capas (el turno solo si el almacén lo permite).
    pub fn multiusuario() -> Self {
        Self {
            turno: ConfigTurno::defecto(),
            verificar_tras_escribir: true,
            esperas_verificacion: vec![Duration::from_millis(250), Duration::from_millis(1250)],
            max_reaplicaciones: 3,
            ventana_vigilancia: Duration::from_secs(60),
            vigilancia_automatica: true,
            intervalo_vigilancia: Duration::from_secs(2),
            tolerancia_lectura_vieja: Duration::from_secs(10),
        }
    }
}

impl ConfigTurno {
    pub fn defecto() -> Self {
        Self {
            modo: ModoTurno::Automatico,
            duracion: Duration::from_secs(60),
            margen: Duration::from_secs(10),
            espera_max: Duration::from_secs(20),
            reintento: Duration::from_secs(1),
            latido: true,
            liberar_tras: Duration::from_secs(5),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigGaleria {
    /// Pausas entre reintentos cuando la lectura llega vieja (Node: 800 ms y 2 s).
    pub esperas_lectura: Vec<Duration>,
    pub concurrencia: ConfigConcurrencia,
    /// Un archivo suelto más reciente que esto no se deja borrar (puede ser una publicación
    /// de otra persona en curso: imagen subida, manifest aún no escrito).
    pub gracia_sueltos: Duration,
    /// Entradas que guarda el anillo del registro.
    pub capacidad_registro: usize,
}

impl Default for ConfigGaleria {
    fn default() -> Self {
        Self {
            esperas_lectura: vec![Duration::from_millis(800), Duration::from_secs(2)],
            concurrencia: ConfigConcurrencia::multiusuario(),
            gracia_sueltos: Duration::from_secs(10 * 60),
            capacidad_registro: 500,
        }
    }
}
