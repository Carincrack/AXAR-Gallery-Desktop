//! Persistencia local en `%APPDATA%\AXAR Gallery Desktop\` (o la carpeta de `--datos`):
//!
//! | Archivo | Contenido |
//! |---|---|
//! | `preferencias.json` | tema, idioma y ancho de la vista previa; tamaño, posición y maximizado de la ventana |
//! | `instalacion.json` | identificador aleatorio de la instalación y nombre visible |
//! | `registro\axar-gallery*.log` | registro rotativo (ver `registro_archivo`) |
//!
//! Decisión (anotada en docs/FASE5-APP.md): el tema, el idioma y el ancho «PC/Teléfono» son
//! opciones de la VISTA PREVIA del propio panel; se recuerdan entre sesiones como preferencia
//! de la persona en este equipo, nunca se escriben en el manifest (la web no cambia).
//! Las credenciales NO están aquí (Credential Manager, fase 7).
//!
//! Escritura atómica: se escribe un `.tmp` y se renombra encima. Un archivo dañado no impide
//! arrancar: se usan los valores por defecto y se anota en el registro.

use axar_sync::Identidad;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const CARPETA_APP: &str = "AXAR Gallery Desktop";

/// Carpeta de datos por defecto: `%APPDATA%\AXAR Gallery Desktop`.
pub fn carpeta_por_defecto() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(CARPETA_APP))
}

/// Carpeta de datos ya creada, con sus rutas.
#[derive(Debug, Clone)]
pub struct Carpeta {
    pub raiz: PathBuf,
    /// `true` si es la de `--datos` (pruebas).
    pub personalizada: bool,
}

impl Carpeta {
    pub fn preparar(raiz: &Path, personalizada: bool) -> io::Result<Self> {
        fs::create_dir_all(raiz.join("registro"))?;
        Ok(Self {
            raiz: raiz.to_path_buf(),
            personalizada,
        })
    }
    pub fn preferencias(&self) -> PathBuf {
        self.raiz.join("preferencias.json")
    }
    pub fn instalacion(&self) -> PathBuf {
        self.raiz.join("instalacion.json")
    }
    pub fn registro(&self) -> PathBuf {
        self.raiz.join("registro")
    }
    /// Cómo se nombra en el diagnóstico (sin la ruta del perfil).
    pub fn descripcion(&self) -> String {
        if self.personalizada {
            format!(
                "--datos «…\\{}»",
                self.raiz
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            )
        } else {
            format!("%APPDATA%\\{CARPETA_APP}")
        }
    }
}

/// Posición y tamaño de la ventana (puntos lógicos).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ventana {
    pub x: f32,
    pub y: f32,
    pub ancho: f32,
    pub alto: f32,
    #[serde(default)]
    pub maximizada: bool,
}

impl Ventana {
    /// ¿Tiene sentido restaurarla? (tamaños razonables y dentro de un escritorio virtual
    /// plausible: 8K y varias pantallas a cada lado).
    pub fn valida(&self) -> bool {
        let finitos = [self.x, self.y, self.ancho, self.alto]
            .iter()
            .all(|v| v.is_finite());
        finitos
            && self.ancho >= 760.0
            && self.alto >= 560.0
            && self.ancho <= 16384.0
            && self.alto <= 16384.0
            && self.x > -16384.0
            && self.x < 16384.0
            && self.y > -16384.0
            && self.y < 16384.0
    }
}

/// Preferencias del panel en este equipo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferencias {
    /// Versión del formato de este archivo.
    pub formato: u32,
    /// Tema de la vista previa: "oscuro" | "claro".
    pub tema: String,
    /// Idioma de la vista previa: "es" | "en".
    pub idioma: String,
    /// Ancho de la vista previa: "pc" | "telefono".
    pub vista: String,
    pub ventana: Option<Ventana>,
}

impl Default for Preferencias {
    fn default() -> Self {
        Self {
            formato: 1,
            tema: "oscuro".into(),
            idioma: "es".into(),
            vista: "pc".into(),
            ventana: None,
        }
    }
}

impl Preferencias {
    /// Valores desconocidos → por defecto (un archivo editado a mano no rompe nada).
    pub fn normalizar(mut self) -> Self {
        if !matches!(self.tema.as_str(), "oscuro" | "claro") {
            self.tema = "oscuro".into();
        }
        if !matches!(self.idioma.as_str(), "es" | "en") {
            self.idioma = "es".into();
        }
        if !matches!(self.vista.as_str(), "pc" | "telefono") {
            self.vista = "pc".into();
        }
        if self.ventana.is_some_and(|v| !v.valida()) {
            self.ventana = None;
        }
        self.formato = 1;
        self
    }
}

/// Resultado de leer un archivo propio: el valor y, si hubo que descartarlo, por qué.
pub struct Leido<T> {
    pub valor: T,
    pub problema: Option<String>,
}

pub fn cargar_preferencias(ruta: &Path) -> Leido<Preferencias> {
    match fs::read_to_string(ruta) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Leido {
            valor: Preferencias::default(),
            problema: None,
        },
        Err(e) => Leido {
            valor: Preferencias::default(),
            problema: Some(format!(
                "no se pudieron leer las preferencias ({e}); se usan las de por defecto"
            )),
        },
        Ok(t) => match serde_json::from_str::<Preferencias>(&t) {
            Ok(p) => Leido {
                valor: p.normalizar(),
                problema: None,
            },
            Err(e) => Leido {
                valor: Preferencias::default(),
                problema: Some(format!(
                    "preferencias dañadas ({e}); se usan las de por defecto"
                )),
            },
        },
    }
}

/// Escribe `contenido` de forma atómica (temporal + renombrar).
pub fn escribir_atomico(ruta: &Path, contenido: &str) -> io::Result<()> {
    let tmp = ruta.with_extension("json.tmp");
    fs::write(&tmp, contenido)?;
    fs::rename(&tmp, ruta)
}

pub fn guardar_preferencias(ruta: &Path, p: &Preferencias) -> io::Result<()> {
    let t = serde_json::to_string_pretty(p).map_err(io::Error::other)?;
    escribir_atomico(ruta, &t)
}

/// Lee la identidad de la instalación o crea una nueva. `nombre` (de `--nombre`) la renombra.
/// Por defecto el nombre visible es «Instalación XXXX» (no se usa el nombre de la cuenta de
/// Windows: es un dato personal y la persona elige el suyo).
pub fn cargar_o_crear_identidad(ruta: &Path, nombre: Option<&str>) -> io::Result<Leido<Identidad>> {
    let mut problema = None;
    let previa = match fs::read_to_string(ruta) {
        Ok(t) => match serde_json::from_str::<Identidad>(&t) {
            Ok(i) if i.id.len() == 16 && i.id.chars().all(|c| c.is_ascii_hexdigit()) => Some(i),
            Ok(_) | Err(_) => {
                problema = Some("instalacion.json dañado: se crea una identidad nueva".to_string());
                None
            }
        },
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let nueva = previa.is_none();
    let mut id = previa.unwrap_or_else(|| {
        let mut i = Identidad::nueva("x");
        i.renombrar(&format!("Instalación {}", i.id[..4].to_uppercase()));
        i
    });
    let renombrar = nombre.is_some_and(|n| Identidad::limpiar(n) != id.nombre);
    if let Some(n) = nombre {
        id.renombrar(n);
    }
    if nueva || renombrar {
        let t = serde_json::to_string_pretty(&id).map_err(io::Error::other)?;
        escribir_atomico(ruta, &t)?;
    }
    Ok(Leido {
        valor: id,
        problema,
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn carpeta(n: &str) -> Carpeta {
        let p = crate::carpeta_pruebas(&format!("datos-{n}"));
        Carpeta::preparar(&p, true).unwrap()
    }

    #[test]
    fn preferencias_ida_y_vuelta_y_tolerancia() {
        let c = carpeta("prefs");
        // sin archivo: por defecto, sin problema
        let l = cargar_preferencias(&c.preferencias());
        assert_eq!(l.valor, Preferencias::default());
        assert!(l.problema.is_none());
        let p = Preferencias {
            tema: "claro".into(),
            idioma: "en".into(),
            vista: "telefono".into(),
            ventana: Some(Ventana {
                x: 100.0,
                y: 50.0,
                ancho: 3440.0,
                alto: 1400.0,
                maximizada: true,
            }),
            ..Default::default()
        };
        guardar_preferencias(&c.preferencias(), &p).unwrap();
        assert_eq!(cargar_preferencias(&c.preferencias()).valor, p);
        assert!(!c.preferencias().with_extension("json.tmp").exists());
        // valores raros → por defecto; ventana absurda → sin ventana
        fs::write(c.preferencias(), r#"{"tema":"rosa","idioma":"fr","vista":"tele","ventana":{"x":0,"y":0,"ancho":10,"alto":10},"otro":1}"#).unwrap();
        let l = cargar_preferencias(&c.preferencias());
        assert_eq!(l.valor, Preferencias::default());
        // JSON roto → por defecto y se dice
        fs::write(c.preferencias(), "{roto").unwrap();
        let l = cargar_preferencias(&c.preferencias());
        assert_eq!(l.valor, Preferencias::default());
        assert!(l.problema.unwrap().contains("dañadas"));
        let _ = fs::remove_dir_all(&c.raiz);
    }

    #[test]
    fn identidad_estable_y_renombrable() {
        let c = carpeta("identidad");
        let a = cargar_o_crear_identidad(&c.instalacion(), None)
            .unwrap()
            .valor;
        assert_eq!(a.id.len(), 16);
        assert!(a.nombre.starts_with("Instalación "));
        let b = cargar_o_crear_identidad(&c.instalacion(), None)
            .unwrap()
            .valor;
        assert_eq!(a, b, "la misma identidad en cada arranque");
        let r = cargar_o_crear_identidad(&c.instalacion(), Some("  Ana\nRuiz "))
            .unwrap()
            .valor;
        assert_eq!(r.id, a.id);
        assert_eq!(r.nombre, "Ana Ruiz");
        assert_eq!(
            cargar_o_crear_identidad(&c.instalacion(), None)
                .unwrap()
                .valor
                .nombre,
            "Ana Ruiz"
        );
        fs::write(c.instalacion(), "{\"id\":\"zz\",\"nombre\":\"x\"}").unwrap();
        let l = cargar_o_crear_identidad(&c.instalacion(), None).unwrap();
        assert!(l.problema.is_some());
        assert_ne!(l.valor.id, a.id);
        let _ = fs::remove_dir_all(&c.raiz);
    }

    #[test]
    fn descripcion_sin_ruta_del_perfil() {
        let c = Carpeta {
            raiz: PathBuf::from(r"C:\Users\alguien\AppData\Roaming\AXAR Gallery Desktop"),
            personalizada: false,
        };
        assert_eq!(c.descripcion(), r"%APPDATA%\AXAR Gallery Desktop");
        let c = Carpeta {
            raiz: PathBuf::from(r"C:\Users\alguien\pruebas\datos-1"),
            personalizada: true,
        };
        assert_eq!(c.descripcion(), "--datos «…\\datos-1»");
    }
}
