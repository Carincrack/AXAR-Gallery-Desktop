//! Textos en español e inglés.
//!
//! Cada clave se declara UNA vez con sus dos traducciones (macro `textos!`): si falta un
//! idioma, no compila. Las pruebas comprueban además que ninguna traducción está vacía y
//! que los marcadores `{n}`, `{t}`… coinciden en los dos idiomas.
//!
//! Hay dos usos, como en el panel web:
//! - la **interfaz** (barra, cajón, avisos): hoy siempre en español, preparada para inglés;
//! - la **vista previa** (los textos de la web): sigue el selector «Idioma ES/EN».

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Idioma {
    #[default]
    Es,
    En,
}

impl Idioma {
    pub fn codigo(self) -> &'static str {
        match self {
            Idioma::Es => "ES",
            Idioma::En => "EN",
        }
    }
}

macro_rules! textos {
    ($($clave:ident => ($es:expr, $en:expr),)*) => {
        /// Clave de texto. Ver el módulo.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum T { $($clave,)* }
        impl T {
            pub const TODAS: &'static [T] = &[$(T::$clave,)*];
            pub fn en(self, idioma: Idioma) -> &'static str {
                match idioma {
                    Idioma::Es => match self { $(T::$clave => $es,)* },
                    Idioma::En => match self { $(T::$clave => $en,)* },
                }
            }
        }
    };
}

textos! {
    // --- Barra superior -------------------------------------------------------------
    TituloApp => ("Panel de la galería", "Gallery panel"),
    SelloDemo => ("Modo demo · ImageKit falso", "Demo mode · fake ImageKit"),
    Revision => ("Revisión {n}", "Revision {n}"),
    Registro => ("Registro", "Log"),
    RegistroErrores => ("Registro · {n} error", "Log · {n} error"),
    RegistroErroresVarios => ("Registro · {n} errores", "Log · {n} errors"),
    Recargar => ("Recargar", "Reload"),
    BorradoresN => ("Borradores ({n})", "Drafts ({n})"),
    QuedanSinPublicarUna => ("Queda 1 imagen sin publicar. Sigue en «Borradores» (arriba) mientras no cierres la aplicación.", "1 image is still unpublished. It stays in «Drafts» (top) until you close the app."),
    QuedanSinPublicar => ("Quedan {n} imágenes sin publicar. Siguen en «Borradores» (arriba) mientras no cierres la aplicación.", "{n} images are still unpublished. They stay in «Drafts» (top) until you close the app."),
    VerComo => ("Ver como", "View as"),
    Pc => ("PC", "PC"),
    Telefono => ("Teléfono", "Phone"),
    Tema => ("Tema", "Theme"),
    Oscuro => ("Oscuro", "Dark"),
    Claro => ("Claro", "Light"),
    IdiomaEt => ("Idioma", "Language"),
    Portada => ("Portada", "Cover"),
    Destacadas => ("Destacadas", "Highlights"),
    Galeria => ("Galería", "Gallery"),
    Equipo => ("Equipo", "Team"),
    Marca => ("Marca", "Brand"),
    AvisoCompilarFuerte => ("Cuándo se ve en la web:", "When it shows on the site:"),
    AvisoCompilar => (
        "lo que publiques aquí se guarda en ImageKit al momento, pero la web lo enseña cuando la galería se vuelva a compilar (lee el índice de imágenes al compilar). Esto es una vista previa de cómo quedará; tema, idioma y «Ver como» solo cambian esta vista.",
        "what you publish here is saved to ImageKit right away, but the site shows it when the gallery is rebuilt (it reads the image index at build time). This is a preview of how it will look; theme, language and «View as» only change this view."
    ),
    EscalaReducida => ("Vista a {n} px, reducida al {p} % para que quepa", "View at {n} px, scaled to {p} % to fit"),
    Escala => ("Vista a {n} px", "View at {n} px"),
    ArchivosSueltos => ("Archivos sueltos", "Loose files"),
    ArchivosSueltosAyuda => (
        "Archivos en ImageKit que la galería no usa (restos de una subida que no terminó). Quitarlos no cambia la web.",
        "Files in ImageKit the gallery does not use (leftovers of an upload that did not finish). Removing them does not change the site."
    ),
    SinSueltos => ("No hay archivos sueltos.", "There are no loose files."),

    // --- Rótulos del editor dentro del lienzo -----------------------------------------
    AyudaPortada => (
        "Lo primero que se ve al abrir la web: cuatro paneles inclinados, uno por tipo. Cada panel enseña la imagen que subas para él; si no hay, la primera pieza de ese tipo; si tampoco, una foto de muestra.",
        "The first thing you see on the site: four slanted panels, one per type. Each panel shows the image you upload for it; if none, the first piece of that type; if none either, a sample photo."
    ),
    NotaPortada => (
        "Ojo: la galería coloca las imágenes de portada por posición (la primera que haya va al primer panel, aunque la subieras para otro). Mientras quede un panel vacío antes, alguna se verá en un panel distinto del elegido; lo que ves aquí es lo que mostrará la web. Para que cada una quede en su sitio, rellena los paneles de izquierda a derecha.",
        "Note: the gallery places cover images by position (the first one goes to the first panel, even if you uploaded it for another). While an earlier panel is empty, some will show in a different panel; what you see here is what the site will show. Fill the panels left to right so each stays in place."
    ),
    AyudaDestacadas => (
        "Debajo de la portada. Son piezas de la Galería marcadas como destacadas, en el mismo orden que en la Galería.",
        "Below the cover. Gallery pieces marked as highlighted, in the same order as in the Gallery."
    ),
    AyudaGaleria => (
        "El muro con todas las piezas y sus filtros. Cada fila respeta la proporción real de cada imagen. Pasa el ratón (o el teclado) por una pieza para editarla.",
        "The wall with every piece and its filters. Each row keeps the real proportion of each image. Hover (or tab) over a piece to edit it."
    ),
    AyudaEquipo => (
        "Las personas del estudio, con lo que hacen y cuántas piezas firman. En la web el logo aparece al pasar el ratón por el nombre; aquí se ve atenuado siempre para poder cambiarlo.",
        "The studio's people, what they do and how many pieces they sign. On the site the logo appears when hovering the name; here it is always shown, dimmed, so you can change it."
    ),
    AyudaMarca => (
        "Logos del estudio. Ojo: la galería actual todavía no muestra esta sección; lo que subas queda guardado y ordenado para cuando la use.",
        "Studio logos. Note: the current gallery does not show this section yet; what you upload is stored and ordered for when it does."
    ),
    CuentaDestacadas => ("{n} destacadas", "{n} highlighted"),
    CuentaDestacada1 => ("1 destacada", "1 highlighted"),
    CuentaTotal => ("{n} en total", "{n} in total"),
    CuentaIntegrantes => ("{n} integrantes", "{n} members"),
    CuentaIntegrante1 => ("1 integrante", "1 member"),
    PanelN => ("Panel {n}", "Panel {n}"),
    OrigenSubida => ("Imagen subida para este panel", "Image uploaded for this panel"),
    OrigenOtra => ("Se ve la subida para {t} (ver aviso)", "Shows the upload for {t} (see note)"),
    OrigenPieza => ("Sin imagen propia: usa la pieza «{t}»", "No own image: uses the piece «{t}»"),
    OrigenVacio => ("Vacío: la web pone una foto de muestra", "Empty: the site shows a sample photo"),
    OrigenBorrador => ("Borrador sin publicar", "Unpublished draft"),
    SoltarOElegir => ("Soltar imagen o elegir", "Drop image or choose"),
    CambiarImagen => ("Cambiar imagen", "Change image"),
    Editar => ("Editar", "Edit"),
    Quitar => ("Quitar", "Remove"),
    Borrar => ("Borrar", "Delete"),
    Destacar => ("Destacar", "Highlight"),
    QuitarDeDestacadas => ("Quitar de Destacadas", "Remove from Highlights"),
    AnadirADestacadas => ("Añadir a Destacadas", "Add to Highlights"),
    AyudaAnadirDestacadas => (
        "Sube una pieza nueva que ya sale aquí. También puedes destacar una de la Galería.",
        "Upload a new piece that already shows here. You can also highlight one from the Gallery."
    ),
    AnadirPiezas => ("+ Añadir piezas", "+ Add pieces"),
    AnadirATipo => ("+ Añadir a {t}", "+ Add to {t}"),
    AnadirPiezasGaleria => ("Añadir piezas a la Galería", "Add pieces to the Gallery"),
    AnadirTipoHueco => ("Añadir a {t}", "Add to {t}"),
    VariasALaVez => ("Puedes soltar varias a la vez.", "You can drop several at once."),
    SinLogoPrimeraPieza => ("Sin logo · se ve su primera pieza", "No logo · shows their first piece"),
    LogoSubido => ("Logo subido", "Logo uploaded"),
    SinLogo => ("Sin logo", "No logo"),
    SubirLogo => ("Subir logo", "Upload logo"),
    CambiarLogo => ("Cambiar logo", "Change logo"),
    QuitarDelEquipo => ("Quitar del equipo", "Remove from team"),
    AnadirIntegrante => ("+ Añadir integrante", "+ Add member"),
    Nombre => ("Nombre", "Name"),
    Anadir => ("Añadir", "Add"),
    AnadirLogo => ("Añadir logo", "Add logo"),
    SinTitulo => ("Sin título", "Untitled"),
    SelloBorrador => ("Borrador · sin publicar", "Draft · unpublished"),
    SelloDestacada => ("Destacada", "Highlighted"),
    MoverAntes => ("Mover antes", "Move earlier"),
    MoverDespues => ("Mover después", "Move later"),
    MoverArriba => ("Mover arriba", "Move up"),
    MoverAbajo => ("Mover abajo", "Move down"),

    // --- Textos de la web (vista previa) ----------------------------------------------
    WebDestacadas => ("DESTACADAS", "HIGHLIGHTS"),
    WebDestacadasSub => ("Una selección del equipo, pieza por pieza.", "A selection from the team, piece by piece."),
    WebGaleria => ("GALERÍA", "GALLERY"),
    WebEquipo => ("EQUIPO", "TEAM"),
    WebEquipoSub => ("Elige a alguien para ver solo sus piezas.", "Pick someone to see only their pieces."),
    WebMarca => ("MARCA", "BRAND"),
    WebMarcaSub => ("Logos e identidad del estudio.", "Studio logos and identity."),
    WebTodo => ("Todo", "All"),
    WebPor => (", por ", ", by "),
    WebVerTodo => ("Ver todo ↓", "View all ↓"),
    WebPieza1 => ("1 pieza", "1 piece"),
    WebPiezas => ("{n} piezas", "{n} pieces"),
    TipoArte => ("Arte", "Art"),
    TipoConceptos => ("Conceptos", "Concepts"),
    TipoEdits => ("Edits", "Edits"),
    TipoModelos => ("Modelos", "Models"),

    // --- Cajón de subida ----------------------------------------------------------------
    SubirImagenes => ("Subir imágenes", "Upload images"),
    Destino => ("Destino:", "Destination:"),
    Cerrar => ("Cerrar", "Close"),
    SueltaAqui => ("Suelta aquí las imágenes o pulsa para elegir", "Drop images here or click to choose"),
    SueltaMas => ("Suelta aquí más imágenes", "Drop more images here"),
    SueltaFormatos => ("JPG, PNG, WebP, AVIF o TIFF · hasta 60 MB cada una", "JPG, PNG, WebP, AVIF or TIFF · up to 60 MB each"),
    AyudaCajon => (
        "Cada imagen se comprime en tu equipo sin pérdida visible y se mide su calidad. Mientras la describes, se ve en su sitio en la vista previa con la marca «Borrador».",
        "Each image is compressed on your computer with no visible loss and its quality is measured. While you describe it, it shows in place in the preview marked «Draft»."
    ),
    CajonVacio => ("Todavía no hay imágenes aquí.", "No images here yet."),
    Comprimiendo => ("Comprimiendo y midiendo la calidad…", "Compressing and measuring quality…"),
    Formato => ("Formato", "Format"),
    Medidas => ("Medidas", "Size"),
    Ssim => ("SSIM", "SSIM"),
    Psnr => ("PSNR", "PSNR"),
    PeorZona => ("peor zona", "worst area"),
    VerIntentos => ("Ver los {n} intentos", "See the {n} attempts"),
    Titulo => ("Título", "Title"),
    TituloOpcional => ("Título (opcional)", "Title (optional)"),
    Autor => ("Autor", "Author"),
    Tipo => ("Tipo", "Type"),
    SaleEnDestacadas => ("Sale también en Destacadas", "Also shows in Highlights"),
    AltEs => ("Texto alternativo · español", "Alt text · Spanish"),
    AltEn => ("Texto alternativo · inglés", "Alt text · English"),
    FaltaAlt => ("Falta el texto alternativo en {t}: sin él no se publica.", "Alt text missing in {t}: it cannot be published without it."),
    FaltaTitulo => ("Falta el título.", "Title missing."),
    Espanol => ("español", "Spanish"),
    Ingles => ("inglés", "English"),
    Publicar => ("Publicar", "Publish"),
    Publicando => ("Publicando…", "Publishing…"),
    Descartar => ("Descartar", "Discard"),
    PublicarListas => ("Publicar las listas", "Publish the ready ones"),
    Publicada => ("Publicada.", "Published."),
    NoSePublico => ("No se publicó.", "Not published."),
    Reintentar => ("Reintentar", "Retry"),

    // --- Avisos, diálogos y registro ----------------------------------------------------
    AvisoTipo => ("Aviso", "Notice"),
    ErrorTipo => ("No se hizo", "Not done"),
    BienTipo => ("Hecho", "Done"),
    Seguro => ("¿Seguro?", "Are you sure?"),
    BorrarDefinitivamente => ("Borrar definitivamente", "Delete permanently"),
    Cancelar => ("Cancelar", "Cancel"),
    ConfirmarBorrar => (
        "Se quitará {t} de la galería y se borrará su archivo de ImageKit. No se puede deshacer.",
        "{t} will be removed from the gallery and its file deleted from ImageKit. This cannot be undone."
    ),
    RegistroTitulo => ("Registro de esta sesión", "Session log"),
    RegistroAyuda => (
        "Todo lo que ha pasado desde que abriste el panel: lo hecho, lo que no se pudo hacer y cada archivo borrado de ImageKit.",
        "Everything since you opened the panel: what was done, what could not be done and every file deleted from ImageKit."
    ),
    RegistroVacio => ("Todavía no ha pasado nada.", "Nothing has happened yet."),

    // --- Actualizaciones ----------------------------------------------------------------
    ActTipo => ("Actualización", "Update"),
    ActDisponible => ("Hay una versión nueva: {n}", "A new version is available: {n}"),
    ActInstalada => ("Instalada: {n}", "Installed: {n}"),
    ActAhora => ("Actualizar ahora", "Update now"),
    ActLuego => ("Más tarde", "Later"),
    ActDescargando => ("Descargando {n}…", "Downloading {n}…"),
    ActVerificando => ("Comprobando la firma y el SHA-256…", "Checking signature and SHA-256…"),
    ActInstalando => ("Instalando: la app se cerrará y se volverá a abrir.", "Installing: the app will close and reopen."),
    ActCorrecta => ("Actualizada a {n}. Tus datos y credenciales siguen igual.", "Updated to {n}. Your data and credentials are unchanged."),
    ActFallida => ("No se pudo actualizar: {t}. Sigues en la versión {n}, que funciona igual.", "Could not update: {t}. You are still on version {n}, which works as before."),
    ActNotas => ("Novedades", "What's new"),
    ActCerrar => ("Cerrar", "Close"),
}

impl T {
    /// Texto con marcadores sustituidos: `T::Revision.con(idioma, &[("n", "9")])`.
    pub fn con(self, idioma: Idioma, valores: &[(&str, &str)]) -> String {
        let mut s = self.en(idioma).to_owned();
        for (k, v) in valores {
            s = s.replace(&format!("{{{k}}}"), v);
        }
        s
    }
}

/// Número con coma decimal en español y punto en inglés (`257,6` / `257.6`).
pub fn decimal(idioma: Idioma, valor: f64, decimales: usize) -> String {
    let s = format!("{valor:.decimales$}");
    match idioma {
        Idioma::Es => s.replace('.', ","),
        Idioma::En => s,
    }
}

/// Tamaño legible (`257,6 KB`).
pub fn tamano(idioma: Idioma, bytes: u64) -> String {
    let b = bytes as f64;
    if b < 1024.0 {
        format!("{bytes} B")
    } else if b < 1024.0 * 1024.0 {
        format!("{} KB", decimal(idioma, b / 1024.0, 1))
    } else {
        format!("{} MB", decimal(idioma, b / 1024.0 / 1024.0, 1))
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn marcadores(s: &str) -> Vec<String> {
        let mut v = Vec::new();
        let mut resto = s;
        while let Some(i) = resto.find('{') {
            let fin = resto[i..]
                .find('}')
                .map(|j| i + j)
                .unwrap_or(resto.len() - 1);
            v.push(resto[i..=fin].to_owned());
            resto = &resto[fin + 1..];
        }
        v.sort();
        v
    }

    #[test]
    fn ninguna_clave_falta_en_ningun_idioma() {
        assert!(T::TODAS.len() > 100);
        for &t in T::TODAS {
            for idioma in [Idioma::Es, Idioma::En] {
                assert!(!t.en(idioma).trim().is_empty(), "{t:?} vacío en {idioma:?}");
            }
            assert_eq!(
                marcadores(t.en(Idioma::Es)),
                marcadores(t.en(Idioma::En)),
                "marcadores distintos en {t:?}"
            );
        }
    }

    #[test]
    fn textos_de_la_web_traducidos() {
        // los de la web no pueden quedarse en español en inglés (salvo nombres propios)
        for t in [
            T::WebDestacadas,
            T::WebGaleria,
            T::WebEquipo,
            T::WebMarca,
            T::WebTodo,
            T::TipoArte,
            T::TipoModelos,
        ] {
            assert_ne!(t.en(Idioma::Es), t.en(Idioma::En), "{t:?}");
        }
    }

    #[test]
    fn sustitucion_y_numeros() {
        assert_eq!(T::Revision.con(Idioma::Es, &[("n", "9")]), "Revisión 9");
        assert_eq!(tamano(Idioma::Es, 263_782), "257,6 KB");
        assert_eq!(tamano(Idioma::En, 263_782), "257.6 KB");
        assert_eq!(decimal(Idioma::Es, 0.9927, 4), "0,9927");
    }
}
