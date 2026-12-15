//! Errores para la persona (sin jerga ni culpas), equivalentes a `ErrorPanel` y `MENSAJES`
//! de `galeria.js`. El `estado_http` se conserva solo como referencia de paridad con el panel
//! Node (409 conflicto, 503 desfasado, 502 ImageKit…); la app no tiene servidor HTTP.

use axar_imagekit::ErrorAlmacen;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Codigo {
    Conflicto,
    Desfasado,
    SinConexion,
    Clave,
    Imagekit,
    ManifestRoto,
    Invalido,
    Datos,
    NoExiste,
    Incierto,
    AMedias,
    Retirada,
    /// Multiusuario: otra persona tiene el turno de edición.
    TurnoOcupado,
    /// Multiusuario: el turno se perdió antes de escribir.
    TurnoPerdido,
    /// Multiusuario: se guardó, otra persona lo pisó y no se pudo reaplicar sin pisarla a ella.
    Pisado,
    /// Archivo suelto demasiado reciente para borrarlo (puede ser una publicación en curso).
    Reciente,
}

impl Codigo {
    /// Código como texto (el `codigo` del panel Node).
    pub fn como_texto(self) -> &'static str {
        match self {
            Codigo::Conflicto => "conflicto",
            Codigo::Desfasado => "desfasado",
            Codigo::SinConexion => "sin-conexion",
            Codigo::Clave => "clave",
            Codigo::Imagekit => "imagekit",
            Codigo::ManifestRoto => "manifest-roto",
            Codigo::Invalido => "invalido",
            Codigo::Datos => "datos",
            Codigo::NoExiste => "no-existe",
            Codigo::Incierto => "incierto",
            Codigo::AMedias => "a-medias",
            Codigo::Retirada => "retirada",
            Codigo::TurnoOcupado => "turno-ocupado",
            Codigo::TurnoPerdido => "turno-perdido",
            Codigo::Pisado => "pisado",
            Codigo::Reciente => "reciente",
        }
    }
}

/// Error con un mensaje pensado para la persona.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorGaleria {
    pub codigo: Codigo,
    pub mensaje: String,
    pub estado_http: u16,
}

impl ErrorGaleria {
    pub fn nuevo(codigo: Codigo, mensaje: impl Into<String>, estado_http: u16) -> Self {
        Self {
            codigo,
            mensaje: mensaje.into(),
            estado_http,
        }
    }
    pub fn datos(m: impl Into<String>) -> Self {
        Self::nuevo(Codigo::Datos, m, 400)
    }
}

impl fmt::Display for ErrorGaleria {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.mensaje)
    }
}

impl std::error::Error for ErrorGaleria {}

/// Los mensajes de `galeria.js` (MENSAJES), adaptados a la app de escritorio solo donde el
/// panel hablaba de su `.env` o de «reiniciar el panel».
pub mod mensajes {
    pub const CONFLICTO: &str = "Alguien guardó cambios desde otra ventana u otro equipo mientras tanto. Para no pisarlos no se ha cambiado nada. Pulsa «Recargar» y vuelve a intentarlo; lo que tenías sin publicar se conserva.";
    pub fn conflicto_tras_subir(nombre: &str) -> String {
        format!("Alguien guardó cambios mientras se subía la imagen. Para no pisarlos, la imagen recién subida («{nombre}») se ha retirado de ImageKit y no se publicó. Tu borrador sigue aquí: pulsa «Recargar» y vuelve a publicarla.")
    }
    pub fn desfasado(vista: u64, conocida: u64) -> String {
        format!("ImageKit todavía entrega una versión anterior del índice de la galería (revisión {vista}; la última guardada desde este panel es la {conocida}). Para no perder nada, no se ha guardado ningún cambio. Espera unos segundos y pulsa «Recargar».")
    }
    pub fn desaparecido(conocida: u64) -> String {
        format!("ImageKit no encuentra el índice de la galería, pero este panel ya guardó la revisión {conocida}. Para no empezar uno vacío encima, no se ha cambiado nada. Espera unos segundos y pulsa «Recargar».")
    }
    pub const SIN_CONEXION: &str = "No se pudo conectar con ImageKit. Revisa la conexión a internet y vuelve a intentarlo. No se ha cambiado nada.";
    /// En Node: «Revisa IMAGEKIT_PRIVATE_KEY en el archivo .env y reinicia el panel».
    pub const CLAVE: &str = "ImageKit no aceptó la clave: acceso revocado o clave no válida. Importa un paquete de acceso nuevo (o vuelve a introducir la clave) en Ajustes. No se ha cambiado nada.";
    pub const IMAGEKIT: &str = "ImageKit no respondió como se esperaba. No se ha cambiado nada; vuelve a intentarlo en un momento.";
    pub const MANIFEST_ROTO: &str = "El índice de la galería guardado en ImageKit no tiene el formato esperado, así que el panel no lo va a tocar. Revisa /axar-gallery/manifest.json en ImageKit.";
    pub fn retirada(nombre: &str) -> String {
        format!("La imagen se subió, pero no se pudo guardar el índice de la galería, así que la imagen («{nombre}») se ha retirado de ImageKit para no dejar nada a medias. La galería sigue como estaba. Tu borrador sigue aquí: vuelve a intentarlo.")
    }
    pub const INCIERTO: &str = "Se perdió la conexión con ImageKit justo al guardar y no se pudo confirmar si la imagen quedó publicada. No se ha borrado nada. Pulsa «Recargar»: si aparece, está bien; si no, quedó como archivo suelto y puedes quitarla desde «Archivos sueltos».";
    /// Versión para cambios sin imagen (en Node el error se traducía como «sin conexión»).
    pub const INCIERTO_CAMBIO: &str = "Se perdió la conexión con ImageKit justo al guardar y no se pudo confirmar si el cambio quedó guardado. No se ha borrado nada. Pulsa «Recargar» para ver cómo quedó.";
    pub fn retirada_fallida(nombre: &str) -> String {
        format!("La imagen se subió, pero no se pudo guardar el índice de la galería. La galería sigue como estaba, pero el archivo «{nombre}» quedó en ImageKit sin usarse. No afecta a la web; puedes quitarlo desde «Archivos sueltos». Vuelve a intentarlo.")
    }
    pub fn turno_ocupado(nombre: &str) -> String {
        format!("{nombre} está guardando cambios en la galería ahora mismo. Para no pisaros, espera unos segundos y vuelve a intentarlo. No se ha cambiado nada.")
    }
    pub const TURNO_PERDIDO: &str = "Se perdió el turno de edición (tardó demasiado o lo tomó otra persona). Para no pisar a nadie no se ha guardado el cambio. Vuelve a intentarlo.";
    pub fn pisado(detalle: &str, suelto: Option<&str>) -> String {
        let extra = match suelto {
            Some(n) => format!(" La imagen («{n}») sigue en ImageKit y aparece en «Archivos sueltos»: vuelve a publicarla o quítala desde allí."),
            None => String::new(),
        };
        format!("Tu cambio se guardó, pero otra persona guardó a la vez y lo sustituyó. {detalle}{extra} Pulsa «Recargar» para ver cómo quedó.")
    }
    pub fn borrado_ok(motivo: &str, archivo: &str) -> String {
        format!("{motivo}: se borró de ImageKit «{archivo}».")
    }
    pub fn borrado_fallido(motivo: &str, archivo: &str) -> String {
        format!("{motivo}: el archivo «{archivo}» no se pudo borrar y quedó en ImageKit sin usarse. No afecta a la web; puedes quitarlo desde «Archivos sueltos».")
    }
}

/// `traducir(e)` de `galeria.js`: error de ImageKit → mensaje claro.
pub fn traducir(e: &ErrorAlmacen) -> ErrorGaleria {
    if e.estado == 0 {
        ErrorGaleria::nuevo(Codigo::SinConexion, mensajes::SIN_CONEXION, 502)
    } else if e.es_clave() {
        ErrorGaleria::nuevo(Codigo::Clave, mensajes::CLAVE, 502)
    } else {
        ErrorGaleria::nuevo(Codigo::Imagekit, mensajes::IMAGEKIT, 502)
    }
}
