//! Cliente REAL de ImageKit (equivale a `src/imagekit.js`), bloqueante, HTTPS con rustls.
//!
//! Endpoints (documentación pública de ImageKit, dic. 2026; los mismos que usa el panel Node):
//! - Subir:   `POST {url_subida}/api/v1/files/upload` (multipart/form-data)
//! - Borrar:  `DELETE {url_api}/v1/files/{fileId}`
//! - Listar:  `GET {url_api}/v1/files?path=…&type=file&limit=1000&skip=…`
//! - Purgar:  `POST {url_api}/v1/files/purge` `{ "url": "…" }`
//! - Leer:    `GET {url_endpoint}{ruta}?v=<marca única>` (público, SIN clave)
//!
//! Autenticación: Basic, con la clave PRIVADA como usuario y la contraseña vacía.
//! Tiempo máximo por petición: 90 s (configurable para las pruebas).
//!
//! SEGURIDAD: la clave llega como [`Secreto`] y solo se usa para construir la cabecera
//! `Authorization`, que vive en memoria que se borra al soltarse (`Zeroizing`). La clave no
//! aparece en `Debug` del cliente, en errores ni en registros; si el servidor la devolviera en
//! un mensaje, se oculta. Las peticiones con clave no siguen redirecciones (no se reenvía la
//! cabecera a otro sitio). La lectura pública no lleva la clave.

use crate::{
    codificar_componente, Almacen, ArchivoRemoto, ArchivoSubido, ErrorAlmacen, Operacion, Subida,
};
use axar_core::Secreto;
use base64::Engine;
use std::fmt;
use std::io::Read;
use std::time::Duration;
use zeroize::Zeroizing;

pub const TIEMPO_MAXIMO: Duration = Duration::from_secs(90);
const LIMITE_PAGINA: usize = 1000;
const LIMITE_RESPUESTA: u64 = 16 * 1024 * 1024;

/// Error de configuración (mensajes sin valores secretos, como `config.js`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorConfig(pub String);

impl fmt::Display for ErrorConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ErrorConfig {}

/// Direcciones y tiempo máximo del cliente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigCliente {
    pub url_endpoint: String,
    pub url_subida: String,
    pub url_api: String,
    pub tiempo_maximo: Duration,
}

fn es_local(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:") || url.starts_with("http://localhost:")
}

impl ConfigCliente {
    /// Configuración de producción: `url_endpoint` debe ser https (p. ej. `https://ik.imagekit.io/tu_id`).
    pub fn imagekit(url_endpoint: &str) -> Result<Self, ErrorConfig> {
        let endpoint = url_endpoint.trim().trim_end_matches('/').to_string();
        let resto = endpoint.strip_prefix("https://").ok_or_else(|| {
            ErrorConfig(
                "La dirección de ImageKit debe ser https, por ejemplo https://ik.imagekit.io/tu_id"
                    .into(),
            )
        })?;
        if resto.is_empty() || resto.contains(char::is_whitespace) {
            return Err(ErrorConfig(
                "La dirección de ImageKit debe ser https, por ejemplo https://ik.imagekit.io/tu_id"
                    .into(),
            ));
        }
        Ok(Self {
            url_endpoint: endpoint,
            url_subida: "https://upload.imagekit.io".into(),
            url_api: "https://api.imagekit.io".into(),
            tiempo_maximo: TIEMPO_MAXIMO,
        })
    }

    /// Solo pruebas: un servidor HTTP local (127.0.0.1) que imita a ImageKit.
    pub fn servidor_local(base: &str, ruta_endpoint: &str, tiempo_maximo: Duration) -> Self {
        Self {
            url_endpoint: format!("{base}{ruta_endpoint}"),
            url_subida: base.into(),
            url_api: base.into(),
            tiempo_maximo,
        }
    }

    fn validar(&self) -> Result<(), ErrorConfig> {
        for u in [&self.url_endpoint, &self.url_subida, &self.url_api] {
            if !(u.starts_with("https://") || es_local(u)) {
                return Err(ErrorConfig(
                    "Las direcciones de ImageKit deben ser https.".into(),
                ));
            }
        }
        Ok(())
    }
}

/// Cliente real. No implementa `Clone` ni expone la clave.
pub struct ClienteImagekit {
    autorizacion: Zeroizing<String>,
    /// Copia para ocultarla si un servidor la devolviera en un mensaje.
    clave: Secreto,
    config: ConfigCliente,
    api: ureq::Agent,
    publico: ureq::Agent,
}

impl fmt::Debug for ClienteImagekit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClienteImagekit")
            .field("url_endpoint", &self.config.url_endpoint)
            .field("clave", &"[oculta]")
            .finish()
    }
}

/// Marca única para saltarse la caché de la CDN: `<ms>-<azar>`.
pub fn marca_unica() -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{ms}-{}", axar_core::nombres::hex_aleatorio(3))
}

impl ClienteImagekit {
    pub fn nuevo(clave: Secreto, config: ConfigCliente) -> Result<Self, ErrorConfig> {
        if clave.esta_vacio() {
            return Err(ErrorConfig("Falta la clave privada de ImageKit.".into()));
        }
        if clave.exponer().starts_with("public_") {
            return Err(ErrorConfig("Esa parece la clave PÚBLICA. Copia la privada (empieza por \"private_\") desde el panel de ImageKit.".into()));
        }
        config.validar()?;
        let usuario = Zeroizing::new(format!("{}:", clave.exponer()));
        let autorizacion = Zeroizing::new(format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode(usuario.as_bytes())
        ));
        let agente = |redirecciones: u32| -> ureq::Agent {
            ureq::Agent::config_builder()
                .timeout_global(Some(config.tiempo_maximo))
                .http_status_as_error(false)
                .max_redirects(redirecciones)
                .user_agent("axar-gallery-desktop")
                .build()
                .into()
        };
        Ok(Self {
            autorizacion,
            clave,
            api: agente(0),
            publico: agente(5),
            config,
        })
    }

    /// Texto sin la clave (por si un servidor la repitiera).
    fn ocultar(&self, t: &str) -> String {
        let k = self.clave.exponer();
        if k.len() >= 4 {
            t.replace(k, "[clave oculta]")
        } else {
            t.to_string()
        }
    }

    fn error_transporte(op: Operacion, e: &ureq::Error) -> ErrorAlmacen {
        let detalle = match e {
            ureq::Error::Timeout(_) => "tiempo agotado",
            _ => "sin conexión",
        };
        ErrorAlmacen::nuevo(op, 0, detalle)
    }

    /// Lee el cuerpo como texto (como mucho 16 MB).
    fn cuerpo(resp: &mut ureq::http::Response<ureq::Body>) -> Result<String, ()> {
        let mut s = String::new();
        resp.body_mut()
            .as_reader()
            .take(LIMITE_RESPUESTA)
            .read_to_string(&mut s)
            .map(|_| s)
            .map_err(|_| ())
    }

    /// Comprueba el estado; si no es 2xx, error con el `message` de ImageKit (sin secretos).
    fn comprobar(
        &self,
        op: Operacion,
        r: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<String, ErrorAlmacen> {
        let mut resp = r.map_err(|e| Self::error_transporte(op, &e))?;
        let estado = resp.status().as_u16();
        let texto = Self::cuerpo(&mut resp);
        if !(200..300).contains(&estado) {
            let t = texto.unwrap_or_default();
            let detalle = serde_json::from_str::<serde_json::Value>(&t)
                .ok()
                .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(String::from))
                .unwrap_or(t);
            return Err(ErrorAlmacen::nuevo(op, estado, self.ocultar(&detalle)));
        }
        texto.map_err(|_| ErrorAlmacen::nuevo(op, 0, "respuesta cortada"))
    }

    fn json(&self, op: Operacion, texto: &str) -> Result<serde_json::Value, ErrorAlmacen> {
        serde_json::from_str(texto).map_err(|_| {
            ErrorAlmacen::nuevo(op, 502, "respuesta de ImageKit con un formato inesperado")
        })
    }
}

/// Construye el cuerpo multipart de la subida. Devuelve (tipo de contenido, cuerpo).
pub fn cuerpo_multipart(s: &Subida<'_>, limite: &str) -> (String, Vec<u8>) {
    let mut b = Vec::with_capacity(s.datos.len() + 1024);
    let limpio = |t: &str| t.replace(['"', '\r', '\n'], "_");
    let campo = |b: &mut Vec<u8>, nombre: &str, valor: &str| {
        b.extend_from_slice(
            format!(
                "--{limite}\r\nContent-Disposition: form-data; name=\"{nombre}\"\r\n\r\n{valor}\r\n"
            )
            .as_bytes(),
        );
    };
    b.extend_from_slice(
        format!(
            "--{limite}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
            limpio(s.nombre),
            limpio(s.mime)
        )
        .as_bytes(),
    );
    b.extend_from_slice(s.datos);
    b.extend_from_slice(b"\r\n");
    campo(&mut b, "fileName", s.nombre);
    campo(&mut b, "folder", s.carpeta);
    campo(&mut b, "useUniqueFileName", "false");
    campo(
        &mut b,
        "overwriteFile",
        if s.sobrescribir { "true" } else { "false" },
    );
    b.extend_from_slice(format!("--{limite}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={limite}"), b)
}

fn numero(v: &serde_json::Value, k: &str) -> Option<u64> {
    v.get(k).and_then(|x| x.as_u64())
}
fn texto(v: &serde_json::Value, k: &str) -> Option<String> {
    v.get(k).and_then(|x| x.as_str()).map(String::from)
}

impl Almacen for ClienteImagekit {
    fn subir(&self, s: &Subida<'_>) -> Result<ArchivoSubido, ErrorAlmacen> {
        let op = Operacion::Subir;
        let limite = format!("----axar{}", axar_core::nombres::hex_aleatorio(12));
        let (tipo, cuerpo) = cuerpo_multipart(s, &limite);
        let url = format!("{}/api/v1/files/upload", self.config.url_subida);
        let r = self
            .api
            .post(&url)
            .header("Authorization", self.autorizacion.as_str())
            .header("Content-Type", &tipo)
            .send(&cuerpo[..]);
        let t = self.comprobar(op, r)?;
        let v = self.json(op, &t)?;
        Ok(ArchivoSubido {
            file_id: texto(&v, "fileId").ok_or_else(|| {
                ErrorAlmacen::nuevo(op, 502, "la respuesta de la subida no trae fileId")
            })?,
            file_path: texto(&v, "filePath").ok_or_else(|| {
                ErrorAlmacen::nuevo(op, 502, "la respuesta de la subida no trae filePath")
            })?,
            url: texto(&v, "url"),
            bytes: numero(&v, "size"),
            ancho: numero(&v, "width"),
            alto: numero(&v, "height"),
        })
    }

    fn borrar(&self, file_id: &str) -> Result<(), ErrorAlmacen> {
        let url = format!(
            "{}/v1/files/{}",
            self.config.url_api,
            codificar_componente(file_id)
        );
        let r = self
            .api
            .delete(&url)
            .header("Authorization", self.autorizacion.as_str())
            .call();
        self.comprobar(Operacion::Borrar, r).map(|_| ())
    }

    fn listar(&self, carpeta: &str) -> Result<Vec<ArchivoRemoto>, ErrorAlmacen> {
        let op = Operacion::Listar;
        let mut todos = Vec::new();
        let mut saltar = 0;
        loop {
            let url = format!(
                "{}/v1/files?path={}&type=file&limit={LIMITE_PAGINA}&skip={saltar}",
                self.config.url_api,
                codificar_componente(carpeta)
            );
            let r = self
                .api
                .get(&url)
                .header("Authorization", self.autorizacion.as_str())
                .call();
            let t = self.comprobar(op, r)?;
            let v = self.json(op, &t)?;
            let pagina = v
                .as_array()
                .ok_or_else(|| ErrorAlmacen::nuevo(op, 502, "el listado no es una lista"))?;
            for a in pagina {
                let (Some(file_id), Some(file_path)) = (texto(a, "fileId"), texto(a, "filePath"))
                else {
                    continue;
                };
                // El real puede devolver también subcarpetas según la versión de la API:
                // se filtran aquí para garantizar «no recursivo».
                if axar_core::carpeta_de(&file_path) != carpeta.trim_end_matches('/') {
                    continue;
                }
                todos.push(ArchivoRemoto {
                    file_id,
                    nombre: texto(a, "name").unwrap_or_default(),
                    file_path,
                    bytes: numero(a, "size").unwrap_or(0),
                    creado: texto(a, "createdAt"),
                });
            }
            if pagina.len() < LIMITE_PAGINA {
                return Ok(todos);
            }
            saltar += LIMITE_PAGINA;
        }
    }

    fn purgar(&self, url: &str) -> Result<(), ErrorAlmacen> {
        let cuerpo = serde_json::json!({ "url": url }).to_string();
        let r = self
            .api
            .post(&format!("{}/v1/files/purge", self.config.url_api))
            .header("Authorization", self.autorizacion.as_str())
            .header("Content-Type", "application/json")
            .send(cuerpo.as_bytes());
        self.comprobar(Operacion::Purgar, r).map(|_| ())
    }

    fn leer_publico(&self, ruta: &str) -> Result<Option<String>, ErrorAlmacen> {
        let op = Operacion::Leer;
        let url = format!("{}{}?v={}", self.config.url_endpoint, ruta, marca_unica());
        let mut resp = self
            .publico
            .get(&url)
            .header("Cache-Control", "no-cache")
            .call()
            .map_err(|e| Self::error_transporte(op, &e))?;
        let estado = resp.status().as_u16();
        if estado == 404 {
            return Ok(None);
        }
        if !(200..300).contains(&estado) {
            return Err(ErrorAlmacen::nuevo(op, estado, ""));
        }
        Self::cuerpo(&mut resp)
            .map(Some)
            .map_err(|_| ErrorAlmacen::nuevo(op, 0, "respuesta cortada"))
    }

    fn url_endpoint(&self) -> String {
        self.config.url_endpoint.clone()
    }
}
