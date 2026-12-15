//! Traducciones entre los tipos del núcleo (`axar-core`, `axar-imaging`, `axar-sync`) y los
//! modelos de vista propios de la interfaz (`axar_ui::modelo`).

use axar_core::{Alt, Manifest, Opcional, Seccion};
use axar_ui::modelo as m;

pub fn tipo_a_vista(t: axar_core::Tipo) -> m::Tipo {
    match t {
        axar_core::Tipo::Arte => m::Tipo::Arte,
        axar_core::Tipo::Conceptos => m::Tipo::Conceptos,
        axar_core::Tipo::Edits => m::Tipo::Edits,
        axar_core::Tipo::Modelos => m::Tipo::Modelos,
    }
}

pub fn tipo_a_nucleo(t: m::Tipo) -> axar_core::Tipo {
    match t {
        m::Tipo::Arte => axar_core::Tipo::Arte,
        m::Tipo::Conceptos => axar_core::Tipo::Conceptos,
        m::Tipo::Edits => axar_core::Tipo::Edits,
        m::Tipo::Modelos => axar_core::Tipo::Modelos,
    }
}

fn alt(a: &Alt) -> m::AltVista {
    m::AltVista {
        es: a.es.clone(),
        en: a.en.clone(),
    }
}

/// Imagen de la vista: el id es la RUTA en ImageKit (estable y única).
fn imagen(i: &axar_core::Imagen) -> m::ImagenVista {
    m::ImagenVista {
        id: i.ruta.clone(),
        ancho: i.ancho as u32,
        alto: i.alto as u32,
        bytes: i.bytes,
    }
}

fn por_orden<T: Clone>(lista: &[T], orden: impl Fn(&T) -> u64) -> Vec<T> {
    let mut v = lista.to_vec();
    v.sort_by_key(|x| orden(x)); // estable, como Array.sort
    v
}

/// Manifest → lo que pinta la vista previa (listas ya ordenadas por `orden`).
pub fn galeria(man: &Manifest, sueltos: &[m::SueltoVista]) -> m::VistaGaleria {
    m::VistaGaleria {
        revision: man.revision,
        piezas: por_orden(&man.piezas, |p| p.orden)
            .iter()
            .map(|p| m::PiezaVista {
                id: p.id.clone(),
                titulo: p.titulo.clone(),
                tipo: tipo_a_vista(p.tipo),
                autor: p.autor.clone(),
                destacada: p.destacada,
                imagen: imagen(&p.imagen),
                alt: alt(&p.alt),
            })
            .collect(),
        portada: man
            .portada
            .iter()
            .map(|p| m::PortadaVista {
                id: p.id.clone(),
                orden: p.orden as usize,
                imagen: imagen(&p.imagen),
                titulo: p.titulo.clone(),
                alt: alt(&p.alt),
            })
            .collect(),
        equipo: por_orden(&man.equipo, |p| p.orden)
            .iter()
            .map(|p| m::IntegranteVista {
                id: p.id.clone(),
                nombre: p.nombre.clone(),
                logo: p.imagen.as_ref().map(imagen),
                alt: match &p.alt {
                    Opcional::Valor(a) => alt(a),
                    _ => m::AltVista::default(),
                },
            })
            .collect(),
        marca: por_orden(&man.marca, |p| p.orden)
            .iter()
            .map(|p| m::LogoVista {
                id: p.id.clone(),
                titulo: p.titulo.clone(),
                imagen: imagen(&p.imagen),
                alt: alt(&p.alt),
            })
            .collect(),
        sueltos: sueltos.to_vec(),
    }
}

/// Rutas de todas las imágenes que se ven.
pub fn rutas(man: &Manifest) -> Vec<String> {
    man.rutas_usadas().into_iter().collect()
}

pub fn suelto(s: &axar_sync::Suelto) -> m::SueltoVista {
    m::SueltoVista {
        file_id: s.file_id.clone(),
        ruta: s.ruta.clone(),
        bytes: s.bytes,
        reciente: s.reciente,
    }
}

/// Nombre legible del formato final.
pub fn nombre_formato(inf: &axar_imaging::Informe) -> String {
    let f = inf.final_.formato.to_uppercase().replace("WEBP", "WebP");
    match inf.decision {
        "webp" | "avif" => match inf.final_.calidad_codec {
            Some(q) => format!("{f} · calidad {q}"),
            None => f,
        },
        "webp-sin-perdida" => "WebP sin pérdida".into(),
        "original-limpio" => format!("{f} original, sin metadatos"),
        _ => format!("{f} original, sin cambios"),
    }
}

fn nombre_candidato(formato: &str) -> String {
    match formato {
        "webp" => "WebP".into(),
        "avif" => "AVIF".into(),
        "webp-sin-perdida" => "WebP sin pérdida".into(),
        otro => otro.to_uppercase(),
    }
}

/// Informe de axar-imaging → informe de la tarjeta del cajón (todo real, nada simulado).
pub fn informe(inf: &axar_imaging::Informe) -> m::InformeCompresion {
    let recodificada = matches!(inf.decision, "webp" | "avif" | "webp-sin-perdida");
    m::InformeCompresion {
        bytes_antes: inf.original.bytes as u64,
        bytes_despues: inf.final_.bytes as u64,
        formato: nombre_formato(inf),
        ancho: inf.final_.ancho,
        alto: inf.final_.alto,
        // si se conservó el original, no hay medida que enseñar
        ssim: if recodificada {
            inf.metricas.ssim
        } else {
            None
        },
        ssim_peor_zona: if recodificada {
            inf.metricas.ssim_peor_zona
        } else {
            None
        },
        psnr: if recodificada {
            inf.metricas.psnr
        } else {
            None
        },
        intentos: inf.candidatos.len() as u32,
        sin_perdida_visible: true,
        veredicto: inf.veredicto.clone(),
        candidatos: inf
            .candidatos
            .iter()
            .map(|c| m::IntentoVista {
                formato: nombre_candidato(c.formato),
                calidad: c.calidad,
                bytes: c.bytes as u64,
                ssim: c.ssim,
                ssim_peor_zona: c.ssim_peor_zona,
                psnr: c.psnr,
                pasa: c.pasa,
            })
            .collect(),
        milisegundos: inf.milisegundos,
    }
}

/// Informe mínimo que necesita la publicación (lo que se guarda en `imagen.calidad`).
pub fn informe_publicacion(inf: &axar_imaging::Informe) -> axar_sync::InformeImagen {
    axar_sync::InformeImagen {
        formato: inf.final_.formato.to_string(),
        ancho: inf.final_.ancho as u64,
        alto: inf.final_.alto as u64,
        decision: inf.decision.to_string(),
        ssim: inf.metricas.ssim,
        psnr: inf.metricas.psnr,
    }
}

/// Sección del núcleo de cada objetivo de la interfaz.
pub fn seccion_de(o: &m::Objetivo) -> Option<(Seccion, &str)> {
    match o {
        m::Objetivo::Pieza(id) => Some((Seccion::Piezas, id)),
        m::Objetivo::Portada(id) => Some((Seccion::Portada, id)),
        m::Objetivo::Integrante(id) => Some((Seccion::Equipo, id)),
        m::Objetivo::Marca(id) => Some((Seccion::Marca, id)),
        m::Objetivo::LogoDe(_) | m::Objetivo::Suelto(_) => None,
    }
}

pub fn seccion_lista(l: m::Lista) -> Seccion {
    match l {
        m::Lista::Piezas => Seccion::Piezas,
        m::Lista::Equipo => Seccion::Equipo,
        m::Lista::Marca => Seccion::Marca,
    }
}

/// Nuevo orden al mover `id` un puesto antes/después DENTRO de `visibles` (lista tal como se
/// ve: solo las destacadas, o solo las del filtro). Se intercambian las dos posiciones en la
/// lista completa: el resto no se mueve. `None` si no hay nada que mover.
pub fn mover(
    completa: &[String],
    id: &str,
    antes: bool,
    visibles: &[String],
) -> Option<Vec<String>> {
    let sub: Vec<&String> = if visibles.is_empty() {
        completa.iter().collect()
    } else {
        completa.iter().filter(|x| visibles.contains(x)).collect()
    };
    let p = sub.iter().position(|x| *x == id)?;
    let vecino = if antes {
        p.checked_sub(1)?
    } else {
        (p + 1 < sub.len()).then_some(p + 1)?
    };
    let (a, b) = (
        completa.iter().position(|x| x == id)?,
        completa.iter().position(|x| x == sub[vecino])?,
    );
    let mut v = completa.to_vec();
    v.swap(a, b);
    Some(v)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn mover_dentro_de_lo_visible() {
        let c = s(&["a", "b", "c", "d", "e"]);
        assert_eq!(
            mover(&c, "c", true, &[]),
            Some(s(&["a", "c", "b", "d", "e"]))
        );
        assert_eq!(mover(&c, "a", true, &[]), None);
        assert_eq!(mover(&c, "e", false, &[]), None);
        // solo b, d y e se ven (p. ej. destacadas): mover d antes → intercambia con b
        assert_eq!(
            mover(&c, "d", true, &s(&["b", "d", "e"])),
            Some(s(&["a", "d", "c", "b", "e"]))
        );
        assert_eq!(
            mover(&c, "d", false, &s(&["b", "d", "e"])),
            Some(s(&["a", "b", "c", "e", "d"]))
        );
        assert_eq!(mover(&c, "x", false, &[]), None);
    }
}
