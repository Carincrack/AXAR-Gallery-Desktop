//! [SIMULADA] Port de `pruebas/secciones.test.js` del panel Node (9 casos): Destacadas,
//! Portada por paneles, Galería por tipo, logos y lecturas viejas del manifest. Cada caso se
//! ejecuta en los modos `Node` y `Multiusuario` con el mismo resultado esperado.
#![allow(linker_messages)]

mod comun;
use axar_core::{validar, Seccion, Tipo};
use axar_sync::{Codigo, DatosPublicacion, EdicionPedida};
use comun::*;

const MANIFEST: &str = axar_core::RUTA_MANIFEST;

fn portada(hueco: i64) -> DatosPublicacion {
    DatosPublicacion {
        seccion: Some(Seccion::Portada),
        hueco: Some(hueco),
        alt: Some(alt()),
        ..Default::default()
    }
}

fn pieza_de(titulo: &str, tipo: Tipo, destacada: bool) -> DatosPublicacion {
    let mut d = pieza(titulo);
    d.tipo = Some(tipo);
    d.destacada = destacada;
    d
}

#[test]
fn s01_destacadas_publica_la_pieza_ya_destacada_y_se_puede_quitar() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Normal")).unwrap();
        let r = p
            .publicar(pieza_de("Estrella", Tipo::Modelos, true))
            .unwrap();
        let m = p.guardado().unwrap();
        let destacadas: Vec<_> = m.piezas.iter().filter(|x| x.destacada).cloned().collect();
        assert_eq!(destacadas.len(), 1);
        assert_eq!(destacadas[0].titulo, "Estrella");
        assert!(destacadas[0]
            .imagen
            .ruta
            .starts_with("/axar-gallery/piezas/modelos/"));
        assert_eq!(
            r.manifest, m,
            "la respuesta trae el manifest guardado (lo que pinta la vista previa)"
        );

        // quitar de Destacadas: sigue en la Galería y su archivo no se toca
        p.galeria
            .editar(
                Seccion::Piezas,
                &destacadas[0].id,
                EdicionPedida {
                    destacada: Some(false),
                    ..Default::default()
                },
                m.revision,
            )
            .esperar()
            .unwrap();
        let m = p.guardado().unwrap();
        assert_eq!(m.piezas.len(), 2);
        assert_eq!(m.piezas.iter().filter(|x| x.destacada).count(), 0);
        assert!(p.falso.existe(&destacadas[0].imagen.ruta));
    }
}

#[test]
fn s02_galeria_carpeta_del_tipo_y_reordenar_dentro_de_destacadas() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza_de("A", Tipo::Edits, true)).unwrap();
        p.publicar(pieza_de("B", Tipo::Conceptos, false)).unwrap();
        p.publicar_con(
            pieza_de("C", Tipo::Edits, true),
            borrador("c.png", 5),
            p.revision(),
        )
        .unwrap();
        let m = p.guardado().unwrap();
        assert!(m.piezas[0].imagen.ruta.contains("/piezas/edits/"));
        assert!(m.piezas[1].imagen.ruta.contains("/piezas/conceptos/"));
        let (a, b, c) = (&m.piezas[0], &m.piezas[1], &m.piezas[2]);
        p.galeria
            .ordenar(
                Seccion::Piezas,
                vec![c.id.clone(), b.id.clone(), a.id.clone()],
                m.revision,
            )
            .esperar()
            .unwrap();
        let m = p.guardado().unwrap();
        let mut d: Vec<_> = m.piezas.iter().filter(|x| x.destacada).collect();
        d.sort_by_key(|x| x.orden);
        let titulos: Vec<&str> = d.iter().map(|x| x.titulo.as_str()).collect();
        assert_eq!(titulos, ["C", "A"]);
    }
}

#[test]
fn s03_portada_cada_imagen_a_su_panel_y_sustituye_borrando_y_diciendolo() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(portada(2)).unwrap();
        let m = p.guardado().unwrap();
        assert_eq!(m.portada.len(), 1);
        assert_eq!(
            m.portada[0].orden, 2,
            "el panel 3 (Edits) queda en orden 2 aunque los anteriores estén vacíos"
        );
        let vieja = m.portada[0].imagen.ruta.clone();

        let r = p.publicar(portada(0)).unwrap();
        assert!(r.avisos.is_empty(), "un panel vacío no sustituye nada");

        let r = p
            .publicar_con(portada(2), borrador("otra.png", 11), p.revision())
            .unwrap();
        let m = p.guardado().unwrap();
        let ordenes: Vec<u64> = m.portada.iter().map(|x| x.orden).collect();
        assert_eq!(ordenes, [0, 2]);
        assert_ne!(m.portada[1].imagen.ruta, vieja);
        assert!(
            !p.falso.existe(&vieja),
            "el archivo anterior se borró de ImageKit"
        );
        assert_eq!(r.avisos.len(), 1);
        assert!(
            r.avisos[0].contains(axar_core::archivo_de(&vieja)),
            "el aviso nombra el archivo borrado"
        );
        assert!(r.avisos[0].contains("se borró de ImageKit"));
        assert_eq!(p.imagenes().len(), 2);

        // quitar el panel 1 no mueve el panel 3
        p.galeria
            .borrar(Seccion::Portada, &m.portada[0].id, m.revision)
            .esperar()
            .unwrap();
        let m = p.guardado().unwrap();
        let ordenes: Vec<u64> = m.portada.iter().map(|x| x.orden).collect();
        assert_eq!(ordenes, [2]);
        assert!(validar(&m).is_empty());

        // panel fuera de rango y ordenar la portada se rechazan
        assert_eq!(p.publicar(portada(4)).unwrap_err().estado_http, 400);
        let e = p
            .galeria
            .ordenar(Seccion::Portada, vec![m.portada[0].id.clone()], m.revision)
            .esperar()
            .unwrap_err();
        assert_eq!(e.estado_http, 409);
    }
}

#[test]
fn s04_logo_de_un_integrante_quitarlo_borra_el_archivo_y_lo_dice() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(DatosPublicacion {
            seccion: Some(Seccion::Equipo),
            integrante: Some("integrante-1".into()),
            alt: Some(alt()),
            ..Default::default()
        })
        .unwrap();
        let ruta = p.guardado().unwrap().equipo[0].imagen.clone().unwrap().ruta;
        let r = p
            .galeria
            .quitar_imagen_integrante("integrante-1", p.revision())
            .esperar()
            .unwrap();
        assert!(p.guardado().unwrap().equipo[0].imagen.is_none());
        assert!(!p.falso.existe(&ruta));
        assert!(r.avisos[0].contains(axar_core::archivo_de(&ruta)));
    }
}

#[test]
fn s05_lectura_vieja_del_manifest_no_se_pierde_nada_ni_se_sube_nada_y_lo_dice() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Uno")).unwrap();
        p.publicar(pieza("Dos")).unwrap();
        let base = p.revision();
        assert_eq!(base, 2);

        // ImageKit/CDN devuelve la revisión 1 durante un rato
        p.falso.simular_cache_vieja(MANIFEST, 100, 0, 1);
        let mut d = pieza("Destacada perdida");
        d.destacada = true;
        let e = p.publicar_con(d, borrador("x.png", 2), base).unwrap_err();
        assert_eq!((e.codigo, e.estado_http), (Codigo::Desfasado, 503));
        assert!(e.mensaje.contains("versión anterior"));
        assert!(e.mensaje.contains("Recargar"));
        let m = p.guardado().unwrap();
        assert_eq!(m.revision, 2, "no se escribió encima de lo publicado");
        assert_eq!(m.piezas.len(), 2, "no se perdió ninguna pieza");
        assert_eq!(p.imagenes().len(), 2, "no se subió nada");

        // cuando ImageKit se pone al día, el mismo cambio funciona
        p.falso.simular_cache_vieja(MANIFEST, 0, 0, 1);
        let mut d = pieza("Destacada");
        d.destacada = true;
        p.publicar_con(d, borrador("x.png", 2), base).unwrap();
        assert_eq!(
            p.guardado()
                .unwrap()
                .piezas
                .iter()
                .filter(|x| x.destacada)
                .count(),
            1
        );
    }
}

#[test]
fn s06_lectura_vieja_pasajera_se_reintenta_sola_y_publica() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Uno")).unwrap();
        p.publicar(pieza("Dos")).unwrap();
        p.falso.simular_cache_vieja(MANIFEST, 1, 0, 1); // solo la próxima lectura llega vieja
        let mut d = pieza("Tres");
        d.destacada = true;
        p.publicar(d).unwrap();
        assert_eq!(p.guardado().unwrap().piezas.len(), 3);
    }
}

#[test]
fn s07_lectura_vieja_justo_despues_de_subir_la_imagen_se_retira_y_lo_dice_con_el_nombre() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Uno")).unwrap();
        p.publicar(pieza("Dos")).unwrap();
        p.falso.simular_cache_vieja(MANIFEST, 100, 1, 1); // la primera lectura bien; después, vieja
        let e = p.publicar(pieza("Tres")).unwrap_err();
        assert_eq!(e.estado_http, 503);
        assert!(
            nombra_imagen(&e.mensaje, "tres"),
            "nombra la imagen retirada: {}",
            e.mensaje
        );
        assert!(e.mensaje.contains("se ha retirado de ImageKit"));
        assert!(e.mensaje.contains("borrador sigue aquí"));
        assert_eq!(p.imagenes().len(), 2);
        assert_eq!(p.guardado().unwrap().piezas.len(), 2);
    }
}

#[test]
fn s08_si_alguien_guarda_mientras_se_sube_el_409_dice_que_imagen_se_retiro() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Uno")).unwrap();
        let base = p.revision();
        // otra ventana guarda justo después de que nuestra imagen se suba
        let mut otro = p.guardado().unwrap();
        otro.revision = base + 1;
        p.falso.al_guardar_una_vez(
            |r| r.contains("/piezas/"),
            move |a| {
                a.poner(MANIFEST, otro.a_texto().into_bytes());
            },
        );
        let mut d = pieza("Carrera");
        d.destacada = true;
        let e = p.publicar(d).unwrap_err();
        assert_eq!(e.estado_http, 409);
        assert!(nombra_imagen(&e.mensaje, "carrera"));
        assert!(e.mensaje.contains("se ha retirado de ImageKit"));
        assert!(e.mensaje.contains("borrador sigue aquí"));
        // el estado ya trae la revisión nueva (lo que pinta «Recargar»)
        assert_eq!(p.revision(), base + 1);
    }
}

#[test]
fn s09_si_el_manifest_desaparece_tras_guardarlo_no_se_empieza_uno_vacio_encima() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Uno")).unwrap();
        p.falso.con_archivos(|a| {
            a.quitar(MANIFEST);
        });
        let e = p.galeria.cargar().esperar().unwrap_err();
        assert_eq!(e.estado_http, 503);
        assert!(e.mensaje.contains("no encuentra el índice"));
        let e = p
            .galeria
            .agregar_integrante("Nadie", 1)
            .esperar()
            .unwrap_err();
        assert_eq!(e.estado_http, 503);
        assert!(
            !p.falso.existe(MANIFEST),
            "no se escribió un manifest vacío"
        );
    }
}
