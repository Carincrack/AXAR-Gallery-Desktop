//! Servicio de galería: equivale a `src/galeria.js` del panel Node, con las capas
//! multiusuario de docs/CONCURRENCIA.md.
//!
//! Reglas (las de Node, más las nuevas):
//!  1. Revisión: cada cambio dice sobre qué revisión se hizo (`revision_base`). Antes de
//!     escribir se relee; si no coincide, no se pisa: conflicto.
//!  2. Nunca sobre una lectura vieja: se recuerda la revisión más alta vista o escrita; si
//!     llega una anterior se reintenta (800 ms, 2 s) y, si sigue vieja, se para sin tocar nada.
//!  3. Orden seguro: publicar = subir imagen → releer y comprobar → escribir manifest (si falla,
//!     la imagen se retira y se dice). Borrar = primero el manifest, luego el archivo.
//!  4. Un cambio cada vez: una cola en UN hilo propio.
//!  5. Todo lo que se borra de ImageKit se cuenta en `avisos` o en el error.
//!  6. (nuevo) Turno de edición cooperativo, si el almacén demuestra rechazar duplicados.
//!  7. (nuevo) Verificación tras escribir y reconciliación por intención; vigilancia posterior.
//!  8. (nuevo) Nada se pierde en silencio: lo que no se puede reaplicar queda como archivo
//!     suelto y en el registro.

use crate::borradores::Borrador;
use crate::config::{ConfigGaleria, ModoTurno};
use crate::error::{mensajes, traducir, Codigo, ErrorGaleria};
use crate::identidad::Identidad;
use crate::registro::Registro;
use crate::turno::Turno;
use axar_core::fecha::{ms_desde_iso, Reloj};
use axar_core::intencion::{recortar, valores_editables, Aplicada, Intencion, Rechazo};
use axar_core::js::{longitud_js, trim_js};
use axar_core::nombres::{es_id_valido, nuevo_id, sanear_nombre};
use axar_core::{
    carpeta_de, carpeta_para, carpetas_gestionadas, ordenar, sellar, validar, Alt, Calidad,
    Cambios, ElementoImagen, Imagen, Manifest, Pieza, Seccion, Tipo, CARPETA_CONTROL, CARPETA_RAIZ,
    HUECOS_PORTADA, NOMBRE_HUECO, RUTA_MANIFEST,
};
use axar_imagekit::{sondear_capacidades, Almacen, ErrorAlmacen, Subida};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Datos de una publicación (`datos` de `galeria.publicar` en Node).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DatosPublicacion {
    pub seccion: Option<Seccion>,
    pub titulo: String,
    pub alt: Option<Alt>,
    pub tipo: Option<Tipo>,
    pub autor: Option<String>,
    pub destacada: bool,
    /// Panel de la portada (0–3). Entero con signo para poder rechazar valores fuera de rango.
    pub hueco: Option<i64>,
    /// Integrante al que pertenece la foto o el logo (equipo).
    pub integrante: Option<String>,
}

/// Cambios pedidos desde la interfaz (`cambios` de `galeria.editar` en Node).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EdicionPedida {
    pub titulo: Option<String>,
    pub nombre: Option<String>,
    pub tipo: Option<Tipo>,
    pub autor: Option<String>,
    pub destacada: Option<bool>,
    pub alt: Option<Alt>,
}

/// Resultado de un cambio: el manifest guardado y los avisos (archivos borrados o sueltos).
#[derive(Debug, Clone, PartialEq)]
pub struct Resultado {
    pub manifest: Manifest,
    pub avisos: Vec<String>,
}

/// Archivo en ImageKit que el manifest no usa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suelto {
    pub file_id: String,
    pub ruta: String,
    pub bytes: u64,
    /// Subido hace menos de `gracia_sueltos`: puede ser una publicación en curso; no se
    /// deja borrar todavía.
    pub reciente: bool,
}

/// Qué capas de concurrencia están activas de verdad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapasActivas {
    pub revision: bool,
    pub turno: bool,
    pub verificacion: bool,
    pub detalle_turno: String,
}

/// Respuesta pendiente de una operación encolada. La interfaz la consulta con
/// [`Tarea::probar`] en cada repintado; las pruebas usan [`Tarea::esperar`].
pub struct Tarea<T> {
    rx: mpsc::Receiver<Result<T, ErrorGaleria>>,
}

impl<T> Tarea<T> {
    pub fn esperar(self) -> Result<T, ErrorGaleria> {
        self.rx.recv().unwrap_or_else(|_| Err(cerrada()))
    }
    pub fn probar(&self) -> Option<Result<T, ErrorGaleria>> {
        match self.rx.try_recv() {
            Ok(r) => Some(r),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(cerrada())),
        }
    }
}

fn cerrada() -> ErrorGaleria {
    ErrorGaleria::nuevo(
        Codigo::Imagekit,
        "La cola de operaciones se cerró. Reinicia la aplicación.",
        500,
    )
}

struct Compartido {
    manifest: Mutex<Option<Manifest>>,
    capas: Mutex<CapasActivas>,
    avisos_tardios: Mutex<Vec<String>>,
}

type Trabajo = Box<dyn FnOnce(&mut Motor) + Send>;

/// Servicio de galería. Clonar = misma cola. La cola termina cuando se sueltan todos los clones.
#[derive(Clone)]
pub struct Galeria {
    tx: mpsc::Sender<Trabajo>,
    compartido: Arc<Compartido>,
    registro: Registro,
}

/// Lo escrito y lo que dejó de usarse.
struct Escrito {
    manifest: Manifest,
    aplicada: Aplicada,
}

enum FalloEscritura {
    /// El manifest con la intención NO llegó (o no se intentó). `verificado`: ya se comprobó.
    NoEscrito {
        error: ErrorGaleria,
        verificado: bool,
    },
    /// No se puede saber si llegó.
    Incierto,
    /// Llegó, otra persona lo pisó y no se pudo reaplicar sin pisarla.
    Pisado(String),
}

enum Verificacion {
    Confirmada(Manifest),
    Pisada(Manifest),
}

struct Vigilado {
    revision: u64,
    valor: serde_json::Value,
    intencion: Intencion,
    escrito_ms: i64,
    hasta: Instant,
}

struct Motor {
    almacen: Arc<dyn Almacen>,
    reloj: Arc<dyn Reloj>,
    config: ConfigGaleria,
    compartido: Arc<Compartido>,
    registro: Registro,
    identidad: Identidad,
    revision_conocida: u64,
    turno: Option<Turno>,
    purgas: Vec<String>,
    vigilados: Vec<Vigilado>,
    ultima_actividad: Instant,
    ultima_vigilancia: Instant,
}

fn es_de_almacen(c: Codigo) -> bool {
    matches!(c, Codigo::SinConexion | Codigo::Clave | Codigo::Imagekit)
}

fn rechazo_a_error(r: &Rechazo) -> ErrorGaleria {
    match r {
        Rechazo::NoExiste(m) => ErrorGaleria::nuevo(Codigo::NoExiste, m.clone(), 404),
        Rechazo::Conflicto(m) => ErrorGaleria::nuevo(Codigo::Conflicto, m.clone(), 409),
        Rechazo::Datos(m) => ErrorGaleria::nuevo(Codigo::Datos, m.clone(), 400),
    }
}

fn alt_limpio(a: &Alt) -> Alt {
    Alt::nuevo(trim_js(&a.es), trim_js(&a.en))
}

fn alt_valido(a: Option<&Alt>) -> bool {
    let v = a.map(|a| serde_json::json!({ "es": a.es, "en": a.en }));
    axar_core::validar_alt(v.as_ref())
}

impl Motor {
    fn ahora(&self) -> String {
        self.reloj.ahora_iso()
    }

    fn poner_estado(&self, m: &Manifest) {
        *self
            .compartido
            .manifest
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(m.clone());
    }

    fn adoptar(&mut self, m: &Manifest) {
        self.revision_conocida = self.revision_conocida.max(m.revision);
        self.poner_estado(m);
    }

    // ------------------------------------------------------------------ arranque

    fn iniciar(&mut self) {
        let c = &self.config.concurrencia;
        let mut capas = CapasActivas {
            revision: true,
            turno: false,
            verificacion: c.verificar_tras_escribir,
            detalle_turno: String::new(),
        };
        match c.turno.modo {
            ModoTurno::Desactivado => capas.detalle_turno = "desactivado por configuración".into(),
            ModoTurno::Forzado => {
                capas.turno = true;
                capas.detalle_turno = "activado sin comprobar (pruebas)".into();
            }
            ModoTurno::Automatico => {
                let marca = format!("{}-{}", self.identidad.id, nuevo_id());
                let cap = sondear_capacidades(self.almacen.as_ref(), CARPETA_CONTROL, &marca);
                capas.turno = cap.rechaza_duplicados == Some(true);
                capas.detalle_turno = cap.detalle;
            }
        }
        if capas.turno {
            self.registro.info(&format!(
                "turno de edición ACTIVADO ({})",
                capas.detalle_turno
            ));
            self.turno = Some(Turno::nuevo(
                self.almacen.clone(),
                self.reloj.clone(),
                self.identidad.clone(),
                c.turno.clone(),
                self.registro.clone(),
            ));
        } else {
            self.registro.aviso(&format!(
                "turno de edición DESACTIVADO: {}; quedan la revisión, la verificación tras escribir y los archivos sueltos",
                capas.detalle_turno
            ));
        }
        *self
            .compartido
            .capas
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = capas;
    }

    fn asegurar_turno(&mut self) -> Result<(), ErrorGaleria> {
        match &self.turno {
            Some(t) => t.asegurar(),
            None => Ok(()),
        }
    }

    // ------------------------------------------------------------------ lectura

    /// Una lectura del manifest público (con marca única). `None` = no existe.
    fn leer_una_vez(&mut self) -> Result<Option<Manifest>, ErrorGaleria> {
        let texto = self.almacen.leer_manifest().map_err(|e| traducir(&e))?;
        let Some(texto) = texto else {
            return Ok(None);
        };
        match Manifest::desde_texto(&texto) {
            Ok(m) => Ok(Some(m)),
            Err(e) => {
                self.registro
                    .error(&format!("[galería] manifest remoto no válido: {e}"));
                Err(ErrorGaleria::nuevo(
                    Codigo::ManifestRoto,
                    mensajes::MANIFEST_ROTO,
                    502,
                ))
            }
        }
    }

    /// Lee y se niega a devolver uno más viejo que el conocido (reintenta antes de rendirse).
    fn leer_remoto(&mut self) -> Result<Manifest, ErrorGaleria> {
        let esperas = self.config.esperas_lectura.clone();
        for intento in 0.. {
            let m = self.leer_una_vez()?;
            match &m {
                Some(m) if m.revision >= self.revision_conocida => {
                    self.adoptar(m);
                    return Ok(m.clone());
                }
                None if self.revision_conocida == 0 => {
                    let v = Manifest::vacio(&self.ahora());
                    self.poner_estado(&v);
                    return Ok(v);
                }
                _ => {}
            }
            if intento >= esperas.len() {
                let conocida = self.revision_conocida;
                let vista = m.as_ref().map(|m| m.revision);
                self.registro.aviso(&format!(
                    "[galería] lectura desfasada: vista {}, conocida {conocida}",
                    vista.map_or("ninguna".to_string(), |v| v.to_string())
                ));
                return Err(match vista {
                    Some(v) => ErrorGaleria::nuevo(
                        Codigo::Desfasado,
                        mensajes::desfasado(v, conocida),
                        503,
                    ),
                    None => ErrorGaleria::nuevo(
                        Codigo::Desfasado,
                        mensajes::desaparecido(conocida),
                        503,
                    ),
                });
            }
            self.reloj.dormir(esperas[intento]);
        }
        unreachable!("el bucle siempre devuelve")
    }

    fn leer_y_comprobar(&mut self, base: u64) -> Result<Manifest, ErrorGaleria> {
        let remoto = self.leer_remoto()?;
        if remoto.revision != base {
            return Err(ErrorGaleria::nuevo(
                Codigo::Conflicto,
                mensajes::CONFLICTO,
                409,
            ));
        }
        Ok(remoto)
    }

    // ------------------------------------------------------------------ escritura

    fn subir_manifest(&mut self, sellado: &Manifest) -> Result<(), ErrorAlmacen> {
        let texto = sellado.a_texto();
        let subido = self.almacen.subir(&Subida {
            datos: texto.as_bytes(),
            nombre: "manifest.json",
            carpeta: CARPETA_RAIZ,
            mime: "application/json",
            sobrescribir: true,
        })?;
        self.adoptar(sellado);
        // La CDN guarda copias hasta un año: se pide que olvide la URL base del manifest
        // (después de responder, sin bloquear la operación).
        self.purgas.push(
            subido
                .url
                .unwrap_or_else(|| format!("{}{RUTA_MANIFEST}", self.almacen.url_endpoint())),
        );
        Ok(())
    }

    /// Capa 3: relee tras escribir y decide si lo escrito sigue ahí.
    fn verificar(&mut self, sellado: &Manifest, intencion: &Intencion) -> Verificacion {
        let esperas = self.config.concurrencia.esperas_verificacion.clone();
        let valor = sellado.a_valor();
        for espera in esperas {
            self.reloj.dormir(espera);
            let Ok(Some(m)) = self.leer_una_vez() else {
                continue; // sin respuesta: no concluyente
            };
            if m.revision < sellado.revision {
                continue; // caché vieja: no concluyente (la vigilancia cubre la «vuelta atrás»)
            }
            if m.revision == sellado.revision && m.a_valor() == valor {
                continue; // lo nuestro sigue ahí
            }
            self.adoptar(&m);
            if intencion.presente(&m) {
                return Verificacion::Confirmada(m);
            }
            return Verificacion::Pisada(m);
        }
        Verificacion::Confirmada(sellado.clone())
    }

    /// Aplica, sella, valida, sube y verifica una intención (reaplicándola si la pisan).
    fn escribir(
        &mut self,
        intencion: &Intencion,
        mut actual: Manifest,
    ) -> Result<Escrito, FalloEscritura> {
        let max = self.config.concurrencia.max_reaplicaciones;
        let mut reaplicaciones = 0u32;
        loop {
            let no_escrito = |error: ErrorGaleria, reap: u32| {
                if reap == 0 {
                    FalloEscritura::NoEscrito {
                        error,
                        verificado: true,
                    }
                } else {
                    FalloEscritura::Pisado(error.mensaje)
                }
            };
            let ahora = self.ahora();
            let aplicada = intencion
                .aplicar(&actual, &ahora)
                .map_err(|r| no_escrito(rechazo_a_error(&r), reaplicaciones))?;
            // Revisión siguiente a la mayor conocida (igual que Node en el caso normal; corrige
            // una «vuelta atrás» de otra escritura con base vieja).
            let base_rev = actual.revision.max(self.revision_conocida);
            let sellado = sellar(&aplicada.manifest, base_rev, &ahora);
            let errores = validar(&sellado);
            if !errores.is_empty() {
                self.registro.error(&format!(
                    "[galería] manifest nuevo no válido, no se sube: {}",
                    errores
                        .iter()
                        .take(5)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(" | ")
                ));
                return Err(no_escrito(
                    ErrorGaleria::nuevo(
                        Codigo::Invalido,
                        format!("Los datos no son válidos: {}", errores[0]),
                        400,
                    ),
                    reaplicaciones,
                ));
            }
            if let Some(t) = &self.turno {
                t.confirmar().map_err(|e| no_escrito(e, reaplicaciones))?;
            }
            let mut sellado = sellado;
            if let Err(e) = self.subir_manifest(&sellado) {
                if !e.es_ambiguo() {
                    return Err(no_escrito(traducir(&e), reaplicaciones));
                }
                // Respuesta perdida o error del servidor: ¿llegó de verdad?
                self.registro.aviso(&format!(
                    "[galería] escritura del manifest sin confirmar ({e}); se comprueba si llegó"
                ));
                match self.leer_una_vez() {
                    Err(_) => return Err(FalloEscritura::Incierto),
                    Ok(Some(m)) if m.revision >= sellado.revision && intencion.presente(&m) => {
                        self.adoptar(&m);
                        sellado = m;
                    }
                    Ok(_) => return Err(no_escrito(traducir(&e), reaplicaciones)),
                }
            }
            if !self.config.concurrencia.verificar_tras_escribir {
                return Ok(Escrito {
                    manifest: sellado,
                    aplicada,
                });
            }
            match self.verificar(&sellado, intencion) {
                Verificacion::Confirmada(m) => {
                    self.vigilar_despues(intencion, &sellado);
                    return Ok(Escrito {
                        manifest: m,
                        aplicada,
                    });
                }
                Verificacion::Pisada(m) => {
                    reaplicaciones += 1;
                    self.registro.aviso(&format!(
                        "[galería] cruce detectado al guardar «{}»: otra persona escribió la revisión {} encima; se vuelve a aplicar ({reaplicaciones}/{max})",
                        intencion.descripcion(),
                        m.revision
                    ));
                    if reaplicaciones > max {
                        return Err(FalloEscritura::Pisado(
                            "Se intentó volver a aplicarlo varias veces sin conseguirlo.".into(),
                        ));
                    }
                    actual = m;
                }
            }
        }
    }

    fn vigilar_despues(&mut self, intencion: &Intencion, sellado: &Manifest) {
        let ventana = self.config.concurrencia.ventana_vigilancia;
        if ventana.is_zero() {
            return;
        }
        let ahora = Instant::now();
        self.vigilados.retain(|v| v.hasta > ahora);
        if self.vigilados.len() >= 20 {
            self.vigilados.remove(0);
        }
        self.vigilados.push(Vigilado {
            revision: sellado.revision,
            valor: sellado.a_valor(),
            intencion: intencion.clone(),
            escrito_ms: self.reloj.ahora_ms(),
            hasta: ahora + ventana,
        });
    }

    /// Borra un archivo que ya no se usa y devuelve SIEMPRE un aviso que lo cuenta.
    fn borrar_y_contar(&mut self, imagen: &Imagen, motivo: &str) -> String {
        match self.almacen.borrar(&imagen.file_id) {
            Ok(()) => mensajes::borrado_ok(motivo, imagen.archivo()),
            Err(e) if e.estado == 404 => {
                format!("{motivo}: «{}» ya no estaba en ImageKit.", imagen.archivo())
            }
            Err(e) => {
                self.registro.aviso(&format!(
                    "[galería] no se pudo borrar {} - {e}",
                    imagen.ruta
                ));
                mensajes::borrado_fallido(motivo, imagen.archivo())
            }
        }
    }

    /// Traduce un fallo de escritura de un cambio sin imagen nueva.
    fn fallo_cambio(&mut self, f: FalloEscritura) -> ErrorGaleria {
        match f {
            FalloEscritura::NoEscrito { error, .. } => error,
            FalloEscritura::Incierto => {
                ErrorGaleria::nuevo(Codigo::Incierto, mensajes::INCIERTO_CAMBIO, 502)
            }
            FalloEscritura::Pisado(d) => {
                self.registro.aviso(&format!(
                    "[galería] cambio pisado sin poder reaplicarlo: {d}"
                ));
                ErrorGaleria::nuevo(Codigo::Pisado, mensajes::pisado(&d, None), 409)
            }
        }
    }

    fn resultado(&mut self, e: Escrito) -> Resultado {
        let mut avisos = Vec::new();
        if let Some(img) = &e.aplicada.imagen_retirada {
            let motivo = e.aplicada.motivo.clone();
            avisos.push(self.borrar_y_contar(img, &motivo));
        }
        Resultado {
            manifest: e.manifest,
            avisos,
        }
    }

    // ------------------------------------------------------------------ operaciones

    fn revisar_datos(d: &DatosPublicacion, m: &Manifest) -> Option<&'static str> {
        let Some(s) = d.seccion else {
            return Some("Falta saber en qué sección va la imagen.");
        };
        if !alt_valido(d.alt.as_ref()) {
            return Some("Falta el texto alternativo en español y en inglés (describe lo que se ve, para quien no puede verlo).");
        }
        let titulo = trim_js(&d.titulo);
        if longitud_js(titulo) > 120 {
            return Some("El título es demasiado largo (máximo 120 caracteres).");
        }
        if s == Seccion::Piezas {
            if titulo.is_empty() {
                return Some("Falta el título.");
            }
            if d.tipo.is_none() {
                return Some("Elige el tipo: Arte, Conceptos, Edits o Modelos.");
            }
            if !d
                .autor
                .as_deref()
                .is_some_and(|a| m.integrante(a).is_some())
            {
                return Some("Elige el autor de la lista del equipo.");
            }
        }
        if s == Seccion::Portada && !d.hueco.is_some_and(|h| h >= 0 && h < HUECOS_PORTADA as i64) {
            return Some("Falta saber en cuál de los 4 paneles de la portada va la imagen.");
        }
        if s == Seccion::Equipo
            && !d
                .integrante
                .as_deref()
                .is_some_and(|i| m.integrante(i).is_some())
        {
            return Some("Elige a qué integrante pertenece la foto o el logo.");
        }
        None
    }

    fn cargar(&mut self) -> Result<Manifest, ErrorGaleria> {
        self.leer_remoto()
    }

    fn publicar(
        &mut self,
        b: Borrador,
        d: DatosPublicacion,
        base: u64,
    ) -> Result<Resultado, ErrorGaleria> {
        self.asegurar_turno()?;
        let remoto = self.leer_y_comprobar(base)?;
        if let Some(p) = Self::revisar_datos(&d, &remoto) {
            return Err(ErrorGaleria::datos(p));
        }
        let seccion = d.seccion.expect("comprobada");
        let Some(formato) = b.informe.formato_web() else {
            return Err(ErrorGaleria::datos("Esta imagen no se pudo pasar a un formato para la web. Expórtala como PNG o JPG y vuelve a soltarla."));
        };

        // 1) Subir la imagen con un nombre nuestro, único y saneado.
        let id = nuevo_id();
        let base_nombre = match seccion {
            Seccion::Equipo => sanear_nombre(
                &remoto
                    .integrante(d.integrante.as_deref().unwrap_or_default())
                    .expect("comprobado")
                    .nombre,
            ),
            Seccion::Portada if trim_js(&d.titulo).is_empty() => sanear_nombre(&format!(
                "portada-{}",
                NOMBRE_HUECO[d.hueco.unwrap_or(0) as usize]
            )),
            _ => sanear_nombre(if d.titulo.is_empty() {
                &b.nombre_original
            } else {
                &d.titulo
            }),
        };
        let nombre = format!("{base_nombre}-{id}.{}", b.extension);
        let carpeta = carpeta_para(seccion, d.tipo);
        let subido = self
            .almacen
            .subir(&Subida {
                datos: &b.datos,
                nombre: &nombre,
                carpeta: &carpeta,
                mime: &b.mime,
                sobrescribir: false,
            })
            .map_err(|e| {
                if e.sin_respuesta() {
                    self.registro.aviso(&format!("[galería] subida de «{nombre}» sin respuesta: si llegó, aparecerá en «Archivos sueltos»"));
                }
                traducir(&e)
            })?;
        let i = &b.informe;
        let imagen = Imagen {
            ruta: subido.file_path.clone(),
            file_id: subido.file_id.clone(),
            ancho: i.ancho,
            alto: i.alto,
            bytes: b.datos.len() as u64,
            formato,
            calidad: Calidad::nueva(&i.decision, i.ssim, i.psnr),
            extra: Default::default(),
        };

        // 2) Releer (por si alguien guardó mientras subía) y escribir el manifest.
        let r = (|| {
            let actual =
                self.leer_y_comprobar(base)
                    .map_err(|error| FalloEscritura::NoEscrito {
                        verificado: !es_de_almacen(error.codigo),
                        error,
                    })?;
            let ahora = self.ahora();
            let alt = alt_limpio(d.alt.as_ref().expect("comprobado"));
            let titulo = trim_js(&d.titulo).to_string();
            let intencion = match seccion {
                Seccion::Equipo => {
                    let integrante = d.integrante.clone().unwrap_or_default();
                    let ruta_previa = actual
                        .integrante(&integrante)
                        .and_then(|p| p.imagen.as_ref())
                        .map(|i| i.ruta.clone());
                    Intencion::PonerImagenIntegrante {
                        integrante,
                        imagen: imagen.clone(),
                        alt,
                        ruta_previa,
                    }
                }
                Seccion::Portada => {
                    let hueco = d.hueco.unwrap_or(0) as u64;
                    Intencion::ColocarPortada {
                        hueco,
                        ocupante_previo: actual
                            .portada
                            .iter()
                            .find(|x| x.orden == hueco)
                            .map(|x| x.id.clone()),
                        elemento: ElementoImagen {
                            id: id.clone(),
                            titulo,
                            alt,
                            imagen: imagen.clone(),
                            creado: ahora.clone(),
                            actualizado: ahora,
                            orden: hueco,
                            extra: Default::default(),
                        },
                    }
                }
                Seccion::Marca => Intencion::AgregarMarca(ElementoImagen {
                    id: id.clone(),
                    titulo,
                    alt,
                    imagen: imagen.clone(),
                    creado: ahora.clone(),
                    actualizado: ahora,
                    orden: 0,
                    extra: Default::default(),
                }),
                Seccion::Piezas => Intencion::AgregarPieza(Pieza {
                    id: id.clone(),
                    titulo,
                    alt,
                    imagen: imagen.clone(),
                    creado: ahora.clone(),
                    actualizado: ahora,
                    tipo: d.tipo.expect("comprobado"),
                    autor: d.autor.clone().unwrap_or_default(),
                    destacada: d.destacada,
                    orden: 0,
                    extra: Default::default(),
                }),
            };
            self.escribir(&intencion, actual)
        })();

        match r {
            Ok(e) => Ok(self.resultado(e)),
            Err(FalloEscritura::Incierto) => Err(ErrorGaleria::nuevo(
                Codigo::Incierto,
                mensajes::INCIERTO,
                502,
            )),
            Err(FalloEscritura::Pisado(detalle)) => {
                // NO se retira: pudo verla otra persona. Queda como suelto (capa 4).
                self.registro.aviso(&format!(
                    "[galería] publicación pisada; {} queda como archivo suelto: {detalle}",
                    subido.file_path
                ));
                Err(ErrorGaleria::nuevo(
                    Codigo::Pisado,
                    mensajes::pisado(&detalle, Some(&nombre)),
                    409,
                ))
            }
            Err(FalloEscritura::NoEscrito { error, verificado }) => {
                // 3) El manifest no se pudo escribir: retirar la imagen recién subida (y decirlo).
                self.registro.error(&format!(
                    "[galería] fallo al guardar el manifest tras subir {} - {}",
                    subido.file_path, error.mensaje
                ));
                if !verificado {
                    // Sin conexión al releer: no se puede comprobar. Mejor un archivo suelto
                    // (inofensivo) que un índice que apunte a una imagen borrada.
                    if self.leer_una_vez().is_err() {
                        return Err(ErrorGaleria::nuevo(
                            Codigo::Incierto,
                            mensajes::INCIERTO,
                            502,
                        ));
                    }
                }
                if let Err(e2) = self.almacen.borrar(&subido.file_id) {
                    self.registro.error(&format!(
                        "[galería] tampoco se pudo retirar {} - {e2}",
                        subido.file_path
                    ));
                    return Err(ErrorGaleria::nuevo(
                        Codigo::AMedias,
                        mensajes::retirada_fallida(&nombre),
                        502,
                    ));
                }
                // (nombre nuevo y único: ningún índice guardado puede mencionarla)
                Err(match error.codigo {
                    Codigo::Desfasado => ErrorGaleria::nuevo(
                        Codigo::Desfasado,
                        format!("{} La imagen recién subida («{nombre}») se ha retirado de ImageKit y no se publicó; tu borrador sigue aquí.", error.mensaje),
                        503,
                    ),
                    Codigo::Conflicto => ErrorGaleria::nuevo(
                        Codigo::Conflicto,
                        mensajes::conflicto_tras_subir(&nombre),
                        409,
                    ),
                    Codigo::Invalido => ErrorGaleria::nuevo(
                        Codigo::Invalido,
                        format!("{} La imagen («{nombre}») se retiró de ImageKit.", error.mensaje),
                        400,
                    ),
                    Codigo::TurnoPerdido => ErrorGaleria::nuevo(
                        Codigo::TurnoPerdido,
                        format!("{} La imagen recién subida («{nombre}») se ha retirado de ImageKit; tu borrador sigue aquí.", error.mensaje),
                        409,
                    ),
                    _ => ErrorGaleria::nuevo(Codigo::Retirada, mensajes::retirada(&nombre), 502),
                })
            }
        }
    }

    fn editar(
        &mut self,
        s: Seccion,
        id: &str,
        c: EdicionPedida,
        base: u64,
    ) -> Result<Resultado, ErrorGaleria> {
        self.asegurar_turno()?;
        let remoto = self.leer_y_comprobar(base)?;
        if !es_id_valido(id) || !remoto.existe(s, id) {
            return Err(ErrorGaleria::nuevo(
                Codigo::NoExiste,
                "Ese elemento ya no existe. Pulsa «Recargar».",
                404,
            ));
        }
        let mut limpio = Cambios {
            titulo: c.titulo.as_deref().map(|t| trim_js(t).to_string()),
            nombre: c.nombre.as_deref().map(|t| trim_js(t).to_string()),
            tipo: c.tipo,
            autor: c.autor.clone(),
            destacada: c.destacada,
            ..Default::default()
        };
        if let Some(a) = &c.alt {
            if !alt_valido(Some(a)) {
                return Err(ErrorGaleria::datos(
                    "Falta el texto alternativo en español y en inglés.",
                ));
            }
            limpio.alt = Some(Some(alt_limpio(a)));
        }
        if s == Seccion::Piezas {
            if let (Some(t), Some(p)) = (limpio.tipo, remoto.pieza(id)) {
                if t != p.tipo {
                    return Err(ErrorGaleria::datos("El tipo decide la carpeta de la imagen en ImageKit. Para cambiarlo, vuelve a publicar la imagen con el tipo nuevo y borra esta."));
                }
            }
        }
        // solo los campos permitidos en cada sección (como `PERMITIDOS` del panel)
        match s {
            Seccion::Piezas => limpio.nombre = None,
            Seccion::Portada | Seccion::Marca => {
                limpio.nombre = None;
                limpio.tipo = None;
                limpio.autor = None;
                limpio.destacada = None;
            }
            Seccion::Equipo => {
                limpio.titulo = None;
                limpio.tipo = None;
                limpio.autor = None;
                limpio.destacada = None;
            }
        }
        let antes = recortar(&valores_editables(&remoto, s, id).expect("existe"), &limpio);
        let intencion = Intencion::Editar {
            seccion: s,
            id: id.into(),
            cambios: Box::new(limpio),
            antes: Box::new(antes),
        };
        match self.escribir(&intencion, remoto) {
            Ok(e) => Ok(self.resultado(e)),
            Err(f) => Err(self.fallo_cambio(f)),
        }
    }

    fn ordenar(
        &mut self,
        s: Seccion,
        ids: Vec<String>,
        base: u64,
    ) -> Result<Resultado, ErrorGaleria> {
        self.asegurar_turno()?;
        let remoto = self.leer_y_comprobar(base)?;
        // La portada no se ordena: cada imagen está en su panel (hueco).
        if s == Seccion::Portada || ordenar(&remoto, s, &ids).is_none() {
            return Err(ErrorGaleria::nuevo(
                Codigo::Datos,
                "El orden no coincide con lo publicado. Pulsa «Recargar».",
                409,
            ));
        }
        let intencion = Intencion::Ordenar { seccion: s, ids };
        match self.escribir(&intencion, remoto) {
            Ok(e) => Ok(self.resultado(e)),
            Err(f) => Err(self.fallo_cambio(f)),
        }
    }

    /// Borra un elemento: primero del manifest y después su archivo (y lo cuenta).
    fn borrar(&mut self, s: Seccion, id: &str, base: u64) -> Result<Resultado, ErrorGaleria> {
        self.asegurar_turno()?;
        let remoto = self.leer_y_comprobar(base)?;
        let intencion = Intencion::Quitar {
            seccion: s,
            id: id.into(),
        };
        match self.escribir(&intencion, remoto) {
            Ok(e) => Ok(self.resultado(e)),
            Err(f) => Err(self.fallo_cambio(f)),
        }
    }

    /// Quita solo la imagen de un integrante (se queda en el equipo, sin logo).
    fn quitar_imagen_integrante(&mut self, id: &str, base: u64) -> Result<Resultado, ErrorGaleria> {
        self.asegurar_turno()?;
        let remoto = self.leer_y_comprobar(base)?;
        let Some(ruta) = remoto
            .integrante(id)
            .and_then(|p| p.imagen.as_ref())
            .map(|i| i.ruta.clone())
        else {
            return Err(ErrorGaleria::nuevo(
                Codigo::NoExiste,
                "Ese integrante ya no tiene imagen. Pulsa «Recargar».",
                404,
            ));
        };
        let intencion = Intencion::QuitarImagenIntegrante {
            integrante: id.into(),
            ruta,
        };
        match self.escribir(&intencion, remoto) {
            Ok(e) => Ok(self.resultado(e)),
            Err(f) => Err(self.fallo_cambio(f)),
        }
    }

    /// Añade un integrante (sin imagen; se le pone luego desde «Equipo»).
    fn agregar_integrante(&mut self, nombre: &str, base: u64) -> Result<Resultado, ErrorGaleria> {
        let limpio = trim_js(nombre).to_string();
        if limpio.is_empty() || longitud_js(&limpio) > 60 {
            return Err(ErrorGaleria::datos(
                "Escribe un nombre (máximo 60 caracteres).",
            ));
        }
        self.asegurar_turno()?;
        let remoto = self.leer_y_comprobar(base)?;
        let mut id = sanear_nombre(&limpio);
        if remoto.integrante(&id).is_some() {
            id = format!("{id}-{}", &nuevo_id()[..4]);
        }
        let intencion = Intencion::AgregarIntegrante { id, nombre: limpio };
        match self.escribir(&intencion, remoto) {
            Ok(e) => Ok(self.resultado(e)),
            Err(f) => Err(self.fallo_cambio(f)),
        }
    }

    /// Archivos de las carpetas de la galería que el manifest no usa (restos de fallos).
    fn listar_sueltos(&mut self) -> Result<Vec<Suelto>, ErrorGaleria> {
        let remoto = self.leer_remoto()?;
        let usadas = remoto.rutas_usadas();
        let gracia = self.config.gracia_sueltos.as_millis() as i64;
        let ahora = self.reloj.ahora_ms();
        let mut sueltos = Vec::new();
        for carpeta in carpetas_gestionadas() {
            for a in self.almacen.listar(&carpeta).map_err(|e| traducir(&e))? {
                if carpeta_de(&a.file_path) != carpeta
                    || a.file_path == RUTA_MANIFEST
                    || usadas.contains(&a.file_path)
                {
                    continue;
                }
                let reciente = a
                    .creado
                    .as_deref()
                    .and_then(ms_desde_iso)
                    .is_some_and(|c| ahora - c < gracia);
                sueltos.push(Suelto {
                    file_id: a.file_id,
                    ruta: a.file_path,
                    bytes: a.bytes,
                    reciente,
                });
            }
        }
        Ok(sueltos)
    }

    /// Borra un archivo suelto, comprobando antes que de verdad no se usa.
    fn borrar_suelto(&mut self, file_id: &str) -> Result<String, ErrorGaleria> {
        self.asegurar_turno()?;
        let sueltos = self.listar_sueltos()?;
        let Some(s) = sueltos.into_iter().find(|s| s.file_id == file_id) else {
            return Err(ErrorGaleria::nuevo(
                Codigo::NoExiste,
                "Ese archivo ya no está suelto (o ya se quitó). Pulsa «Recargar».",
                404,
            ));
        };
        if s.reciente {
            return Err(ErrorGaleria::nuevo(
                Codigo::Reciente,
                "Este archivo se subió hace muy poco: puede ser una publicación de otra persona que aún está en curso. Espera unos minutos y vuelve a intentarlo.",
                409,
            ));
        }
        self.almacen.borrar(file_id).map_err(|e| traducir(&e))?;
        self.registro
            .info(&format!("[galería] archivo suelto borrado: {}", s.ruta));
        Ok(s.ruta)
    }

    /// Rutas que el manifest usa pero que no aparecen en ImageKit (enlaces rotos).
    fn revisar_integridad(&mut self) -> Result<Vec<String>, ErrorGaleria> {
        let remoto = self.leer_remoto()?;
        let mut existentes = std::collections::BTreeSet::new();
        for carpeta in carpetas_gestionadas() {
            for a in self.almacen.listar(&carpeta).map_err(|e| traducir(&e))? {
                existentes.insert(a.file_path);
            }
        }
        let rotas: Vec<String> = remoto
            .rutas_usadas()
            .into_iter()
            .filter(|r| !existentes.contains(r))
            .collect();
        for r in &rotas {
            self.registro.error(&format!(
                "[galería] el manifest apunta a un archivo que el listado no muestra: {r}"
            ));
        }
        Ok(rotas)
    }

    /// Vigilancia posterior: ¿sigue ahí lo escrito en los últimos segundos?
    fn vigilar(&mut self) -> Vec<String> {
        self.ultima_vigilancia = Instant::now();
        let ahora_i = Instant::now();
        self.vigilados.retain(|v| v.hasta > ahora_i);
        if self.vigilados.is_empty() {
            return vec![];
        }
        let Ok(Some(mut m)) = self.leer_una_vez() else {
            return vec![];
        };
        let tolerancia = self
            .config
            .concurrencia
            .tolerancia_lectura_vieja
            .as_millis() as i64;
        let mut avisos = Vec::new();
        let pendientes = std::mem::take(&mut self.vigilados);
        for v in pendientes {
            if v.intencion.presente(&m) && m.revision >= v.revision {
                self.vigilados.push(v);
                continue;
            }
            let mismo = m.revision == v.revision && m.a_valor() != v.valor;
            let vuelta_atras = m.revision < v.revision
                && self.reloj.ahora_ms() - v.escrito_ms >= tolerancia
                && !v.intencion.presente(&m);
            if m.revision < v.revision && !vuelta_atras {
                self.vigilados.push(v); // caché vieja todavía: se vuelve a mirar
                continue;
            }
            if !(mismo || vuelta_atras) {
                // revisión mayor sin lo nuestro: puede ser un cambio deliberado de otra
                // persona; no se deshace, pero se dice.
                let a = format!(
                    "«{}» ya no está en la revisión {} de la galería: otra persona lo cambió después.",
                    v.intencion.descripcion(),
                    m.revision
                );
                self.registro.aviso(&format!("[galería] {a}"));
                avisos.push(a);
                continue;
            }
            self.registro.aviso(&format!(
                "[galería] vigilancia: «{}» fue pisado por otra escritura (revisión {}); se vuelve a aplicar",
                v.intencion.descripcion(),
                m.revision
            ));
            if let Err(e) = self.asegurar_turno() {
                avisos.push(format!(
                    "Otra persona guardó encima de «{}» y no se pudo volver a aplicar ahora: {}",
                    v.intencion.descripcion(),
                    e.mensaje
                ));
                continue;
            }
            self.adoptar(&m);
            match self.escribir(&v.intencion, m.clone()) {
                Ok(e) => {
                    let r = self.resultado(e);
                    m = r.manifest.clone();
                    avisos.push(format!(
                        "Otra persona guardó a la vez que tú; tu cambio («{}») se ha vuelto a aplicar.",
                        v.intencion.descripcion()
                    ));
                    avisos.extend(r.avisos);
                }
                Err(f) => {
                    let suelto = v.intencion.imagen_nueva().map(|i| i.archivo().to_string());
                    let detalle = match f {
                        FalloEscritura::Pisado(d) => d,
                        FalloEscritura::NoEscrito { error, .. } => error.mensaje,
                        FalloEscritura::Incierto => mensajes::INCIERTO_CAMBIO.into(),
                    };
                    avisos.push(mensajes::pisado(&detalle, suelto.as_deref()));
                }
            }
        }
        if !avisos.is_empty() {
            self.compartido
                .avisos_tardios
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .extend(avisos.clone());
        }
        avisos
    }

    // ------------------------------------------------------------------ ciclo de vida

    fn tras_trabajo(&mut self) {
        self.ultima_actividad = Instant::now();
        for url in std::mem::take(&mut self.purgas) {
            if let Err(e) = self.almacen.purgar(&url) {
                self.registro.aviso(&format!(
                    "[galería] no se pudo purgar la caché del manifest: {e}"
                ));
            }
        }
    }

    fn en_reposo(&mut self) {
        let c = self.config.concurrencia.clone();
        if c.vigilancia_automatica
            && !self.vigilados.is_empty()
            && self.ultima_vigilancia.elapsed() >= c.intervalo_vigilancia
        {
            self.vigilar();
        }
        if let Some(t) = &self.turno {
            if t.tenido() && self.ultima_actividad.elapsed() >= c.turno.liberar_tras {
                t.liberar();
            }
        }
    }
}

impl Galeria {
    /// Arranca el servicio con su hilo de cola. Al empezar comprueba las capacidades del
    /// almacén (si el turno está en modo automático).
    pub fn iniciar(
        almacen: Arc<dyn Almacen>,
        reloj: Arc<dyn Reloj>,
        identidad: Identidad,
        config: ConfigGaleria,
    ) -> Galeria {
        let registro = Registro::nuevo(config.capacidad_registro, reloj.clone(), &identidad.nombre);
        let compartido = Arc::new(Compartido {
            manifest: Mutex::new(None),
            capas: Mutex::new(CapasActivas {
                revision: true,
                turno: false,
                verificacion: false,
                detalle_turno: "comprobando".into(),
            }),
            avisos_tardios: Mutex::new(Vec::new()),
        });
        let (tx, rx) = mpsc::channel::<Trabajo>();
        let mut motor = Motor {
            almacen,
            reloj,
            config,
            compartido: compartido.clone(),
            registro: registro.clone(),
            identidad,
            revision_conocida: 0,
            turno: None,
            purgas: Vec::new(),
            vigilados: Vec::new(),
            ultima_actividad: Instant::now(),
            ultima_vigilancia: Instant::now(),
        };
        std::thread::Builder::new()
            .name("axar-galeria-cola".into())
            .spawn(move || {
                motor.iniciar();
                let c = &motor.config.concurrencia;
                let tic = c
                    .intervalo_vigilancia
                    .min(c.turno.liberar_tras)
                    .max(Duration::from_millis(20));
                loop {
                    match rx.recv_timeout(tic) {
                        Ok(trabajo) => {
                            trabajo(&mut motor);
                            motor.tras_trabajo();
                        }
                        Err(RecvTimeoutError::Timeout) => motor.en_reposo(),
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
                // al cerrar: soltar el turno (Drop de Turno)
                motor.turno.take();
            })
            .expect("hilo de la cola");
        Galeria {
            tx,
            compartido,
            registro,
        }
    }

    fn encolar<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Motor) -> Result<T, ErrorGaleria> + Send + 'static,
    ) -> Tarea<T> {
        let (tx, rx) = mpsc::channel();
        let trabajo: Trabajo = Box::new(move |m: &mut Motor| {
            let _ = tx.send(f(m));
        });
        if self.tx.send(trabajo).is_err() {
            let (tx2, rx2) = mpsc::channel();
            let _ = tx2.send(Err(cerrada()));
            return Tarea { rx: rx2 };
        }
        Tarea { rx }
    }

    /// Lee el manifest de ImageKit (nunca uno más viejo que el conocido).
    pub fn cargar(&self) -> Tarea<Manifest> {
        self.encolar(|m| m.cargar())
    }

    /// Publica una imagen ya comprimida. Devuelve el manifest guardado y los avisos.
    pub fn publicar(
        &self,
        b: Borrador,
        d: DatosPublicacion,
        revision_base: u64,
    ) -> Tarea<Resultado> {
        self.encolar(move |m| m.publicar(b, d, revision_base))
    }

    /// Cambia textos, autor o destacada de un elemento.
    pub fn editar(
        &self,
        s: Seccion,
        id: &str,
        c: EdicionPedida,
        revision_base: u64,
    ) -> Tarea<Resultado> {
        let id = id.to_string();
        self.encolar(move |m| m.editar(s, &id, c, revision_base))
    }

    pub fn ordenar(&self, s: Seccion, ids: Vec<String>, revision_base: u64) -> Tarea<Resultado> {
        self.encolar(move |m| m.ordenar(s, ids, revision_base))
    }

    /// Borra un elemento: primero del manifest y después su archivo.
    pub fn borrar(&self, s: Seccion, id: &str, revision_base: u64) -> Tarea<Resultado> {
        let id = id.to_string();
        self.encolar(move |m| m.borrar(s, &id, revision_base))
    }

    pub fn quitar_imagen_integrante(&self, id: &str, revision_base: u64) -> Tarea<Resultado> {
        let id = id.to_string();
        self.encolar(move |m| m.quitar_imagen_integrante(&id, revision_base))
    }

    pub fn agregar_integrante(&self, nombre: &str, revision_base: u64) -> Tarea<Resultado> {
        let nombre = nombre.to_string();
        self.encolar(move |m| m.agregar_integrante(&nombre, revision_base))
    }

    /// Archivos que el manifest no usa, carpeta por carpeta (el listado no es recursivo).
    pub fn listar_sueltos(&self) -> Tarea<Vec<Suelto>> {
        self.encolar(|m| m.listar_sueltos())
    }

    /// Borra un archivo suelto (comprueba antes que de verdad no se usa).
    pub fn borrar_suelto(&self, file_id: &str) -> Tarea<String> {
        let id = file_id.to_string();
        self.encolar(move |m| m.borrar_suelto(&id))
    }

    /// Rutas del manifest que no existen en ImageKit (debería ser siempre vacío).
    pub fn revisar_integridad(&self) -> Tarea<Vec<String>> {
        self.encolar(|m| m.revisar_integridad())
    }

    /// Ejecuta ya la vigilancia posterior (la app también la hace sola en reposo).
    pub fn vigilar(&self) -> Tarea<Vec<String>> {
        self.encolar(|m| Ok(m.vigilar()))
    }

    /// Suelta el turno de edición si se tiene.
    pub fn liberar_turno(&self) -> Tarea<()> {
        self.encolar(|m| {
            if let Some(t) = &m.turno {
                t.liberar();
            }
            Ok(())
        })
    }

    /// Estado en memoria (lo que pinta la interfaz).
    pub fn manifest(&self) -> Option<Manifest> {
        self.compartido
            .manifest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn registro(&self) -> Registro {
        self.registro.clone()
    }

    pub fn capas(&self) -> CapasActivas {
        self.compartido
            .capas
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Avisos de la vigilancia (cruces detectados después de responder). Los vacía.
    pub fn tomar_avisos_tardios(&self) -> Vec<String> {
        std::mem::take(
            &mut *self
                .compartido
                .avisos_tardios
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
        )
    }
}
