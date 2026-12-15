# AXAR Gallery Desktop

Aplicación de escritorio nativa (Windows) en Rust para administrar la galería de AXAR (ARX Studio) sobre ImageKit.
Estado: en construcción. Léase `docs/ARQUITECTURA.md` (arquitectura y plan) y `docs/PARIDAD.md` (qué debe igualar al panel Node).

Compilar (Windows, con las herramientas de F:\BuildTools):

    cmd /c "F:\BuildTools\VC\Auxiliary\Build\vcvars64.bat && cargo build --release"

Todo lo generado va a F: (CARGO_TARGET_DIR); C: no tiene espacio.
