//! Actualizaciones firmadas de AXAR Gallery Desktop.
//!
//! Cada versión publica en GitHub Releases: el instalador, `latest.json` y `latest.json.sig`.
//! - `latest.json` lleva versión, `sequence` (entero creciente), notas ES/EN, `url`, `sha256`, `size`.
//! - `latest.json.sig` es una firma Ed25519 (hex) sobre los BYTES EXACTOS de `latest.json`.
//!   La app solo lleva claves PÚBLICAS (una activa y una de reserva para rotarla).
//! - La firma cubre el `sha256` del instalador: cambiar un byte del instalador la invalida.
//! - Anti-degradación: se rechaza `version` ≤ instalada (y la app, además, `sequence` ≤ la mayor vista).
//! Nada de esto usa tokens: los Releases públicos se leen sin credenciales.

use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub version: String,
    pub sequence: u64,
    pub pub_date: String,
    pub notes_es: String,
    pub notes_en: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorUpdate {
    /// La firma no es válida con ninguna clave de confianza.
    FirmaInvalida,
    /// El JSON no tiene el formato esperado.
    Formato(String),
    /// La dirección de descarga no es de confianza.
    UrlNoPermitida,
    /// Red o disco.
    Descarga(String),
    /// El archivo descargado no coincide con el `sha256` firmado.
    HashDistinto,
}

impl std::fmt::Display for ErrorUpdate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FirmaInvalida => write!(f, "la firma de la actualización no es válida (se descarta)"),
            Self::Formato(m) => write!(f, "formato de actualización no válido: {m}"),
            Self::UrlNoPermitida => write!(f, "la dirección de descarga no es de confianza"),
            Self::Descarga(m) => write!(f, "no se pudo descargar: {m}"),
            Self::HashDistinto => write!(f, "el instalador descargado no coincide con la firma (se descarta)"),
        }
    }
}
impl std::error::Error for ErrorUpdate {}

// --- versiones ---------------------------------------------------------------------------

pub fn partes(v: &str) -> Option<(u64, u64, u64)> {
    let mut it = v.trim().trim_start_matches('v').split('.');
    let r = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    it.next().is_none().then_some(r)
}

/// ¿`nueva` es estrictamente posterior a `instalada`? Si alguna no se entiende: no.
pub fn es_mas_nueva(nueva: &str, instalada: &str) -> bool {
    matches!((partes(nueva), partes(instalada)), (Some(a), Some(b)) if a > b)
}

// --- firma ----------------------------------------------------------------------------------

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn de_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 || !s.is_ascii() {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect()
}

/// Par nuevo: (semilla privada en hex, clave pública en hex).
pub fn generar_par() -> (String, String) {
    let k = SigningKey::generate(&mut rand_core::OsRng);
    (hex(&k.to_bytes()), hex(k.verifying_key().as_bytes()))
}

/// Firma `bytes` con la semilla privada (hex). Devuelve la firma en hex.
pub fn firmar(bytes: &[u8], semilla_hex: &str) -> Result<String, ErrorUpdate> {
    let s: [u8; 32] = de_hex(semilla_hex)
        .and_then(|v| v.try_into().ok())
        .ok_or_else(|| ErrorUpdate::Formato("la clave privada debe ser 64 caracteres hexadecimales".into()))?;
    Ok(hex(&SigningKey::from_bytes(&s).sign(bytes).to_bytes()))
}

/// Comprueba la firma con CUALQUIERA de las claves públicas de confianza.
pub fn verificar_firma(bytes: &[u8], firma_hex: &str, claves_hex: &[&str]) -> Result<(), ErrorUpdate> {
    let firma: [u8; 64] = de_hex(firma_hex).and_then(|v| v.try_into().ok()).ok_or(ErrorUpdate::FirmaInvalida)?;
    let firma = Signature::from_bytes(&firma);
    for c in claves_hex {
        let Some(k) = de_hex(c).and_then(|v| <[u8; 32]>::try_from(v).ok()) else { continue };
        let Ok(k) = VerifyingKey::from_bytes(&k) else { continue };
        if k.verify(bytes, &firma).is_ok() {
            return Ok(());
        }
    }
    Err(ErrorUpdate::FirmaInvalida)
}

/// Verifica la firma y SOLO ENTONCES interpreta el JSON. `prefijo_url`: la descarga debe empezar así.
pub fn analizar(json: &[u8], firma_hex: &str, claves_hex: &[&str], prefijo_url: &str) -> Result<Version, ErrorUpdate> {
    verificar_firma(json, firma_hex, claves_hex)?;
    let v: Version = serde_json::from_slice(json).map_err(|e| ErrorUpdate::Formato(e.to_string()))?;
    if partes(&v.version).is_none() {
        return Err(ErrorUpdate::Formato("versión no válida".into()));
    }
    if !v.url.starts_with(prefijo_url) || v.url.contains("..") {
        return Err(ErrorUpdate::UrlNoPermitida);
    }
    if v.sha256.len() != 64 || de_hex(&v.sha256).is_none() || v.size == 0 {
        return Err(ErrorUpdate::Formato("sha256 o tamaño no válidos".into()));
    }
    Ok(v)
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub fn sha256_archivo(ruta: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(ruta)?;
    let mut h = Sha256::new();
    let mut b = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut b)?;
        if n == 0 {
            return Ok(hex(&h.finalize()));
        }
        h.update(&b[..n]);
    }
}

// --- red ------------------------------------------------------------------------------------

fn agente(segundos: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(segundos)))
        .build()
        .into()
}

/// Lee un archivo pequeño (`latest.json`, `.sig`). `None` si no existe (404).
pub fn leer_pequeno(url: &str) -> Result<Option<Vec<u8>>, ErrorUpdate> {
    match agente(20).get(url).call() {
        Ok(mut r) => r
            .body_mut()
            .with_config()
            .limit(256 * 1024)
            .read_to_vec()
            .map(Some)
            .map_err(|e| ErrorUpdate::Descarga(e.to_string())),
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        Err(e) => Err(ErrorUpdate::Descarga(e.to_string())),
    }
}

/// Descarga el instalador con progreso y comprueba tamaño y `sha256` firmados.
/// Si algo no cuadra borra lo descargado y devuelve error.
pub fn descargar(v: &Version, destino: &Path, mut progreso: impl FnMut(u64, u64)) -> Result<(), ErrorUpdate> {
    let r = (|| {
        let mut resp = agente(900).get(&v.url).call().map_err(|e| ErrorUpdate::Descarga(e.to_string()))?;
        let mut lector = resp.body_mut().as_reader();
        let mut f = std::fs::File::create(destino).map_err(|e| ErrorUpdate::Descarga(e.to_string()))?;
        let mut h = Sha256::new();
        let mut hecho = 0u64;
        let mut b = vec![0u8; 64 * 1024];
        loop {
            let n = lector.read(&mut b).map_err(|e| ErrorUpdate::Descarga(e.to_string()))?;
            if n == 0 {
                break;
            }
            hecho += n as u64;
            if hecho > v.size {
                return Err(ErrorUpdate::HashDistinto);
            }
            h.update(&b[..n]);
            f.write_all(&b[..n]).map_err(|e| ErrorUpdate::Descarga(e.to_string()))?;
            progreso(hecho, v.size);
        }
        f.flush().map_err(|e| ErrorUpdate::Descarga(e.to_string()))?;
        if hecho != v.size || hex(&h.finalize()) != v.sha256.to_lowercase() {
            return Err(ErrorUpdate::HashDistinto);
        }
        Ok(())
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(destino);
    }
    r
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;

    const PREFIJO: &str = "https://github.com/ARX/AXAR/releases/download/";

    fn json(version: &str, seq: u64, instalador: &[u8]) -> Vec<u8> {
        serde_json::to_vec_pretty(&Version {
            version: version.into(),
            sequence: seq,
            pub_date: "2026-12-15".into(),
            notes_es: "Notas".into(),
            notes_en: "Notes".into(),
            url: format!("{PREFIJO}v{version}/Setup.exe"),
            sha256: sha256_hex(instalador),
            size: instalador.len() as u64,
        })
        .unwrap()
    }

    #[test]
    fn versiones() {
        assert!(es_mas_nueva("0.2.0", "0.1.9"));
        assert!(es_mas_nueva("v1.0.0", "0.99.99"));
        assert!(!es_mas_nueva("0.1.0", "0.1.0"));
        assert!(!es_mas_nueva("0.1.0", "0.2.0"));
        assert!(!es_mas_nueva("basura", "0.1.0"));
        assert!(!es_mas_nueva("0.2", "0.1.0"));
        assert!(!es_mas_nueva("0.2.0.1", "0.1.0"));
    }

    #[test]
    fn firma_ida_y_vuelta_y_alteraciones() {
        let (privada, publica) = generar_par();
        let j = json("0.2.0", 2, b"instalador");
        let f = firmar(&j, &privada).unwrap();
        let v = analizar(&j, &f, &[&publica], PREFIJO).unwrap();
        assert_eq!(v.version, "0.2.0");
        // un byte distinto en el JSON
        let mut roto = j.clone();
        roto[10] ^= 1;
        assert_eq!(analizar(&roto, &f, &[&publica], PREFIJO).err(), Some(ErrorUpdate::FirmaInvalida));
        // firma de otra clave
        let (otra, _) = generar_par();
        let f2 = firmar(&j, &otra).unwrap();
        assert_eq!(analizar(&j, &f2, &[&publica], PREFIJO).err(), Some(ErrorUpdate::FirmaInvalida));
        // firma o clave basura: sin pánico
        assert!(analizar(&j, "zz", &[&publica], PREFIJO).is_err());
        assert!(analizar(&j, &f, &["no-es-hex", ""], PREFIJO).is_err());
        assert!(analizar(&j, &f, &[], PREFIJO).is_err());
    }

    #[test]
    fn rotacion_de_clave_acepta_la_de_reserva() {
        let (p1, k1) = generar_par();
        let (p2, k2) = generar_par();
        let j = json("0.3.0", 3, b"x");
        assert!(analizar(&j, &firmar(&j, &p2).unwrap(), &[&k1, &k2], PREFIJO).is_ok());
        assert!(analizar(&j, &firmar(&j, &p1).unwrap(), &[&k1, &k2], PREFIJO).is_ok());
    }

    #[test]
    fn url_fuera_de_confianza_se_rechaza() {
        let (p, k) = generar_par();
        let mut v: Version = serde_json::from_slice(&json("0.2.0", 2, b"x")).unwrap();
        for mala in ["https://evil.example/Setup.exe", "http://github.com/ARX/AXAR/releases/download/x", &format!("{PREFIJO}../../x")] {
            v.url = mala.into();
            let j = serde_json::to_vec(&v).unwrap();
            assert_eq!(analizar(&j, &firmar(&j, &p).unwrap(), &[&k], PREFIJO).err(), Some(ErrorUpdate::UrlNoPermitida), "{mala}");
        }
    }

    fn servidor(cuerpo: Vec<u8>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/Setup.exe", l.local_addr().unwrap());
        std::thread::spawn(move || {
            for s in l.incoming().take(4) {
                let mut s = s.unwrap();
                let mut b = [0u8; 2048];
                let _ = s.read(&mut b);
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", cuerpo.len());
                let _ = s.write_all(&cuerpo);
            }
        });
        url
    }

    fn carpeta(n: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("axar-upd-{n}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn descarga_correcta_y_manipulada() {
        let datos = vec![7u8; 300_000];
        let mut v: Version = serde_json::from_slice(&json("0.2.0", 2, &datos)).unwrap();
        v.url = servidor(datos.clone());
        let d = carpeta("ok");
        let destino = d.join("Setup.exe");
        let mut ultimo = 0;
        descargar(&v, &destino, |h, t| {
            assert_eq!(t, 300_000);
            ultimo = h;
        })
        .unwrap();
        assert_eq!(ultimo, 300_000);
        assert_eq!(sha256_archivo(&destino).unwrap(), v.sha256);

        // el servidor entrega otra cosa: error y el archivo no se queda
        let mut falso = datos.clone();
        falso[1000] ^= 1;
        v.url = servidor(falso);
        assert_eq!(descargar(&v, &destino, |_, _| {}).err(), Some(ErrorUpdate::HashDistinto));
        assert!(!destino.exists());

        // más grande que lo firmado
        v.url = servidor(vec![7u8; 400_000]);
        assert_eq!(descargar(&v, &destino, |_, _| {}).err(), Some(ErrorUpdate::HashDistinto));
        assert!(!destino.exists());
        let _ = std::fs::remove_dir_all(d);
    }
}
