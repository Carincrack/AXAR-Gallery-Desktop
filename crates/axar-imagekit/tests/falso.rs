//! [SIMULADA] El ImageKit falso hace lo que promete (base de todas las pruebas de sync).

// El enlazador de MSVC informa de que crea un .lib de exportación (símbolos de aws-lc): no es un fallo.
#![allow(linker_messages)]

use axar_core::fecha::RelojManual;
use axar_imagekit::falso::{Fallo, ImagekitFalso, ModoDuplicado, Momento};
use axar_imagekit::{sondear_capacidades, Almacen, Operacion, Subida};
use std::sync::Arc;
use std::time::Duration;

fn subida<'a>(
    datos: &'a [u8],
    nombre: &'a str,
    carpeta: &'a str,
    sobrescribir: bool,
) -> Subida<'a> {
    Subida {
        datos,
        nombre,
        carpeta,
        mime: "application/octet-stream",
        sobrescribir,
    }
}

#[test]
fn duplicados_segun_modo() {
    let f = ImagekitFalso::nuevo();
    let a = f
        .subir(&subida(
            b"1",
            "repetida-abc.png",
            "/axar-gallery/marca",
            false,
        ))
        .unwrap();
    assert_eq!(
        a.file_path, "/axar-gallery/marca/repetida-abc.png",
        "sin sufijo aleatorio"
    );
    let e = f
        .subir(&subida(
            b"2",
            "repetida-abc.png",
            "/axar-gallery/marca",
            false,
        ))
        .unwrap_err();
    assert_eq!(e.estado, 400);
    assert_eq!(
        f.texto("/axar-gallery/marca/repetida-abc.png").as_deref(),
        Some("1")
    );
    f.subir(&subida(
        b"3",
        "repetida-abc.png",
        "/axar-gallery/marca",
        true,
    ))
    .unwrap();
    assert_eq!(
        f.texto("/axar-gallery/marca/repetida-abc.png").as_deref(),
        Some("3")
    );
    f.modo_duplicado(ModoDuplicado::Sobrescribe);
    f.subir(&subida(
        b"4",
        "repetida-abc.png",
        "/axar-gallery/marca",
        false,
    ))
    .unwrap();
    assert_eq!(
        f.texto("/axar-gallery/marca/repetida-abc.png").as_deref(),
        Some("4")
    );
}

#[test]
fn capacidades_se_detectan_con_el_falso() {
    let f = ImagekitFalso::nuevo();
    let c = sondear_capacidades(&f, "/axar-gallery/_control", "abc");
    assert_eq!(c.rechaza_duplicados, Some(true), "{}", c.detalle);
    assert!(f.rutas().is_empty(), "la sonda se borra");
    f.modo_duplicado(ModoDuplicado::Sobrescribe);
    let c = sondear_capacidades(&f, "/axar-gallery/_control", "abc");
    assert_eq!(c.rechaza_duplicados, Some(false));
    assert!(f.rutas().is_empty());
    f.modo_duplicado(ModoDuplicado::Rechaza);
    f.fallar_proxima(Operacion::Subir, Fallo::Estado(503), 1);
    assert_eq!(sondear_capacidades(&f, "/c", "x").rechaza_duplicados, None);
}

#[test]
fn respuesta_perdida_hace_la_operacion() {
    let f = ImagekitFalso::nuevo();
    f.fallar_proxima(Operacion::Subir, Fallo::PerderRespuesta, 0);
    let e = f.subir(&subida(b"x", "a.json", "/c", true)).unwrap_err();
    assert_eq!(e.estado, 0);
    assert!(
        f.existe("/c/a.json"),
        "se guardó aunque el cliente vio un error"
    );
    f.fallar_proxima(Operacion::Subir, Fallo::SinConexion, 0);
    assert!(f.subir(&subida(b"y", "b.json", "/c", true)).is_err());
    assert!(!f.existe("/c/b.json"));
    f.fallar_proxima(Operacion::Borrar, Fallo::Estado(500), 1);
    let id = f
        .subir(&subida(b"z", "c.json", "/c", true))
        .unwrap()
        .file_id;
    f.borrar("no-existe").unwrap_err();
    assert_eq!(
        f.borrar(&id).unwrap_err().estado,
        500,
        "la segunda llamada falla"
    );
    f.borrar(&id).unwrap();
}

#[test]
fn cache_vieja_y_propagacion_lenta() {
    let reloj = RelojManual::nuevo(1_000_000);
    let f = ImagekitFalso::con_reloj(Arc::new(reloj.clone()));
    for v in ["1", "2", "3"] {
        f.subir(&subida(
            v.as_bytes(),
            "manifest.json",
            "/axar-gallery",
            true,
        ))
        .unwrap();
        reloj.avanzar(Duration::from_secs(1));
    }
    f.simular_cache_vieja("/axar-gallery/manifest.json", 2, 1, 1);
    let leer = || f.leer_manifest().unwrap().unwrap();
    assert_eq!(leer(), "3", "salta una lectura");
    assert_eq!(leer(), "2");
    assert_eq!(leer(), "2");
    assert_eq!(leer(), "3", "se pone al día");
    f.simular_cache_vieja("/axar-gallery/manifest.json", 1, 0, 2);
    assert_eq!(leer(), "1", "dos versiones atrás");
    f.retraso_lectura(Duration::from_millis(1500));
    assert_eq!(leer(), "2", "la CDN entrega lo de hace 1,5 s");
    reloj.avanzar(Duration::from_secs(2));
    assert_eq!(leer(), "3");
    assert_eq!(f.leer_publico("/no/existe.json").unwrap(), None);
}

#[test]
fn listado_no_recursivo_y_con_retraso() {
    let reloj = RelojManual::nuevo(0);
    let f = ImagekitFalso::con_reloj(Arc::new(reloj.clone()));
    f.subir(&subida(b"a", "a.webp", "/axar-gallery/piezas/arte", false))
        .unwrap();
    f.subir(&subida(b"m", "manifest.json", "/axar-gallery", true))
        .unwrap();
    assert_eq!(
        f.listar("/axar-gallery").unwrap().len(),
        1,
        "no entra en subcarpetas"
    );
    assert_eq!(f.listar("/axar-gallery/piezas/arte/").unwrap().len(), 1);
    f.retraso_listado(Duration::from_secs(10));
    f.subir(&subida(b"b", "b.webp", "/axar-gallery/piezas/arte", false))
        .unwrap();
    assert_eq!(
        f.listar("/axar-gallery/piezas/arte").unwrap().len(),
        0,
        "lo reciente aún no aparece"
    );
    reloj.avanzar(Duration::from_secs(11));
    assert_eq!(f.listar("/axar-gallery/piezas/arte").unwrap().len(), 2);
}

#[test]
fn compuertas_ordenan_dos_hilos() {
    let f = ImagekitFalso::nuevo();
    f.modo_duplicado(ModoDuplicado::RechazaNoAtomico);
    let c = f.detener(
        Operacion::Subir,
        Momento::EntreComprobarYGuardar,
        Some("turno"),
        0,
    );
    let f2 = f.clone();
    let h = std::thread::spawn(move || f2.subir(&subida(b"A", "turno.json", "/ctl", false)));
    assert!(c.esperar_llegada(Duration::from_secs(5)));
    // B comprueba y guarda mientras A está entre su comprobación y su guardado
    f.subir(&subida(b"B", "turno.json", "/ctl", false)).unwrap();
    c.soltar();
    h.join().unwrap().unwrap();
    assert_eq!(
        f.texto("/ctl/turno.json").as_deref(),
        Some("A"),
        "la no atomicidad deja ganar a los dos"
    );
    assert_eq!(c.llegadas(), 1);
}

#[test]
fn gancho_al_guardar_simula_a_otra_persona() {
    let f = ImagekitFalso::nuevo();
    f.al_guardar_una_vez(
        |ruta| !ruta.ends_with("manifest.json"),
        |a| {
            a.poner("/axar-gallery/manifest.json", b"del otro".to_vec());
        },
    );
    f.subir(&subida(b"img", "x.webp", "/axar-gallery/marca", false))
        .unwrap();
    assert_eq!(
        f.texto("/axar-gallery/manifest.json").as_deref(),
        Some("del otro")
    );
    f.subir(&subida(b"img", "y.webp", "/axar-gallery/marca", false))
        .unwrap();
    assert_eq!(f.cuantas(Operacion::Subir), 2);
}
