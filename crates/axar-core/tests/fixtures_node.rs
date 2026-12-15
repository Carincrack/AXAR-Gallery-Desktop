//! [SIMULADA] Paridad con el panel Node mediante FIXTURES DORADOS.
//!
//! Los JSON de `tests/fixtures/` los genera `generar.mjs` ejecutando el código real del panel
//! (`src/manifest.js`, `nombres.js`, `firma.js` de AXAR-Admin, etiqueta `node-final-pre-rust`).
//! Regenerar: `node crates/axar-core/tests/fixtures/generar.mjs F:/GitProyects/AXAR-Admin`.

use axar_core::fecha::ms_desde_iso;
use axar_core::firma::detectar_firma;
use axar_core::nombres::{es_id_valido, sanear_nombre};
use axar_core::*;
use serde_json::Value;

fn fixture(nombre: &str) -> Value {
    let ruta = format!("{}/tests/fixtures/{nombre}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(ruta).expect("fixture")).expect("json")
}

fn textos(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_str().unwrap().to_string())
        .collect()
}

#[test]
fn validacion_igual_que_node_caso_a_caso() {
    let casos = fixture("validacion.json");
    let mut n = 0;
    for c in casos.as_array().unwrap() {
        let nombre = c["nombre"].as_str().unwrap();
        let esperado = textos(&c["errores"]);
        let obtenido = validar_valor(&c["manifest"]);
        assert_eq!(obtenido, esperado, "caso «{nombre}»");
        if esperado.is_empty() {
            // válido en Node ⇒ se lee en Rust y se reescribe con el mismo contenido
            let m = Manifest::desde_valor(c["manifest"].clone())
                .unwrap_or_else(|e| panic!("caso «{nombre}»: {e}"));
            assert_eq!(m.a_valor(), c["manifest"], "caso «{nombre}»: ida y vuelta");
            assert!(validar(&m).is_empty());
        } else {
            assert!(Manifest::desde_valor(c["manifest"].clone()).is_err());
        }
        n += 1;
    }
    assert!(n >= 60, "se probaron {n} casos");
}

const ALT_ES: &str = "Degradado de violeta a verde";
const ALT_EN: &str = "Purple to green gradient";
const ISO: &str = "2026-12-15T08:00:00.000Z";

fn imagen(carpeta: &str, nombre: &str, formato: FormatoImagen, calidad: Value) -> Imagen {
    serde_json::from_value(serde_json::json!({
        "ruta": format!("{carpeta}/{nombre}"), "fileId": format!("id-{nombre}"),
        "ancho": 1600, "alto": 1000, "bytes": 263796, "formato": formato.como_texto(), "calidad": calidad,
    }))
    .unwrap()
}

fn calidad_normal() -> Value {
    serde_json::json!({ "decision": "webp", "ssim": 0.9931, "psnr": 42.5 })
}

fn nueva_pieza(id: &str, titulo: &str, tipo: Tipo, destacada: bool) -> Pieza {
    Pieza {
        id: id.into(),
        titulo: titulo.into(),
        alt: Alt::nuevo(ALT_ES, ALT_EN),
        imagen: imagen(
            &format!("/axar-gallery/piezas/{}", tipo.como_texto()),
            &format!("{id}.webp"),
            FormatoImagen::Webp,
            calidad_normal(),
        ),
        creado: ISO.into(),
        actualizado: ISO.into(),
        tipo,
        autor: "integrante-1".into(),
        destacada,
        orden: 0,
        extra: Default::default(),
    }
}

fn nuevo_elemento(id: &str, carpeta: &str, f: FormatoImagen, calidad: Calidad) -> ElementoImagen {
    let mut img = imagen(
        carpeta,
        &format!("{id}.{}", f.extension()),
        f,
        calidad_normal(),
    );
    img.calidad = calidad;
    ElementoImagen {
        id: id.into(),
        titulo: String::new(),
        alt: Alt::nuevo(ALT_ES, ALT_EN),
        imagen: img,
        creado: ISO.into(),
        actualizado: ISO.into(),
        orden: 0,
        extra: Default::default(),
    }
}

#[test]
fn cambios_puros_y_serializacion_iguales_que_node() {
    let fx = fixture("cambios.json");
    let pasos = fx["pasos"].as_array().unwrap();
    let normal: Calidad = serde_json::from_value(calidad_normal()).unwrap();
    let mut m = Manifest::vacio(ISO);
    let mut resultados = vec![("vacío", m.clone())];
    let mut paso = |nombre: &'static str, nuevo: Manifest, m: &mut Manifest| {
        *m = nuevo;
        resultados.push((nombre, m.clone()));
    };
    let nm = agregar(
        &m,
        NuevoElemento::Pieza(nueva_pieza("pieza-a", "Cañón", Tipo::Arte, false)),
    );
    paso("agregar pieza a", nm, &mut m);
    let nm = agregar(
        &m,
        NuevoElemento::Pieza(nueva_pieza("pieza-b", "Ñandú «azul»", Tipo::Modelos, true)),
    );
    paso("agregar pieza b", nm, &mut m);
    let por = "/axar-gallery/portada";
    let nm = colocar_en_hueco(
        &m,
        2,
        nuevo_elemento("por-1", por, FormatoImagen::Webp, normal.clone()),
    )
    .0;
    paso("portada hueco 2", nm, &mut m);
    let nm = colocar_en_hueco(
        &m,
        0,
        nuevo_elemento(
            "por-2",
            por,
            FormatoImagen::Avif,
            Calidad::nueva("avif", Some(1.0), None),
        ),
    )
    .0;
    paso("portada hueco 0", nm, &mut m);
    let (nm, sustituido) = colocar_en_hueco(
        &m,
        2,
        nuevo_elemento(
            "por-3",
            por,
            FormatoImagen::Jpeg,
            Calidad::nueva("original-limpio", Some(1.0), Some(f64::INFINITY)),
        ),
    );
    assert_eq!(sustituido.unwrap().id, "por-1");
    paso("portada hueco 2 sustituye", nm, &mut m);
    let nm = agregar(
        &m,
        NuevoElemento::Marca(nuevo_elemento(
            "mar-1",
            "/axar-gallery/marca",
            FormatoImagen::Png,
            Calidad::nueva("webp-sin-perdida", Some(1.0), None),
        )),
    );
    paso("agregar marca", nm, &mut m);
    let c = Cambios {
        titulo: Some("Cañón bis".into()),
        destacada: Some(true),
        alt: Some(Some(Alt::nuevo("Nuevo", "New"))),
        ..Default::default()
    };
    let nm = editar(
        &m,
        Seccion::Piezas,
        "pieza-a",
        &c,
        "2026-12-15T09:00:00.000Z",
    )
    .unwrap();
    paso("editar pieza a", nm, &mut m);
    let nm = ordenar(
        &m,
        Seccion::Piezas,
        &["pieza-b".to_string(), "pieza-a".to_string()],
    )
    .unwrap();
    paso("ordenar piezas", nm, &mut m);
    let nm = quitar(&m, Seccion::Piezas, "pieza-a").unwrap().0;
    paso("quitar pieza a", nm, &mut m);
    let nm = quitar(&m, Seccion::Portada, "por-2").unwrap().0;
    paso("quitar portada hueco 0", nm, &mut m);
    let c = Cambios {
        imagen: Some(Some(imagen(
            "/axar-gallery/equipo",
            "integrante-1-abc.webp",
            FormatoImagen::Webp,
            calidad_normal(),
        ))),
        alt: Some(Some(Alt::nuevo("Logo", "Logo"))),
        ..Default::default()
    };
    let nm = editar(
        &m,
        Seccion::Equipo,
        "integrante-1",
        &c,
        "2026-12-15T10:00:00.000Z",
    )
    .unwrap();
    paso("foto integrante-1", nm, &mut m);
    let nm = agregar(
        &m,
        NuevoElemento::Integrante(Integrante {
            id: "tercera-persona".into(),
            nombre: "Tercera Persona".into(),
            orden: 0,
            imagen: None,
            alt: Opcional::Nulo,
            creado: ISO.into(),
            actualizado: ISO.into(),
            extra: Default::default(),
        }),
    );
    paso("agregar integrante", nm, &mut m);
    let c = Cambios {
        imagen: Some(None),
        alt: Some(None),
        ..Default::default()
    };
    let nm = editar(
        &m,
        Seccion::Equipo,
        "integrante-1",
        &c,
        "2026-12-15T11:00:00.000Z",
    )
    .unwrap();
    paso("quitar foto integrante-1", nm, &mut m);
    let nm = quitar(&m, Seccion::Equipo, "integrante-2").unwrap().0;
    paso("quitar integrante-2", nm, &mut m);
    let nm = sellar(&m, 7, ISO);
    paso("sellar", nm, &mut m);

    assert_eq!(resultados.len(), pasos.len());
    let mut exactos = 0;
    for ((nombre, rust), node) in resultados.iter().zip(pasos) {
        assert_eq!(*nombre, node["nombre"].as_str().unwrap());
        let texto_node = node["texto"].as_str().unwrap();
        let valor_node: Value = serde_json::from_str(texto_node).unwrap();
        assert_eq!(
            rust.a_valor(),
            valor_node,
            "paso «{nombre}»: mismo contenido"
        );
        assert!(validar(rust).is_empty(), "paso «{nombre}»");
        if node["ordenCanonico"].as_bool().unwrap() {
            assert_eq!(
                rust.a_texto(),
                texto_node,
                "paso «{nombre}»: mismos bytes que JSON.stringify(m, null, 2)"
            );
            exactos += 1;
        }
    }
    assert!(exactos >= 12, "{exactos} pasos idénticos byte a byte");

    assert!(fx["ordenar_incompleto"].as_bool().unwrap());
    assert!(ordenar(&m, Seccion::Piezas, &[]).is_none());
    assert!(editar(&m, Seccion::Piezas, "nadie", &Cambios::default(), ISO).is_none());
    assert!(quitar(&m, Seccion::Marca, "nadie").is_none());
    let rutas: Vec<String> = m.rutas_usadas().into_iter().collect();
    assert_eq!(rutas, textos(&fx["rutas_usadas"]));
}

#[test]
fn nombres_iguales_que_node() {
    for c in fixture("nombres.json").as_array().unwrap() {
        let e = c["entrada"].as_str().unwrap();
        assert_eq!(sanear_nombre(e), c["saneado"].as_str().unwrap(), "«{e}»");
        assert_eq!(es_id_valido(e), c["idValido"].as_bool().unwrap(), "«{e}»");
    }
}

#[test]
fn firma_igual_que_node() {
    for c in fixture("firma.json").as_array().unwrap() {
        let hex = c["hex"].as_str().unwrap();
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let esperado = c["firma"].as_str();
        assert_eq!(
            detectar_firma(&bytes).map(|f| f.como_texto()),
            esperado,
            "{hex}"
        );
    }
}

#[test]
fn fechas_iguales_que_date_parse() {
    for c in fixture("fechas.json").as_array().unwrap() {
        let t = c["texto"].as_str().unwrap();
        let r = ms_desde_iso(t);
        match &c["ms"] {
            Value::Null => assert_eq!(r, None, "«{t}» debe ser inválida"),
            Value::String(_) => assert!(r.is_some(), "«{t}» (hora local) debe ser válida"),
            v => assert_eq!(r, v.as_i64(), "«{t}»"),
        }
    }
}
