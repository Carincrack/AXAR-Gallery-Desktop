//! SIMULADO: pruebas del servicio SIN ventana contra el ImageKit FALSO.
//! Orden → axar_sync::Galeria / axar_imaging → Evento, con compresión REAL.

use axar_app::actualizador::SinActualizador;
use axar_app::demo::{self, RelojDemo};
use axar_app::imagenes::FuenteFalsa;
use axar_app::registro_archivo::RegistroArchivo;
use axar_app::servicio::{config_pruebas, Arranque, InfoApp, Servicio};
use axar_core::{Manifest, Secreto};
use axar_imagekit::falso::{Fallo, ImagekitFalso};
use axar_imagekit::{Almacen, Operacion};
use axar_sync::Identidad;
use axar_ui::conectar;
use axar_ui::modelo::*;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Banco {
    con: axar_ui::Conexion,
    falso: ImagekitFalso,
    servicio: Option<Servicio>,
    registro: RegistroArchivo,
    vistos: Vec<Evento>,
}

impl Banco {
    fn nuevo(nombre: &str) -> Banco {
        let reloj = Arc::new(RelojDemo::default());
        let falso = ImagekitFalso::con_reloj(reloj.clone());
        demo::sembrar(&falso, &reloj, None).unwrap();
        let carpeta = axar_app::carpeta_pruebas(nombre);
        let registro = RegistroArchivo::abrir(&carpeta).unwrap();
        let (ui, app) = conectar();
        let info = InfoApp {
            version: "prueba".into(),
            sistema: "prueba".into(),
            renderizador: Arc::new(Mutex::new("ninguno".into())),
            datos: "prueba".into(),
            proveedor: "ninguno".into(),
        };
        let s = Servicio::iniciar(
            Arranque {
                almacen: Arc::new(falso.clone()),
                fuente: Arc::new(FuenteFalsa(falso.clone())),
                identidad: Identidad::nueva("Prueba"),
                config: config_pruebas(),
                demo: true,
                actualizador: Box::new(SinActualizador),
                registro: Some(registro.clone()),
                info,
                despertar: Arc::new(|| {}),
                reintentos: vec![Duration::from_millis(200)],
            },
            app,
        );
        let mut b = Banco {
            con: ui,
            falso,
            servicio: Some(s),
            registro,
            vistos: Vec::new(),
        };
        b.esperar("galería inicial", |e| matches!(e, Evento::Galeria(_)));
        b
    }

    fn enviar(&self, o: Orden) {
        self.con.ordenes.send(o).unwrap();
    }

    /// Espera un evento que cumpla `f` (máx. 60 s) y lo devuelve.
    fn esperar(&mut self, que: &str, f: impl Fn(&Evento) -> bool) -> Evento {
        let fin = Instant::now() + Duration::from_secs(60);
        loop {
            let resto = fin.saturating_duration_since(Instant::now());
            assert!(!resto.is_zero(), "no llegó: {que}");
            if let Ok(e) = self.con.eventos.recv_timeout(resto) {
                self.vistos.push(e.clone());
                if f(&e) {
                    return e;
                }
            }
        }
    }

    fn manifest(&self) -> Manifest {
        Manifest::desde_texto(&self.falso.leer_manifest().unwrap().unwrap()).unwrap()
    }

    fn galeria_tras(&mut self, rev: u64) -> VistaGaleria {
        match self.esperar(
            &format!("galería > {rev}"),
            |e| matches!(e, Evento::Galeria(g) if g.revision > rev),
        ) {
            Evento::Galeria(g) => g,
            _ => unreachable!(),
        }
    }

    fn error(&mut self) -> (String, Option<Orden>) {
        match self.esperar("aviso de error", |e| {
            matches!(
                e,
                Evento::Aviso {
                    gravedad: Gravedad::Error,
                    ..
                }
            )
        }) {
            Evento::Aviso {
                texto, reintentar, ..
            } => (texto, reintentar),
            _ => unreachable!(),
        }
    }

    /// Prepara una foto con la compresión REAL y devuelve (id, informe).
    fn preparar(&mut self, destino: Destino) -> (u64, InformeCompresion) {
        self.enviar(Orden::PrepararArchivos {
            destino,
            rutas: vec![foto()],
        });
        match self.esperar("borrador listo", |e| {
            matches!(
                e,
                Evento::BorradorListo { .. } | Evento::BorradorFallido { .. }
            )
        }) {
            Evento::BorradorListo {
                borrador, informe, ..
            } => (borrador, informe),
            otro => panic!("falló la preparación: {otro:?}"),
        }
    }

    fn cerrar(mut self) {
        let s = self.servicio.take().unwrap();
        drop(self.con);
        assert!(
            s.esperar_fin(Duration::from_secs(10)),
            "el servicio no terminó"
        );
    }
}

/// Una foto real de recursos/muestras o, si no está, una generada (JPEG 1600×1000).
fn foto() -> PathBuf {
    if let Some(c) = demo::carpeta_muestras() {
        return c.join("muestra-09.jpg");
    }
    let p = axar_app::carpeta_pruebas("foto");
    std::fs::create_dir_all(&p).unwrap();
    let f = p.join("foto.jpg");
    std::fs::write(&f, demo::imagen_sintetica(1600, 1000, 3)).unwrap();
    f
}

fn datos(titulo: &str, alt_en: &str) -> DatosBorrador {
    DatosBorrador {
        titulo: titulo.into(),
        autor: "integrante-1".into(),
        tipo: Some(Tipo::Arte),
        destacada: true,
        alt_es: "Montañas con niebla".into(),
        alt_en: alt_en.into(),
    }
}

#[test]
fn flujo_principal_publicar_editar_destacar_ordenar_borrar_recargar() {
    let mut b = Banco::nuevo("flujo");
    let rev0 = b.manifest().revision;
    let n0 = b.manifest().piezas.len();

    // comprimir REAL: hay progreso e informe con candidatos medidos
    let (id, inf) = b.preparar(Destino::Piezas {
        tipo: Tipo::Arte,
        destacada: true,
    });
    assert!(b
        .vistos
        .iter()
        .any(|e| matches!(e, Evento::Progreso { borrador, .. } if *borrador == id)));
    assert!(
        inf.bytes_despues > 0
            && inf.bytes_antes > 0
            && !inf.candidatos.is_empty()
            && !inf.veredicto.is_empty()
    );

    // sin alt en inglés no se sube nada
    b.enviar(Orden::Publicar {
        borrador: id,
        datos: datos("Valle", ""),
    });
    b.esperar("publicación rechazada", |e| {
        matches!(e, Evento::PublicacionFallida { .. })
    });
    assert_eq!(b.manifest().revision, rev0);

    // publicar
    b.enviar(Orden::Publicar {
        borrador: id,
        datos: datos("Valle", "Misty mountains"),
    });
    b.esperar(
        "publicado",
        |e| matches!(e, Evento::Publicado { borrador } if *borrador == id),
    );
    let g = b.galeria_tras(rev0);
    let m = b.manifest();
    assert_eq!(m.piezas.len(), n0 + 1);
    let p = m
        .piezas
        .iter()
        .find(|p| p.titulo == "Valle")
        .unwrap()
        .clone();
    assert!(p.destacada && p.alt.en == "Misty mountains" && b.falso.existe(&p.imagen.ruta));
    assert!(g.piezas.iter().any(|x| x.id == p.id));

    // editar título y alt
    let r = m.revision;
    b.enviar(Orden::Editar {
        objetivo: Objetivo::Pieza(p.id.clone()),
        edicion: Edicion {
            titulo: Some("Valle al amanecer".into()),
            alt: Some(AltVista {
                es: "Valle".into(),
                en: "Valley".into(),
            }),
            ..Default::default()
        },
    });
    b.galeria_tras(r);
    let m = b.manifest();
    let q = m.pieza(&p.id).unwrap();
    assert_eq!(
        (q.titulo.as_str(), q.alt.en.as_str()),
        ("Valle al amanecer", "Valley")
    );

    // destacar (alternar)
    let r = m.revision;
    b.enviar(Orden::CambiarDestacada {
        pieza: p.id.clone(),
    });
    b.galeria_tras(r);
    let m = b.manifest();
    assert!(!m.pieza(&p.id).unwrap().destacada);

    // ordenar: la nueva sube un puesto
    let ids = m.ids_por_orden(axar_core::Seccion::Piezas);
    let pos = ids.iter().position(|x| *x == p.id).unwrap();
    b.enviar(Orden::Mover {
        lista: Lista::Piezas,
        id: p.id.clone(),
        antes: true,
        visibles: vec![],
    });
    b.galeria_tras(m.revision);
    let m = b.manifest();
    assert_eq!(
        m.ids_por_orden(axar_core::Seccion::Piezas)
            .iter()
            .position(|x| *x == p.id)
            .unwrap(),
        pos - 1
    );

    // borrar: sale del manifest y su archivo de ImageKit
    b.enviar(Orden::Borrar(Objetivo::Pieza(p.id.clone())));
    b.galeria_tras(m.revision);
    let m = b.manifest();
    assert!(m.pieza(&p.id).is_none() && !b.falso.existe(&p.imagen.ruta));

    // recargar
    b.enviar(Orden::Recargar);
    b.esperar(
        "recargada",
        |e| matches!(e, Evento::Aviso { texto, .. } if texto.contains("recargada")),
    );
    b.cerrar();
}

#[test]
fn error_persistente_con_reintento_y_red_caida() {
    let mut b = Banco::nuevo("errores");
    let (id, _) = b.preparar(Destino::Piezas {
        tipo: Tipo::Arte,
        destacada: false,
    });
    let rev0 = b.manifest().revision;

    // la subida falla sin red: error que se queda, con «Reintentar» = la misma orden
    for _ in 0..4 {
        b.falso
            .fallar_proxima(Operacion::Subir, Fallo::SinConexion, 0);
    }
    b.enviar(Orden::Publicar {
        borrador: id,
        datos: datos("Reintento", "Retry"),
    });
    b.esperar("fallida", |e| {
        matches!(e, Evento::PublicacionFallida { .. })
    });
    let (_, reintentar) = b.error();
    let orden = reintentar.expect("el error trae Reintentar");
    assert!(matches!(orden, Orden::Publicar { borrador, .. } if borrador == id));
    assert_eq!(b.manifest().revision, rev0);

    // «Reintentar» hasta que vuelve la red (quedan fallos encolados): se publica el MISMO borrador
    let mut publicado = false;
    for _ in 0..5 {
        b.enviar(orden.clone());
        if matches!(
            b.esperar("resultado", |e| matches!(
                e,
                Evento::Publicado { .. } | Evento::PublicacionFallida { .. }
            )),
            Evento::Publicado { .. }
        ) {
            publicado = true;
            break;
        }
    }
    assert!(publicado, "el reintento no llegó a publicar");
    assert!(b.manifest().piezas.iter().any(|p| p.titulo == "Reintento"));

    // lectura sin conexión: la barra lo refleja y se reintenta sola hasta volver
    for _ in 0..3 {
        b.falso
            .fallar_proxima(Operacion::Leer, Fallo::SinConexion, 0);
    }
    b.enviar(Orden::Recargar);
    b.esperar("sin conexión", |e| {
        matches!(e, Evento::Conexion(EstadoConexion::SinConexion { .. }))
    });
    let (_, r) = b.error();
    assert_eq!(r, Some(Orden::Recargar));
    b.esperar("de nuevo en línea", |e| {
        matches!(e, Evento::Conexion(EstadoConexion::EnLinea))
    });
    b.cerrar();
}

#[test]
fn cancelar_compresion_y_descartar() {
    let mut b = Banco::nuevo("cancelar");
    b.enviar(Orden::PrepararArchivos {
        destino: Destino::Marca,
        rutas: vec![foto()],
    });
    let id = match b.esperar("nuevo", |e| matches!(e, Evento::BorradorNuevo { .. })) {
        Evento::BorradorNuevo { borrador, .. } => borrador,
        _ => unreachable!(),
    };
    b.enviar(Orden::CancelarPreparacion { borrador: id });
    b.esperar("cancelado o listo", |e| {
        matches!(
            e,
            Evento::BorradorCancelado { .. } | Evento::BorradorListo { .. }
        )
    });
    // si llegó a terminar antes de cancelar, descartarlo también lo quita
    b.enviar(Orden::Descartar { borrador: id });
    b.enviar(Orden::Publicar {
        borrador: id,
        datos: datos("X", "X"),
    });
    b.esperar("ya no existe", |e| {
        matches!(e, Evento::PublicacionFallida { .. })
    });
    b.cerrar();
}

#[test]
fn portada_equipo_logo_y_marca() {
    let mut b = Banco::nuevo("secciones");
    // portada, hueco 0
    let (id, _) = b.preparar(Destino::Portada { panel: 0 });
    let r = b.manifest().revision;
    b.enviar(Orden::Publicar {
        borrador: id,
        datos: datos("", "Cover"),
    });
    b.galeria_tras(r);
    assert!(b.manifest().portada.iter().any(|p| p.orden == 0));

    // logo del integrante 2
    let (id, _) = b.preparar(Destino::Logo {
        integrante: "integrante-2".into(),
    });
    let r = b.manifest().revision;
    b.enviar(Orden::Publicar {
        borrador: id,
        datos: datos("", "Logo"),
    });
    b.galeria_tras(r);
    assert!(b
        .manifest()
        .integrante("integrante-2")
        .unwrap()
        .imagen
        .is_some());

    // quitar el logo
    let r = b.manifest().revision;
    b.enviar(Orden::Borrar(Objetivo::LogoDe("integrante-2".into())));
    b.galeria_tras(r);
    assert!(b
        .manifest()
        .integrante("integrante-2")
        .unwrap()
        .imagen
        .is_none());

    // añadir integrante
    let r = b.manifest().revision;
    b.enviar(Orden::AnadirIntegrante {
        nombre: "Tercera".into(),
    });
    b.galeria_tras(r);
    assert!(b.manifest().equipo.iter().any(|p| p.nombre == "Tercera"));

    // marca
    let (id, _) = b.preparar(Destino::Marca);
    let r = b.manifest().revision;
    b.enviar(Orden::Publicar {
        borrador: id,
        datos: datos("Logo 2", "Logo 2"),
    });
    b.galeria_tras(r);
    assert_eq!(b.manifest().marca.len(), 2);
    b.cerrar();
}

#[test]
fn la_clave_de_prueba_nunca_aparece_en_el_registro() {
    let mut b = Banco::nuevo("secreto");
    let clave = Secreto::from("sk_prueba_NO_REAL");
    b.registro.ocultar(&clave);
    // la clave llega por un error (p. ej. un mensaje del servidor que la repite)
    b.registro
        .error(&format!("respuesta rara: {}", clave.exponer()));
    b.enviar(Orden::CopiarDiagnostico);
    let d = match b.esperar("diagnóstico", |e| matches!(e, Evento::Diagnostico(_))) {
        Evento::Diagnostico(d) => d,
        _ => unreachable!(),
    };
    let registro = b.registro.clone();
    b.cerrar();
    let mut todo = d;
    for f in registro.archivos() {
        todo.push_str(&std::fs::read_to_string(f).unwrap_or_default());
    }
    assert!(todo.contains("respuesta rara"), "se registró la línea");
    assert!(!todo.contains("sk_prueba_NO_REAL"), "la clave apareció");
}
