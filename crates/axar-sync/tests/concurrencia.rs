//! [SIMULADA] Pruebas NUEVAS de concurrencia: dos (o más) personas administrando la MISMA
//! galería sobre el ImageKit falso. Las intercalaciones se fuerzan de forma determinista con
//! compuertas (`ImagekitFalso::detener`) en puntos exactos de cada operación: no dependen de
//! la velocidad de la máquina.
#![allow(linker_messages)]

mod comun;
use axar_core::fecha::{Reloj, RelojManual, RelojSistema};
use axar_core::{Manifest, Seccion};
use axar_imagekit::falso::{Compuerta, Fallo, ImagekitFalso, ModoDuplicado, Momento};
use axar_imagekit::Operacion;
use axar_sync::*;
use comun::*;
use std::sync::Arc;
use std::time::Duration;

const MANIFEST: &str = axar_core::RUTA_MANIFEST;
const ESPERA: Duration = Duration::from_secs(10);

/// Capa 3 sola (sin turno), vigilancia manual.
fn config_sin_turno() -> ConfigGaleria {
    let mut c = config(Modo::Multiusuario);
    c.concurrencia.turno.modo = ModoTurno::Desactivado;
    c
}

/// Dos clientes A y B sobre el mismo falso, con la galería ya cargada y una pieza «Z».
struct Dos {
    falso: ImagekitFalso,
    reloj: RelojManual,
    a: Galeria,
    b: Galeria,
}

fn dos(c: ConfigGaleria) -> Dos {
    let reloj = RelojManual::nuevo(INICIO_MS);
    let falso = ImagekitFalso::con_reloj(Arc::new(reloj.clone()));
    let a = otro_cliente(&falso.cliente("A"), &reloj, c.clone(), "Ana");
    let b = otro_cliente(&falso.cliente("B"), &reloj, c, "Beto");
    a.cargar().esperar().unwrap();
    a.publicar(borrador("z.png", 1), pieza("Z"), 0)
        .esperar()
        .unwrap();
    b.cargar().esperar().unwrap();
    Dos { falso, reloj, a, b }
}

fn titulos(m: &Manifest) -> Vec<String> {
    m.piezas.iter().map(|p| p.titulo.clone()).collect()
}

fn en_hilo<T: Send + 'static>(t: Tarea<T>) -> std::thread::JoinHandle<Result<T, ErrorGaleria>> {
    std::thread::spawn(move || t.esperar())
}

fn llega(c: &Compuerta) {
    assert!(
        c.esperar_llegada(ESPERA),
        "la operación no llegó a la compuerta"
    );
}

fn edicion_titulo(t: &str) -> EdicionPedida {
    EdicionPedida {
        titulo: Some(t.into()),
        ..Default::default()
    }
}

#[test]
fn c01_carrera_detectada_en_la_verificacion_se_reaplica_sin_pisar_al_otro() {
    let d = dos(config_sin_turno());
    let base = d.a.manifest().unwrap().revision;
    let z = d.a.manifest().unwrap().piezas[0].id.clone();
    d.b.publicar(borrador("y.png", 2), pieza("Y"), base)
        .esperar()
        .unwrap();
    let base = base + 1;
    d.a.cargar().esperar().unwrap();
    let y = d.b.manifest().unwrap().piezas[1].id.clone();
    // B comprueba y se queda antes de subir; A escribe y se queda antes de verificar
    let gb = d.falso.detener(
        Operacion::Subir,
        Momento::Antes,
        Some("B|/axar-gallery/manifest.json"),
        0,
    );
    let ga = d.falso.detener(
        Operacion::Leer,
        Momento::Antes,
        Some("A|/axar-gallery/manifest.json"),
        1,
    );
    let hb = en_hilo(d.b.editar(
        Seccion::Piezas,
        &y,
        EdicionPedida {
            destacada: Some(true),
            ..Default::default()
        },
        base,
    ));
    llega(&gb);
    let ha = en_hilo(d.a.editar(Seccion::Piezas, &z, edicion_titulo("Z bis"), base));
    llega(&ga);
    gb.soltar(); // B escribe ENCIMA de A (misma revisión, otro contenido)
    hb.join().unwrap().unwrap();
    ga.soltar(); // A relee, ve el pisotón y reaplica su intención
    let r = ha.join().unwrap().unwrap();
    let m = manifest_guardado(&d.falso).unwrap();
    assert_eq!(r.manifest, m);
    assert_eq!(m.revision, base + 2, "revisión siguiente tras reaplicar");
    assert_eq!(m.pieza(&z).unwrap().titulo, "Z bis", "el cambio de A está");
    assert!(
        m.pieza(&y).unwrap().destacada,
        "el cambio de B sigue (no se pisó)"
    );
    assert!(d.a.registro().contiene("cruce detectado"));
    sin_enlaces_rotos(&d.falso);
}

#[test]
fn c02_escritura_ajena_que_llega_tarde_la_vigilancia_la_detecta_y_reaplica() {
    let d = dos(config_sin_turno());
    let base = d.a.manifest().unwrap().revision;
    let z = d.a.manifest().unwrap().piezas[0].id.clone();
    let gb = d.falso.detener(
        Operacion::Subir,
        Momento::Antes,
        Some("B|/axar-gallery/manifest.json"),
        0,
    );
    let hb = en_hilo(d.b.publicar(borrador("b.png", 3), pieza("De Beto"), base));
    llega(&gb);
    // A hace TODO (comprobar, escribir, verificar) mientras B espera con su base vieja
    d.a.editar(Seccion::Piezas, &z, edicion_titulo("Z de Ana"), base)
        .esperar()
        .unwrap();
    gb.soltar();
    hb.join().unwrap().unwrap(); // B pisa a A sin saberlo (comprobó antes)
    let m = manifest_guardado(&d.falso).unwrap();
    assert_eq!(
        m.pieza(&z).unwrap().titulo,
        "Z",
        "el cambio de A está pisado… de momento"
    );
    let avisos = d.a.vigilar().esperar().unwrap();
    assert!(
        avisos.iter().any(|x| x.contains("se ha vuelto a aplicar")),
        "{avisos:?}"
    );
    assert_eq!(d.a.tomar_avisos_tardios(), avisos);
    let m = manifest_guardado(&d.falso).unwrap();
    assert_eq!(m.pieza(&z).unwrap().titulo, "Z de Ana");
    assert!(titulos(&m).contains(&"De Beto".to_string()));
    assert!(
        d.b.vigilar().esperar().unwrap().is_empty(),
        "lo de B sigue ahí"
    );
    sin_enlaces_rotos(&d.falso);
}

#[test]
fn c03_publicacion_pisada_tarde_se_reaplica_y_la_imagen_sigue_enlazada() {
    let d = dos(config_sin_turno());
    let base = d.a.manifest().unwrap().revision;
    let gb = d.falso.detener(
        Operacion::Subir,
        Momento::Antes,
        Some("B|/axar-gallery/manifest.json"),
        0,
    );
    let hb = en_hilo(d.b.borrar(Seccion::Piezas, &d.b.manifest().unwrap().piezas[0].id, base));
    llega(&gb);
    d.a.publicar(borrador("a.png", 4), pieza("De Ana"), base)
        .esperar()
        .unwrap();
    gb.soltar();
    hb.join().unwrap().unwrap();
    assert!(!titulos(&manifest_guardado(&d.falso).unwrap()).contains(&"De Ana".into()));
    d.a.vigilar().esperar().unwrap();
    let m = manifest_guardado(&d.falso).unwrap();
    assert_eq!(
        titulos(&m),
        ["De Ana"],
        "la pieza de Ana vuelve; Z sigue borrada por Beto"
    );
    sin_enlaces_rotos(&d.falso);
}

#[test]
fn c04_el_mismo_campo_cambiado_por_los_dos_no_se_pisa_y_se_avisa() {
    let d = dos(config_sin_turno());
    let base = d.a.manifest().unwrap().revision;
    let z = d.a.manifest().unwrap().piezas[0].id.clone();
    let gb = d.falso.detener(
        Operacion::Subir,
        Momento::Antes,
        Some("B|/axar-gallery/manifest.json"),
        0,
    );
    let ga = d.falso.detener(
        Operacion::Leer,
        Momento::Antes,
        Some("A|/axar-gallery/manifest.json"),
        1,
    );
    let hb = en_hilo(d.b.editar(Seccion::Piezas, &z, edicion_titulo("Título de Beto"), base));
    llega(&gb);
    let ha = en_hilo(d.a.editar(Seccion::Piezas, &z, edicion_titulo("Título de Ana"), base));
    llega(&ga);
    gb.soltar();
    hb.join().unwrap().unwrap();
    ga.soltar();
    let e = ha.join().unwrap().unwrap_err();
    assert_eq!(e.codigo, Codigo::Pisado);
    assert!(e.mensaje.contains("otra persona guardó a la vez"));
    let m = manifest_guardado(&d.falso).unwrap();
    assert_eq!(
        m.pieza(&z).unwrap().titulo,
        "Título de Beto",
        "no se pisa el cambio ajeno"
    );
}

#[test]
fn c05_portada_pisada_sin_poder_reaplicar_la_imagen_queda_suelta_y_se_dice() {
    let d = dos(config_sin_turno());
    let base = d.a.manifest().unwrap().revision;
    let panel0 = |n: &str| DatosPublicacion {
        seccion: Some(Seccion::Portada),
        hueco: Some(0),
        titulo: n.into(),
        alt: Some(alt()),
        ..Default::default()
    };
    let gb = d.falso.detener(
        Operacion::Subir,
        Momento::Antes,
        Some("B|/axar-gallery/manifest.json"),
        0,
    );
    let ga = d.falso.detener(
        Operacion::Leer,
        Momento::Antes,
        Some("A|/axar-gallery/manifest.json"),
        2,
    );
    let hb = en_hilo(d.b.publicar(borrador("b.png", 5), panel0("Panel de Beto"), base));
    llega(&gb);
    let ha = en_hilo(d.a.publicar(borrador("a.png", 6), panel0("Panel de Ana"), base));
    llega(&ga);
    gb.soltar();
    hb.join().unwrap().unwrap();
    ga.soltar();
    let e = ha.join().unwrap().unwrap_err();
    assert_eq!(e.codigo, Codigo::Pisado);
    assert!(
        nombra_imagen(&e.mensaje, "panel-de-ana") && e.mensaje.contains("Archivos sueltos"),
        "{}",
        e.mensaje
    );
    let m = manifest_guardado(&d.falso).unwrap();
    assert_eq!(
        m.portada[0].titulo, "Panel de Beto",
        "no se sustituye la imagen de Beto"
    );
    let sueltos = d.a.listar_sueltos().esperar().unwrap();
    assert_eq!(
        sueltos.len(),
        1,
        "la imagen de Ana no se pierde en silencio"
    );
    assert!(sueltos[0].ruta.contains("panel-de-ana"));
    sin_enlaces_rotos(&d.falso);
}

#[test]
fn c06_respuesta_perdida_y_sin_lectura_es_incierto_y_no_borra_nada() {
    for modo in MODOS {
        let p = panel(modo);
        p.publicar(pieza("Uno")).unwrap();
        let m = p.guardado().unwrap();
        let pz = m.piezas[0].clone();
        p.falso.fallar_proxima_en(
            Operacion::Subir,
            Some("manifest.json"),
            Fallo::PerderRespuesta,
            0,
        );
        p.falso.fallar_proxima_en(
            Operacion::Leer,
            Some("manifest.json"),
            Fallo::SinConexion,
            1,
        );
        let e = p
            .galeria
            .borrar(Seccion::Piezas, &pz.id, m.revision)
            .esperar()
            .unwrap_err();
        assert_eq!(e.codigo, Codigo::Incierto, "{modo:?}");
        assert!(
            p.falso.existe(&pz.imagen.ruta),
            "no se borra un archivo sin confirmar el manifest"
        );
        sin_enlaces_rotos(&p.falso);
        // al recargar se ve que el borrado sí llegó; el archivo queda como suelto, visible
        p.galeria.cargar().esperar().unwrap();
        assert!(p.guardado().unwrap().piezas.is_empty());
        assert_eq!(p.galeria.listar_sueltos().esperar().unwrap().len(), 1);
    }
}

#[test]
fn c07_respuesta_perdida_en_una_edicion_se_confirma_releyendo() {
    let p = panel(Modo::Multiusuario);
    p.publicar(pieza("Uno")).unwrap();
    let m = p.guardado().unwrap();
    p.falso.fallar_proxima_en(
        Operacion::Subir,
        Some("manifest.json"),
        Fallo::PerderRespuesta,
        0,
    );
    let r = p
        .galeria
        .editar(
            Seccion::Piezas,
            &m.piezas[0].id,
            edicion_titulo("Dos"),
            m.revision,
        )
        .esperar()
        .unwrap();
    assert_eq!(r.manifest.piezas[0].titulo, "Dos");
    assert_eq!(
        p.guardado().unwrap().revision,
        m.revision + 1,
        "sin duplicar la escritura"
    );
}

#[test]
fn c08_lectura_vieja_en_la_verificacion_no_provoca_reaplicaciones_falsas() {
    let p = panel(Modo::Multiusuario);
    p.publicar(pieza("Uno")).unwrap();
    p.publicar(pieza("Dos")).unwrap();
    // la comprobación previa y la relectura leen bien; las de verificación llegan viejas
    p.falso.simular_cache_vieja(MANIFEST, 10, 2, 1);
    let r = p.publicar(pieza("Tres")).unwrap();
    assert_eq!(r.manifest.revision, 3);
    let m = p.guardado().unwrap();
    assert_eq!(m.revision, 3);
    assert_eq!(
        titulos(&m),
        ["Uno", "Dos", "Tres"],
        "ni se pierde ni se duplica"
    );
    assert!(!p.galeria.registro().contiene("cruce detectado"));
}

#[test]
fn c09_cola_con_muchas_operaciones_desde_varios_hilos() {
    let p = panel(Modo::Multiusuario);
    let g = p.galeria.clone();
    let hilos: Vec<_> = (0..4)
        .map(|h| {
            let g = g.clone();
            std::thread::spawn(move || {
                for i in 0..10 {
                    loop {
                        let base = g.manifest().unwrap().revision;
                        match g
                            .publicar(
                                borrador("x.png", (h * 10 + i) as u8),
                                pieza(&format!("h{h}-{i}")),
                                base,
                            )
                            .esperar()
                        {
                            Ok(_) => break,
                            Err(e) if e.codigo == Codigo::Conflicto => continue, // otro hilo guardó antes
                            Err(e) => panic!("{e}"),
                        }
                    }
                }
            })
        })
        .collect();
    for h in hilos {
        h.join().unwrap();
    }
    let m = p.guardado().unwrap();
    assert_eq!(m.piezas.len(), 40);
    assert_eq!(m.revision, 40, "una escritura por publicación, en fila");
    let mut ordenes: Vec<u64> = m.piezas.iter().map(|x| x.orden).collect();
    ordenes.sort_unstable();
    assert_eq!(ordenes, (0..40).collect::<Vec<u64>>());
    assert_eq!(
        p.imagenes().len(),
        40,
        "ni una imagen huérfana: las retiradas por conflicto se borraron"
    );
    sin_enlaces_rotos(&p.falso);
}

// ---------------------------------------------------------------------------- turno (capa 2)

fn config_turno_sistema() -> ConfigGaleria {
    let mut c = config(Modo::Multiusuario);
    c.concurrencia.esperas_verificacion = vec![Duration::from_millis(2)];
    c.esperas_lectura = vec![Duration::from_millis(2), Duration::from_millis(2)];
    c.concurrencia.turno.reintento = Duration::from_millis(10);
    c.concurrencia.turno.espera_max = Duration::from_secs(5);
    c.concurrencia.turno.liberar_tras = Duration::from_millis(30);
    c
}

#[test]
fn c10_con_turno_la_segunda_persona_espera_y_no_se_pisa_nada() {
    let falso = ImagekitFalso::nuevo(); // reloj del sistema
    let crear = |n: &str, q: &str| {
        let g = Galeria::iniciar(
            Arc::new(falso.cliente(n)),
            Arc::new(RelojSistema),
            Identidad::nueva(q),
            config_turno_sistema(),
        );
        g.cargar().esperar().unwrap();
        g
    };
    let a = crear("A", "Ana");
    let b = crear("B", "Beto");
    assert!(a.capas().turno && b.capas().turno);
    // A se detiene a mitad de su publicación CON el turno tomado
    let ga = falso.detener(
        Operacion::Subir,
        Momento::Antes,
        Some("A|/axar-gallery/manifest.json"),
        0,
    );
    let ha = en_hilo(a.publicar(borrador("a.png", 1), pieza("De Ana"), 0));
    llega(&ga);
    let hb = en_hilo(b.agregar_integrante("Nueva", 0));
    std::thread::sleep(Duration::from_millis(150));
    assert!(
        manifest_guardado(&falso).is_none(),
        "B no escribió: espera el turno"
    );
    ga.soltar();
    ha.join().unwrap().unwrap();
    // B obtiene el turno cuando A lo suelta, y su base (0) ya es vieja: conflicto explícito
    let e = hb.join().unwrap().unwrap_err();
    assert_eq!(e.codigo, Codigo::Conflicto);
    let r = b
        .agregar_integrante("Nueva", b.manifest().unwrap().revision)
        .esperar()
        .unwrap();
    assert_eq!(r.manifest.piezas.len(), 1, "la pieza de Ana sigue");
    assert_eq!(r.manifest.equipo.len(), 3);
    sin_enlaces_rotos(&falso);
}

#[test]
fn c11_turno_ocupado_se_rinde_con_el_nombre_de_quien_lo_tiene() {
    let mut c = config(Modo::Multiusuario);
    c.concurrencia.turno.espera_max = Duration::from_secs(5);
    let reloj = RelojManual::nuevo(INICIO_MS);
    let falso = ImagekitFalso::con_reloj(Arc::new(reloj.clone()));
    let a = otro_cliente(&falso.cliente("A"), &reloj, c.clone(), "Ana");
    let b = otro_cliente(&falso.cliente("B"), &reloj, c, "Beto");
    a.agregar_integrante("Tercera", 0).esperar().unwrap(); // A se queda el turno (liberar_tras = 1 h)
    let e = b.agregar_integrante("Cuarta", 1).esperar().unwrap_err();
    assert_eq!(e.codigo, Codigo::TurnoOcupado);
    assert!(e.mensaje.starts_with("Ana está guardando"), "{}", e.mensaje);
    a.liberar_turno().esperar().unwrap();
    b.agregar_integrante("Cuarta", 1).esperar().unwrap();
    assert_eq!(manifest_guardado(&falso).unwrap().equipo.len(), 4);
}

fn turno_de(falso: &ImagekitFalso, reloj: &Arc<dyn Reloj>, quien: &str) -> axar_sync::turno::Turno {
    let mut c = ConfigTurno::defecto();
    c.latido = false;
    c.espera_max = Duration::from_secs(5);
    axar_sync::turno::Turno::nuevo(
        Arc::new(falso.cliente(quien)),
        reloj.clone(),
        Identidad::nueva(quien),
        c,
        Registro::nuevo(50, reloj.clone(), quien),
    )
}

fn turno_caducado(falso: &ImagekitFalso) {
    falso.con_archivos(|a| {
        a.poner(
            axar_core::RUTA_TURNO,
            br#"{"propietario":{"id":"x","nombre":"Fantasma"},"token":"viejo","adquirido":"2026-12-15T07:00:00.000Z","latido":"2026-12-15T07:00:00.000Z","caduca":"2026-12-15T07:01:00.000Z"}"#.to_vec(),
        );
    });
}

#[test]
fn c12_turno_caducado_tomado_por_dos_a_la_vez_solo_gana_uno() {
    let reloj = RelojManual::nuevo(INICIO_MS);
    let r: Arc<dyn Reloj> = Arc::new(reloj.clone());
    let falso = ImagekitFalso::con_reloj(r.clone());
    turno_caducado(&falso);
    // los dos ven el turno caducado y llegan a la vez al borrado (por fileId)
    let gc = falso.detener(Operacion::Borrar, Momento::Antes, Some("C|"), 0);
    let gd = falso.detener(Operacion::Borrar, Momento::Antes, Some("D|"), 0);
    let tc = Arc::new(turno_de(&falso, &r, "C"));
    let td = Arc::new(turno_de(&falso, &r, "D"));
    let (c2, d2) = (tc.clone(), td.clone());
    let hc = std::thread::spawn(move || c2.asegurar());
    let hd = std::thread::spawn(move || d2.asegurar());
    llega(&gc);
    llega(&gd);
    gc.soltar();
    gd.soltar();
    let rc = hc.join().unwrap();
    let rd = hd.join().unwrap();
    assert!(
        rc.is_ok() ^ rd.is_ok(),
        "exactamente uno gana: {rc:?} {rd:?}"
    );
    let perdedor = if rc.is_ok() { rd } else { rc };
    assert_eq!(perdedor.unwrap_err().codigo, Codigo::TurnoOcupado);
    assert!(tc.tenido() ^ td.tenido());
    let ganador = if tc.tenido() { &tc } else { &td };
    assert!(ganador.confirmar().is_ok());
    let contenido = falso.texto(axar_core::RUTA_TURNO).unwrap();
    assert!(!contenido.contains("Fantasma"));
}

#[test]
fn c13_almacen_con_rechazo_no_atomico_la_relectura_evita_dos_propietarios() {
    let reloj = RelojManual::nuevo(INICIO_MS);
    let r: Arc<dyn Reloj> = Arc::new(reloj.clone());
    let falso = ImagekitFalso::con_reloj(r.clone());
    falso.modo_duplicado(ModoDuplicado::RechazaNoAtomico);
    let gc = falso.detener(
        Operacion::Subir,
        Momento::EntreComprobarYGuardar,
        Some("C|"),
        0,
    );
    let tc = Arc::new(turno_de(&falso, &r, "C"));
    let td = turno_de(&falso, &r, "D");
    let c2 = tc.clone();
    let hc = std::thread::spawn(move || c2.asegurar());
    llega(&gc); // C comprobó que no existe y aún no guardó
    assert!(td.asegurar().is_ok(), "D crea el turno");
    gc.soltar(); // C guarda ENCIMA (el almacén no rechazó): dos «creadores»
    let rc = hc.join().unwrap();
    // C lee su token (el último guardado): gana C; D lo detecta antes de escribir
    assert!(rc.is_ok());
    assert_eq!(td.confirmar().unwrap_err().codigo, Codigo::TurnoPerdido);
    assert!(tc.confirmar().is_ok());
}

#[test]
fn c14_capacidades_si_el_almacen_sobrescribe_el_turno_se_desactiva_y_se_registra() {
    let reloj = RelojManual::nuevo(INICIO_MS);
    let falso = ImagekitFalso::con_reloj(Arc::new(reloj.clone()));
    falso.modo_duplicado(ModoDuplicado::Sobrescribe);
    let g = otro_cliente(&falso, &reloj, config(Modo::Multiusuario), "Ana");
    g.cargar().esperar().unwrap();
    let capas = g.capas();
    assert!(!capas.turno && capas.verificacion && capas.revision);
    assert!(g.registro().contiene("turno de edición DESACTIVADO"));
    g.publicar(borrador("x.png", 1), pieza("Sin turno"), 0)
        .esperar()
        .unwrap();
    assert!(!falso.existe(axar_core::RUTA_TURNO));
    assert!(
        falso.rutas().iter().all(|r| !r.contains("sonda")),
        "la sonda se borró"
    );
}

#[test]
fn c15_turno_perdido_antes_de_escribir_retira_la_imagen_y_no_escribe() {
    let p = panel(Modo::Multiusuario);
    let base = p.revision();
    // otra app (o una mano) sustituye el turno mientras se sube la imagen
    p.falso.al_guardar_una_vez(
        |r| r.contains("/piezas/"),
        |a| {
            a.poner(
                axar_core::RUTA_TURNO,
                br#"{"propietario":{"id":"y","nombre":"Otra"},"token":"ajeno","adquirido":"2026-12-15T08:00:00.000Z","latido":"2026-12-15T08:00:00.000Z","caduca":"2026-12-15T09:00:00.000Z"}"#.to_vec(),
            );
        },
    );
    let e = p
        .publicar_con(pieza("Tarde"), borrador("t.png", 3), base)
        .unwrap_err();
    assert_eq!(e.codigo, Codigo::TurnoPerdido);
    assert!(nombra_imagen(&e.mensaje, "tarde") && e.mensaje.contains("retirado"));
    assert!(p.imagenes().is_empty());
    assert!(p.guardado().is_none());
}

#[test]
fn c16_turno_latido_renueva_y_se_pierde_si_otro_lo_toma() {
    let reloj = RelojManual::nuevo(INICIO_MS);
    let r: Arc<dyn Reloj> = Arc::new(reloj.clone());
    let falso = ImagekitFalso::con_reloj(r.clone());
    let t = turno_de(&falso, &r, "C");
    t.asegurar().unwrap();
    reloj.avanzar(Duration::from_secs(45));
    assert!(t.vigente(), "45 s < 60 s − margen de 10 s");
    t.asegurar().unwrap(); // quedan 15 s (< 2/3 de 60): renueva
    assert!(t.vigente());
    reloj.avanzar(Duration::from_secs(55));
    assert!(
        !t.vigente(),
        "a menos del margen de caducar ya no se escribe"
    );
    assert_eq!(t.confirmar().unwrap_err().codigo, Codigo::TurnoPerdido);
    t.asegurar().unwrap(); // retira su propio turno caducado y toma uno nuevo sin esperar
    assert!(t.vigente());
    reloj.avanzar(Duration::from_secs(30));
    assert!(t.latir() && t.vigente());
    turno_caducado(&falso); // otro contenido: el turno ya no es nuestro
    assert!(!t.latir());
    assert!(!t.tenido());
}

// ------------------------------------------------- todas las intercalaciones de dos escritores

#[derive(Debug, Clone, Copy)]
enum OpB {
    Publicar,
    Destacar,
    Borrar,
}

/// Puntos de la publicación de A donde se detiene mientras B hace su operación completa.
const PUNTOS: [(&str, Operacion, &str, usize); 5] = [
    (
        "antes de la primera lectura",
        Operacion::Leer,
        "A|/axar-gallery/manifest.json",
        0,
    ),
    (
        "antes de subir la imagen",
        Operacion::Subir,
        "A|/axar-gallery/piezas/",
        0,
    ),
    (
        "antes de releer",
        Operacion::Leer,
        "A|/axar-gallery/manifest.json",
        1,
    ),
    (
        "antes de escribir el manifest",
        Operacion::Subir,
        "A|/axar-gallery/manifest.json",
        0,
    ),
    (
        "antes de verificar",
        Operacion::Leer,
        "A|/axar-gallery/manifest.json",
        2,
    ),
];

fn op_b(b: &Galeria, op: OpB, base: u64, z: &str) -> Tarea<Resultado> {
    match op {
        OpB::Publicar => b.publicar(borrador("b.png", 9), pieza("De Beto"), base),
        OpB::Destacar => b.editar(
            Seccion::Piezas,
            z,
            EdicionPedida {
                destacada: Some(true),
                ..Default::default()
            },
            base,
        ),
        OpB::Borrar => b.borrar(Seccion::Piezas, z, base),
    }
}

/// ¿El efecto de la operación de B está en `m`?
fn efecto_b(m: &Manifest, op: OpB, z: &str) -> bool {
    match op {
        OpB::Publicar => titulos(m).contains(&"De Beto".to_string()),
        OpB::Destacar => m.pieza(z).is_some_and(|p| p.destacada),
        OpB::Borrar => m.pieza(z).is_none(),
    }
}

fn comprobar_invariantes(
    falso: &ImagekitFalso,
    ra: &Result<Resultado, ErrorGaleria>,
    rb: &Result<Resultado, ErrorGaleria>,
    op: OpB,
    z: &str,
    caso: &str,
) {
    sin_enlaces_rotos(falso);
    let m = manifest_guardado(falso).unwrap();
    // A: si dijo que sí, su pieza está; si dijo que no, no está y el error es explícito
    let a_esta = titulos(&m).contains(&"De Ana".to_string());
    match ra {
        Ok(_) => assert!(a_esta, "{caso}: A publicó pero su pieza no está"),
        Err(e) => {
            assert!(
                !a_esta,
                "{caso}: A falló ({:?}) pero su pieza está",
                e.codigo
            );
            assert!(!e.mensaje.is_empty());
        }
    }
    match rb {
        Ok(_) => assert!(
            efecto_b(&m, op, z),
            "{caso}: B dijo que sí pero su cambio no está"
        ),
        Err(e) => assert!(!e.mensaje.is_empty(), "{caso}"),
    }
    // nada se pierde en silencio: cada imagen sin usar la nombra algún error
    let usadas = m.rutas_usadas();
    for img in imagenes(falso) {
        if usadas.contains(&img) {
            continue;
        }
        let nombre = axar_core::archivo_de(&img);
        let dicho = [ra, rb]
            .iter()
            .any(|r| r.as_ref().err().is_some_and(|e| e.mensaje.contains(nombre)));
        assert!(dicho, "{caso}: {img} quedó suelto sin decirlo");
    }
}

#[test]
fn c17_dos_escritores_en_todas_las_intercalaciones_sin_turno() {
    for (nombre, op, filtro, saltar) in PUNTOS {
        for opb in [OpB::Publicar, OpB::Destacar, OpB::Borrar] {
            let caso = format!("sin turno · A se detiene {nombre} · B {opb:?}");
            let d = dos(config_sin_turno());
            let base = d.a.manifest().unwrap().revision;
            let z = d.a.manifest().unwrap().piezas[0].id.clone();
            let g = d.falso.detener(op, Momento::Antes, Some(filtro), saltar);
            let ha = en_hilo(d.a.publicar(borrador("a.png", 8), pieza("De Ana"), base));
            llega(&g);
            let rb = op_b(&d.b, opb, base, &z).esperar();
            g.soltar();
            let ra = ha.join().unwrap();
            for _ in 0..2 {
                d.a.vigilar().esperar().unwrap();
                d.b.vigilar().esperar().unwrap();
            }
            comprobar_invariantes(&d.falso, &ra, &rb, opb, &z, &caso);
            let _ = &d.reloj;
        }
    }
}

#[test]
fn c18_dos_escritores_en_todas_las_intercalaciones_con_turno() {
    for (nombre, op, filtro, saltar) in PUNTOS {
        for opb in [OpB::Publicar, OpB::Destacar, OpB::Borrar] {
            let caso = format!("con turno · A se detiene {nombre} · B {opb:?}");
            let falso = ImagekitFalso::nuevo();
            let crear = |n: &str, q: &str| {
                let g = Galeria::iniciar(
                    Arc::new(falso.cliente(n)),
                    Arc::new(RelojSistema),
                    Identidad::nueva(q),
                    config_turno_sistema(),
                );
                g.cargar().esperar().unwrap();
                g
            };
            let a = crear("A", "Ana");
            let b = crear("B", "Beto");
            a.publicar(borrador("z.png", 1), pieza("Z"), 0)
                .esperar()
                .unwrap();
            b.cargar().esperar().unwrap();
            let base = a.manifest().unwrap().revision;
            let z = a.manifest().unwrap().piezas[0].id.clone();
            let g = falso.detener(op, Momento::Antes, Some(filtro), saltar);
            let ha = en_hilo(a.publicar(borrador("a.png", 8), pieza("De Ana"), base));
            llega(&g);
            let hb = en_hilo(op_b(&b, opb, base, &z));
            std::thread::sleep(Duration::from_millis(60));
            // mientras A tiene el turno, B no puede haber escrito nada
            let m = manifest_guardado(&falso).unwrap();
            assert!(m.revision <= base + 1, "{caso}");
            sin_enlaces_rotos(&falso);
            g.soltar();
            let ra = ha.join().unwrap();
            let rb = hb.join().unwrap();
            assert!(ra.is_ok(), "{caso}: con turno A termina siempre: {ra:?}");
            assert!(
                !a.registro().contiene("cruce detectado")
                    && !b.registro().contiene("cruce detectado"),
                "{caso}: con turno no hay cruces"
            );
            comprobar_invariantes(&falso, &ra, &rb, opb, &z, &caso);
        }
    }
}
