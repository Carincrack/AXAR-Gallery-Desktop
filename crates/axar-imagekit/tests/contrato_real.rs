//! [REAL · PENDIENTE DE CREDENCIALES] Pruebas de CONTRATO contra ImageKit de verdad.
//!
//! Están marcadas `#[ignore]` y NO se han ejecutado nunca: hacen falta una clave privada y una
//! dirección de ImageKit, que aún no se han facilitado. Trabajan SOLO dentro de una carpeta de
//! pruebas dedicada (`/axar-pruebas-contrato/<marca>`), nunca en `/axar-gallery`, y borran lo
//! que crean.
//!
//! Cómo activarlas (cuando el usuario facilite credenciales; no pegues la clave en ningún archivo):
//! ```text
//! # PowerShell, solo en esa ventana:
//! $env:AXAR_IK_CLAVE = "<clave privada>"        # se lee como Secreto y no se imprime
//! $env:AXAR_IK_ENDPOINT = "https://ik.imagekit.io/<id>"
//! cargo test -p axar-imagekit --test contrato_real -- --ignored --test-threads=1 --nocapture
//! Remove-Item Env:AXAR_IK_CLAVE
//! ```
//! Cada prueba imprime lo OBSERVADO (no la clave) para anotarlo en docs/CONCURRENCIA.md.

// El enlazador de MSVC informa de que crea un .lib de exportación (símbolos de aws-lc): no es un fallo.
#![allow(linker_messages)]

use axar_imagekit::cliente::{ClienteImagekit, ConfigCliente};
use axar_imagekit::{sondear_capacidades, Almacen, Secreto, Subida};
use std::time::{Duration, Instant};

fn cliente() -> ClienteImagekit {
    let clave = std::env::var("AXAR_IK_CLAVE").expect("falta AXAR_IK_CLAVE");
    let endpoint = std::env::var("AXAR_IK_ENDPOINT").expect("falta AXAR_IK_ENDPOINT");
    ClienteImagekit::nuevo(
        Secreto::from(clave),
        ConfigCliente::imagekit(&endpoint).unwrap(),
    )
    .expect("configuración")
}

fn carpeta() -> String {
    format!("/axar-pruebas-contrato/{}", axar_core::nombres::nuevo_id())
}

fn subir(
    c: &ClienteImagekit,
    carpeta: &str,
    nombre: &str,
    datos: &[u8],
    sobrescribir: bool,
) -> Result<axar_imagekit::ArchivoSubido, axar_imagekit::ErrorAlmacen> {
    c.subir(&Subida {
        datos,
        nombre,
        carpeta,
        mime: "application/json",
        sobrescribir,
    })
}

/// Contrato 1 (decide la capa 2 «turno»): ¿qué hace una subida con overwriteFile=false sobre
/// un archivo que ya existe? Esperado (hipótesis): 400 y el contenido no cambia.
#[test]
#[ignore = "REAL: necesita credenciales de ImageKit (ver cabecera)"]
fn contrato_subida_duplicada_con_overwrite_false() {
    let c = cliente();
    let dir = carpeta();
    let a = subir(&c, &dir, "dup.json", b"{\"v\":1}", false).unwrap();
    let r = subir(&c, &dir, "dup.json", b"{\"v\":2}", false);
    println!(
        "segunda subida overwriteFile=false → {:?}",
        r.as_ref()
            .map(|x| &x.file_id)
            .map_err(|e| (e.estado, &e.detalle))
    );
    std::thread::sleep(Duration::from_secs(5));
    let contenido = c.leer_publico(&format!("{dir}/dup.json")).unwrap();
    println!("contenido tras 5 s: {contenido:?}");
    let caps = sondear_capacidades(&c, &dir, "sonda");
    println!("capacidades: {caps:?}");
    let _ = c.borrar(&a.file_id);
    if let Ok(b) = r {
        let _ = c.borrar(&b.file_id);
    }
}

/// Contrato 2: latencia de propagación de una escritura leída con ?v= (la base de las capas 1 y 3).
#[test]
#[ignore = "REAL: necesita credenciales de ImageKit (ver cabecera)"]
fn contrato_latencia_de_propagacion_con_marca_v() {
    let c = cliente();
    let dir = carpeta();
    let a = subir(&c, &dir, "prop.json", b"1", true).unwrap();
    for v in 2..=5 {
        subir(&c, &dir, "prop.json", v.to_string().as_bytes(), true).unwrap();
        let t = Instant::now();
        loop {
            let leido = c.leer_publico(&format!("{dir}/prop.json")).unwrap();
            if leido.as_deref() == Some(&v.to_string()) {
                break;
            }
            assert!(
                t.elapsed() < Duration::from_secs(120),
                "no se propagó en 2 minutos"
            );
            std::thread::sleep(Duration::from_millis(200));
        }
        println!(
            "versión {v}: visible por la CDN con ?v= en {:?}",
            t.elapsed()
        );
    }
    let _ = c.borrar(&a.file_id);
}

/// Contrato 3: el listado es por carpeta (¿recursivo?) y cuánto tarda en reflejar una subida.
#[test]
#[ignore = "REAL: necesita credenciales de ImageKit (ver cabecera)"]
fn contrato_listado_por_carpeta() {
    let c = cliente();
    let dir = carpeta();
    let a = subir(&c, &dir, "a.json", b"1", false).unwrap();
    let b = subir(&c, &format!("{dir}/sub"), "b.json", b"1", false).unwrap();
    let t = Instant::now();
    while c.listar(&dir).unwrap().is_empty() && t.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(500));
    }
    let l = c.listar(&dir).unwrap();
    println!(
        "listado de {dir} tras {:?}: {:?}",
        t.elapsed(),
        l.iter().map(|x| &x.file_path).collect::<Vec<_>>()
    );
    let _ = c.borrar(&a.file_id);
    let _ = c.borrar(&b.file_id);
}

/// Contrato 4: la purga de una URL se acepta.
#[test]
#[ignore = "REAL: necesita credenciales de ImageKit (ver cabecera)"]
fn contrato_purga() {
    let c = cliente();
    let dir = carpeta();
    let a = subir(&c, &dir, "purga.json", b"1", true).unwrap();
    let url = a
        .url
        .clone()
        .unwrap_or_else(|| format!("{}{}", c.url_endpoint(), a.file_path));
    println!(
        "purga → {:?}",
        c.purgar(&url).map_err(|e| (e.estado, e.detalle))
    );
    let _ = c.borrar(&a.file_id);
}

/// Contrato 5: límite de peticiones (429). Hace ráfagas de listados y anota cuándo aparece.
#[test]
#[ignore = "REAL: necesita credenciales de ImageKit (ver cabecera); consume cuota"]
fn contrato_limite_429() {
    let c = cliente();
    for i in 0..60 {
        if let Err(e) = c.listar("/axar-pruebas-contrato") {
            println!("petición {i}: estado {} ({})", e.estado, e.detalle);
            if e.estado == 429 {
                return;
            }
        }
    }
    println!("60 listados seguidos sin 429");
}

/// Contrato 6: claves inválidas → 401/403 sin que la clave aparezca en el error.
#[test]
#[ignore = "REAL: necesita la dirección de ImageKit (ver cabecera)"]
fn contrato_clave_invalida() {
    let endpoint = std::env::var("AXAR_IK_ENDPOINT").expect("falta AXAR_IK_ENDPOINT");
    let malo = ClienteImagekit::nuevo(
        Secreto::from("private_clave_inventada_para_probar"),
        ConfigCliente::imagekit(&endpoint).unwrap(),
    )
    .unwrap();
    let e = malo.listar("/axar-pruebas-contrato").unwrap_err();
    println!("clave inválida → {} {}", e.estado, e.detalle);
    assert!(e.es_clave(), "se esperaba 401 o 403");
    assert!(!format!("{e:?}").contains("clave_inventada"));
}
