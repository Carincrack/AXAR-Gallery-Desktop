//! De dónde salen las credenciales del ImageKit REAL.
//!
//! La app nunca lleva credenciales dentro (docs/ARQUITECTURA.md §3). Se piden a un
//! [`ProveedorCredenciales`]:
//! - [`AlmacenWindows`]: Windows Credential Manager + paquete de acceso `.axaraccess`.
//!   **Fase 7**: hoy siempre responde «no hay» (la app arranca en modo demo).
//! - [`SoloEntorno`]: para pruebas MANUALES con `--real`: lee `IMAGEKIT_PRIVATE_KEY` e
//!   `IMAGEKIT_URL_ENDPOINT` del entorno del proceso. La clave va directa a un [`Secreto`]
//!   (se borra de memoria al soltarse y no se puede imprimir) y jamás se registra: los
//!   mensajes solo dicen QUÉ variable falta, nunca su valor.
//!
//! Con unas [`Credenciales`] se construye el cliente real ([`construir_cliente`]); en esta
//! fase no se ejecuta contra ImageKit (no hay claves).

use axar_core::Secreto;
use axar_imagekit::cliente::{ClienteImagekit, ConfigCliente};

/// Dirección y clave de ImageKit. No implementa `Debug` ni `Clone` (lleva un secreto).
pub struct Credenciales {
    pub url_endpoint: String,
    pub clave: Secreto,
}

/// Por qué no hay credenciales: textos para la pantalla «Configurar acceso» (sin valores).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SinCredenciales {
    pub faltan: Vec<String>,
}

pub trait ProveedorCredenciales: Send {
    /// Nombre para el registro y el diagnóstico.
    fn nombre(&self) -> &'static str;
    fn obtener(&self) -> Result<Credenciales, SinCredenciales>;
}

/// Nombre con el que se guarda el acceso en el Administrador de credenciales de Windows.
pub const OBJETIVO_WINDOWS: &str = "AXAR Gallery Desktop/ImageKit";
/// Deploy Hook de Vercel (opcional): hace que la web se reconstruya al publicar.
pub const OBJETIVO_HOOK: &str = "AXAR Gallery Desktop/VercelHook";

/// Administrador de credenciales de Windows (cifrado con la cuenta de Windows de la persona,
/// DPAPI). Guarda la dirección (como «usuario») y la clave privada (como «contraseña»).
/// La clave nunca va a un archivo de la app, ni al registro, ni a la interfaz.
pub struct AlmacenWindows;

#[cfg(windows)]
mod wincred {
    use super::*;
    use windows::core::PCWSTR;
    use windows::Win32::Security::Credentials::{
        CredDeleteW, CredFree, CredReadW, CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE,
        CRED_TYPE_GENERIC,
    };

    fn ancho(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn guardar(objetivo: &str, endpoint: &str, clave: &str) -> Result<(), String> {
        let mut objetivo = ancho(objetivo);
        let mut usuario = ancho(endpoint);
        let mut blob: Vec<u8> = clave.as_bytes().to_vec();
        let cred = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: windows::core::PWSTR(objetivo.as_mut_ptr()),
            UserName: windows::core::PWSTR(usuario.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_mut_ptr(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: los búferes viven durante la llamada y la API copia lo que recibe.
        let r = unsafe { CredWriteW(&cred, 0) };
        blob.iter_mut().for_each(|b| *b = 0);
        r.map_err(|e| format!("Windows no pudo guardar el acceso (código {:#x}).", e.code().0))
    }

    pub fn leer(objetivo: &str) -> Option<(String, Secreto)> {
        let objetivo = ancho(objetivo);
        let mut p: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: `p` solo se usa si la llamada tiene éxito y se libera con CredFree.
        unsafe {
            CredReadW(PCWSTR(objetivo.as_ptr()), CRED_TYPE_GENERIC, None, &mut p).ok()?;
            let c = &*p;
            let usuario = if c.UserName.is_null() {
                String::new()
            } else {
                c.UserName.to_string().unwrap_or_default()
            };
            let bytes = std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize);
            let clave = String::from_utf8(bytes.to_vec()).ok();
            CredFree(p as *const _);
            Some((usuario, Secreto::from(clave?)))
        }
    }

    pub fn borrar(objetivo: &str) -> bool {
        let objetivo = ancho(objetivo);
        // SAFETY: cadena terminada en cero, viva durante la llamada.
        unsafe { CredDeleteW(PCWSTR(objetivo.as_ptr()), CRED_TYPE_GENERIC, None).is_ok() }
    }
}

impl AlmacenWindows {
    /// Guarda dirección y clave en el Administrador de credenciales de Windows.
    pub fn guardar(endpoint: &str, clave: &Secreto) -> Result<(), String> {
        #[cfg(windows)]
        {
            wincred::guardar(OBJETIVO_WINDOWS, endpoint, clave.exponer())
        }
        #[cfg(not(windows))]
        {
            let _ = (endpoint, clave);
            Err("Solo disponible en Windows.".into())
        }
    }
    /// Guarda (o con texto vacío, borra) el Deploy Hook de Vercel.
    pub fn guardar_hook(url: &str) -> Result<(), String> {
        #[cfg(windows)]
        {
            if url.trim().is_empty() {
                wincred::borrar(OBJETIVO_HOOK);
                return Ok(());
            }
            wincred::guardar(OBJETIVO_HOOK, "vercel", url.trim())
        }
        #[cfg(not(windows))]
        {
            let _ = url;
            Err("Solo disponible en Windows.".into())
        }
    }
    pub fn leer_hook() -> Option<Secreto> {
        #[cfg(windows)]
        {
            wincred::leer(OBJETIVO_HOOK).map(|(_, c)| c).filter(|c| !c.esta_vacio())
        }
        #[cfg(not(windows))]
        {
            None
        }
    }
    /// Olvida el acceso guardado.
    pub fn borrar() -> bool {
        #[cfg(windows)]
        {
            wincred::borrar(OBJETIVO_WINDOWS)
        }
        #[cfg(not(windows))]
        {
            false
        }
    }
}

impl ProveedorCredenciales for AlmacenWindows {
    fn nombre(&self) -> &'static str {
        "Administrador de credenciales de Windows"
    }
    fn obtener(&self) -> Result<Credenciales, SinCredenciales> {
        #[cfg(windows)]
        if let Some((url_endpoint, clave)) = wincred::leer(OBJETIVO_WINDOWS) {
            if !url_endpoint.is_empty() && !clave.esta_vacio() {
                return Ok(Credenciales { url_endpoint, clave });
            }
        }
        Err(SinCredenciales {
            faltan: vec!["Esta instalación todavía no tiene guardado el acceso a ImageKit.".into()],
        })
    }
}

pub const VAR_CLAVE: &str = "IMAGEKIT_PRIVATE_KEY";
pub const VAR_ENDPOINT: &str = "IMAGEKIT_URL_ENDPOINT";

/// Credenciales del entorno del proceso (solo pruebas manuales con `--real`).
type Lector = Box<dyn Fn(&str) -> Option<String> + Send>;

pub struct SoloEntorno {
    leer: Lector,
}

impl SoloEntorno {
    pub fn del_proceso() -> Self {
        Self {
            leer: Box::new(|k| std::env::var(k).ok()),
        }
    }
    /// Con otro lector (pruebas).
    pub fn con_lector(f: impl Fn(&str) -> Option<String> + Send + 'static) -> Self {
        Self { leer: Box::new(f) }
    }
}

impl ProveedorCredenciales for SoloEntorno {
    fn nombre(&self) -> &'static str {
        "variables de entorno (solo pruebas manuales)"
    }
    fn obtener(&self) -> Result<Credenciales, SinCredenciales> {
        let clave = (self.leer)(VAR_CLAVE)
            .map(Secreto::from)
            .filter(|s| !s.exponer().trim().is_empty());
        let url = (self.leer)(VAR_ENDPOINT)
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty());
        let mut faltan = Vec::new();
        if clave.is_none() {
            faltan.push(format!(
                "Falta la variable de entorno {VAR_CLAVE} (la clave privada de ImageKit)."
            ));
        }
        match &url {
            None => faltan.push(format!("Falta la variable de entorno {VAR_ENDPOINT} (por ejemplo https://ik.imagekit.io/tu_id).")),
            Some(u) => {
                if let Err(e) = ConfigCliente::imagekit(u) {
                    faltan.push(format!("{VAR_ENDPOINT} no es válida: {e}"));
                }
            }
        }
        match (clave, url) {
            (Some(clave), Some(url_endpoint)) if faltan.is_empty() => Ok(Credenciales {
                url_endpoint,
                clave,
            }),
            _ => Err(SinCredenciales { faltan }),
        }
    }
}

/// Construye el cliente REAL (no hace ninguna petición al construirse).
pub fn construir_cliente(c: Credenciales) -> Result<ClienteImagekit, String> {
    let config = ConfigCliente::imagekit(&c.url_endpoint).map_err(|e| e.to_string())?;
    ClienteImagekit::nuevo(c.clave, config).map_err(|e| e.to_string())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn entorno_completo_incompleto_y_sin_valores_en_los_mensajes() {
        let p = SoloEntorno::con_lector(|k| match k {
            VAR_CLAVE => Some("sk_prueba_NO_REAL".into()),
            VAR_ENDPOINT => Some("https://ik.imagekit.falso/prueba".into()),
            _ => None,
        });
        let c = p.obtener().expect("credenciales completas");
        assert_eq!(c.url_endpoint, "https://ik.imagekit.falso/prueba");
        assert_eq!(c.clave.exponer(), "sk_prueba_NO_REAL");
        // construir el cliente no hace peticiones y su Debug no enseña la clave
        let cliente = construir_cliente(c).unwrap();
        assert!(!format!("{cliente:?}").contains("sk_prueba_NO_REAL"));

        let p = SoloEntorno::con_lector(|k| (k == VAR_ENDPOINT).then(|| "http://inseguro".into()));
        let e = p.obtener().err().unwrap();
        assert_eq!(e.faltan.len(), 2);
        assert!(e.faltan[0].contains(VAR_CLAVE));
        assert!(e.faltan[1].contains("no es válida"));

        let p = SoloEntorno::con_lector(|k| (k == VAR_CLAVE).then(|| "sk_prueba_NO_REAL".into()));
        let e = p.obtener().err().unwrap();
        assert!(e.faltan.iter().all(|f| !f.contains("sk_prueba_NO_REAL")));
        assert!(e.faltan[0].contains(VAR_ENDPOINT));

        assert!(AlmacenWindows.obtener().is_err());
    }
}
