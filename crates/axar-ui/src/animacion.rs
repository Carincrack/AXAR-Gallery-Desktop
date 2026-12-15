//! Animación: las mismas curvas que el CSS y un animador que solo pide repintar
//! mientras alguna transición está en marcha (en reposo, la CPU queda a cero).

use std::collections::HashMap;

use eframe::egui::Id;

/// `cubic-bezier(x1, y1, x2, y2)` de CSS.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Curva {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

impl Curva {
    pub const fn nueva(x1: f32, y1: f32, x2: f32, y2: f32) -> Self {
        Self { x1, y1, x2, y2 }
    }
    /// Curva de la marca: paneles de la portada (`cubic-bezier(0.7, 0, 0.2, 1)`).
    pub const AXAR: Curva = Curva::nueva(0.7, 0.0, 0.2, 1.0);
    /// `ease` (la curva por defecto de `transition`).
    pub const EASE: Curva = Curva::nueva(0.25, 0.1, 0.25, 1.0);
    pub const EASE_IN_OUT: Curva = Curva::nueva(0.42, 0.0, 0.58, 1.0);
    pub const LINEAL: Curva = Curva::nueva(0.0, 0.0, 1.0, 1.0);

    fn bez(a1: f32, a2: f32, t: f32) -> f32 {
        // B(t) con P0 = 0 y P3 = 1
        let u = 1.0 - t;
        3.0 * u * u * t * a1 + 3.0 * u * t * t * a2 + t * t * t
    }
    fn bez_deriv(a1: f32, a2: f32, t: f32) -> f32 {
        let u = 1.0 - t;
        3.0 * u * u * a1 + 6.0 * u * t * (a2 - a1) + 3.0 * t * t * (1.0 - a2)
    }

    /// Progreso visual (y) para un progreso de tiempo `x` en [0, 1], como hacen los navegadores:
    /// Newton-Raphson y, si no converge, bisección.
    pub fn valor(&self, x: f32) -> f32 {
        if x <= 0.0 {
            return 0.0;
        }
        if x >= 1.0 {
            return 1.0;
        }
        let mut t = x;
        for _ in 0..8 {
            let err = Self::bez(self.x1, self.x2, t) - x;
            if err.abs() < 1e-6 {
                return Self::bez(self.y1, self.y2, t);
            }
            let d = Self::bez_deriv(self.x1, self.x2, t);
            if d.abs() < 1e-6 {
                break;
            }
            t -= err / d;
        }
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        t = x;
        for _ in 0..40 {
            let v = Self::bez(self.x1, self.x2, t);
            if (v - x).abs() < 1e-6 {
                break;
            }
            if v < x {
                lo = t;
            } else {
                hi = t;
            }
            t = 0.5 * (lo + hi);
        }
        Self::bez(self.y1, self.y2, t)
    }
}

/// Una transición de `desde` a `hasta` que empieza en `inicio` (segundos del reloj de egui).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transicion {
    pub desde: f32,
    pub hasta: f32,
    pub inicio: f64,
    pub duracion: f32,
    pub retardo: f32,
    pub curva: Curva,
}

impl Transicion {
    pub fn valor_en(&self, ahora: f64) -> f32 {
        let t = ((ahora - self.inicio) as f32 - self.retardo).max(0.0);
        if self.duracion <= 0.0 {
            return self.hasta;
        }
        let x = (t / self.duracion).clamp(0.0, 1.0);
        self.desde + (self.hasta - self.desde) * self.curva.valor(x)
    }
    pub fn terminada(&self, ahora: f64) -> bool {
        (ahora - self.inicio) as f32 >= self.retardo + self.duracion
    }
}

/// Guarda las transiciones en curso. Cada fotograma se pregunta «¿qué valor tiene X, que
/// quiere llegar a Y?»; si Y cambió, arranca una transición desde el valor actual
/// (como hace CSS cuando cambia una propiedad a mitad de transición).
#[derive(Default)]
pub struct Animador {
    estado: HashMap<Id, Transicion>,
    /// Hay al menos una transición sin terminar en este fotograma: hay que repintar.
    pub en_marcha: bool,
    /// «Reducir animaciones» de Windows: todo cambia al instante.
    pub reducir: bool,
    pub ahora: f64,
}

impl Animador {
    /// Llamar al principio de cada fotograma.
    pub fn empezar(&mut self, ahora: f64) {
        self.ahora = ahora;
        self.en_marcha = false;
    }

    pub fn valor(&mut self, id: Id, objetivo: f32, (duracion, curva): (f32, Curva)) -> f32 {
        self.valor_con_retardo(id, objetivo, (duracion, curva), 0.0)
    }

    /// Igual que [`Self::valor`], con `transition-delay`.
    pub fn valor_con_retardo(
        &mut self,
        id: Id,
        objetivo: f32,
        (duracion, curva): (f32, Curva),
        retardo: f32,
    ) -> f32 {
        let ahora = self.ahora;
        let reducir = self.reducir;
        let tr = self.estado.entry(id).or_insert(Transicion {
            desde: objetivo,
            hasta: objetivo,
            inicio: ahora,
            duracion: 0.0,
            retardo: 0.0,
            curva,
        });
        if tr.hasta != objetivo {
            let actual = tr.valor_en(ahora);
            *tr = Transicion {
                desde: actual,
                hasta: objetivo,
                inicio: ahora,
                duracion: if reducir { 0.0 } else { duracion },
                retardo: if reducir { 0.0 } else { retardo },
                curva,
            };
        }
        let v = tr.valor_en(ahora);
        if !tr.terminada(ahora) {
            self.en_marcha = true;
        }
        v
    }

    /// Animación cíclica (barra de progreso indeterminada). Mantiene el repintado
    /// mientras se pida, así que solo debe llamarse cuando se ve.
    pub fn ciclo(&mut self, periodo: f32) -> f32 {
        if self.reducir {
            return 0.5;
        }
        self.en_marcha = true;
        ((self.ahora as f32) / periodo).fract()
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn extremos_de_las_curvas() {
        for c in [Curva::AXAR, Curva::EASE, Curva::EASE_IN_OUT, Curva::LINEAL] {
            assert_eq!(c.valor(0.0), 0.0);
            assert_eq!(c.valor(1.0), 1.0);
            // monótonas (todas las del CSS lo son)
            let mut prev = 0.0;
            for i in 1..=100 {
                let v = c.valor(i as f32 / 100.0);
                assert!(v + 1e-5 >= prev, "{c:?} no es monótona en {i}");
                prev = v;
            }
        }
    }

    #[test]
    fn lineal_es_identidad_y_axar_es_simetrica() {
        for i in 0..=10 {
            let x = i as f32 / 10.0;
            assert!((Curva::LINEAL.valor(x) - x).abs() < 1e-4);
        }
        // cubic-bezier(0.7, 0, 0.2, 1): arranca lento y frena tarde; a la mitad del tiempo va por ~la mitad
        let m = Curva::AXAR.valor(0.5);
        assert!(m > 0.35 && m < 0.75, "mitad = {m}");
        assert!(Curva::AXAR.valor(0.2) < 0.06, "el arranque debe ser lento");
        assert!(Curva::AXAR.valor(0.8) > 0.94, "la llegada debe ser suave");
    }

    #[test]
    fn ease_coincide_con_valores_de_referencia() {
        // Valores de cubic-bezier(0.25, 0.1, 0.25, 1) calculados con la fórmula de los navegadores
        let casos = [(0.25, 0.4085), (0.5, 0.8024), (0.75, 0.9604)];
        for (x, y) in casos {
            let v = Curva::EASE.valor(x);
            assert!((v - y).abs() < 2e-3, "ease({x}) = {v}, esperado {y}");
        }
    }

    #[test]
    fn transicion_con_retardo_y_cambio_a_mitad() {
        let mut a = Animador::default();
        let id = Id::unique("x");
        a.empezar(0.0);
        assert_eq!(a.valor(id, 1.0, (0.7, Curva::AXAR)), 1.0);
        assert!(!a.en_marcha);
        a.empezar(1.0);
        a.valor(id, 3.4, (0.7, Curva::AXAR));
        assert!(a.en_marcha);
        a.empezar(1.35);
        let medio = a.valor(id, 3.4, (0.7, Curva::AXAR));
        assert!(medio > 1.0 && medio < 3.4);
        // vuelve atrás a mitad: arranca desde el valor actual, sin saltos
        a.empezar(1.35);
        let v = a.valor(id, 1.0, (0.7, Curva::AXAR));
        assert!((v - medio).abs() < 1e-4);
        a.empezar(5.0);
        assert_eq!(a.valor(id, 1.0, (0.7, Curva::AXAR)), 1.0);
        assert!(!a.en_marcha);

        let t = Transicion {
            desde: 0.0,
            hasta: 1.0,
            inicio: 0.0,
            duracion: 0.5,
            retardo: 0.25,
            curva: Curva::LINEAL,
        };
        assert_eq!(t.valor_en(0.2), 0.0);
        assert!((t.valor_en(0.5) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn reducir_animaciones_salta_al_final() {
        let mut a = Animador::default();
        a.reducir = true;
        let id = Id::unique("y");
        a.empezar(0.0);
        a.valor(id, 0.0, (0.7, Curva::AXAR));
        a.empezar(0.1);
        assert_eq!(a.valor(id, 1.0, (0.7, Curva::AXAR)), 1.0);
        assert!(!a.en_marcha);
    }
}
