//! ImageKit FALSO, en memoria, con INYECCIÓN DE FALLOS (feature `testkit`).
//!
//! Equivale a `src/imagekitFalso.js` del panel Node pero sin servidor HTTP (no abre puertos) y
//! con más control para demostrar cada capa de concurrencia:
//!
//! | Inyección | Método |
//! |---|---|
//! | Latencia por operación | [`ImagekitFalso::latencia`] |
//! | Fallo HTTP (400/401/403/429/500…) en la n-ésima llamada | [`ImagekitFalso::fallar_proxima`] con [`Fallo::Estado`] |
//! | Respuesta perdida tras hacerse la operación | [`Fallo::PerderRespuesta`] |
//! | Sin conexión / tiempo agotado (no se hace) | [`Fallo::SinConexion`], [`Fallo::TiempoAgotado`] |
//! | Lecturas viejas de un archivo (devuelve la versión N veces anterior) | [`ImagekitFalso::simular_cache_vieja`] |
//! | Propagación lenta: la CDN entrega lo que había hace X ms | [`ImagekitFalso::retraso_lectura`] |
//! | Listado con retraso (lo recién subido aún no aparece) | [`ImagekitFalso::retraso_listado`] |
//! | Subida con `overwriteFile=false` sobre un archivo existente | [`ModoDuplicado`]: `Rechaza`, `Sobrescribe`, `RechazaNoAtomico` |
//! | Carreras deterministas entre varios clientes | [`ImagekitFalso::detener`] → [`Compuerta`] |
//! | «Otra persona guarda justo después de X» | [`ImagekitFalso::al_guardar_una_vez`] |
//!
//! Varios «clientes» comparten el mismo falso clonándolo (es un `Arc`).

use crate::{Almacen, ArchivoRemoto, ArchivoSubido, ErrorAlmacen, Operacion, Subida};
use axar_core::fecha::{iso_desde_ms, Reloj, RelojSistema};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::Duration;

/// Qué hace el falso ante una subida con `overwriteFile=false` sobre un archivo que ya existe.
/// NO sabemos aún qué hace el ImageKit real: por eso se prueban todos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModoDuplicado {
    /// 400 «A file with the same name already exists…» (lo que hace el falso de Node).
    Rechaza,
    /// Lo sobrescribe sin error.
    Sobrescribe,
    /// Rechaza, pero la comprobación y el guardado no son atómicos: dos subidas simultáneas
    /// pueden pasar las dos la comprobación (punto de parada [`Momento::EntreComprobarYGuardar`]).
    RechazaNoAtomico,
}

/// Fallo programado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fallo {
    /// Responde con este estado HTTP y NO hace la operación.
    Estado(u16),
    /// Hace la operación, pero la respuesta se pierde (el cliente ve estado 0).
    PerderRespuesta,
    /// No llega a hacerse: sin conexión (estado 0).
    SinConexion,
    /// No llega a hacerse: tiempo agotado (estado 0).
    TiempoAgotado,
}

/// Momento de una operación en el que puede detenerse una [`Compuerta`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Momento {
    Antes,
    /// Solo subidas en modo `RechazaNoAtomico`: tras comprobar que no existe y antes de guardar.
    EntreComprobarYGuardar,
    /// Hecha la operación, antes de responder.
    Despues,
}

/// Punto de parada para provocar intercalaciones exactas entre hilos.
#[derive(Clone)]
pub struct Compuerta {
    interior: Arc<(Mutex<EstadoCompuerta>, Condvar)>,
}

#[derive(Default)]
struct EstadoCompuerta {
    llegadas: usize,
    soltada: bool,
}

impl Compuerta {
    fn nueva() -> Self {
        Self {
            interior: Arc::new((Mutex::new(EstadoCompuerta::default()), Condvar::new())),
        }
    }
    /// Espera a que una operación llegue a la compuerta. `false` si no llega en `max`.
    pub fn esperar_llegada(&self, max: Duration) -> bool {
        let (m, c) = &*self.interior;
        let g = m.lock().unwrap_or_else(|e| e.into_inner());
        let (g, _) = c
            .wait_timeout_while(g, max, |e| e.llegadas == 0)
            .unwrap_or_else(|e| e.into_inner());
        g.llegadas > 0
    }
    /// Deja continuar a quien espera (y a los que lleguen después).
    pub fn soltar(&self) {
        let (m, c) = &*self.interior;
        m.lock().unwrap_or_else(|e| e.into_inner()).soltada = true;
        c.notify_all();
    }
    pub fn llegadas(&self) -> usize {
        self.interior
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .llegadas
    }
    fn pasar(&self) {
        let (m, c) = &*self.interior;
        let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
        g.llegadas += 1;
        c.notify_all();
        let _g = c
            .wait_while(g, |e| !e.soltada)
            .unwrap_or_else(|e| e.into_inner());
    }
}

struct Parada {
    op: Operacion,
    momento: Momento,
    filtro: Option<String>,
    saltar: usize,
    compuerta: Compuerta,
}

/// Un archivo guardado en el falso.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivoFalso {
    pub file_id: String,
    pub file_path: String,
    pub nombre: String,
    pub datos: Vec<u8>,
    pub mime: String,
    pub creado_ms: i64,
    pub actualizado_ms: i64,
}

/// Una llamada recibida (para que las pruebas vean qué se pidió).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Llamada {
    pub op: Operacion,
    /// Ruta, fileId o URL según la operación.
    pub objetivo: String,
}

struct CacheVieja {
    ruta: String,
    n: usize,
    saltar: usize,
    retroceso: usize,
}

type Gancho = Box<dyn FnOnce(&mut Archivos) + Send>;

struct Estado {
    archivos: Archivos,
    fallos: HashMap<Operacion, VecDeque<(Option<String>, usize, Fallo)>>,
    latencias: HashMap<Operacion, Duration>,
    cache_vieja: Option<CacheVieja>,
    retraso_lectura_ms: i64,
    retraso_listado_ms: i64,
    modo_duplicado: ModoDuplicado,
    llamadas: Vec<Llamada>,
    ganchos: Vec<(FiltroRuta, Gancho)>,
    paradas: Vec<Parada>,
}

/// Condición sobre la ruta para un gancho.
type FiltroRuta = Box<dyn Fn(&str) -> bool + Send>;
/// (momento, contenido o `None` si se borró).
type Version = (i64, Option<Vec<u8>>);

/// Contenido del falso: archivos actuales e historial de versiones por ruta (para las
/// lecturas viejas y la propagación lenta).
#[derive(Default)]
pub struct Archivos {
    actuales: BTreeMap<String, ArchivoFalso>,
    /// ruta → [(momento, contenido o None si se borró)]
    historial: HashMap<String, Vec<Version>>,
    contador: u64,
    ahora_ms: i64,
}

impl Archivos {
    fn nuevo_id(&mut self) -> String {
        self.contador += 1;
        format!(
            "{:04x}{}",
            self.contador,
            axar_core::nombres::hex_aleatorio(10)
        )
    }

    /// Guarda (o sobrescribe) un archivo como lo haría una subida aceptada.
    pub fn poner(&mut self, ruta: &str, datos: Vec<u8>) -> ArchivoFalso {
        let ahora = self.ahora_ms;
        let existente = self.actuales.get(ruta).cloned();
        let nombre = axar_core::archivo_de(ruta).to_string();
        let a = ArchivoFalso {
            file_id: existente
                .as_ref()
                .map(|e| e.file_id.clone())
                .unwrap_or_else(|| self.nuevo_id()),
            file_path: ruta.to_string(),
            mime: mime_de(&nombre).into(),
            nombre,
            datos: datos.clone(),
            creado_ms: existente.as_ref().map(|e| e.creado_ms).unwrap_or(ahora),
            actualizado_ms: ahora,
        };
        self.actuales.insert(ruta.to_string(), a.clone());
        self.historial
            .entry(ruta.to_string())
            .or_default()
            .push((ahora, Some(datos)));
        a
    }

    /// Borra por ruta (como si alguien lo quitara a mano).
    pub fn quitar(&mut self, ruta: &str) -> Option<ArchivoFalso> {
        let a = self.actuales.remove(ruta)?;
        let ahora = self.ahora_ms;
        self.historial
            .entry(ruta.to_string())
            .or_default()
            .push((ahora, None));
        Some(a)
    }

    pub fn leer(&self, ruta: &str) -> Option<&ArchivoFalso> {
        self.actuales.get(ruta)
    }

    pub fn texto(&self, ruta: &str) -> Option<String> {
        self.leer(ruta)
            .map(|a| String::from_utf8_lossy(&a.datos).into_owned())
    }

    pub fn rutas(&self) -> Vec<String> {
        self.actuales.keys().cloned().collect()
    }

    fn por_id(&self, file_id: &str) -> Option<String> {
        self.actuales
            .values()
            .find(|a| a.file_id == file_id)
            .map(|a| a.file_path.clone())
    }
}

fn mime_de(nombre: &str) -> &'static str {
    match nombre.rsplit('.').next().unwrap_or("") {
        "webp" => "image/webp",
        "avif" => "image/avif",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "json" => "application/json",
        _ => "application/octet-stream",
    }
}

/// ImageKit sustituye por `_` lo que no sea alfanumérico, punto o guion.
fn limpiar_nombre(n: &str) -> String {
    n.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// `"/a/b/"` → `"/a/b"`, `"a"` → `"/a"`.
fn normalizar_carpeta(c: &str) -> String {
    let partes: Vec<&str> = c.split('/').filter(|p| !p.is_empty()).collect();
    format!("/{}", partes.join("/"))
}

/// ImageKit falso compartible entre «clientes» (clonar = mismo almacén).
#[derive(Clone)]
pub struct ImagekitFalso {
    estado: Arc<Mutex<Estado>>,
    reloj: Arc<dyn Reloj>,
    endpoint: String,
    /// Nombre del «cliente» que usa este manejador (para filtrar fallos y compuertas).
    etiqueta: Option<Arc<str>>,
}

impl Default for ImagekitFalso {
    fn default() -> Self {
        Self::nuevo()
    }
}

impl ImagekitFalso {
    pub fn nuevo() -> Self {
        Self::con_reloj(Arc::new(RelojSistema))
    }

    pub fn con_reloj(reloj: Arc<dyn Reloj>) -> Self {
        Self {
            estado: Arc::new(Mutex::new(Estado {
                archivos: Archivos::default(),
                fallos: HashMap::new(),
                latencias: HashMap::new(),
                cache_vieja: None,
                retraso_lectura_ms: 0,
                retraso_listado_ms: 0,
                modo_duplicado: ModoDuplicado::Rechaza,
                llamadas: Vec::new(),
                ganchos: Vec::new(),
                paradas: Vec::new(),
            })),
            reloj,
            endpoint: "https://ik.imagekit.falso/demo-axar".into(),
            etiqueta: None,
        }
    }

    /// Manejador del MISMO almacén para otro cliente: sus llamadas se registran como
    /// `"<nombre>|<objetivo>"`, así los filtros de fallos y compuertas pueden distinguir
    /// entre clientes (p. ej. `Some("A|/axar-gallery/manifest.json")`).
    pub fn cliente(&self, nombre: &str) -> Self {
        Self {
            etiqueta: Some(Arc::from(nombre)),
            ..self.clone()
        }
    }

    fn objetivo(&self, x: &str) -> String {
        match &self.etiqueta {
            Some(e) => format!("{e}|{x}"),
            None => x.to_string(),
        }
    }

    fn bloquear(&self) -> MutexGuard<'_, Estado> {
        let mut g = self.estado.lock().unwrap_or_else(|e| e.into_inner());
        g.archivos.ahora_ms = self.reloj.ahora_ms();
        g
    }

    // ------------------------------------------------------------------ configuración

    pub fn modo_duplicado(&self, m: ModoDuplicado) {
        self.bloquear().modo_duplicado = m;
    }

    /// Hace fallar la llamada número `saltar + 1` a `op` (las anteriores pasan). Se pueden
    /// encolar varias.
    pub fn fallar_proxima(&self, op: Operacion, fallo: Fallo, saltar: usize) {
        self.fallar_proxima_en(op, None, fallo, saltar);
    }

    /// Como [`Self::fallar_proxima`], pero solo cuentan las llamadas cuyo objetivo (ruta, fileId
    /// o URL) contenga `filtro`.
    pub fn fallar_proxima_en(
        &self,
        op: Operacion,
        filtro: Option<&str>,
        fallo: Fallo,
        saltar: usize,
    ) {
        self.bloquear().fallos.entry(op).or_default().push_back((
            filtro.map(String::from),
            saltar,
            fallo,
        ));
    }

    pub fn latencia(&self, op: Operacion, d: Duration) {
        self.bloquear().latencias.insert(op, d);
    }

    /// Tras `saltar` lecturas normales de `ruta`, las `n` siguientes devuelven la versión
    /// `retroceso` veces anterior (1 = la anterior), como una caché vieja.
    pub fn simular_cache_vieja(&self, ruta: &str, n: usize, saltar: usize, retroceso: usize) {
        self.bloquear().cache_vieja = Some(CacheVieja {
            ruta: ruta.into(),
            n,
            saltar,
            retroceso: retroceso.max(1),
        });
    }

    /// Lectura pública: la CDN entrega lo que había hace `d` (propagación lenta).
    pub fn retraso_lectura(&self, d: Duration) {
        self.bloquear().retraso_lectura_ms = d.as_millis() as i64;
    }

    /// Listado: los archivos subidos hace menos de `d` aún no aparecen.
    pub fn retraso_listado(&self, d: Duration) {
        self.bloquear().retraso_listado_ms = d.as_millis() as i64;
    }

    /// Detiene la ocurrencia número `saltar + 1` de `op` (cuyo objetivo contenga `filtro`) en
    /// `momento`, hasta que la prueba llame a [`Compuerta::soltar`].
    pub fn detener(
        &self,
        op: Operacion,
        momento: Momento,
        filtro: Option<&str>,
        saltar: usize,
    ) -> Compuerta {
        let compuerta = Compuerta::nueva();
        self.bloquear().paradas.push(Parada {
            op,
            momento,
            filtro: filtro.map(String::from),
            saltar,
            compuerta: compuerta.clone(),
        });
        compuerta
    }

    /// Ejecuta `accion` (con el almacén bloqueado) justo después del primer guardado cuya ruta
    /// cumpla `filtro`. Simula «otra persona guarda justo después de esto».
    pub fn al_guardar_una_vez(
        &self,
        filtro: impl Fn(&str) -> bool + Send + 'static,
        accion: impl FnOnce(&mut Archivos) + Send + 'static,
    ) {
        self.bloquear()
            .ganchos
            .push((Box::new(filtro), Box::new(accion)));
    }

    /// Acceso directo al contenido (para preparar y comprobar en las pruebas).
    pub fn con_archivos<R>(&self, f: impl FnOnce(&mut Archivos) -> R) -> R {
        f(&mut self.bloquear().archivos)
    }

    pub fn texto(&self, ruta: &str) -> Option<String> {
        self.bloquear().archivos.texto(ruta)
    }

    pub fn existe(&self, ruta: &str) -> bool {
        self.bloquear().archivos.leer(ruta).is_some()
    }

    pub fn rutas(&self) -> Vec<String> {
        self.bloquear().archivos.rutas()
    }

    pub fn llamadas(&self) -> Vec<Llamada> {
        self.bloquear().llamadas.clone()
    }

    pub fn cuantas(&self, op: Operacion) -> usize {
        self.bloquear()
            .llamadas
            .iter()
            .filter(|l| l.op == op)
            .count()
    }

    // ------------------------------------------------------------------ mecánica interna

    /// Registra la llamada, decide si falla y devuelve las compuertas que tocan.
    fn entrar(&self, op: Operacion, objetivo: &str) -> (Option<Fallo>, Vec<(Momento, Compuerta)>) {
        let latencia;
        let r = {
            let mut g = self.bloquear();
            g.llamadas.push(Llamada {
                op,
                objetivo: objetivo.into(),
            });
            latencia = g.latencias.get(&op).copied();
            let mut fallo = None;
            if let Some(cola) = g.fallos.get_mut(&op) {
                let pos = cola
                    .iter()
                    .position(|(f, _, _)| f.as_deref().map_or(true, |f| objetivo.contains(f)));
                if let Some(i) = pos {
                    if cola[i].1 > 0 {
                        cola[i].1 -= 1;
                    } else {
                        fallo = cola.remove(i).map(|x| x.2);
                    }
                }
            }
            let mut paradas = Vec::new();
            g.paradas.retain_mut(|p| {
                let coincide =
                    p.op == op && p.filtro.as_deref().map_or(true, |f| objetivo.contains(f));
                if !coincide {
                    return true;
                }
                if p.saltar > 0 {
                    p.saltar -= 1;
                    return true;
                }
                paradas.push((p.momento, p.compuerta.clone()));
                false
            });
            (fallo, paradas)
        };
        if let Some(d) = latencia {
            std::thread::sleep(d);
        }
        r
    }

    fn parar(paradas: &[(Momento, Compuerta)], m: Momento) {
        for (momento, c) in paradas {
            if *momento == m {
                c.pasar();
            }
        }
    }

    fn error_fallo(op: Operacion, f: Fallo) -> ErrorAlmacen {
        match f {
            Fallo::Estado(e) => {
                ErrorAlmacen::nuevo(op, e, format!("Fallo simulado en {}", op.como_texto()))
            }
            Fallo::PerderRespuesta | Fallo::SinConexion => {
                ErrorAlmacen::nuevo(op, 0, "sin conexión")
            }
            Fallo::TiempoAgotado => ErrorAlmacen::nuevo(op, 0, "tiempo agotado"),
        }
    }

    /// Guarda y dispara los ganchos «al guardar».
    fn guardar(g: &mut Estado, ruta: &str, datos: Vec<u8>) -> ArchivoFalso {
        let a = g.archivos.poner(ruta, datos);
        let mut i = 0;
        while i < g.ganchos.len() {
            if (g.ganchos[i].0)(ruta) {
                let (_, accion) = g.ganchos.remove(i);
                accion(&mut g.archivos);
            } else {
                i += 1;
            }
        }
        a
    }
}

impl Almacen for ImagekitFalso {
    fn subir(&self, s: &Subida<'_>) -> Result<ArchivoSubido, ErrorAlmacen> {
        let op = Operacion::Subir;
        let carpeta = normalizar_carpeta(s.carpeta);
        let nombre = limpiar_nombre(s.nombre);
        let ruta = if carpeta == "/" {
            format!("/{nombre}")
        } else {
            format!("{carpeta}/{nombre}")
        };
        let (fallo, paradas) = self.entrar(op, &self.objetivo(&ruta));
        Self::parar(&paradas, Momento::Antes);
        let perder = match fallo {
            Some(Fallo::PerderRespuesta) => true,
            Some(f) => return Err(Self::error_fallo(op, f)),
            None => false,
        };
        if s.nombre.is_empty() {
            return Err(ErrorAlmacen::nuevo(
                op,
                400,
                "Missing file or fileName parameter",
            ));
        }
        let ya_existe = |g: &Estado| g.archivos.leer(&ruta).is_some();
        let modo = self.bloquear().modo_duplicado;
        let rechazo = || {
            ErrorAlmacen::nuevo(
                op,
                400,
                "A file with the same name already exists at the exact location.",
            )
        };
        let a = if modo == ModoDuplicado::RechazaNoAtomico && !s.sobrescribir {
            if ya_existe(&self.bloquear()) {
                return Err(rechazo());
            }
            Self::parar(&paradas, Momento::EntreComprobarYGuardar);
            Self::guardar(&mut self.bloquear(), &ruta, s.datos.to_vec())
        } else {
            let mut g = self.bloquear();
            if ya_existe(&g) && !s.sobrescribir && modo != ModoDuplicado::Sobrescribe {
                return Err(rechazo());
            }
            Self::guardar(&mut g, &ruta, s.datos.to_vec())
        };
        Self::parar(&paradas, Momento::Despues);
        if perder {
            return Err(Self::error_fallo(op, Fallo::PerderRespuesta));
        }
        Ok(ArchivoSubido {
            url: Some(format!("{}{}", self.endpoint, a.file_path)),
            file_id: a.file_id,
            file_path: a.file_path,
            bytes: Some(a.datos.len() as u64),
            ancho: None,
            alto: None,
        })
    }

    fn borrar(&self, file_id: &str) -> Result<(), ErrorAlmacen> {
        let op = Operacion::Borrar;
        let (fallo, paradas) = self.entrar(op, &self.objetivo(file_id));
        Self::parar(&paradas, Momento::Antes);
        let perder = match fallo {
            Some(Fallo::PerderRespuesta) => true,
            Some(f) => return Err(Self::error_fallo(op, f)),
            None => false,
        };
        {
            let mut g = self.bloquear();
            match g.archivos.por_id(file_id) {
                Some(ruta) => {
                    g.archivos.quitar(&ruta);
                }
                None => {
                    return Err(ErrorAlmacen::nuevo(
                        op,
                        404,
                        "The requested file does not exist.",
                    ))
                }
            }
        }
        Self::parar(&paradas, Momento::Despues);
        if perder {
            return Err(Self::error_fallo(op, Fallo::PerderRespuesta));
        }
        Ok(())
    }

    fn listar(&self, carpeta: &str) -> Result<Vec<ArchivoRemoto>, ErrorAlmacen> {
        let op = Operacion::Listar;
        let carpeta = normalizar_carpeta(carpeta);
        let (fallo, paradas) = self.entrar(op, &self.objetivo(&carpeta));
        Self::parar(&paradas, Momento::Antes);
        if let Some(f) = fallo {
            if f != Fallo::PerderRespuesta {
                return Err(Self::error_fallo(op, f));
            }
        }
        let lista = {
            let g = self.bloquear();
            let limite = g.archivos.ahora_ms - g.retraso_listado_ms;
            g.archivos
                .actuales
                .values()
                .filter(|a| axar_core::carpeta_de(&a.file_path) == carpeta)
                .filter(|a| g.retraso_listado_ms == 0 || a.creado_ms <= limite)
                .map(|a| ArchivoRemoto {
                    file_id: a.file_id.clone(),
                    file_path: a.file_path.clone(),
                    nombre: a.nombre.clone(),
                    bytes: a.datos.len() as u64,
                    creado: Some(iso_desde_ms(a.creado_ms)),
                })
                .collect()
        };
        Self::parar(&paradas, Momento::Despues);
        if fallo == Some(Fallo::PerderRespuesta) {
            return Err(Self::error_fallo(op, Fallo::PerderRespuesta));
        }
        Ok(lista)
    }

    fn purgar(&self, url: &str) -> Result<(), ErrorAlmacen> {
        let op = Operacion::Purgar;
        let (fallo, paradas) = self.entrar(op, &self.objetivo(url));
        Self::parar(&paradas, Momento::Antes);
        Self::parar(&paradas, Momento::Despues);
        match fallo {
            Some(f) => Err(Self::error_fallo(op, f)),
            None => Ok(()),
        }
    }

    fn leer_publico(&self, ruta: &str) -> Result<Option<String>, ErrorAlmacen> {
        let op = Operacion::Leer;
        let (fallo, paradas) = self.entrar(op, &self.objetivo(ruta));
        Self::parar(&paradas, Momento::Antes);
        if let Some(f) = fallo {
            return Err(Self::error_fallo(op, f));
        }
        let r = {
            let mut g = self.bloquear();
            let historial: Vec<(i64, Option<Vec<u8>>)> =
                g.archivos.historial.get(ruta).cloned().unwrap_or_default();
            // 1) propagación lenta: lo que había hace retraso_lectura
            let limite = g.archivos.ahora_ms - g.retraso_lectura_ms;
            let visibles: Vec<&(i64, Option<Vec<u8>>)> =
                historial.iter().filter(|(t, _)| *t <= limite).collect();
            let mut contenido: Option<Vec<u8>> = if g.retraso_lectura_ms > 0 {
                visibles.last().and_then(|x| x.1.clone())
            } else {
                g.archivos.leer(ruta).map(|a| a.datos.clone())
            };
            // 2) caché vieja: versión N veces anterior (solo si existe, como en Node)
            if let Some(c) = g.cache_vieja.as_mut() {
                if c.ruta == ruta && contenido.is_some() {
                    if c.saltar > 0 {
                        c.saltar -= 1;
                    } else if c.n > 0 {
                        c.n -= 1;
                        let versiones: Vec<&Vec<u8>> =
                            historial.iter().filter_map(|x| x.1.as_ref()).collect();
                        if versiones.len() > c.retroceso {
                            contenido = Some(versiones[versiones.len() - 1 - c.retroceso].clone());
                        }
                    }
                }
            }
            contenido.map(|d| String::from_utf8_lossy(&d).into_owned())
        };
        Self::parar(&paradas, Momento::Despues);
        Ok(r)
    }

    fn url_endpoint(&self) -> String {
        self.endpoint.clone()
    }
}
