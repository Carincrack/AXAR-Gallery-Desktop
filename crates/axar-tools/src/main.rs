//! Herramientas de publicación (no van dentro de la app).
//!
//!   axar-tools generar-claves <carpeta>
//!       Crea `<carpeta>/axar-actualizador.key` (PRIVADA, hex) y escribe la clave pública por pantalla.
//!       La privada se guarda solo ahí; no la imprime.
//!   axar-tools firmar <instalador.exe> <version> <sequence> <url-del-instalador> <notas-es> <notas-en> <salida>
//!       Lee la clave privada de la variable AXAR_CLAVE_ACTUALIZADOR (hex), calcula el sha256 y escribe
//!       `<salida>/latest.json` y `<salida>/latest.json.sig`.
use axar_update::{firmar, generar_par, sha256_archivo, Version};
use std::path::Path;

fn salir(m: &str) -> ! {
    eprintln!("{m}");
    std::process::exit(1)
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("generar-claves") if a.len() == 2 => {
            let carpeta = Path::new(&a[1]);
            let ruta = carpeta.join("axar-actualizador.key");
            if ruta.exists() {
                salir("Ya hay una clave en esa carpeta; no se sobrescribe.");
            }
            std::fs::create_dir_all(carpeta).unwrap_or_else(|e| salir(&e.to_string()));
            let (privada, publica) = generar_par();
            std::fs::write(&ruta, privada).unwrap_or_else(|e| salir(&e.to_string()));
            println!("Clave privada guardada en {} (NO la compartas ni la subas a ningún sitio).", ruta.display());
            println!("Clave pública: {publica}");
        }
        Some("firmar") if a.len() == 8 => {
            let privada = std::env::var("AXAR_CLAVE_ACTUALIZADOR").unwrap_or_else(|_| salir("Falta la variable AXAR_CLAVE_ACTUALIZADOR."));
            let ruta = Path::new(&a[1]);
            let sha256 = sha256_archivo(ruta).unwrap_or_else(|e| salir(&format!("No se pudo leer el instalador: {e}")));
            let size = std::fs::metadata(ruta).map(|m| m.len()).unwrap_or(0);
            let v = Version {
                version: a[2].trim_start_matches('v').to_string(),
                sequence: a[3].parse().unwrap_or_else(|_| salir("sequence debe ser un número entero.")),
                pub_date: pub_date(),
                notes_es: a[5].clone(),
                notes_en: a[6].clone(),
                url: a[4].clone(),
                sha256,
                size,
            };
            let json = serde_json::to_vec_pretty(&v).unwrap();
            let firma = firmar(&json, privada.trim()).unwrap_or_else(|e| salir(&e.to_string()));
            let salida = Path::new(&a[7]);
            std::fs::create_dir_all(salida).unwrap_or_else(|e| salir(&e.to_string()));
            std::fs::write(salida.join("latest.json"), &json).unwrap_or_else(|e| salir(&e.to_string()));
            std::fs::write(salida.join("latest.json.sig"), firma).unwrap_or_else(|e| salir(&e.to_string()));
            println!("Escritos latest.json y latest.json.sig para la versión {}.", v.version);
        }
        _ => salir("Uso: axar-tools generar-claves <carpeta> | firmar <instalador> <version> <sequence> <url> <notas-es> <notas-en> <salida>"),
    }
}

fn pub_date() -> String {
    // sin dependencias: segundos desde 1970 → fecha civil (UTC)
    let s = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let z = s / 86400 + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}
