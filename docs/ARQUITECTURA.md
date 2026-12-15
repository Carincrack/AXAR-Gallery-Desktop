# AXAR Gallery Desktop — arquitectura y plan

Aplicación de escritorio nativa para Windows, en Rust, que sustituye al panel Node.js
(`F:\GitProyects\AXAR-Admin`, etiqueta git `node-final-pre-rust`, copia verificable en
`F:\Respaldos\AXAR-Admin-node-2026-12-15.bundle`). Informe de auditoría de partida:
`AUDITORIA_AXAR_ADMIN_MIGRACION_RUST.txt` (escritorio de Axel).

Reglas del proyecto (del encargo):
- Sin Tauri ni Electron; sin Node, sin servidor local, sin navegador.
- El proyecto Node se conserva intacto hasta demostrar paridad. La galería pública no se toca.
- El manifest `schemaVersion: 1` NO cambia (la galería pública depende de él).
- Ninguna fase se da por terminada sin sus pruebas. Pruebas simuladas y reales, separadas y rotuladas.
- Ninguna credencial en código, instalador, registros ni interfaz. Cuando haga falta una, se detiene esa
  parte y se explica (ver «Credenciales por fase»).

## 1. Interfaz: egui / eframe (decisión y justificación)

Candidatos para una interfaz 100 % nativa en Rust:

| Opción | Qué es | Veredicto para este proyecto |
|---|---|---|
| **egui + eframe** | Modo inmediato, dibujo propio por GPU (OpenGL o wgpu/DX12), licencia MIT/Apache | **Elegida** |
| Slint | Declarativa, muy cuidada | Licencia: GPLv3, de pago o «royalty-free con atribución obligatoria»; recorta imágenes solo en rectángulos redondeados (el paralelogramo exigiría trucos) |
| iced | Elm, wgpu, MIT | Texto/entrada y animación menos maduros; accesibilidad más débil |
| Dioxus + Blitz | HTML/CSS renderizado de forma nativa | Blitz es pre-alfa: riesgo alto |
| wry/WebView2 directo | Lo que usa Tauri por debajo | Es una web dentro de una ventana: contradice el encargo de una app nativa |
| WinUI 3 / Win32 (crate `windows`) | Nativo de Microsoft | Rust poco maduro; coste de desarrollo muy alto |

Por qué egui encaja con la identidad visual de AXAR:
- **Paralelogramos exactos.** egui permite dibujar mallas con textura (`epaint::Mesh`). Un paralelogramo con
  imagen es una malla de 4 vértices con coordenadas de textura: reproduce `clip-path: polygon(...)` sin trucos.
- **Vista previa PC/Teléfono.** El lienzo se compone en un espacio virtual de 1440 o 390 unidades y se escala:
  equivale a las unidades de contenedor (`cqw`/`cqh`) del CSS.
- **Transiciones.** Interpolación propia con las mismas curvas (`cubic-bezier(0.7, 0, 0.2, 1)`, 0,2–0,7 s) y
  repintado solo mientras hay animación: en reposo la CPU está a cero.
- **Seguridad y mantenimiento.** Una sola cadena de herramientas (Rust), sin motor web que actualizar.
- **Rendimiento.** Medido en el prototipo (fase 1): se elige `glow` (OpenGL) frente a `wgpu` (DX12) por arranque
  0,3–0,7 s frente a ~1 s, 150 MB frente a 350 MB de memoria y 0 % de CPU en reposo (ver docs/PROTOTIPO-UI.md).
- Accesibilidad: AccessKit (lector de pantalla) y teclado completo; arrastrar y soltar desde el Explorador
  (winit); selector de archivos nativo (`rfd`).

**Limitaciones conocidas, declaradas antes de sustituir nada:**
1. *Jost variable.* (Corregido tras el prototipo, fase 1) egui 0.38 SÍ aplica ejes de fuente variable: se usa la Jost
   variable con los pesos exactos del CSS (licencia OFL conservada en `recursos/`). Las flechas y símbolos que Jost no
   trae se leen de Segoe UI Symbol del propio Windows, sin distribuirla.
2. *`filter: grayscale()` de los paneles.* Se resuelve con una copia en grises de la textura (solo portada) o
   un sombreador; el prototipo decide cuál.
3. *Texto sin composición tipográfica avanzada.* Suficiente para español e inglés; no hay ligaduras.
4. *Aspecto por defecto.* egui parece «herramienta de desarrollo» si se usa tal cual: todos los controles
   (botones, filtros, diálogos, cajón, avisos) se dibujan con componentes propios y el tema AXAR.

## 2. Estructura del código

Un workspace con módulos independientes; las dependencias van siempre hacia el núcleo.

```
AXAR-Gallery-Desktop\
  Cargo.toml                workspace
  crates\
    axar-core\              núcleo sin E/S ni red: tipos del manifest (serde), validación, funciones puras
                            de cambio, nombres saneados, firma real de archivo, errores de dominio
    axar-imaging\           compresión: decodificar, EXIF/orientación, sRGB, redimensionar, candidatos
                            WebP/AVIF/sin pérdida, SSIM/PSNR, umbral, limpieza de metadatos
    axar-imagekit\          trait `Almacen` (subir/borrar/listar/purgar/leer manifest), cliente real
                            (HTTPS, rustls) e ImageKit FALSO con inyección de fallos (feature `testkit`)
    axar-sync\              persistencia y concurrencia: cola de operaciones, revisión, reintentos,
                            protocolo multiusuario (ver §4), borradores, archivos sueltos, registro
    axar-secrets\           Windows Credential Manager, «paquete de acceso» cifrado, zeroize
    axar-update\            comprobación, descarga y verificación de versiones; anti-degradación
    axar-ui\                egui: tema AXAR, componentes, vista previa de la galería, secciones, i18n
    axar-app\               binario: une todo, registro/diagnóstico, ciclo de vida
    axar-tools\             binario de desarrollo: generar claves del actualizador, firmar versiones,
                            ejecutar pruebas de contrato
  installer\                script del instalador (Inno Setup), iconos
  .github\workflows\        compilación y publicación de versiones
  docs\                     este documento, PARIDAD.md, PROTOTIPO-UI.md, SEGURIDAD.md
  recursos\                 fuentes Jost (variable), iconos, fotos de muestra (solo pruebas)
```

Datos de usuario (nunca se borran al actualizar): `%APPDATA%\AXAR Gallery Desktop\` (preferencias, registro
rotativo, identificador de instalación). Credenciales: Windows Credential Manager (no están en esa carpeta).

## 3. Distribución ≠ autorización

El instalador es lo que se reparte; **no da ningún poder**. Quien instala la app no puede administrar la
galería hasta tener credenciales de ImageKit. Consecuencias de diseño:
- El ejecutable no contiene ninguna credencial (ni clave privada ni datos de la cuenta). Aunque el repositorio
  de publicación sea público y cualquiera descargue el instalador, no obtiene acceso.
- La autorización es la **clave privada de ImageKit** guardada en el Credential Manager de cada usuario.
- **Paquete de acceso** (`.axaraccess`): para incorporar a alguien, la app de quien administra el acceso
  exporta un archivo cifrado (Argon2id + XChaCha20-Poly1305, contraseña de un solo uso que se entrega por otro
  canal) con la dirección de ImageKit y la clave. El nuevo integrante lo importa en su app, que lo guarda en
  su Credential Manager y descarta el archivo. La clave nunca se pega en chats ni se escribe en archivos
  en claro, y no pasa por la interfaz salvo en esa pantalla de importación.
- **Honestidad sobre el alcance:** la clave privada de ImageKit da acceso a toda la cuenta y no consta que
  ImageKit permita claves acotadas por usuario (se verifica en la fase 4). Por tanto, retirar a alguien =
  **rotar la clave** en ImageKit y reenviar un paquete nuevo a los demás. La app detecta el rechazo (401/403) y
  muestra «Acceso revocado o clave no válida» con el paso siguiente. Sin gestión de usuarios, sin servidor.
- Cada instalación tiene un identificador aleatorio y un nombre visible elegido por la persona. No es
  seguridad: sirve para el registro y para saber quién tiene el turno de edición (§4).

## 4. Concurrencia con varias personas (sin suponer atomicidad de ImageKit)

ImageKit no documenta «escribir solo si no cambió». El diseño no la supone; por capas, de la más débil a la
más fuerte, y se comprueba en la fase 4 qué ofrece de verdad:
1. **Revisión optimista** (heredada): cada acción lleva la revisión base; se relee con marca única `?v=` y se
   exige que coincida; lecturas viejas se reintentan (800 ms, 2 s) y, si siguen viejas, se detiene sin escribir.
2. **Turno de edición cooperativo («lease»):** un archivo de control `/axar-gallery/_control/turno.json`
   (propietario, fecha de caducidad corta, latido). Se crea subiendo con `overwriteFile=false`; si el archivo
   existe, la subida falla y esa falla ES la exclusión mutua. *Hipótesis a comprobar en real:* que ImageKit
   rechace de verdad la subida duplicada. Si no, esta capa se desactiva y se documenta.
3. **Verificación tras escribir con reconciliación por intención:** tras guardar el manifest se vuelve a leer
   (con retardos) y se compara el contenido con lo escrito. Si otra persona escribió en medio (revisión mayor
   o contenido distinto con la misma revisión), no se da por buena la escritura: cada operación se expresa
   como una *intención* (p. ej. «añadir pieza X», «destacar Y») y se **reaplica sobre la versión nueva** con
   revisión siguiente; si la intención ya está presente, no se duplica.
4. **Sin pérdida silenciosa:** los archivos que quedaron huérfanos tras un cruce aparecen en «Archivos sueltos»
   y en el registro; nada se borra sin decirlo.
El ImageKit falso permite **inyectar carreras** (dos escritores, caché vieja, respuesta perdida) para demostrar
cada capa. Las pruebas de contrato reales se hacen en una carpeta de pruebas dedicada, nunca en la galería real.

## 5. Procesamiento de imágenes

Se reconstruye el pipeline actual sin cambiar criterios: SSIM global ≥ 0,99; SSIM de la peor zona 64×64 ≥ 0,97;
PSNR ≥ 40 dB (y del alfa si hay transparencia); lado máximo 3840 px sin ampliar; nunca mayor que el original;
transparencia conservada; formato por firma real; EXIF/GPS fuera; orientación EXIF aplicada.
Candidatos: WebP con pérdida, AVIF y WebP sin pérdida (`image`, `webp`, `ravif`, `fast_image_resize`, gestión
de color en Rust puro). **Los resultados no se suponen iguales a sharp:** un banco de comparación ejecuta ambos
motores sobre las mismas fotos y documenta diferencias de peso, calidad y velocidad (`docs/COMPRESION-RUST-VS-SHARP.md`)
antes de aprobar el motor nuevo. Si Rust queda por debajo del umbral en algún caso, se recalibra el rango de
calidades, no el umbral.

## 6. Seguridad

- Credenciales: Windows Credential Manager (DPAPI del usuario), `zeroize` en memoria, nunca en la interfaz
  salvo la pantalla de importación, nunca en registros (los tipos secretos no implementan `Debug`/`Display`).
- Sin puertos locales: no hay superficie de red de escucha.
- Archivos: firma real, límites (60 MB, 120 MP), formatos permitidos, SVG/animaciones rechazados, nombres
  generados `[a-z0-9-]`, rutas validadas.
- Operaciones destructivas: confirmación explícita, cola serializada y registro.
- Auditoría de dependencias (`cargo-audit`, `cargo-deny`) en cada compilación.
- Permisos mínimos: la app solo abre archivos elegidos por el usuario; sin ejecutar procesos salvo el
  instalador ya verificado.

## 7. Actualizaciones desde GitHub

Repositorio público independiente (solo publicación): `axar-gallery-desktop-releases` (nombre provisional).
El código fuente sigue en el repositorio privado. **Ningún token dentro del ejecutable.**

Cada versión publica: instalador, `latest.json`, `latest.json.sig` y notas.
- `latest.json` (ES/EN): `version`, `sequence` (entero creciente), `pub_date`, `notes_es`, `notes_en`,
  `url` del instalador, `sha256`, `size`.
- Firma **Ed25519** separada sobre los bytes exactos de `latest.json`. La app incluye solo la(s) clave(s)
  pública(s) (una activa y una de reserva para rotación). La clave privada no está en ningún repositorio ni
  en el instalador: vive en un secreto de GitHub Actions y en una copia cifrada fuera de línea.
- La firma cubre el `sha256` del instalador, así que cambiar un solo byte del instalador lo invalida.
- **Anti-degradación:** se rechaza `version` ≤ instalada y `sequence` ≤ la mayor vista (guardada localmente);
  una firma válida de una versión vieja no sirve.
- Flujo: al iniciar y cada pocas horas → descarga `latest.json` → verifica firma → si es nueva, aviso
  arriba a la derecha (versión instalada, nueva, notas, «Actualizar ahora») → descarga con progreso →
  verifica `sha256` → lanza el instalador en modo silencioso (cierra y reabre la app) → resultado visible.
- Instalar no toca `%APPDATA%\AXAR Gallery Desktop\` ni el Credential Manager.
- GitHub Actions (repositorio privado): al crear una etiqueta `v*` → compila en Windows, ejecuta pruebas,
  genera el instalador, calcula `sha256`, firma `latest.json` con la clave del actualizador y publica el
  Release en el repositorio público con un token de alcance mínimo (solo ese repositorio).

## 8. Instalador

Inno Setup (gratuito, estable, silencioso por línea de comandos). Instalación **por usuario** (sin
administrador) en `%LOCALAPPDATA%\Programs\AXAR Gallery Desktop`, accesos directos en menú Inicio y escritorio
(opcional), icono y versión de AXAR, `AppId` fijo, desinstalación limpia (conserva datos y credenciales salvo
que la persona lo pida). Firma de código de Windows: opcional al principio (ver credenciales); sin ella,
SmartScreen avisará, pero la integridad de las actualizaciones la garantiza la firma Ed25519.

## 9. Plan por fases y criterio de «terminada»

| Fase | Contenido | Se da por terminada cuando |
|---|---|---|
| 0 | Respaldo y preparación | Commit, etiqueta y copia verificada del panel Node; esqueleto que compila ✔ |
| 1 | Arquitectura y prototipo de interfaz | Ventana egui con tema, Jost, paralelogramos, 5 secciones de muestra, PC/Teléfono, claro/oscuro, ES/EN, animaciones; medidas de arranque/RAM/binario; limitaciones documentadas |
| 2 | Núcleo y manifest | Tipos, validación, funciones puras, nombres, firma de archivo; pruebas portadas (manifest y validación) |
| 3 | Procesamiento de imágenes | Pipeline + SSIM/PSNR + pruebas portadas + informe Rust vs sharp |
| 4 | Cliente ImageKit y sincronización | Trait, cliente, falso con fallos, cola, revisión, reintentos, turno, reconciliación; pruebas simuladas portadas; **pruebas de contrato reales** (necesitan credencial) |
| 5 | Aplicación gráfica | Interfaz conectada al núcleo, subida con arrastrar y soltar, cajón, avisos, registro |
| 6 | Cinco secciones | Paridad funcional con el panel Node, cada sección con sus pruebas |
| 7 | Seguridad y credenciales | Credential Manager, paquete de acceso, revisión de seguridad con pruebas |
| 8 | Instalador | Instalar, actualizar y desinstalar en limpio, probado |
| 9 | Actualizaciones de GitHub | Firma, anti-degradación, flujo completo contra un repositorio de prueba |
| 10 | Pruebas completas y distribución | Matriz de paridad completa, banco de rendimiento, primer Release real |

## 10. Credenciales por fase (se pedirán cuando toque, nunca antes)

| Fase | Credencial | Para qué | Dónde se obtiene | Cómo se guarda |
|---|---|---|---|---|
| 4 | Clave privada y dirección de ImageKit (pueden ser las actuales) | Pruebas de contrato en una carpeta de pruebas y uso real | Panel de ImageKit → Developer options → API keys | La pegas tú en la pantalla de la app; va al Credential Manager (DPAPI) |
| 8 | Certificado de firma de código de Windows (opcional) | Evitar la advertencia de SmartScreen | Autoridad certificadora o servicio de firma administrada | Secreto de GitHub Actions; nunca en el repositorio |
| 9 | Par de claves Ed25519 del actualizador | Firmar `latest.json` | Lo genera `axar-tools` en tu equipo | Privada: secreto de GitHub Actions + copia cifrada fuera de línea. Pública: dentro de la app |
| 9 | Nombre del repositorio público de publicación y un token de alcance mínimo | Publicar Releases desde Actions | Tu cuenta de GitHub (token «fine-grained», permiso de contenido solo en ese repositorio) | Secreto de GitHub Actions |

## 11. Riesgos técnicos

1. Paridad de compresión Rust frente a sharp (peso, calidad, velocidad de AVIF).
2. Que ImageKit no rechace la subida duplicada: sin turno cooperativo, solo quedan las capas 1, 3 y 4.
3. Fidelidad visual de egui: mitigada con el prototipo antes de comprometer las secciones.
4. Instalador sin firma de código: advertencia de SmartScreen.
5. Pérdida de la clave del actualizador: copia cifrada fuera de línea y clave de reserva en la app.
6. Mantener las dos implementaciones hasta la paridad: se usa la matriz de `PARIDAD.md`.
