//! [SIMULADA] Cliente REAL contra un servidor HTTP local de prueba (127.0.0.1, puerto
//! efímero, solo durante la prueba). NO es ImageKit: comprueba cabeceras, multipart, rutas y
//! manejo de errores 4xx/5xx/tiempo agotado/conexión cortada, y que la clave no se filtra.

// El enlazador de MSVC informa de que crea un .lib de exportación (símbolos de aws-lc): no es un fallo.
#![allow(linker_messages)]

use axar_imagekit::cliente::{ClienteImagekit, ConfigCliente};
use axar_imagekit::{Almacen, Operacion, Secreto, Subida};
use base64::Engine;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const CLAVE: &str = "private_PRUEBA_no_es_una_clave_real_123";

#[derive(Debug, Clone)]
struct Peticion {
    metodo: String,
    ruta: String,
    cabeceras: Vec<(String, String)>,
    cuerpo: Vec<u8>,
}

impl Peticion {
    fn cabecera(&self, k: &str) -> Option<&str> {
        self.cabeceras
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(k))
            .map(|(_, v)| v.as_str())
    }
}

enum Respuesta {
    Http(u16, String),
    Cerrar,
    Dormir(Duration),
}

type Manejador = dyn Fn(&Peticion) -> Respuesta + Send + Sync;

struct Servidor {
    base: String,
    peticiones: Arc<Mutex<Vec<Peticion>>>,
}

fn leer_peticion(s: &mut TcpStream) -> Option<Peticion> {
    let mut buf = Vec::new();
    let mut byte = [0u8; 1];
    while !buf.ends_with(b"\r\n\r\n") {
        if s.read(&mut byte).ok()? == 0 {
            return None;
        }
        buf.push(byte[0]);
    }
    let cab = String::from_utf8_lossy(&buf).to_string();
    let mut lineas = cab.split("\r\n");
    let primera: Vec<&str> = lineas.next()?.split(' ').collect();
    let cabeceras: Vec<(String, String)> = lineas
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect();
    let largo: usize = cabeceras
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse().ok())
        .unwrap_or(0);
    let mut cuerpo = vec![0u8; largo];
    s.read_exact(&mut cuerpo).ok()?;
    Some(Peticion {
        metodo: primera[0].into(),
        ruta: primera[1].into(),
        cabeceras,
        cuerpo,
    })
}

fn servidor(manejador: Arc<Manejador>) -> Servidor {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", l.local_addr().unwrap().port());
    let peticiones = Arc::new(Mutex::new(Vec::new()));
    let p2 = peticiones.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { continue };
            let m = manejador.clone();
            let p3 = p2.clone();
            std::thread::spawn(move || {
                let Some(p) = leer_peticion(&mut s) else {
                    return;
                };
                p3.lock().unwrap().push(p.clone());
                match m(&p) {
                    Respuesta::Cerrar => {}
                    Respuesta::Dormir(d) => std::thread::sleep(d),
                    Respuesta::Http(estado, cuerpo) => {
                        let _ = write!(
                            s,
                            "HTTP/1.1 {estado} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{cuerpo}",
                            cuerpo.len()
                        );
                    }
                }
            });
        }
    });
    Servidor { base, peticiones }
}

fn cliente(base: &str, clave: &str, tiempo: Duration) -> ClienteImagekit {
    ClienteImagekit::nuevo(
        Secreto::from(clave),
        ConfigCliente::servidor_local(base, "/demo", tiempo),
    )
    .unwrap()
}

fn esperado_auth() -> String {
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{CLAVE}:"))
    )
}

#[test]
fn subida_multipart_con_basic_y_sin_sobrescribir() {
    let s = servidor(Arc::new(|p: &Peticion| {
        if p.ruta == "/api/v1/files/upload" {
            Respuesta::Http(200, r#"{"fileId":"f1","filePath":"/axar-gallery/marca/logo-abc.png","url":"https://x/y","size":4,"width":2,"height":2}"#.into())
        } else {
            Respuesta::Http(404, "{}".into())
        }
    }));
    let c = cliente(&s.base, CLAVE, Duration::from_secs(10));
    let r = c
        .subir(&Subida {
            datos: b"\x89PNG",
            nombre: "logo-abc.png",
            carpeta: "/axar-gallery/marca",
            mime: "image/png",
            sobrescribir: false,
        })
        .unwrap();
    assert_eq!(r.file_id, "f1");
    assert_eq!(r.file_path, "/axar-gallery/marca/logo-abc.png");
    assert_eq!(r.bytes, Some(4));
    let p = s.peticiones.lock().unwrap()[0].clone();
    assert_eq!(p.metodo, "POST");
    assert_eq!(p.cabecera("authorization"), Some(esperado_auth().as_str()));
    let tipo = p.cabecera("content-type").unwrap();
    assert!(tipo.starts_with("multipart/form-data; boundary="));
    let cuerpo = String::from_utf8_lossy(&p.cuerpo);
    for parte in [
        "name=\"file\"; filename=\"logo-abc.png\"\r\nContent-Type: image/png\r\n\r\n\u{FFFD}PNG\r\n",
        "name=\"fileName\"\r\n\r\nlogo-abc.png\r\n",
        "name=\"folder\"\r\n\r\n/axar-gallery/marca\r\n",
        "name=\"useUniqueFileName\"\r\n\r\nfalse\r\n",
        "name=\"overwriteFile\"\r\n\r\nfalse\r\n",
    ] {
        assert!(cuerpo.contains(parte), "falta {parte:?} en {cuerpo}");
    }
    let limite = tipo.split("boundary=").nth(1).unwrap();
    assert!(cuerpo.ends_with(&format!("--{limite}--\r\n")));
}

#[test]
fn errores_4xx_5xx_con_detalle_y_sin_la_clave() {
    let s = servidor(Arc::new(|p: &Peticion| {
        if p.metodo == "DELETE" {
            // un servidor que (mal) repite la clave en su mensaje
            Respuesta::Http(
                403,
                format!(r#"{{"message":"Clave {CLAVE} no autorizada"}}"#),
            )
        } else if p.ruta.starts_with("/v1/files?") {
            Respuesta::Http(429, r#"{"message":"Too many requests"}"#.into())
        } else if p.ruta == "/v1/files/purge" {
            Respuesta::Http(503, "servicio caído".into())
        } else {
            Respuesta::Http(
                400,
                r#"{"message":"A file with the same name already exists at the exact location."}"#
                    .into(),
            )
        }
    }));
    let c = cliente(&s.base, CLAVE, Duration::from_secs(10));
    let e = c.borrar("f/1").unwrap_err();
    assert_eq!((e.operacion, e.estado), (Operacion::Borrar, 403));
    assert!(e.es_clave());
    assert!(!e.detalle.contains(CLAVE) && e.detalle.contains("[clave oculta]"));
    assert!(!format!("{e} {e:?}").contains(CLAVE));
    assert!(!format!("{c:?}").contains(CLAVE));
    assert_eq!(
        s.peticiones.lock().unwrap()[0].ruta,
        "/v1/files/f%2F1",
        "fileId codificado"
    );
    let e = c.listar("/axar-gallery").unwrap_err();
    assert_eq!((e.estado, e.detalle.as_str()), (429, "Too many requests"));
    let e = c.purgar("https://x/m.json").unwrap_err();
    assert_eq!(e.estado, 503);
    assert!(e.es_ambiguo());
    let e = c
        .subir(&Subida {
            datos: b"x",
            nombre: "a.json",
            carpeta: "/c",
            mime: "application/json",
            sobrescribir: true,
        })
        .unwrap_err();
    assert_eq!(e.estado, 400);
    assert!(e.es_rechazo());
    let p = s.peticiones.lock().unwrap();
    assert!(String::from_utf8_lossy(&p.last().unwrap().cuerpo)
        .contains("name=\"overwriteFile\"\r\n\r\ntrue"));
}

#[test]
fn tiempo_agotado_y_conexion_cortada_dan_estado_0() {
    let s = servidor(Arc::new(|p: &Peticion| {
        if p.metodo == "DELETE" {
            Respuesta::Dormir(Duration::from_secs(3))
        } else {
            Respuesta::Cerrar
        }
    }));
    let c = cliente(&s.base, CLAVE, Duration::from_millis(500));
    let e = c.borrar("f1").unwrap_err();
    assert_eq!((e.estado, e.detalle.as_str()), (0, "tiempo agotado"));
    let e = c.purgar("https://x").unwrap_err();
    assert_eq!(e.estado, 0);
    assert!(e.sin_respuesta());
    // puerto sin nadie escuchando
    let libre = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://127.0.0.1:{}", libre.local_addr().unwrap().port());
    drop(libre);
    let e = cliente(&base, CLAVE, Duration::from_secs(20))
        .listar("/x")
        .unwrap_err();
    assert_eq!((e.estado, e.detalle.as_str()), (0, "sin conexión"));
}

#[test]
fn lectura_publica_con_marca_unica_y_sin_clave() {
    let s = servidor(Arc::new(|p: &Peticion| {
        if p.ruta.starts_with("/demo/axar-gallery/manifest.json?v=") {
            Respuesta::Http(200, r#"{"schemaVersion":1}"#.into())
        } else {
            Respuesta::Http(404, String::new())
        }
    }));
    let c = cliente(&s.base, CLAVE, Duration::from_secs(10));
    assert_eq!(
        c.leer_manifest().unwrap().as_deref(),
        Some(r#"{"schemaVersion":1}"#)
    );
    assert_eq!(
        c.leer_manifest().unwrap().as_deref(),
        Some(r#"{"schemaVersion":1}"#)
    );
    assert_eq!(
        c.leer_publico("/axar-gallery/_control/turno.json").unwrap(),
        None
    );
    let p = s.peticiones.lock().unwrap();
    assert!(
        p.iter().all(|x| x.cabecera("authorization").is_none()),
        "la CDN pública no recibe la clave"
    );
    assert_ne!(
        p[0].ruta, p[1].ruta,
        "cada lectura lleva una marca ?v= distinta"
    );
}

#[test]
fn listado_paginado_no_recursivo_y_purga_json() {
    let s = servidor(Arc::new(|p: &Peticion| {
        if p.ruta.starts_with("/v1/files?") {
            let pagina: Vec<serde_json::Value> = if p.ruta.contains("skip=0") {
                (0..1000)
                    .map(|i| serde_json::json!({"fileId": format!("f{i}"), "filePath": format!("/axar-gallery/marca/m{i}.png"), "name": format!("m{i}.png"), "size": 10, "createdAt": "2026-12-15T08:00:00.000Z"}))
                    .collect()
            } else {
                vec![
                    serde_json::json!({"fileId": "x", "filePath": "/axar-gallery/marca/ultimo.png", "name": "ultimo.png", "size": 1}),
                    serde_json::json!({"fileId": "y", "filePath": "/axar-gallery/marca/sub/otro.png", "name": "otro.png", "size": 1}),
                ]
            };
            Respuesta::Http(200, serde_json::Value::from(pagina).to_string())
        } else {
            Respuesta::Http(201, r#"{"requestId":"r"}"#.into())
        }
    }));
    let c = cliente(&s.base, CLAVE, Duration::from_secs(10));
    let l = c.listar("/axar-gallery/marca").unwrap();
    assert_eq!(l.len(), 1001, "dos páginas, sin la subcarpeta");
    assert_eq!(l[0].creado.as_deref(), Some("2026-12-15T08:00:00.000Z"));
    c.purgar("https://ik.imagekit.io/x/axar-gallery/manifest.json")
        .unwrap();
    let p = s.peticiones.lock().unwrap();
    assert!(p[0]
        .ruta
        .contains("path=%2Faxar-gallery%2Fmarca&type=file&limit=1000&skip=0"));
    assert!(p[1].ruta.contains("skip=1000"));
    let purga = p.iter().find(|x| x.ruta == "/v1/files/purge").unwrap();
    assert_eq!(purga.cabecera("content-type"), Some("application/json"));
    assert_eq!(
        String::from_utf8_lossy(&purga.cuerpo),
        r#"{"url":"https://ik.imagekit.io/x/axar-gallery/manifest.json"}"#
    );
}

#[test]
fn configuracion_rechaza_errores_tipicos_sin_mostrar_valores() {
    let e = ClienteImagekit::nuevo(
        Secreto::from("public_abc"),
        ConfigCliente::imagekit("https://ik.imagekit.io/x").unwrap(),
    )
    .unwrap_err();
    assert!(e.0.contains("PÚBLICA") && !e.0.contains("public_abc"));
    assert!(ClienteImagekit::nuevo(
        Secreto::from(""),
        ConfigCliente::imagekit("https://ik.imagekit.io/x").unwrap()
    )
    .is_err());
    assert!(ConfigCliente::imagekit("http://ik.imagekit.io/x").is_err());
    assert!(ConfigCliente::imagekit("ik.imagekit.io/x").is_err());
    let mut c = ConfigCliente::imagekit("https://ik.imagekit.io/x/").unwrap();
    assert_eq!(c.url_endpoint, "https://ik.imagekit.io/x");
    c.url_api = "http://otro.sitio".into();
    assert!(ClienteImagekit::nuevo(Secreto::from(CLAVE), c).is_err());
}
