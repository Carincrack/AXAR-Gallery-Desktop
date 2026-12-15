# Fase 5 — La aplicación (`axar-app`)

Alcance RECORTADO por decisión del usuario (consumo): servicio de punta a punta, modo demo,
binario arrancando, persistencia mínima y pruebas del servicio. Lo omitido está al final.

## Cómo se ejecuta

```
cargo build -p axar-app --release        # target\release\axar-gallery-desktop.exe
axar-gallery-desktop [--demo | --real] [--datos <carpeta>] [--nombre <texto>] [--simular-actualizacion]
```

- Sin opciones = **modo demo** (no hay credenciales guardadas): ImageKit FALSO en memoria con
  una galería semilla (12 piezas de `recursos/muestras` si están — solo pruebas, no
  distribuibles —; si no, imágenes generadas). La barra muestra «MODO DEMO · IMAGEKIT FALSO».
- `--real`: pide credenciales al proveedor. Hoy: Credential Manager (fase 7, siempre «no hay»)
  y, solo para pruebas manuales, `IMAGEKIT_PRIVATE_KEY` + `IMAGEKIT_URL_ENDPOINT` del entorno
  (a un `Secreto`, dadas de alta como secreto en el registro antes de usarse, nunca impresas).
  Sin credenciales se ve la pantalla «Configurar acceso» (no pide pegar nada). **El modo real
  no se ha ejecutado nunca** (no hay credenciales en esta fase).
- `AXAR_RENDER=glow|wgpu` fuerza renderizador; por defecto glow y, si falla antes del primer
  fotograma, wgpu (DX12). Se anota en el registro cuál se usó.

## Arquitectura del servicio (`src/servicio.rs`)

```
interfaz ──Orden──▶ despachador ──▶ compresión (1 hilo, en cola; Control = progreso/cancelar)
   ▲                    │       └─▶ operaciones (1 hilo, en serie) ──▶ axar_sync::Galeria
   └──────Evento────────┴── imágenes (3 hilos: leer + decodificar las publicadas)
```

- El despachador nunca espera a ImageKit. Cada 0,5 s pasa el registro de `axar-sync` al archivo
  y a la interfaz, recoge avisos tardíos de la vigilancia, avanza el actualizador y reintenta
  la lectura sin conexión (5/15/30/60 s).
- Operaciones en serie; la revisión base es la del último manifest conocido.
- Errores: aviso de error persistente con «Reintentar» = la misma `Orden`. Publicar fallido
  conserva el borrador (en `axar_sync::Borradores`: 3 h, 60, 1,5 GB).
- Cada evento llama a `request_repaint` (la interfaz no repinta en reposo).
- Alt ES+EN obligatorio también en el servicio (no solo en la interfaz).

## Persistencia (`%APPDATA%\AXAR Gallery Desktop\`, o `--datos`)

- `preferencias.json` (tema, idioma, vista PC/Teléfono, ventana; escritura atómica). Son de la
  vista previa local: nunca van al manifest.
- `instalacion.json` (id de 16 hex + nombre visible «Instalación XXXX»).
- `registro\axar-gallery.log` rotativo (1 MiB × 5), hora local con desfase y severidad; se
  ocultan secretos registrados, cualquier `private_…` y las rutas del perfil (%USERPROFILE%…).

## Pruebas (todas SIMULADO, ImageKit falso)

- `tests/servicio.rs` (sin ventana): flujo principal con compresión real (progreso, informe,
  alt obligatorio, publicar, editar, destacar, ordenar, borrar, recargar); error persistente con
  reintento + red caída con reintento automático; cancelar/descartar; portada, logo, integrante
  y marca; la clave «sk_prueba_NO_REAL» no aparece en registro ni diagnóstico.
- Unitarias: argumentos, preferencias/identidad, registro (rotación, sin secretos), credenciales
  de entorno, actualizador simulado, semilla demo, mover en lista visible, píxeles.

## Pendiente (omitido por el recorte)

- Instancia única y gancho de pánico con diálogo: **código escrito** en `main.rs`/`sistema.rs`
  pero sin probar a mano.
- Icono AXAR y recurso de versión del .exe (build.rs vacío).
- «Copiar diagnóstico»: implementado y cubierto por la prueba del secreto; sin revisión visual.
- `--simular-actualizacion`: implementado (`actualizador.rs`), sin prueba con ventana.
- Prueba de humo con ventana (`AXAR_GUION=humo` existe en `main.rs`, sin test automático) y la
  ronda completa de capturas (`AXAR_GUION=capturas`).
- Verificar en la fase 6, sección por sección, contra el panel Node; PARIDAD.md sin cambios.
- Modo real: Credential Manager + paquete de acceso (fase 7), actualizador real (fase 9).
