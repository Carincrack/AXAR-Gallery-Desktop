//! Registro rotativo a archivo: `<datos>\registro\axar-gallery.log` (+ `.1.log` … `.N.log`).
//!
//! - Una línea por entrada: fecha y hora LOCAL con su desfase, severidad y texto.
//! - Límite de tamaño por archivo y número de archivos viejos (rotación al pasarse).
//! - Sin secretos: todo pasa por [`limpiar`] (claves con forma `private_…`, los valores
//!   secretos que se le hayan dado con [`RegistroArchivo::ocultar`] y las rutas del perfil
//!   del usuario, que se sustituyen por `%USERPROFILE%`/`%APPDATA%`…). Los secretos que se le
//!   dan se guardan como [`Secreto`] (se borran de memoria al soltarse y no se pueden imprimir).
//! - Guarda los últimos errores en memoria para el diagnóstico.

use axar_core::Secreto;
use axar_sync::Severidad;
use std::collections::VecDeque;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

pub const NOMBRE: &str = "axar-gallery";
/// 1 MiB por archivo y 4 archivos viejos: como mucho ~5 MiB de registro.
pub const MAX_BYTES: u64 = 1024 * 1024;
pub const MAX_VIEJOS: usize = 4;
const ULTIMOS_ERRORES: usize = 20;

struct Interior {
    carpeta: PathBuf,
    max_bytes: u64,
    max_viejos: usize,
    archivo: Option<File>,
    tamano: u64,
    ocultos: Vec<Secreto>,
    errores: VecDeque<String>,
}

/// Registro a archivo, compartible entre hilos (clonar = el mismo).
#[derive(Clone)]
pub struct RegistroArchivo {
    interior: Arc<Mutex<Interior>>,
}

fn ruta_n(carpeta: &Path, n: usize) -> PathBuf {
    if n == 0 {
        carpeta.join(format!("{NOMBRE}.log"))
    } else {
        carpeta.join(format!("{NOMBRE}.{n}.log"))
    }
}

/// Rutas del perfil del usuario que no deben salir en registros ni diagnósticos, con su
/// sustituto. Ordenadas de la más larga a la más corta.
pub fn rutas_personales() -> Vec<(String, String)> {
    let mut v = Vec::new();
    for var in [
        "LOCALAPPDATA",
        "APPDATA",
        "TEMP",
        "TMP",
        "USERPROFILE",
        "HOMEPATH",
    ] {
        if let Ok(valor) = std::env::var(var) {
            if valor.len() > 3 {
                v.push((valor, format!("%{var}%")));
            }
        }
    }
    if let Ok(u) = std::env::var("USERNAME") {
        // «C:\Users\nombre» aunque llegue con barras normales
        if u.len() > 1 {
            v.push((format!("Users/{u}"), "Users/%USERNAME%".into()));
        }
    }
    v.sort_by_key(|(a, _)| std::cmp::Reverse(a.len()));
    v
}

/// Sustituye `buscar` por `poner` sin distinguir mayúsculas (rutas de Windows).
fn reemplazar_sin_mayusculas(texto: &str, buscar: &str, poner: &str) -> String {
    if buscar.is_empty() {
        return texto.to_string();
    }
    let bajo = texto.to_lowercase();
    let b = buscar.to_lowercase();
    // si pasar a minúsculas cambia longitudes (letras raras), mejor no tocar
    if bajo.len() != texto.len() || b.len() != buscar.len() {
        return texto.replace(buscar, poner);
    }
    let mut r = String::with_capacity(texto.len());
    let mut i = 0;
    while let Some(p) = bajo[i..].find(&b) {
        r.push_str(&texto[i..i + p]);
        r.push_str(poner);
        i += p + b.len();
    }
    r.push_str(&texto[i..]);
    r
}

/// Texto apto para el registro y el diagnóstico: una sola línea, sin claves ni rutas del
/// perfil del usuario.
pub fn limpiar(texto: &str, ocultos: &[Secreto]) -> String {
    let mut t: String = texto
        .chars()
        .map(|c| {
            // saltos de línea y demás controles: un espacio (una entrada = una línea)
            if c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    for s in ocultos {
        if s.exponer().len() >= 4 {
            t = t.replace(s.exponer(), "[clave oculta]");
        }
    }
    t = axar_sync::registro::ocultar_secretos(&t);
    for (ruta, sustituto) in rutas_personales() {
        t = reemplazar_sin_mayusculas(&t, &ruta, &sustituto);
        let barras = ruta.replace('\\', "/");
        if barras != ruta {
            t = reemplazar_sin_mayusculas(&t, &barras, &sustituto);
        }
    }
    t
}

pub fn texto_severidad(s: Severidad) -> &'static str {
    match s {
        Severidad::Info => "INFO ",
        Severidad::Aviso => "AVISO",
        Severidad::Error => "ERROR",
    }
}

impl RegistroArchivo {
    /// Abre (o crea) el registro en `carpeta` con los límites por defecto.
    pub fn abrir(carpeta: &Path) -> io::Result<Self> {
        Self::con_limites(carpeta, MAX_BYTES, MAX_VIEJOS)
    }

    pub fn con_limites(carpeta: &Path, max_bytes: u64, max_viejos: usize) -> io::Result<Self> {
        fs::create_dir_all(carpeta)?;
        let ruta = ruta_n(carpeta, 0);
        let archivo = OpenOptions::new().create(true).append(true).open(&ruta)?;
        let tamano = archivo.metadata().map(|m| m.len()).unwrap_or(0);
        Ok(Self {
            interior: Arc::new(Mutex::new(Interior {
                carpeta: carpeta.to_path_buf(),
                max_bytes: max_bytes.max(256),
                max_viejos,
                archivo: Some(archivo),
                tamano,
                ocultos: Vec::new(),
                errores: VecDeque::new(),
            })),
        })
    }

    /// A partir de ahora, este valor nunca aparecerá en el registro ni en el diagnóstico.
    pub fn ocultar(&self, s: &Secreto) {
        self.bloquear().ocultos.push(s.duplicar());
    }

    fn bloquear(&self) -> std::sync::MutexGuard<'_, Interior> {
        self.interior.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Limpia un texto con los secretos registrados (para el diagnóstico).
    pub fn limpiar(&self, texto: &str) -> String {
        let g = self.bloquear();
        limpiar(texto, &g.ocultos)
    }

    pub fn anotar(&self, severidad: Severidad, texto: &str) {
        let hora = crate::sistema::ahora().completa();
        let mut g = self.bloquear();
        let limpio = limpiar(texto, &g.ocultos);
        if severidad == Severidad::Error {
            if g.errores.len() == ULTIMOS_ERRORES {
                g.errores.pop_front();
            }
            g.errores.push_back(format!("{hora} {limpio}"));
        }
        let linea = format!("{hora} [{}] {limpio}\r\n", texto_severidad(severidad));
        if g.tamano + linea.len() as u64 > g.max_bytes && g.tamano > 0 {
            rotar(&mut g);
        }
        if let Some(f) = g.archivo.as_mut() {
            if f.write_all(linea.as_bytes()).is_ok() {
                let _ = f.flush();
                g.tamano += linea.len() as u64;
            }
        }
    }

    pub fn info(&self, t: &str) {
        self.anotar(Severidad::Info, t)
    }
    pub fn aviso(&self, t: &str) {
        self.anotar(Severidad::Aviso, t)
    }
    pub fn error(&self, t: &str) {
        self.anotar(Severidad::Error, t)
    }

    /// Últimos errores (ya limpios), del más viejo al más nuevo.
    pub fn ultimos_errores(&self) -> Vec<String> {
        self.bloquear().errores.iter().cloned().collect()
    }

    /// Archivo actual del registro.
    pub fn ruta(&self) -> PathBuf {
        ruta_n(&self.bloquear().carpeta, 0)
    }

    /// Todos los archivos del registro que existen (actual + viejos).
    pub fn archivos(&self) -> Vec<PathBuf> {
        let g = self.bloquear();
        (0..=g.max_viejos)
            .map(|n| ruta_n(&g.carpeta, n))
            .filter(|p| p.exists())
            .collect()
    }
}

fn rotar(g: &mut Interior) {
    g.archivo = None; // cerrar antes de renombrar (Windows no renombra archivos abiertos)
    let viejo = ruta_n(&g.carpeta, g.max_viejos);
    let _ = fs::remove_file(&viejo);
    for n in (0..g.max_viejos).rev() {
        let de = ruta_n(&g.carpeta, n);
        if de.exists() {
            let _ = fs::rename(&de, ruta_n(&g.carpeta, n + 1));
        }
    }
    if g.max_viejos == 0 {
        let _ = fs::remove_file(ruta_n(&g.carpeta, 0));
    }
    g.archivo = OpenOptions::new()
        .create(true)
        .append(true)
        .open(ruta_n(&g.carpeta, 0))
        .ok();
    g.tamano = 0;
}

static GLOBAL: OnceLock<RegistroArchivo> = OnceLock::new();

/// Deja el registro accesible desde el gancho de pánico.
pub fn poner_global(r: RegistroArchivo) {
    let _ = GLOBAL.set(r);
}

pub fn global() -> Option<&'static RegistroArchivo> {
    GLOBAL.get()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn carpeta(nombre: &str) -> PathBuf {
        let p = crate::carpeta_pruebas(&format!("reg-{nombre}"));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn rota_con_limite_de_tamano_y_de_archivos() {
        let c = carpeta("rota");
        let r = RegistroArchivo::con_limites(&c, 1000, 2).unwrap();
        for i in 0..200 {
            r.info(&format!("línea número {i} con algo de texto para llenar"));
        }
        let archivos = r.archivos();
        assert_eq!(archivos.len(), 3, "actual + 2 viejos: {archivos:?}");
        for a in &archivos {
            let n = fs::metadata(a).unwrap().len();
            assert!(n <= 1000, "{a:?} ocupa {n}");
        }
        let actual = fs::read_to_string(r.ruta()).unwrap();
        assert!(actual.contains("línea número 199"));
        // formato: fecha local con desfase y severidad
        let primera = actual.lines().next().unwrap();
        assert_eq!(&primera[4..5], "-");
        assert!(primera.contains(" [INFO ] "), "{primera}");
        assert!(!c.join(format!("{NOMBRE}.3.log")).exists());
        let _ = fs::remove_dir_all(&c);
    }

    #[test]
    fn nunca_escribe_secretos_ni_rutas_del_perfil() {
        let c = carpeta("secretos");
        let r = RegistroArchivo::abrir(&c).unwrap();
        let clave = Secreto::from("sk_prueba_NO_REAL");
        r.ocultar(&clave);
        // un fallo de programación que intentara registrar la clave (simulado)
        r.error(&format!("fallo con la clave {} en medio", clave.exponer()));
        r.error("cabecera con private_ABCDEF123= dentro");
        if let Ok(perfil) = std::env::var("USERPROFILE") {
            r.info(&format!("abierto {perfil}\\Imagenes\\foto.jpg"));
        }
        let texto = fs::read_to_string(r.ruta()).unwrap();
        assert!(!texto.contains("sk_prueba_NO_REAL"), "{texto}");
        assert!(!texto.contains("ABCDEF123"));
        assert!(texto.contains("[clave oculta]"));
        if let Ok(perfil) = std::env::var("USERPROFILE") {
            assert!(
                !texto.to_lowercase().contains(&perfil.to_lowercase()),
                "{texto}"
            );
            assert!(texto.contains("%USERPROFILE%\\Imagenes\\foto.jpg"));
        }
        assert!(r
            .ultimos_errores()
            .iter()
            .all(|e| !e.contains("sk_prueba_NO_REAL")));
        assert_eq!(r.ultimos_errores().len(), 2);
        let _ = fs::remove_dir_all(&c);
    }

    #[test]
    fn una_linea_por_entrada() {
        let c = carpeta("lineas");
        let r = RegistroArchivo::abrir(&c).unwrap();
        r.aviso("uno\ndos\rtres");
        let texto = fs::read_to_string(r.ruta()).unwrap();
        assert_eq!(texto.lines().count(), 1);
        assert!(texto.contains("uno dos tres"));
        let _ = fs::remove_dir_all(&c);
    }
}
