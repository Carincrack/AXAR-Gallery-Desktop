//! Lo poco que se pregunta a Windows: «reducir animaciones» y medidas del proceso.

/// `true` si Windows pide no animar (Configuración → Accesibilidad → Efectos visuales →
/// «Efectos de animación» desactivado). Equivale a `prefers-reduced-motion: reduce`.
#[cfg(windows)]
pub fn reducir_animaciones() -> bool {
    use windows::Win32::Foundation::TRUE;
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    };
    let mut activas = TRUE;
    // SAFETY: SPI_GETCLIENTAREAANIMATION escribe un BOOL en el puntero que se le pasa.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut activas as *mut _ as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    ok.is_ok() && !activas.as_bool()
}

#[cfg(not(windows))]
pub fn reducir_animaciones() -> bool {
    false
}

/// Memoria del proceso: (conjunto de trabajo, bytes privados) en bytes.
#[cfg(windows)]
pub fn memoria_proceso() -> Option<(u64, u64)> {
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS_EX {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..Default::default()
    };
    // SAFETY: la estructura tiene el tamaño declarado en `cb`.
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut c as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
            c.cb,
        )
    };
    ok.ok()
        .map(|_| (c.WorkingSetSize as u64, c.PrivateUsage as u64))
}

#[cfg(not(windows))]
pub fn memoria_proceso() -> Option<(u64, u64)> {
    None
}

/// Segundos desde que el sistema creó este proceso (para «arranque → primer fotograma»).
#[cfg(windows)]
pub fn segundos_desde_creacion() -> Option<f64> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut cre, mut sal, mut nuc, mut usu) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: punteros válidos a FILETIME locales.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut cre, &mut sal, &mut nuc, &mut usu).ok()? };
    // SAFETY: función sin precondiciones.
    let ahora = unsafe { GetSystemTimePreciseAsFileTime() };
    let a = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    Some((a(ahora).saturating_sub(a(cre))) as f64 / 1e7)
}

#[cfg(not(windows))]
pub fn segundos_desde_creacion() -> Option<f64> {
    None
}

/// Tiempo de CPU consumido por el proceso (núcleo + usuario), en segundos.
#[cfg(windows)]
pub fn cpu_proceso() -> Option<f64> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut cre, mut sal, mut nuc, mut usu) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    // SAFETY: punteros válidos a FILETIME locales.
    unsafe { GetProcessTimes(GetCurrentProcess(), &mut cre, &mut sal, &mut nuc, &mut usu).ok()? };
    let a = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
    Some((a(nuc) + a(usu)) as f64 / 1e7)
}

#[cfg(not(windows))]
pub fn cpu_proceso() -> Option<f64> {
    None
}
