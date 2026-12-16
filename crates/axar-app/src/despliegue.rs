//! Deploy Hook de Vercel: tras publicar, pide que la web (Astro) se reconstruya.
//! La URL es un secreto: nunca se imprime ni se registra; los errores solo dicen QUÉ pasó.

/// Comprueba que parece un Deploy Hook de Vercel (https y api.vercel.com).
pub fn validar(url: &str) -> Result<(), String> {
    let u = url.trim();
    if u.starts_with("https://api.vercel.com/v1/integrations/deploy/") && !u.contains(char::is_whitespace) {
        Ok(())
    } else {
        Err("Eso no parece un Deploy Hook de Vercel (debe empezar por https://api.vercel.com/v1/integrations/deploy/). Cópialo de Vercel → Settings → Git → Deploy Hooks.".into())
    }
}

/// Lanza el build. `Err` lleva un texto para la persona, sin la URL.
pub fn lanzar(url: &str) -> Result<(), String> {
    let agente: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .into();
    match agente.post(url.trim()).send_empty() {
        Ok(r) if r.status().is_success() => Ok(()),
        Ok(r) => Err(match r.status().as_u16() {
            403 | 404 => "Vercel no reconoce el Deploy Hook (puede haberse borrado o regenerado)".to_string(),
            429 => "Vercel limitó las peticiones; espera unos minutos".to_string(),
            c => format!("Vercel respondió con el error {c}"),
        }),
        Err(ureq::Error::Timeout(_)) => Err("Vercel tardó demasiado en responder".into()),
        Err(_) => Err("no hubo conexión con Vercel".into()),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn valida_la_direccion() {
        assert!(validar("https://api.vercel.com/v1/integrations/deploy/prj_x/abc").is_ok());
        for mala in ["http://api.vercel.com/v1/integrations/deploy/x", "https://evil.example/v1/integrations/deploy/x", "hola", ""] {
            assert!(validar(mala).is_err());
        }
    }
    #[test]
    fn los_errores_no_repiten_la_url() {
        let secreto = "SECRETO123";
        let e = lanzar(&format!("http://127.0.0.1:9/{secreto}")).unwrap_err();
        assert!(!e.contains(secreto));
    }
}
