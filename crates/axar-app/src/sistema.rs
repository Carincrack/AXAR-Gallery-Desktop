//! Lo que depende de Windows: hora local, versión del sistema, instancia única y cuadros de
//! diálogo nativos. Fuera de Windows hay sustitutos sencillos (para compilar y probar).

/// Fecha y hora local partida.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoraLocal {
    pub anio: i32,
    pub mes: u32,
    pub dia: u32,
    pub hora: u32,
    pub minuto: u32,
    pub segundo: u32,
    pub ms: u32,
    /// Diferencia con UTC en minutos (p. ej. +60 en Madrid en invierno).
    pub desfase_min: i32,
}

impl HoraLocal {
    /// `2026-12-15 10:23:45.123 +01:00`
    pub fn completa(&self) -> String {
        let s = if self.desfase_min < 0 { '-' } else { '+' };
        let d = self.desfase_min.abs();
        format!(
            "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} {s}{:02}:{:02}",
            self.anio,
            self.mes,
            self.dia,
            self.hora,
            self.minuto,
            self.segundo,
            self.ms,
            d / 60,
            d % 60
        )
    }
    /// `10:23:45`
    pub fn corta(&self) -> String {
        format!("{:02}:{:02}:{:02}", self.hora, self.minuto, self.segundo)
    }
}

/// Días desde 1970-01-01 (algoritmo de Howard Hinnant).
pub fn dias_desde_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y } as i64;
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

#[cfg(windows)]
mod imp {
    use super::HoraLocal;
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime, OSVERSIONINFOW};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, MessageBoxW, SetForegroundWindow, ShowWindow, MB_ICONERROR,
        MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, SW_RESTORE,
    };

    pub fn ahora() -> HoraLocal {
        // SAFETY: llamadas sin punteros; devuelven estructuras por valor.
        let (l, u) = unsafe { (GetLocalTime(), GetSystemTime()) };
        let min = |t: &windows::Win32::Foundation::SYSTEMTIME| {
            super::dias_desde_civil(t.wYear as i32, t.wMonth as u32, t.wDay as u32) * 1440
                + t.wHour as i64 * 60
                + t.wMinute as i64
        };
        // redondeado a cuartos de hora (las dos lecturas pueden caer en minutos distintos)
        let bruto = min(&l) - min(&u);
        let desfase = ((bruto as f64 / 15.0).round() * 15.0) as i32;
        HoraLocal {
            anio: l.wYear as i32,
            mes: l.wMonth as u32,
            dia: l.wDay as u32,
            hora: l.wHour as u32,
            minuto: l.wMinute as u32,
            segundo: l.wSecond as u32,
            ms: l.wMilliseconds as u32,
            desfase_min: desfase,
        }
    }

    pub fn version_windows() -> String {
        let mut v = OSVERSIONINFOW {
            dwOSVersionInfoSize: std::mem::size_of::<OSVERSIONINFOW>() as u32,
            ..Default::default()
        };
        // SAFETY: `v` es una estructura válida con su tamaño puesto, como exige RtlGetVersion.
        let r = unsafe { windows::Wdk::System::SystemServices::RtlGetVersion(&mut v) };
        if r.is_err() {
            return "Windows (versión desconocida)".into();
        }
        let nombre = if v.dwMajorVersion == 10 && v.dwBuildNumber >= 22000 {
            "Windows 11"
        } else if v.dwMajorVersion == 10 {
            "Windows 10"
        } else {
            "Windows"
        };
        format!(
            "{nombre} ({}.{}.{})",
            v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber
        )
    }

    /// Mutex con nombre de Windows: mientras exista, la instancia es la única.
    pub struct Instancia(HANDLE);

    // SAFETY: el HANDLE de un mutex se puede usar y cerrar desde cualquier hilo.
    unsafe impl Send for Instancia {}

    impl Drop for Instancia {
        fn drop(&mut self) {
            // SAFETY: handle propio, se cierra una sola vez.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }

    /// `Ok(Some)` = somos la única; `Ok(None)` = ya hay otra abierta.
    pub fn tomar_instancia(nombre: &str) -> Result<Option<Instancia>, String> {
        let n = HSTRING::from(nombre);
        // SAFETY: nombre válido terminado en nulo (HSTRING); sin atributos de seguridad.
        let h = unsafe { CreateMutexW(None, false, &n) }
            .map_err(|e| format!("no se pudo crear el mutex de instancia única: {e}"))?;
        // SAFETY: lectura del último error del hilo justo tras la llamada.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            // SAFETY: handle recién abierto, no se usa más.
            unsafe {
                let _ = CloseHandle(h);
            }
            return Ok(None);
        }
        Ok(Some(Instancia(h)))
    }

    /// Trae al frente la ventana con este título (la otra instancia). `true` si la encontró.
    pub fn enfocar_ventana(titulo: &str) -> bool {
        let t = HSTRING::from(titulo);
        // SAFETY: título válido; la clase se omite.
        let Ok(hwnd) = (unsafe { FindWindowW(PCWSTR::null(), &t) }) else {
            return false;
        };
        if hwnd.is_invalid() {
            return false;
        }
        // SAFETY: hwnd válido devuelto por FindWindowW.
        unsafe {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
        true
    }

    pub fn mensaje(titulo: &str, texto: &str, error: bool) {
        let (t, x) = (HSTRING::from(titulo), HSTRING::from(texto));
        let icono = if error {
            MB_ICONERROR
        } else {
            MB_ICONINFORMATION
        };
        // SAFETY: cadenas válidas; sin ventana propietaria.
        unsafe {
            MessageBoxW(None, &x, &t, MB_OK | icono | MB_SETFOREGROUND);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::HoraLocal;
    pub fn ahora() -> HoraLocal {
        let ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let dias = ms.div_euclid(86_400_000);
        let resto = ms.rem_euclid(86_400_000);
        let (y, m, d) = super::civil_desde_dias(dias);
        HoraLocal {
            anio: y,
            mes: m,
            dia: d,
            hora: (resto / 3_600_000) as u32,
            minuto: (resto / 60_000 % 60) as u32,
            segundo: (resto / 1000 % 60) as u32,
            ms: (resto % 1000) as u32,
            desfase_min: 0,
        }
    }
    pub fn version_windows() -> String {
        std::env::consts::OS.to_string()
    }
    pub struct Instancia;
    pub fn tomar_instancia(_: &str) -> Result<Option<Instancia>, String> {
        Ok(Some(Instancia))
    }
    pub fn enfocar_ventana(_: &str) -> bool {
        false
    }
    pub fn mensaje(titulo: &str, texto: &str, _error: bool) {
        eprintln!("{titulo}: {texto}");
    }
}

#[cfg(not(windows))]
fn civil_desde_dias(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((if m <= 2 { y + 1 } else { y }) as i32, m, d)
}

pub use imp::{enfocar_ventana, tomar_instancia, version_windows, Instancia};

/// Hora local actual.
pub fn ahora() -> HoraLocal {
    imp::ahora()
}

/// Cuadro de diálogo nativo (bloquea el hilo que lo llama hasta que se cierra).
pub fn mensaje(titulo: &str, texto: &str, error: bool) {
    imp::mensaje(titulo, texto, error)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn dias_civiles() {
        assert_eq!(dias_desde_civil(1970, 1, 1), 0);
        // 2026-12-15T08:00:00Z = 1 797 321 600 000 ms
        assert_eq!(
            dias_desde_civil(2026, 12, 15),
            1_797_321_600_000 / 86_400_000
        );
        assert_eq!(dias_desde_civil(2000, 3, 1), 11_017);
    }

    #[test]
    fn formato_de_hora() {
        let h = HoraLocal {
            anio: 2026,
            mes: 12,
            dia: 5,
            hora: 9,
            minuto: 3,
            segundo: 7,
            ms: 45,
            desfase_min: -210,
        };
        assert_eq!(h.completa(), "2026-12-05 09:03:07.045 -03:30");
        assert_eq!(h.corta(), "09:03:07");
        let a = ahora();
        assert!(a.anio >= 2024 && (1..=12).contains(&a.mes));
    }
}
