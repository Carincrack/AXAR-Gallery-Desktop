//! [SIMULADA] Port de `pruebas/galeria.test.js` del panel Node (13 casos) contra el ImageKit
//! FALSO. Cada caso se ejecuta en los dos modos: `Node` (solo capa 1, idéntico al panel) y
//! `Multiusuario` (capas 1–4): los resultados esperados son los mismos.
#![allow(linker_messages)]

mod comun;
use axar_core::{validar, Manifest, Seccion};
use axar_imagekit::falso::Fallo;
use axar_imagekit::{Almacen, Operacion, Subida};
use axar_sync::{Codigo, EdicionPedida};
use comun::*;

#[test]
fn g01_publicar_sube_la_imagen_a_su_carpeta_y_escribe_un_manifest_valido() {
    for modo in MODOS {
        let p = panel(modo);
        let mut d = pieza("Degradado");
        d.destacada = true;
        p.publicar(d).unwrap();
        let m = p.guardado().unwrap();
        assert!(validar(&m).is_empty());
        assert_eq!(m.revision, 1, "{modo:?}");
        assert_eq!(m.piezas.len(), 1);
        let pz = &m.piezas[0];
        assert_eq!(pz.titulo, "Degradado");
        assert!(pz.destacada);
        assert_eq!(pz.alt, alt());
        assert!(
            ruta_publicada(&pz.imagen.ruta, "/axar-gallery/piezas/arte/", "degradado"),
            "{}",
            pz.imagen.ruta
        );
        assert!(
            p.falso.existe(&pz.imagen.ruta),
            "el archivo existe en ImageKit"
        );
        let bytes = p
            .falso
            .con_archivos(|a| a.leer(&pz.imagen.ruta).unwrap().datos.len() as u64);
        assert_eq!(bytes, pz.imagen.bytes);
        if modo == Modo::Multiusuario {
            assert!(
                p.galeria.capas().turno,
                "el falso rechaza duplicados: turno activo"
            );
        }
    }
}

#[test]
fn g02_sin_texto_alternativo_en_los_dos_idiomas_no_se_publica_y_no_se_sube_nada() {
    for modo in MODOS {
        let p = panel(modo);
        for a in [
            Some(axar_core::Alt::nuevo("", "x")),
            Some(axar_core::Alt::nuevo("x", "   ")),
            None,
        ] {
            let mut d = pieza("Degradado");
            d.alt = a;
            let e = p.publicar(d).unwrap_err();
            assert_eq!(e.estado_http, 400);
            assert!(e.mensaje.contains("texto alternativo"));
        }
        assert!(p.imagenes().is_empty());
        assert!(p.guardado().is_none());
    }
}

#[test]
fn g03_revision_vieja_da_409_y_no_se_pisa_nada() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Degradado")).unwrap();
        let e = p
            .publicar_con(pieza("Tarde"), borrador("prueba.png", 3), 0)
            .unwrap_err();
        assert_eq!((e.codigo, e.estado_http), (Codigo::Conflicto, 409));
        assert!(e.mensaje.contains("Recargar"));
        assert_eq!(p.guardado().unwrap().piezas.len(), 1);
        assert_eq!(p.imagenes().len(), 1, "no quedó ninguna imagen extra");
    }
}

#[test]
fn g04_si_alguien_guarda_mientras_se_sube_la_imagen_se_retira_y_se_avisa() {
    for modo in MODOS {
        let p = panel(modo);
        let base = p.revision();
        // el socio escribe otro manifest justo después de nuestra subida de imagen
        p.falso.al_guardar_una_vez(
            |r| r.contains("/piezas/"),
            move |a| {
                let mut m = Manifest::vacio("2026-12-15T08:00:00.000Z");
                m.revision = base + 5;
                a.poner(axar_core::RUTA_MANIFEST, m.a_texto().into_bytes());
            },
        );
        let e = p.publicar(pieza("Carrera")).unwrap_err();
        assert_eq!(e.estado_http, 409, "{modo:?}");
        assert!(p.imagenes().is_empty(), "la imagen subida se retiró");
        assert_eq!(
            p.guardado().unwrap().revision,
            base + 5,
            "el manifest del otro queda intacto"
        );
    }
}

#[test]
fn g05_si_falla_la_escritura_del_manifest_la_imagen_se_retira_y_la_galeria_queda_como_estaba() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Degradado")).unwrap();
        let antes = p.guardado().unwrap();
        p.falso.fallar_proxima_en(
            Operacion::Subir,
            Some("manifest.json"),
            Fallo::Estado(500),
            0,
        );
        let e = p.publicar(pieza("Fallida")).unwrap_err();
        assert_eq!(e.estado_http, 502);
        assert!(e.mensaje.contains("se ha retirado"), "{}", e.mensaje);
        assert_eq!(p.guardado().unwrap(), antes);
        assert_eq!(p.imagenes().len(), 1);
        sin_enlaces_rotos(&p.falso);
    }
}

#[test]
fn g06_si_falla_el_manifest_y_la_retirada_mensaje_accionable_y_nada_roto() {
    for modo in MODOS {
        let p = panel(modo);
        p.falso.fallar_proxima_en(
            Operacion::Subir,
            Some("manifest.json"),
            Fallo::Estado(500),
            0,
        );
        p.falso
            .fallar_proxima(Operacion::Borrar, Fallo::Estado(500), 0);
        let e = p.publicar(pieza("Degradado")).unwrap_err();
        assert_eq!((e.codigo, e.estado_http), (Codigo::AMedias, 502));
        assert!(e.mensaje.contains("Archivos sueltos"));
        assert!(p.guardado().is_none());
        let sueltos = p.galeria.listar_sueltos().esperar().unwrap();
        assert_eq!(sueltos.len(), 1);
        assert_eq!(
            p.galeria
                .borrar_suelto(&sueltos[0].file_id)
                .esperar()
                .unwrap(),
            sueltos[0].ruta
        );
        assert!(p.imagenes().is_empty());
    }
}

#[test]
fn g07_respuesta_perdida_al_guardar_el_manifest_si_se_guardo_no_se_retira_la_imagen() {
    for modo in MODOS {
        let p = panel(modo);
        p.falso.fallar_proxima_en(
            Operacion::Subir,
            Some("manifest.json"),
            Fallo::PerderRespuesta,
            0,
        );
        p.publicar(pieza("Conexión cortada")).unwrap();
        let m = p.guardado().unwrap();
        assert_eq!(m.piezas.len(), 1);
        assert!(p.falso.existe(&m.piezas[0].imagen.ruta));
    }
}

#[test]
fn g08_un_archivo_que_ya_existe_con_el_mismo_nombre_no_se_sobrescribe_nunca() {
    // El cliente real envía overwriteFile=false y useUniqueFileName=false (comprobado en
    // axar-imagekit/tests/cliente_local.rs, junto con el 401 sin la clave en el error).
    let p = panel(Modo::Node);
    let datos = Subida {
        datos: b"uno",
        nombre: "repetida-abc.png",
        carpeta: "/axar-gallery/marca",
        mime: "image/png",
        sobrescribir: false,
    };
    let primera = p.falso.subir(&datos).unwrap();
    assert_eq!(
        primera.file_path, "/axar-gallery/marca/repetida-abc.png",
        "sin sufijo aleatorio"
    );
    let e = p
        .falso
        .subir(&Subida {
            datos: b"dos",
            ..datos
        })
        .unwrap_err();
    assert_eq!(e.estado, 400);
    assert_eq!(
        p.falso
            .texto("/axar-gallery/marca/repetida-abc.png")
            .as_deref(),
        Some("uno")
    );
    // y una publicación nunca reutiliza un nombre: cada imagen lleva un id nuevo
    p.publicar(pieza("Misma")).unwrap();
    p.publicar(pieza("Misma")).unwrap();
    let m = p.guardado().unwrap();
    assert_ne!(m.piezas[0].imagen.ruta, m.piezas[1].imagen.ruta);
}

#[test]
fn g09_editar_destacar_ordenar_y_borrar_con_el_manifest_primero() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Uno")).unwrap();
        p.publicar_con(pieza("Dos"), borrador("b.png", 9), p.revision())
            .unwrap();
        let m = p.guardado().unwrap();
        let (uno, dos) = (m.piezas[0].clone(), m.piezas[1].clone());
        let r = p
            .galeria
            .editar(
                Seccion::Piezas,
                &uno.id,
                EdicionPedida {
                    titulo: Some("Uno bis".into()),
                    destacada: Some(true),
                    alt: Some(axar_core::Alt::nuevo("Nuevo", "New")),
                    ..Default::default()
                },
                m.revision,
            )
            .esperar()
            .unwrap();
        let m = p.guardado().unwrap();
        assert_eq!(r.manifest, m);
        assert_eq!(m.pieza(&uno.id).unwrap().titulo, "Uno bis");
        assert!(m.pieza(&uno.id).unwrap().destacada);

        let e = p
            .galeria
            .editar(
                Seccion::Piezas,
                &uno.id,
                EdicionPedida {
                    alt: Some(axar_core::Alt::nuevo("", "x")),
                    ..Default::default()
                },
                m.revision,
            )
            .esperar()
            .unwrap_err();
        assert_eq!(e.estado_http, 400, "no se puede dejar sin alt");

        p.galeria
            .ordenar(
                Seccion::Piezas,
                vec![dos.id.clone(), uno.id.clone()],
                m.revision,
            )
            .esperar()
            .unwrap();
        let m = p.guardado().unwrap();
        assert_eq!(m.pieza(&dos.id).unwrap().orden, 0);
        assert_eq!(m.pieza(&uno.id).unwrap().orden, 1);

        let e = p
            .galeria
            .ordenar(Seccion::Piezas, vec![dos.id.clone()], m.revision)
            .esperar()
            .unwrap_err();
        assert_eq!(e.estado_http, 409, "un orden incompleto se rechaza");

        let r = p
            .galeria
            .borrar(Seccion::Piezas, &uno.id, m.revision)
            .esperar()
            .unwrap();
        let m = p.guardado().unwrap();
        assert_eq!(m.piezas.len(), 1);
        assert_eq!(m.piezas[0].orden, 0);
        assert!(!p.falso.existe(&uno.imagen.ruta), "el archivo se borró");
        assert!(r.avisos[0].contains("se borró de ImageKit"), "y se dice");
        assert!(validar(&m).is_empty());
    }
}

#[test]
fn g10_borrar_si_el_archivo_no_se_puede_borrar_la_pieza_sale_igual_y_se_avisa() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Degradado")).unwrap();
        let m = p.guardado().unwrap();
        p.falso
            .fallar_proxima(Operacion::Borrar, Fallo::Estado(500), 0);
        let r = p
            .galeria
            .borrar(Seccion::Piezas, &m.piezas[0].id, m.revision)
            .esperar()
            .unwrap();
        assert_eq!(r.avisos.len(), 1);
        assert!(r.avisos[0].contains("Archivos sueltos"));
        assert!(p.guardado().unwrap().piezas.is_empty());
    }
}

#[test]
fn g11_equipo_anadir_foto_reemplazar_portada_y_marca() {
    for modo in MODOS {
        let p = panel(modo);
        p.galeria
            .agregar_integrante("Tercera Persona", 0)
            .esperar()
            .unwrap();
        let m = p.guardado().unwrap();
        assert_eq!(m.equipo.len(), 3);
        let nueva = m.equipo[2].clone();
        assert_eq!(nueva.id, "tercera-persona");

        let foto = |semilla| {
            let d = axar_sync::DatosPublicacion {
                seccion: Some(Seccion::Equipo),
                integrante: Some(nueva.id.clone()),
                alt: Some(axar_core::Alt::nuevo("Logo de Tercera", "Tercera logo")),
                ..Default::default()
            };
            p.publicar_con(d, borrador("logo.png", semilla), p.revision())
        };
        foto(1).unwrap();
        let primera = p.guardado().unwrap().equipo[2].imagen.clone().unwrap();
        assert!(ruta_publicada(
            &primera.ruta,
            "/axar-gallery/equipo/",
            "tercera-persona"
        ));
        let r = foto(2).unwrap();
        let segunda = p.guardado().unwrap().equipo[2].imagen.clone().unwrap();
        assert_ne!(primera.ruta, segunda.ruta);
        assert!(!p.falso.existe(&primera.ruta), "la foto anterior se borró");
        assert!(p.falso.existe(&segunda.ruta));
        assert!(r.avisos[0].contains("Imagen anterior de Tercera Persona"));

        for s in [Seccion::Portada, Seccion::Marca] {
            let d = axar_sync::DatosPublicacion {
                seccion: Some(s),
                hueco: Some(0),
                titulo: String::new(),
                alt: Some(alt()),
                ..Default::default()
            };
            p.publicar_con(d, borrador("x.png", 4), p.revision())
                .unwrap();
        }
        let m = p.guardado().unwrap();
        assert!(m.portada[0]
            .imagen
            .ruta
            .starts_with("/axar-gallery/portada/"));
        assert!(m.marca[0].imagen.ruta.starts_with("/axar-gallery/marca/"));
        assert!(validar(&m).is_empty());

        // un autor con piezas no se puede quitar
        let mut d = pieza("Suya");
        d.autor = Some(nueva.id.clone());
        p.publicar(d).unwrap();
        let e = p
            .galeria
            .borrar(Seccion::Equipo, &nueva.id, p.revision())
            .esperar()
            .unwrap_err();
        assert_eq!(e.estado_http, 400);
        assert!(e.mensaje.contains("autor"));
    }
}

#[test]
fn g12_un_manifest_remoto_roto_no_se_sobrescribe() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Degradado")).unwrap();
        p.falso.con_archivos(|a| {
            a.poner(
                axar_core::RUTA_MANIFEST,
                br#"{"schemaVersion": 99}"#.to_vec(),
            );
        });
        let e = p.publicar(pieza("Degradado")).unwrap_err();
        assert_eq!((e.codigo, e.estado_http), (Codigo::ManifestRoto, 502));
        assert!(e.mensaje.contains("no lo va a tocar"));
        assert_eq!(
            p.falso.texto(axar_core::RUTA_MANIFEST).as_deref(),
            Some(r#"{"schemaVersion": 99}"#)
        );
        assert!(p.galeria.registro().contiene("manifest remoto no válido"));
    }
}

#[test]
fn g13_validacion_del_esquema_detecta_lo_que_falta_o_sobra() {
    // Port directo; la paridad completa (60+ casos con los mensajes exactos de Node) está en
    // axar-core/tests/fixtures_node.rs.
    let m = Manifest::vacio("2026-12-15T08:00:00.000Z");
    assert!(validar(&m).is_empty());
    let v = m.a_valor();
    let con = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut x = v.clone();
        f(&mut x);
        axar_core::validar_valor(&x)
    };
    assert!(!con(&|x| x["schemaVersion"] = 2.into()).is_empty());
    assert!(!con(&|x| x["revision"] = (-1).into()).is_empty());
    let pieza = serde_json::json!({ "id": "abc", "titulo": "T", "tipo": "arte", "autor": "integrante-1",
        "alt": { "es": "Degradado", "en": "Gradient" }, "destacada": false, "orden": 0,
        "creado": "2026-12-15T08:00:00.000Z", "actualizado": "2026-12-15T08:00:00.000Z",
        "imagen": { "ruta": "/axar-gallery/piezas/arte/t-abc.webp", "fileId": "f", "ancho": 10, "alto": 10, "bytes": 100, "formato": "webp", "calidad": { "decision": "webp" } } });
    let con_pieza = |f: &dyn Fn(&mut serde_json::Value)| {
        let mut pz = pieza.clone();
        f(&mut pz);
        con(&|x| x["piezas"] = serde_json::json!([pz.clone()]))
    };
    assert!(con_pieza(&|_| {}).is_empty());
    assert!(con_pieza(&|p| p["alt"]["en"] = "".into())
        .iter()
        .any(|e| e.contains("alternativo")));
    assert!(con_pieza(&|p| p["autor"] = "nadie".into())
        .iter()
        .any(|e| e.contains("autor")));
    assert!(
        con_pieza(&|p| p["imagen"]["ruta"] = "/axar-gallery/piezas/edits/t-abc.webp".into())
            .iter()
            .any(|e| e.contains("carpeta"))
    );
    assert!(
        con_pieza(&|p| p["imagen"]["ruta"] = "/axar-gallery/../secreto.webp".into())
            .iter()
            .any(|e| e.contains("ruta"))
    );
    assert!(
        con(&|x| x["piezas"] = serde_json::json!([pieza.clone(), pieza.clone()]))
            .iter()
            .any(|e| e.contains("repetido"))
    );
}
