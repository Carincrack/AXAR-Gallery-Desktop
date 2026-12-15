//! Geometría pura: lienzo virtual, paralelogramos (`clip-path`), `object-fit: cover`,
//! reparto `flex` de los paneles y filas justificadas del muro. Sin egui salvo los tipos
//! `Pos2`/`Rect`, para poder probarla sin ventana.

use eframe::egui::{pos2, vec2, Color32, Mesh, Pos2, Rect, Shape, TextureId};

// ------------------------------------------------------------------------------------
// Lienzo virtual
// ------------------------------------------------------------------------------------

/// Ancho virtual de la vista previa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ancho {
    Pc,
    Telefono,
}

impl Ancho {
    pub fn unidades(self) -> f32 {
        match self {
            Ancho::Pc => 1440.0,
            Ancho::Telefono => 390.0,
        }
    }
}

/// Escala del lienzo: cuántos puntos de pantalla mide una unidad virtual.
/// Igual que el panel web: se reduce para que quepa, nunca se amplía.
pub fn escala_lienzo(disponible: f32, ancho: Ancho) -> f32 {
    (disponible / ancho.unidades()).clamp(0.05, 1.0)
}

/// Equivalente de `cqw`: porcentaje del ancho del lienzo, en unidades virtuales.
pub fn cqw(ancho: Ancho, porcentaje: f32) -> f32 {
    ancho.unidades() * porcentaje / 100.0
}

/// `clamp(min, valor, max)` de CSS.
pub fn clamp_css(min: f32, valor: f32, max: f32) -> f32 {
    valor.max(min).min(max)
}

/// `--margen: clamp(16px, 3.2cqw, 56px)` del lienzo.
pub fn margen_lienzo(ancho: Ancho) -> f32 {
    clamp_css(16.0, cqw(ancho, 3.2), 56.0)
}

// ------------------------------------------------------------------------------------
// Paralelogramos
// ------------------------------------------------------------------------------------

/// `polygon(c 0, 100% 0, calc(100% - c) 100%, 0 100%)`: el corte de la marca, inclinado
/// hacia la derecha. Orden: arriba-izq, arriba-der, abajo-der, abajo-izq (sentido horario).
pub fn paralelogramo(r: Rect, corte: f32) -> [Pos2; 4] {
    let c = corte.min(r.width() * 0.5).max(0.0);
    [
        pos2(r.left() + c, r.top()),
        pos2(r.right(), r.top()),
        pos2(r.right() - c, r.bottom()),
        pos2(r.left(), r.bottom()),
    ]
}

/// Variante vertical del teléfono: `polygon(0 s, 100% 0, 100% calc(100% - s), 0 100%)`.
pub fn paralelogramo_vertical(r: Rect, corte: f32) -> [Pos2; 4] {
    let c = corte.min(r.height() * 0.5).max(0.0);
    [
        pos2(r.left(), r.top() + c),
        pos2(r.right(), r.top()),
        pos2(r.right(), r.bottom() - c),
        pos2(r.left(), r.bottom()),
    ]
}

/// Polígono por porcentajes (como `polygon(18% 0, 100% 0, 82% 100%, 0 100%)`).
pub fn poligono_pct(r: Rect, puntos: &[(f32, f32)]) -> Vec<Pos2> {
    puntos
        .iter()
        .map(|&(x, y)| pos2(r.left() + r.width() * x, r.top() + r.height() * y))
        .collect()
}

/// ¿Está `p` dentro del polígono convexo (en sentido horario o antihorario)?
pub fn dentro_convexo(poli: &[Pos2], p: Pos2) -> bool {
    let n = poli.len();
    if n < 3 {
        return false;
    }
    let mut signo = 0.0f32;
    for i in 0..n {
        let a = poli[i];
        let b = poli[(i + 1) % n];
        let cruz = (b - a).x * (p - a).y - (b - a).y * (p - a).x;
        if cruz.abs() < 1e-6 {
            continue;
        }
        if signo == 0.0 {
            signo = cruz.signum();
        } else if cruz.signum() != signo {
            return false;
        }
    }
    true
}

/// Recorta el segmento `a-b` al polígono convexo (Cyrus-Beck). `None` si queda fuera.
pub fn recortar_segmento(poli: &[Pos2], a: Pos2, b: Pos2) -> Option<(Pos2, Pos2)> {
    let n = poli.len();
    // centroide para orientar las normales hacia dentro
    let c = poli.iter().fold(vec2(0.0, 0.0), |s, p| s + p.to_vec2()) / n as f32;
    let d = b - a;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for i in 0..n {
        let p = poli[i];
        let q = poli[(i + 1) % n];
        let e = q - p;
        let mut nrm = vec2(-e.y, e.x);
        if nrm.dot(c.to_pos2() - p) < 0.0 {
            nrm = -nrm;
        }
        let num = nrm.dot(a - p);
        let den = nrm.dot(d);
        if den.abs() < 1e-9 {
            if num < 0.0 {
                return None;
            }
        } else {
            let t = -num / den;
            if den > 0.0 {
                t0 = t0.max(t);
            } else {
                t1 = t1.min(t);
            }
            if t0 > t1 {
                return None;
            }
        }
    }
    Some((a + d * t0, a + d * t1))
}

/// Rayas de `repeating-linear-gradient(-62deg, transparent 0 14px, color 14px 15px)` dentro
/// de un polígono convexo: líneas de `grosor` cada `paso` unidades.
pub fn rayas(poli: &[Pos2], paso: f32, grosor: f32, color: Color32) -> Vec<Shape> {
    if poli.is_empty() || paso <= 0.0 {
        return Vec::new();
    }
    // dirección de las rayas: perpendicular al eje del degradado (-62° en CSS)
    let ang = (-62.0f32 + 90.0).to_radians();
    let dir = vec2(ang.sin(), -ang.cos()); // CSS: 0deg = hacia arriba, sentido horario
    let nrm = vec2(-dir.y, dir.x);
    let mut caja = Rect::NOTHING;
    for p in poli {
        caja.extend_with(*p);
    }
    let centro = caja.center();
    let radio = caja.size().length();
    let mut s = -radio;
    let mut out = Vec::new();
    while s <= radio {
        let o = centro + nrm * s;
        if let Some((a, b)) = recortar_segmento(poli, o - dir * radio, o + dir * radio) {
            out.push(Shape::line_segment([a, b], (grosor, color)));
        }
        s += paso;
    }
    out
}

// ------------------------------------------------------------------------------------
// Imágenes
// ------------------------------------------------------------------------------------

/// Coordenadas de textura de `object-fit: cover` con `object-position` (0..1, 0..1).
pub fn uv_cover(caja: Vec2Like, imagen: Vec2Like, posicion: (f32, f32)) -> Rect {
    let (cw, ch) = caja;
    let (iw, ih) = imagen;
    if cw <= 0.0 || ch <= 0.0 || iw <= 0.0 || ih <= 0.0 {
        return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    }
    let rc = cw / ch;
    let ri = iw / ih;
    if ri > rc {
        // imagen más ancha: se recorta a los lados
        let uw = rc / ri;
        let u0 = (1.0 - uw) * posicion.0;
        Rect::from_min_max(pos2(u0, 0.0), pos2(u0 + uw, 1.0))
    } else {
        let vh = ri / rc;
        let v0 = (1.0 - vh) * posicion.1;
        Rect::from_min_max(pos2(0.0, v0), pos2(1.0, v0 + vh))
    }
}

/// `object-fit: contain`: rectángulo que ocupa la imagen dentro de la caja.
pub fn rect_contain(caja: Rect, imagen: Vec2Like) -> Rect {
    let (iw, ih) = imagen;
    if iw <= 0.0 || ih <= 0.0 {
        return caja;
    }
    let s = (caja.width() / iw).min(caja.height() / ih);
    Rect::from_center_size(caja.center(), vec2(iw * s, ih * s))
}

pub type Vec2Like = (f32, f32);

/// Desplaza los vértices de un polígono convexo hacia fuera (`d` > 0) o hacia dentro (`d` < 0)
/// por la bisectriz, para el borde suavizado.
fn inflar_convexo(poli: &[Pos2], d: f32) -> Vec<Pos2> {
    let n = poli.len();
    let c = poli.iter().fold(vec2(0.0, 0.0), |s, p| s + p.to_vec2()) / n as f32;
    (0..n)
        .map(|i| {
            let prev = poli[(i + n - 1) % n];
            let p = poli[i];
            let next = poli[(i + 1) % n];
            let mut n1 = (p - prev).normalized().rot90();
            let mut n2 = (next - p).normalized().rot90();
            if n1.dot(p - c.to_pos2()) < 0.0 {
                n1 = -n1;
            }
            if n2.dot(p - c.to_pos2()) < 0.0 {
                n2 = -n2;
            }
            let bis = (n1 + n2).normalized();
            let cos = bis.dot(n1).max(0.2);
            p + bis * (d / cos)
        })
        .collect()
}

/// Malla de un polígono convexo con textura (o color liso si `textura` es `None`) y borde
/// suavizado de `suavizado` puntos (≈1 píxel físico). Las coordenadas de textura se
/// interpolan con `uv_de`: así el recorte es exacto, como `clip-path`.
pub fn malla_convexa(
    poli: &[Pos2],
    textura: Option<TextureId>,
    uv_de: impl Fn(Pos2) -> Pos2,
    color: impl Fn(Pos2) -> Color32,
    suavizado: f32,
) -> Mesh {
    let mut m = match textura {
        Some(t) => Mesh::with_texture(t),
        None => Mesh::default(),
    };
    let n = poli.len() as u32;
    if n < 3 {
        return m;
    }
    let dentro = inflar_convexo(poli, -suavizado * 0.5);
    let fuera = inflar_convexo(poli, suavizado * 0.5);
    let uv_blanco = eframe::egui::epaint::WHITE_UV;
    let uv = |p: Pos2| {
        if textura.is_some() {
            uv_de(p)
        } else {
            uv_blanco
        }
    };
    // vértices a mano: `colored_vertex` exige una malla SIN textura (debug_assert de epaint)
    use eframe::egui::epaint::Vertex;
    for p in &dentro {
        m.vertices.push(Vertex { pos: *p, uv: uv(*p), color: color(*p) });
    }
    for p in &fuera {
        m.vertices.push(Vertex { pos: *p, uv: uv(*p), color: Color32::TRANSPARENT });
    }
    for i in 1..n - 1 {
        m.add_triangle(0, i, i + 1);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.add_triangle(i, j, n + i);
        m.add_triangle(j, n + j, n + i);
    }
    m
}

/// Recorta un polígono convexo a la franja `a ≤ coord ≤ b` (coord = y si `vertical`, x si no).
/// Sutherland-Hodgman con dos semiplanos. Sirve para los degradados `::after` (de 45 % a
/// 100 % del alto, o de 0 a 60 % del ancho en el teléfono).
pub fn recortar_franja(poli: &[Pos2], vertical: bool, a: f32, b: f32) -> Vec<Pos2> {
    let coord = |p: Pos2| if vertical { p.y } else { p.x };
    let cortar = |entrada: Vec<Pos2>, limite: f32, mayor: bool| -> Vec<Pos2> {
        let dentro = |p: Pos2| {
            if mayor {
                coord(p) >= limite
            } else {
                coord(p) <= limite
            }
        };
        let mut out = Vec::new();
        let n = entrada.len();
        for i in 0..n {
            let p = entrada[i];
            let q = entrada[(i + 1) % n];
            let (dp, dq) = (dentro(p), dentro(q));
            if dp {
                out.push(p);
            }
            if dp != dq {
                let t = (limite - coord(p)) / (coord(q) - coord(p));
                out.push(p + (q - p) * t);
            }
        }
        out
    };
    let r = cortar(poli.to_vec(), a, true);
    if r.len() < 3 {
        return Vec::new();
    }
    cortar(r, b, false)
}

// ------------------------------------------------------------------------------------
// Flex
// ------------------------------------------------------------------------------------

/// Paneles de la portada: `flex: <grow> 1 0` con `li + li { margin-left: 10px - s }`.
/// Devuelve (inicio, ancho) de cada panel a lo largo del eje principal.
pub fn reparto_paneles(total: f32, crecimientos: &[f32], solape: f32) -> Vec<(f32, f32)> {
    let n = crecimientos.len();
    if n == 0 {
        return Vec::new();
    }
    let suma: f32 = crecimientos.iter().sum();
    // los márgenes negativos (10 - s) hacen que los paneles se monten: hay más espacio que repartir
    let libre = total - (n as f32 - 1.0) * solape;
    let mut x = 0.0;
    let mut out = Vec::with_capacity(n);
    for (i, g) in crecimientos.iter().enumerate() {
        if i > 0 {
            x += solape;
        }
        let w = libre * g / suma;
        out.push((x, w));
        x += w;
    }
    out
}

/// Una pieza del muro: `flex: calc(r * 100) 1 calc(r * alto)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemFila {
    pub base: f32,
    pub crecer: f32,
}

/// Posición calculada de una pieza (en unidades del contenedor).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colocado {
    pub fila: usize,
    pub x: f32,
    pub ancho: f32,
}

/// Filas justificadas del muro, idénticas a `display: flex; flex-wrap: wrap` con el
/// pseudoelemento `::after { flex-grow: 100000 }` (que se come el hueco de la última fila
/// para que no se estire). `gap_x` es el `column-gap`.
pub fn filas_justificadas(items: &[ItemFila], ancho: f32, gap_x: f32) -> Vec<Colocado> {
    // el ::after es un item más de base 0 al final
    let mut todos: Vec<ItemFila> = items.to_vec();
    todos.push(ItemFila {
        base: 0.0,
        crecer: 100_000.0,
    });
    let mut lineas: Vec<Vec<usize>> = Vec::new();
    let mut actual: Vec<usize> = Vec::new();
    let mut usado = 0.0;
    for (i, it) in todos.iter().enumerate() {
        // con min-width: 0 el tamaño hipotético es la base
        let extra = if actual.is_empty() {
            it.base
        } else {
            gap_x + it.base
        };
        if !actual.is_empty() && usado + extra > ancho + 0.01 {
            lineas.push(std::mem::take(&mut actual));
            usado = 0.0;
            actual.push(i);
            usado += it.base;
        } else {
            actual.push(i);
            usado += extra;
        }
    }
    if !actual.is_empty() {
        lineas.push(actual);
    }
    let mut out = vec![
        Colocado {
            fila: 0,
            x: 0.0,
            ancho: 0.0
        };
        items.len()
    ];
    for (f, linea) in lineas.iter().enumerate() {
        let bases: f32 = linea.iter().map(|&i| todos[i].base).sum();
        let gaps = gap_x * (linea.len() as f32 - 1.0);
        let libre = ancho - bases - gaps;
        let mut anchos: Vec<f32> = linea.iter().map(|&i| todos[i].base).collect();
        if libre >= 0.0 {
            let suma: f32 = linea.iter().map(|&i| todos[i].crecer).sum();
            for (k, &i) in linea.iter().enumerate() {
                anchos[k] += libre * todos[i].crecer / suma;
            }
        } else {
            // flex-shrink: 1, ponderado por la base
            let suma: f32 = bases.max(1e-6);
            for (k, &i) in linea.iter().enumerate() {
                anchos[k] = (todos[i].base + libre * todos[i].base / suma).max(0.0);
            }
        }
        let mut x = 0.0;
        for (k, &i) in linea.iter().enumerate() {
            if i < items.len() {
                out[i] = Colocado {
                    fila: f,
                    x,
                    ancho: anchos[k],
                };
            }
            x += anchos[k] + gap_x;
        }
    }
    out
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// En debug, epaint comprueba que no se añadan vértices de color a una malla con
    /// textura (pánico visto al abrir la Portada). Con y sin textura debe funcionar.
    #[test]
    fn malla_convexa_con_textura_no_dispara_el_assert_de_epaint() {
        let poli = [Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(8.0, 10.0), Pos2::new(-2.0, 10.0)];
        let t = TextureId::User(7);
        let m = malla_convexa(&poli, Some(t), |p| Pos2::new(p.x / 10.0, p.y / 10.0), |_| Color32::WHITE, 1.0);
        assert_eq!(m.texture_id, t);
        assert_eq!(m.vertices.len(), 8);
        assert_eq!(m.indices.len(), (2 + 8) * 3);
        assert!(m.is_valid());
        let m = malla_convexa(&poli, None, |p| p, |_| Color32::RED, 1.0);
        assert!(m.is_valid() && m.texture_id == TextureId::default());
    }

    #[test]
    fn escala_del_lienzo_reduce_y_no_amplia() {
        assert_eq!(escala_lienzo(1440.0, Ancho::Pc), 1.0);
        assert_eq!(escala_lienzo(3000.0, Ancho::Pc), 1.0);
        assert!((escala_lienzo(1339.2, Ancho::Pc) - 0.93).abs() < 1e-4);
        assert_eq!(escala_lienzo(800.0, Ancho::Telefono), 1.0);
        assert!((margen_lienzo(Ancho::Pc) - 46.08).abs() < 1e-3);
        assert_eq!(margen_lienzo(Ancho::Telefono), 16.0);
        assert!((cqw(Ancho::Pc, 13.5) - 194.4).abs() < 1e-3);
    }

    #[test]
    fn paralelogramo_exacto_de_la_marca() {
        let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(100.0, 40.0));
        let p = paralelogramo(r, 13.0);
        assert_eq!(
            p,
            [
                pos2(23.0, 20.0),
                pos2(110.0, 20.0),
                pos2(97.0, 60.0),
                pos2(10.0, 60.0)
            ]
        );
        // lados inclinados paralelos
        let a = p[3] - p[0];
        let b = p[2] - p[1];
        assert!((a.x - b.x).abs() < 1e-5 && (a.y - b.y).abs() < 1e-5);
        assert!(dentro_convexo(&p, pos2(60.0, 40.0)));
        assert!(
            !dentro_convexo(&p, pos2(12.0, 21.0)),
            "la esquina recortada queda fuera"
        );
        assert!(!dentro_convexo(&p, pos2(108.0, 59.0)));
        let v = paralelogramo_vertical(r, 5.0);
        assert_eq!(v[0], pos2(10.0, 25.0));
        assert_eq!(v[2], pos2(110.0, 55.0));
    }

    #[test]
    fn recorte_de_segmentos() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0));
        let p = paralelogramo(r, 0.0);
        let (a, b) = recortar_segmento(&p, pos2(-5.0, 5.0), pos2(15.0, 5.0)).unwrap();
        assert!((a.x - 0.0).abs() < 1e-4 && (b.x - 10.0).abs() < 1e-4);
        assert!(recortar_segmento(&p, pos2(-5.0, 20.0), pos2(15.0, 20.0)).is_none());
    }

    #[test]
    fn franja_del_degradado() {
        let r = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
        let p = paralelogramo(r, 20.0);
        let f = recortar_franja(&p, true, 45.0, 100.0);
        assert_eq!(f.len(), 4);
        assert!(f.iter().all(|q| q.y >= 45.0 - 1e-4));
        // en y = 45 el borde izquierdo está en x = 20 - 20·0,45 = 11
        assert!(f
            .iter()
            .any(|q| (q.y - 45.0).abs() < 1e-4 && (q.x - 11.0).abs() < 1e-3));
        assert!(recortar_franja(&p, false, 200.0, 300.0).is_empty());
    }

    #[test]
    fn object_fit_cover() {
        // imagen 2:1 en caja cuadrada: se ve la mitad central
        let uv = uv_cover((100.0, 100.0), (200.0, 100.0), (0.5, 0.5));
        assert!((uv.min.x - 0.25).abs() < 1e-5 && (uv.max.x - 0.75).abs() < 1e-5);
        assert_eq!((uv.min.y, uv.max.y), (0.0, 1.0));
        // object-position 50% 22% en una imagen alta
        let uv = uv_cover((200.0, 100.0), (100.0, 100.0), (0.5, 0.22));
        assert!((uv.height() - 0.5).abs() < 1e-5 && (uv.min.y - 0.11).abs() < 1e-5);
    }

    #[test]
    fn reparto_de_los_paneles_con_solape() {
        // 4 paneles, el activo crece 3,4; s = 121.3 → margen 10 - s
        let solape = 10.0 - 121.3;
        let r = reparto_paneles(1348.0, &[3.4, 1.0, 1.0, 1.0], solape);
        let fin = r.last().map(|(x, w)| x + w).unwrap();
        assert!(
            (fin - 1348.0).abs() < 1e-3,
            "el último panel termina en el borde: {fin}"
        );
        assert!((r[0].1 / r[1].1 - 3.4).abs() < 1e-4);
        // cada panel empieza (s - 10) antes de que termine el anterior
        assert!((r[1].0 - (r[0].0 + r[0].1 + solape)).abs() < 1e-3);
    }

    #[test]
    fn filas_justificadas_como_flexbox() {
        let alto = 345.6;
        let gap = 14.0;
        let ancho = 1347.84;
        let r = [1.6, 1.5, 0.75, 1.2];
        let items: Vec<ItemFila> = r
            .iter()
            .map(|&r| ItemFila {
                base: r * alto,
                crecer: r * 100.0,
            })
            .collect();
        let c = filas_justificadas(&items, ancho, gap);
        // 1.6*345.6 + 1.5*345.6 = 1071 + gap < 1347; + 0.75*345.6 = 1345 + 2 gaps > 1347 → salta
        assert_eq!(c[0].fila, 0);
        assert_eq!(c[1].fila, 0);
        assert_eq!(c[2].fila, 1);
        // la primera fila se justifica al ancho completo (el ::after salta a la última)
        let fin = c[1].x + c[1].ancho;
        assert!((fin - ancho).abs() < 0.05, "fin = {fin}");
        // misma altura en la fila: ancho/r constante
        assert!((c[0].ancho / 1.6 - c[1].ancho / 1.5).abs() < 1e-2);
        // la última fila NO se estira: el ::after se come casi todo el hueco
        assert!((c[2].ancho - 0.75 * alto).abs() < 1.0);
        // nada se sale del contenedor
        for x in &c {
            assert!(x.x + x.ancho <= ancho + 0.05);
        }
    }

    #[test]
    fn telefono_una_pieza_por_fila() {
        let items = [
            ItemFila {
                base: 1.6 * 220.0,
                crecer: 160.0,
            },
            ItemFila {
                base: 1.5 * 220.0,
                crecer: 150.0,
            },
        ];
        let c = filas_justificadas(&items, 358.0, 14.0);
        assert_eq!(c[0].fila, 0);
        assert_eq!(c[1].fila, 1);
    }
}
