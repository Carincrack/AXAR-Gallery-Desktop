//! Banco de comparación Rust vs sharp (parte Rust). Ver docs/COMPRESION-RUST-VS-SHARP.md.
//!
//! Subcomandos:
//!   comprimir <carpeta_salida> <imagen>...
//!       Comprime cada imagen con axar-imaging; guarda `<nombre>.rust.<ext>` y
//!       `<nombre>.rust.json` (informe) en la carpeta y escribe una línea JSON por imagen.
//!   medir <pares.json>
//!       Lee una lista de pares `{ref, cand, ancho, alto, canales}` (píxeles crudos)
//!       y escribe las métricas de calidad.rs para cada par (para comparar con calidad.js).
//!   velocidad <imagen> <velocidad_avif>...
//!       Comprime la misma imagen con varias velocidades de rav1e (tiempo y tamaño).

use std::path::Path;
use std::time::Instant;

use axar_imaging::{comprimir_con, medir_calidad, Control};
use serde_json::{json, Value};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("comprimir") if args.len() >= 3 => cmd_comprimir(&args[1], &args[2..]),
        Some("medir") if args.len() == 2 => cmd_medir(&args[1]),
        Some("velocidad") if args.len() >= 3 => cmd_velocidad(&args[1], &args[2..]),
        _ => {
            eprintln!("uso: comparar comprimir <salida> <imagenes...> | medir <pares.json> | velocidad <imagen> <v>...");
            std::process::exit(2);
        }
    }
}

fn cmd_comprimir(salida: &str, imagenes: &[String]) {
    std::fs::create_dir_all(salida).expect("carpeta de salida");
    for ruta in imagenes {
        let bytes = std::fs::read(ruta).expect("leer imagen");
        let nombre = Path::new(ruta)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .to_string();
        // AXAR_VELOCIDAD_AVIF=4 para medir otro compromiso velocidad/tamaño de rav1e.
        let mut control = Control::nuevo();
        control.velocidad_avif = std::env::var("AXAR_VELOCIDAD_AVIF")
            .ok()
            .and_then(|v| v.parse().ok());
        let t = Instant::now();
        match comprimir_con(&bytes, &control) {
            Ok(r) => {
                let ms = t.elapsed().as_millis();
                let archivo = format!("{salida}/{nombre}.rust.{}", r.extension);
                std::fs::write(&archivo, &r.buffer).unwrap();
                let informe = serde_json::to_value(&r.informe).unwrap();
                std::fs::write(
                    format!("{salida}/{nombre}.rust.json"),
                    serde_json::to_string_pretty(&informe).unwrap(),
                )
                .unwrap();
                println!(
                    "{}",
                    json!({"imagen": nombre, "archivo": archivo, "ms": ms, "informe": informe})
                );
            }
            Err(e) => println!("{}", json!({"imagen": nombre, "error": e.mensaje})),
        }
    }
}

fn cmd_medir(pares: &str) {
    let lista: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(pares).unwrap()).unwrap();
    let mut salida = Vec::new();
    for p in lista {
        let a = std::fs::read(p["ref"].as_str().unwrap()).unwrap();
        let b = std::fs::read(p["cand"].as_str().unwrap()).unwrap();
        let (w, h, c) = (
            p["ancho"].as_u64().unwrap() as usize,
            p["alto"].as_u64().unwrap() as usize,
            p["canales"].as_u64().unwrap() as usize,
        );
        let m = medir_calidad(&a, &b, w, h, c).expect("tamaños");
        let num = |x: f64| if x.is_finite() { json!(x) } else { json!(null) };
        salida.push(json!({
            "nombre": p["nombre"],
            "ssim": m.ssim,
            "ssimPeorZona": m.ssim_peor_zona,
            "psnr": num(m.psnr),
            "psnrAlfa": m.psnr_alfa.map(num),
        }));
    }
    println!("{}", serde_json::to_string_pretty(&salida).unwrap());
}

fn cmd_velocidad(imagen: &str, velocidades: &[String]) {
    let bytes = std::fs::read(imagen).unwrap();
    for v in velocidades {
        let mut control = Control::nuevo();
        control.velocidad_avif = Some(v.parse().unwrap());
        let t = Instant::now();
        let r = comprimir_con(&bytes, &control).unwrap();
        let avif: Vec<String> = r
            .informe
            .candidatos
            .iter()
            .filter(|c| c.formato == "avif")
            .map(|c| {
                format!(
                    "q{}:{}B{}",
                    c.calidad.unwrap_or(0),
                    c.bytes,
                    if c.pasa { "✓" } else { "✗" }
                )
            })
            .collect();
        println!(
            "velocidad {v}: {} ms, decisión {} {:?} {} B · avif [{}]",
            t.elapsed().as_millis(),
            r.informe.decision,
            r.informe.final_.calidad_codec,
            r.informe.final_.bytes,
            avif.join(" ")
        );
    }
}
