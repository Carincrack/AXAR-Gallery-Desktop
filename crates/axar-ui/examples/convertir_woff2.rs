//! Herramienta de una sola vez: convierte las Jost WOFF2 (OFL) a TTF para que egui las lea.
//!
//! Uso: `cargo run -p axar-ui --example convertir_woff2 -- <entrada.woff2> <salida.ttf>`
//!
//! Por qué TTF variable y no instancias estáticas: egui 0.38 aplica los ejes de las
//! fuentes variables (`FontTweak::coords`), así que podemos usar los pesos exactos del
//! CSS (350, 450, 600) sin generar un archivo por peso. Ver docs/PROTOTIPO-UI.md.

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        eprintln!("uso: convertir_woff2 <entrada.woff2> <salida.ttf>");
        std::process::exit(2);
    }
    let datos = std::fs::read(&args[1]).expect("no se pudo leer la entrada");
    assert!(
        woff2_patched::decode::is_woff2(&datos),
        "la entrada no es WOFF2"
    );
    let ttf = woff2_patched::decode::convert_woff2_to_ttf(&mut datos.as_slice())
        .expect("WOFF2 no válido");
    std::fs::write(&args[2], &ttf).expect("no se pudo escribir la salida");
    println!("{} → {} ({} bytes)", args[1], args[2], ttf.len());
}
