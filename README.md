# AXAR Gallery Desktop

App de escritorio (Rust) para administrar la galería de AXAR. Uso interno del equipo.

- **Instalar:** descarga `AXAR-Gallery-Desktop-Setup-X.Y.Z.exe` de la última [Release](../../releases/latest).
- **Actualizar:** la app avisa sola con un botón «Actualizar» que pita arriba a la derecha.
- **Publicar una versión nueva:** `git tag v0.3.0 && git push origin v0.3.0` (el flujo de GitHub compila, firma y publica).
- Requiere el secreto `AXAR_CLAVE_ACTUALIZADOR` en Settings → Secrets → Actions.
- Compilar local: `cargo build --release -p axar-app`.
