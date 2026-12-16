//! Paquete de acceso `.axaraccess`: un archivo cifrado con una contraseña de un solo uso que
//! lleva la dirección y la clave privada de ImageKit de una persona a otra del equipo.
//!
//! Formato: `AXARACC1` (8 bytes) · parámetros Argon2id (m KiB, t, p: 3×u32) · sal (16) ·
//! nonce (24) · texto cifrado con XChaCha20-Poly1305 (la cabecera va autenticada).
//! La contraseña NO viaja en el archivo: se entrega por otro canal. El archivo solo sirve
//! con su contraseña y cualquier cambio en él se detecta (autenticado).
//!
//! Lo que NO resuelve (y no finge resolver): quien tenga archivo + contraseña tiene la clave
//! (es la clave de la cuenta de ImageKit). Retirar a alguien = rotar la clave en ImageKit.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, OsRng};
use chacha20poly1305::{AeadCore, XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

const MAGIA: &[u8; 8] = b"AXARACC1";
const LONG_CABECERA: usize = 8 + 12 + 16 + 24;
/// Contraseña mínima: el archivo viaja por canales que no controlamos.
pub const MIN_CONTRASENA: usize = 8;

/// Coste de Argon2id (memoria en KiB, pasadas, hilos). Fuerte por defecto; las pruebas usan uno
/// ligero porque en depuración sería lento.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coste {
    pub memoria_kib: u32,
    pub pasadas: u32,
    pub hilos: u32,
}

impl Coste {
    pub const FUERTE: Coste = Coste { memoria_kib: 64 * 1024, pasadas: 3, hilos: 1 };
    pub const LIGERO: Coste = Coste { memoria_kib: 256, pasadas: 1, hilos: 1 };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorPaquete {
    /// La contraseña es demasiado corta.
    ContrasenaCorta,
    /// No es un archivo de acceso de AXAR (o está cortado).
    NoEsPaquete,
    /// Contraseña incorrecta o archivo alterado (no se distinguen a propósito).
    ContrasenaOAlterado,
    /// Cifrado interno (no debería pasar).
    Interno(String),
}

impl std::fmt::Display for ErrorPaquete {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ContrasenaCorta => write!(f, "La contraseña debe tener al menos {MIN_CONTRASENA} caracteres."),
            Self::NoEsPaquete => write!(f, "Ese archivo no es un archivo de acceso de AXAR, o está dañado."),
            Self::ContrasenaOAlterado => write!(f, "Contraseña incorrecta, o el archivo fue modificado."),
            Self::Interno(m) => write!(f, "Error interno de cifrado: {m}"),
        }
    }
}

impl std::error::Error for ErrorPaquete {}

/// Contenido del paquete. NO implementa `Debug`: lleva la clave.
#[derive(Serialize, Deserialize)]
pub struct Acceso {
    pub endpoint: String,
    pub clave: String,
    /// Deploy Hook de Vercel (opcional; paquetes antiguos no lo traen).
    #[serde(default)]
    pub hook: String,
}

impl Drop for Acceso {
    fn drop(&mut self) {
        self.clave.zeroize();
        self.hook.zeroize();
    }
}

fn derivar(contrasena: &str, sal: &[u8], c: Coste) -> Result<[u8; 32], ErrorPaquete> {
    let params = Params::new(c.memoria_kib, c.pasadas, c.hilos, Some(32))
        .map_err(|e| ErrorPaquete::Interno(e.to_string()))?;
    let mut clave = [0u8; 32];
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
        .hash_password_into(contrasena.as_bytes(), sal, &mut clave)
        .map_err(|e| ErrorPaquete::Interno(e.to_string()))?;
    Ok(clave)
}

/// Cifra el acceso con la contraseña.
pub fn crear(acceso: &Acceso, contrasena: &str, coste: Coste) -> Result<Vec<u8>, ErrorPaquete> {
    if contrasena.chars().count() < MIN_CONTRASENA {
        return Err(ErrorPaquete::ContrasenaCorta);
    }
    let mut sal = [0u8; 16];
    {
        use chacha20poly1305::aead::rand_core::RngCore;
        OsRng.fill_bytes(&mut sal);
    }
    let mut cabecera = Vec::with_capacity(LONG_CABECERA);
    cabecera.extend_from_slice(MAGIA);
    cabecera.extend_from_slice(&coste.memoria_kib.to_le_bytes());
    cabecera.extend_from_slice(&coste.pasadas.to_le_bytes());
    cabecera.extend_from_slice(&coste.hilos.to_le_bytes());
    cabecera.extend_from_slice(&sal);
    let nonce = XChaCha20Poly1305::generate_nonce(&mut OsRng);
    cabecera.extend_from_slice(&nonce);

    let mut k = derivar(contrasena, &sal, coste)?;
    let cifrador = XChaCha20Poly1305::new((&k).into());
    k.zeroize();
    let mut texto = serde_json::to_vec(acceso).map_err(|e| ErrorPaquete::Interno(e.to_string()))?;
    let cifrado = cifrador
        .encrypt(&nonce, chacha20poly1305::aead::Payload { msg: &texto, aad: &cabecera })
        .map_err(|_| ErrorPaquete::Interno("no se pudo cifrar".into()));
    texto.zeroize();
    let mut salida = cabecera;
    salida.extend_from_slice(&cifrado?);
    Ok(salida)
}

/// Descifra un paquete. `max_coste` evita que un archivo malicioso pida gigas de memoria.
pub fn abrir(bytes: &[u8], contrasena: &str) -> Result<Acceso, ErrorPaquete> {
    if bytes.len() <= LONG_CABECERA + 16 || &bytes[..8] != MAGIA {
        return Err(ErrorPaquete::NoEsPaquete);
    }
    let u = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap());
    let coste = Coste { memoria_kib: u(8), pasadas: u(12), hilos: u(16) };
    // topes: el archivo no es de fiar hasta que se autentica
    if coste.memoria_kib > 256 * 1024 || coste.pasadas > 10 || coste.hilos == 0 || coste.hilos > 8 {
        return Err(ErrorPaquete::NoEsPaquete);
    }
    let sal = &bytes[20..36];
    let nonce = XNonce::from_slice(&bytes[36..60]);
    let cabecera = &bytes[..LONG_CABECERA];
    let mut k = derivar(contrasena, sal, coste)?;
    let cifrador = XChaCha20Poly1305::new((&k).into());
    k.zeroize();
    let mut texto = cifrador
        .decrypt(nonce, chacha20poly1305::aead::Payload { msg: &bytes[LONG_CABECERA..], aad: cabecera })
        .map_err(|_| ErrorPaquete::ContrasenaOAlterado)?;
    let r = serde_json::from_slice::<Acceso>(&texto).map_err(|_| ErrorPaquete::NoEsPaquete);
    texto.zeroize();
    r
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ejemplo() -> Acceso {
        Acceso { endpoint: "https://ik.imagekit.io/cuenta_de_prueba".into(), clave: "private_NO_REAL_clave_de_prueba".into(), hook: "https://api.vercel.com/v1/integrations/deploy/prj_NO_REAL/hook_de_prueba".into() }
    }

    #[test]
    fn ida_y_vuelta() {
        let p = crear(&ejemplo(), "contraseña-de-un-uso", Coste::LIGERO).unwrap();
        let a = abrir(&p, "contraseña-de-un-uso").unwrap();
        assert_eq!(a.endpoint, "https://ik.imagekit.io/cuenta_de_prueba");
        assert_eq!(a.clave, "private_NO_REAL_clave_de_prueba");
        assert!(a.hook.contains("hook_de_prueba"));
    }

    #[test]
    fn la_clave_no_aparece_en_claro_en_el_archivo() {
        let p = crear(&ejemplo(), "contraseña-de-un-uso", Coste::LIGERO).unwrap();
        let s = String::from_utf8_lossy(&p);
        assert!(!s.contains("private_NO_REAL"));
        assert!(!s.contains("ik.imagekit.io"));
        assert!(!s.contains("vercel"));
    }

    #[test]
    fn contrasena_incorrecta_falla() {
        let p = crear(&ejemplo(), "contraseña-de-un-uso", Coste::LIGERO).unwrap();
        assert_eq!(abrir(&p, "otra-contraseña-1").err(), Some(ErrorPaquete::ContrasenaOAlterado));
    }

    #[test]
    fn cualquier_cambio_se_detecta() {
        let p = crear(&ejemplo(), "contraseña-de-un-uso", Coste::LIGERO).unwrap();
        for i in [LONG_CABECERA + 1, LONG_CABECERA + 10, p.len() - 1, 40, 25] {
            let mut q = p.clone();
            q[i] ^= 0x01;
            assert!(abrir(&q, "contraseña-de-un-uso").is_err(), "byte {i}");
        }
    }

    #[test]
    fn contrasena_corta_se_rechaza() {
        assert_eq!(crear(&ejemplo(), "corta", Coste::LIGERO).err(), Some(ErrorPaquete::ContrasenaCorta));
    }

    #[test]
    fn basura_y_cortes_no_hacen_panico() {
        assert_eq!(abrir(b"", "x").err(), Some(ErrorPaquete::NoEsPaquete));
        assert_eq!(abrir(b"AXARACC1corto", "x").err(), Some(ErrorPaquete::NoEsPaquete));
        let p = crear(&ejemplo(), "contraseña-de-un-uso", Coste::LIGERO).unwrap();
        for n in 0..p.len().min(120) {
            let _ = abrir(&p[..n], "contraseña-de-un-uso");
        }
    }

    #[test]
    fn un_archivo_que_pide_demasiada_memoria_se_rechaza_sin_calcular() {
        let mut p = crear(&ejemplo(), "contraseña-de-un-uso", Coste::LIGERO).unwrap();
        p[8..12].copy_from_slice(&(4_000_000u32).to_le_bytes());
        assert_eq!(abrir(&p, "contraseña-de-un-uso").err(), Some(ErrorPaquete::NoEsPaquete));
    }

    #[test]
    fn dos_paquetes_iguales_salen_distintos() {
        let a = crear(&ejemplo(), "contraseña-de-un-uso", Coste::LIGERO).unwrap();
        let b = crear(&ejemplo(), "contraseña-de-un-uso", Coste::LIGERO).unwrap();
        assert_ne!(a, b);
    }
}
