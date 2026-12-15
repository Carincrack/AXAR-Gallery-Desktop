//! Capa 2: turno de edición cooperativo («lease») con `/axar-gallery/_control/turno.json`.
//!
//! - Tomar = SUBIR el archivo con `overwriteFile=false`. Si ya existe, la subida falla y esa
//!   falla ES la exclusión mutua. Solo vale si el almacén rechaza de verdad los duplicados
//!   (se comprueba al iniciar con `sondear_capacidades`).
//! - Tras crearlo se RELEE y se exige ver el propio `token` (detecta almacenes cuyo rechazo no
//!   es atómico: dos subidas simultáneas que pasan las dos).
//! - Renovar (latido) = releer, comprobar que el token sigue siendo el propio y reescribir con
//!   caducidad nueva.
//! - Un turno ajeno caducado (pasada su caducidad + margen) se retira borrándolo POR fileId,
//!   tomado del listado ANTES de releer el contenido: si entretanto otra persona lo retiró y
//!   creó uno nuevo, se ve su token fresco y no se borra; si se borra un fileId viejo, da 404
//!   y no pasa nada. Después se intenta crear: de dos que lo retiran a la vez, solo uno crea.
//! - Antes de cada escritura del manifest se CONFIRMA releyendo que el token sigue siendo el
//!   propio y que no está a punto de caducar.
//!
//! No es seguridad: cualquiera con la clave puede ignorarlo. Es cooperación entre apps AXAR.

use crate::config::ConfigTurno;
use crate::error::{mensajes, traducir, Codigo, ErrorGaleria};
use crate::identidad::Identidad;
use crate::registro::Registro;
use axar_core::fecha::{iso_desde_ms, ms_desde_iso, Reloj};
use axar_core::{CARPETA_CONTROL, RUTA_TURNO};
use axar_imagekit::{Almacen, Subida};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Propietario {
    pub id: String,
    pub nombre: String,
}

/// Contenido de `turno.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContenidoTurno {
    pub propietario: Propietario,
    pub token: String,
    pub adquirido: String,
    pub latido: String,
    pub caduca: String,
}

impl ContenidoTurno {
    fn caduca_ms(&self) -> Option<i64> {
        ms_desde_iso(&self.caduca)
    }
}

#[derive(Debug, Clone)]
struct Propio {
    token: String,
    caduca_ms: i64,
    adquirido: String,
}

struct Interior {
    almacen: Arc<dyn Almacen>,
    reloj: Arc<dyn Reloj>,
    identidad: Identidad,
    config: ConfigTurno,
    registro: Registro,
    propio: Mutex<Option<Propio>>,
    /// Token del último turno propio dado por perdido: si `turno.json` aún lo lleva, es nuestro
    /// y se puede retirar sin esperar a que caduque para los demás.
    ultimo_perdido: Mutex<Option<String>>,
}

/// Lectura de `turno.json`.
enum Lectura {
    NoExiste,
    Valido(ContenidoTurno),
    /// Existe pero no se entiende: se trata como caducado.
    Ilegible,
}

pub struct Turno {
    i: Arc<Interior>,
    parar: Arc<AtomicBool>,
    latido: Option<JoinHandle<()>>,
}

impl Interior {
    fn ms(d: Duration) -> i64 {
        d.as_millis() as i64
    }

    fn leer(&self) -> Result<Lectura, ErrorGaleria> {
        match self.almacen.leer_publico(RUTA_TURNO) {
            Ok(None) => Ok(Lectura::NoExiste),
            Ok(Some(t)) => Ok(serde_json::from_str(&t)
                .map(Lectura::Valido)
                .unwrap_or(Lectura::Ilegible)),
            Err(e) => Err(traducir(&e)),
        }
    }

    fn contenido(&self, token: &str, adquirido: &str, caduca_ms: i64) -> Vec<u8> {
        serde_json::to_vec_pretty(&ContenidoTurno {
            propietario: Propietario {
                id: self.identidad.id.clone(),
                nombre: self.identidad.nombre.clone(),
            },
            token: token.into(),
            adquirido: adquirido.into(),
            latido: self.reloj.ahora_iso(),
            caduca: iso_desde_ms(caduca_ms),
        })
        .expect("serializable")
    }

    fn subir(&self, datos: &[u8], sobrescribir: bool) -> Result<(), axar_imagekit::ErrorAlmacen> {
        self.almacen
            .subir(&Subida {
                datos,
                nombre: "turno.json",
                carpeta: CARPETA_CONTROL,
                mime: "application/json",
                sobrescribir,
            })
            .map(|_| ())
    }

    fn vigente(&self) -> bool {
        let ahora = self.reloj.ahora_ms();
        self.propio
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|p| ahora < p.caduca_ms - Self::ms(self.config.margen))
    }

    fn token_propio(&self) -> Option<Propio> {
        self.propio
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn perder(&self, motivo: &str) {
        let habia = self.propio.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(p) = habia {
            *self
                .ultimo_perdido
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = Some(p.token);
            self.registro
                .aviso(&format!("turno de edición perdido: {motivo}"));
        }
    }

    /// ¿El turno.json actual lleva este token? Reintenta si aún no se ve.
    fn releer_confirma(&self, token: &str) -> bool {
        for intento in 0..3 {
            match self.leer() {
                Ok(Lectura::Valido(c)) => return c.token == token,
                Ok(Lectura::Ilegible) => return false,
                Ok(Lectura::NoExiste) | Err(_) => {
                    if intento < 2 {
                        self.reloj.dormir(self.config.reintento / 4);
                    }
                }
            }
        }
        false
    }

    /// Renueva si se tiene. `false` si se perdió.
    fn latir(&self) -> bool {
        let Some(p) = self.token_propio() else {
            return false;
        };
        match self.leer() {
            Ok(Lectura::Valido(c)) if c.token == p.token => {}
            Ok(_) => {
                self.perder("otra persona lo tiene o ya no existe");
                return false;
            }
            Err(_) => return self.vigente(), // sin conexión: se mantiene hasta su caducidad
        }
        let caduca = self.reloj.ahora_ms() + Self::ms(self.config.duracion);
        if self
            .subir(&self.contenido(&p.token, &p.adquirido, caduca), true)
            .is_err()
        {
            return self.vigente();
        }
        if !self.releer_confirma(&p.token) {
            self.perder("al renovarlo apareció otro propietario");
            return false;
        }
        if let Some(q) = self
            .propio
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
        {
            if q.token == p.token {
                q.caduca_ms = caduca;
            }
        }
        true
    }

    /// Retira un turno ajeno caducado (o ilegible). Ver la explicación del módulo.
    /// `propio_caducado`: token de un turno PROPIO que este proceso ya dio por perdido (se puede
    /// retirar aunque los demás aún no lo consideren caducado).
    fn retirar_caducado(&self, quien: &str, propio_caducado: Option<&str>) -> bool {
        let Ok(lista) = self.almacen.listar(CARPETA_CONTROL) else {
            return false;
        };
        let Some(archivo) = lista.into_iter().find(|a| a.file_path == RUTA_TURNO) else {
            return false;
        };
        // releer DESPUÉS de saber el fileId
        let ahora = self.reloj.ahora_ms();
        let sigue_caducado = match self.leer() {
            Ok(Lectura::Valido(c)) => {
                propio_caducado == Some(c.token.as_str())
                    || c.caduca_ms()
                        .esta_caducado_o_falta(ahora, Self::ms(self.config.margen))
            }
            Ok(Lectura::Ilegible) => true,
            _ => false,
        };
        if sigue_caducado && self.almacen.borrar(&archivo.file_id).is_ok() {
            self.registro.aviso(&format!(
                "se retiró un turno de edición caducado de {quien}"
            ));
            return true;
        }
        false
    }

    fn asegurar(&self) -> Result<(), ErrorGaleria> {
        let inicio = self.reloj.ahora_ms();
        let mut ocupado_por = String::from("Otra persona");
        let mut propio_caducado: Option<String> = self
            .ultimo_perdido
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        loop {
            let ahora = self.reloj.ahora_ms();
            if let Some(p) = self.token_propio() {
                if ahora < p.caduca_ms - Self::ms(self.config.margen) {
                    if p.caduca_ms - ahora < Self::ms(self.config.duracion) * 2 / 3 {
                        self.latir();
                    }
                    if self.vigente() {
                        return Ok(());
                    }
                } else {
                    self.perder("caducó");
                    propio_caducado = Some(p.token.clone());
                }
            }
            let token = axar_core::nombres::hex_aleatorio(8);
            let adquirido = iso_desde_ms(ahora);
            let caduca = ahora + Self::ms(self.config.duracion);
            match self.subir(&self.contenido(&token, &adquirido, caduca), false) {
                Ok(()) => {
                    if self.releer_confirma(&token) {
                        *self.propio.lock().unwrap_or_else(|e| e.into_inner()) = Some(Propio {
                            token,
                            caduca_ms: caduca,
                            adquirido,
                        });
                        self.registro.info("turno de edición tomado");
                        return Ok(());
                    }
                    self.registro.aviso("se creó el turno pero la relectura muestra otro propietario (el almacén no rechazó un duplicado simultáneo)");
                }
                Err(e) if e.es_rechazo() => match self.leer()? {
                    Lectura::Valido(c) => {
                        let mio = propio_caducado.as_deref() == Some(c.token.as_str());
                        let caducado = mio
                            || c.caduca_ms()
                                .esta_caducado_o_falta(ahora, Self::ms(self.config.margen));
                        if caducado
                            && self
                                .retirar_caducado(&c.propietario.nombre, propio_caducado.as_deref())
                        {
                            continue;
                        }
                        ocupado_por = c.propietario.nombre;
                    }
                    Lectura::Ilegible => {
                        if self.retirar_caducado("(archivo ilegible)", None) {
                            continue;
                        }
                    }
                    Lectura::NoExiste => {}
                },
                Err(e) => return Err(traducir(&e)),
            }
            if self.reloj.ahora_ms() - inicio >= Self::ms(self.config.espera_max) {
                return Err(ErrorGaleria::nuevo(
                    Codigo::TurnoOcupado,
                    mensajes::turno_ocupado(&ocupado_por),
                    423,
                ));
            }
            self.reloj.dormir(self.config.reintento);
        }
    }

    fn confirmar(&self) -> Result<(), ErrorGaleria> {
        let perdido = || ErrorGaleria::nuevo(Codigo::TurnoPerdido, mensajes::TURNO_PERDIDO, 409);
        let Some(p) = self.token_propio() else {
            return Err(perdido());
        };
        if !self.vigente() {
            self.perder("a punto de caducar");
            return Err(perdido());
        }
        match self.leer()? {
            Lectura::Valido(c) if c.token == p.token => Ok(()),
            _ => {
                self.perder("otra persona lo tomó");
                Err(perdido())
            }
        }
    }

    fn liberar(&self) {
        let Some(p) = self.token_propio() else {
            return;
        };
        self.propio.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Ok(Lectura::Valido(c)) = self.leer() {
            if c.token != p.token {
                return;
            }
            if let Ok(lista) = self.almacen.listar(CARPETA_CONTROL) {
                if let Some(a) = lista.into_iter().find(|a| a.file_path == RUTA_TURNO) {
                    if self.almacen.borrar(&a.file_id).is_ok() {
                        self.registro.info("turno de edición liberado");
                    }
                }
            }
        }
    }
}

trait Caducidad {
    fn esta_caducado_o_falta(self, ahora: i64, margen: i64) -> bool;
}
impl Caducidad for Option<i64> {
    fn esta_caducado_o_falta(self, ahora: i64, margen: i64) -> bool {
        match self {
            None => true,
            Some(c) => ahora > c + margen,
        }
    }
}

impl Turno {
    pub fn nuevo(
        almacen: Arc<dyn Almacen>,
        reloj: Arc<dyn Reloj>,
        identidad: Identidad,
        config: ConfigTurno,
        registro: Registro,
    ) -> Self {
        let latido_activo = config.latido;
        let i = Arc::new(Interior {
            almacen,
            reloj,
            identidad,
            config,
            registro,
            propio: Mutex::new(None),
            ultimo_perdido: Mutex::new(None),
        });
        let parar = Arc::new(AtomicBool::new(false));
        let latido = latido_activo.then(|| {
            let i2 = i.clone();
            let p2 = parar.clone();
            std::thread::Builder::new()
                .name("axar-turno-latido".into())
                .spawn(move || {
                    let paso = Duration::from_millis(50);
                    let intervalo = (i2.config.duracion / 3).max(paso);
                    let mut esperado = Duration::ZERO;
                    while !p2.load(Ordering::Relaxed) {
                        std::thread::sleep(paso);
                        esperado += paso;
                        if esperado >= intervalo {
                            esperado = Duration::ZERO;
                            if i2.token_propio().is_some() {
                                i2.latir();
                            }
                        }
                    }
                })
                .expect("hilo de latido")
        });
        Self { i, parar, latido }
    }

    /// Toma el turno (o lo renueva). Espera a que otra persona lo suelte hasta `espera_max`.
    pub fn asegurar(&self) -> Result<(), ErrorGaleria> {
        self.i.asegurar()
    }
    /// Comprobación justo antes de escribir el manifest.
    pub fn confirmar(&self) -> Result<(), ErrorGaleria> {
        self.i.confirmar()
    }
    pub fn latir(&self) -> bool {
        self.i.latir()
    }
    pub fn vigente(&self) -> bool {
        self.i.vigente()
    }
    pub fn tenido(&self) -> bool {
        self.i.token_propio().is_some()
    }
    pub fn liberar(&self) {
        self.i.liberar();
    }
}

impl Drop for Turno {
    fn drop(&mut self) {
        self.parar.store(true, Ordering::Relaxed);
        if let Some(h) = self.latido.take() {
            let _ = h.join();
        }
        self.i.liberar();
    }
}
