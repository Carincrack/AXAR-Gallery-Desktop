# Prototipo de interfaz (fase 1): egui + eframe

Estado: **terminado (fase 1)**. Medidas reales del 15-12-2026.

## Cómo ejecutarlo

```
export CARGO_TARGET_DIR=F:/build-cache/target-ui
cargo run -p axar-ui --release --example prototipo            # glow (OpenGL), por defecto
AXAR_RENDER=wgpu cargo run -p axar-ui --release --example prototipo   # wgpu forzado a DX12
AXAR_GUION=capturas …   # recorre la interfaz, guarda docs/capturas/*.png y se cierra
AXAR_GUION=medir …      # mide arranque, animación, memoria y CPU en reposo y se cierra
cargo test -p axar-ui --lib
```

Todo lo que hay detrás de la interfaz está **simulado** en `examples/prototipo.rs` (ImageKit, compresión,
publicación, actualizaciones). Las fotos son las 12 de muestra de la galería, copiadas en
`recursos/muestras/` **solo para el prototipo: su licencia no está confirmada y no se distribuyen**.

## Arquitectura de la capa de interfaz (`crates/axar-ui`)

| Módulo | Qué hace |
|---|---|
| `tema` | Colores del CSS (marco del editor siempre oscuro; paleta del lienzo oscura/clara), medidas y duraciones/curvas |
| `tipografia` | Jost variable (OFL) con los pesos exactos del CSS; respaldo de símbolos |
| `animacion` | `cubic-bezier` como los navegadores; `Animador` que solo pide repintar mientras hay transición; «reducir animaciones» |
| `geometria` | Lienzo virtual (1440/390), `clamp()`/`cqw`, paralelogramos (`clip-path`), `object-fit`, flex de los paneles, filas justificadas, recortes |
| `componentes` | Chip/botón en paralelogramo, segmentado, campo, casilla, selector, hueco, sello, progreso, foco visible, AccessKit |
| `i18n` | Textos ES/EN declarados una vez por clave (si falta un idioma, no compila) |
| `modelo` | **Frontera**: modelos de vista propios, `Orden` (interfaz → app) y `Evento` (app → interfaz) por `mpsc` |
| `texturas` | Sube a la GPU los píxeles que llegan por `Evento::Imagen`; copia en grises para la portada |
| `vista_previa/*` | Lienzo y las 5 secciones (portada, destacadas, galería, equipo, marca) |
| `barra`, `cajon`, `avisos` | Barra fija, cajón de subida, avisos/actualización/diálogos |
| `app` | `AxarApp` (`eframe::App`): estado, bucle de fotograma, arrastrar y soltar, medición |
| `sistema` | Windows: `SPI_GETCLIENTAREAANIMATION`, memoria y CPU del proceso |

Frontera: la interfaz no depende de ningún otro crate del workspace. `axar-app` (fase 5) traducirá
`Orden` → llamadas a `axar-sync`/`axar-imaging` y sus resultados → `Evento`. La interfaz nunca
decodifica imágenes: recibe `Pixeles` ya hechos.

## Decisiones tomadas sin preguntar (y por qué)

1. **Jost variable en vez de instancias estáticas.** El encargo pedía generar instancias 300/400/500 con
   `fontTools`. Se comprobó que **egui 0.38 aplica ejes de fuentes variables** (`FontTweak::coords`), lo
   que permite usar los pesos EXACTOS del CSS (200, 300, 350, 400, 450, 500, 600), sin redondear 350→300/400.
   Por eso se usa la misma Jost variable de la web (`@fontsource-variable/jost` 5.3.1, subconjuntos latin y
   latin-ext), convertida de WOFF2 a TTF sin tocar contornos con `examples/convertir_woff2.rs`
   (`woff2-patched`). Licencia OFL en `recursos/fuentes/OFL-Jost.txt`. Además, `fontTools` no estaba
   instalado en `F:\PyTools\imgenv` (sin pip) y no se quiso instalar nada desde PyPI.
   La limitación n.º 1 de ARQUITECTURA.md («egui no aplica ejes de fuente variable») **ya no es cierta**.
2. **Símbolos (← → ↑ ↓ ◐ ▶).** Ni Jost ni la fuente de respaldo de egui los traen. Se lee Segoe UI Symbol
   del propio Windows en tiempo de ejecución (no se distribuye), igual que hace el navegador.
3. **Gris de la portada** (`filter: grayscale(1) brightness(.45)` con transición de 0,5 s): textura en
   color teñida por el brillo + copia en grises encima con opacidad = cantidad de gris. Como `grayscale(g)` es
   lineal en `g`, el resultado coincide con el CSS en los extremos y durante la transición. Sin sombreadores
   propios (sirve igual en glow y wgpu). Coste: una textura más por cada imagen de la portada (4).
4. **Logo del equipo.** La web lo enseña al pasar el ratón; el panel Node lo enseña siempre. Aquí se ve
   siempre (para poder cambiarlo) pero atenuado al 55 %, y a color al pasar por la fila: reproduce la idea de
   la web sin esconder el control.
5. **Sello «Destacada» y controles.** En el CSS el sello (z-index 3) tapa los botones «← →». Aquí se oculta
   mientras se ven los controles.
6. **Editar** no abre ventana en el prototipo (fase 6); avisa de ello.

## Mediciones

Equipo: i9-10900K, RTX 4070 Ti (controlador NVIDIA 621.47), 16 GB, Windows 11 Pro, pantalla al 100 % (ppp 1,0),
ventana 1440×900 con la vista en PC (1440), **12 fotos de muestra cargadas** (decodificadas a 1600 px como
máximo, 91,1 MB de texturas: color + mipmaps, más la copia en gris de las 4 de la portada).
Método: `AXAR_GUION=medir` (ver `examples/prototipo.rs`). Cada renderizador se compiló aparte
(`--no-default-features --features render-glow` / `render-wgpu`) y se ejecutó dos veces (glow, cuatro).
El renderizador real se comprobó en el propio proceso: glow → «OpenGL 3.3.0 NVIDIA 621.47»; wgpu → «Dx12».

- **Arranque**: desde que Windows crea el proceso hasta que se presenta el primer fotograma con contenido.
  Las 12 fotos ya estaban cargadas en ese mismo fotograma (se decodifican en paralelo durante el arranque),
  salvo en una corrida de glow (1,13 s).
- **Animación**: 8 s cambiando el panel activo de la portada cada 0,9 s (la transición flex de 0,7 s).
  «Intervalo» = tiempo entre fotogramas (vsync a 60 Hz = 16,67 ms). «CPU de la interfaz» = lo que tarda
  `AxarApp::ui` (composición + teselado lo hace eframe aparte).
- **Reposo**: CPU del proceso (núcleo + usuario, `GetProcessTimes`) en 20 s a partir del segundo 50, sin tocar
  nada; memoria al final de ese intervalo (≈ 70 s tras el arranque).

| Medida | glow (OpenGL) | wgpu (DX12) |
|---|---|---|
| Tamaño del ejecutable release (solo ese renderizador) | **6 569 472 B (6,3 MiB)** | 11 446 272 B (10,9 MiB) |
| Arranque hasta el primer fotograma | **0,33 – 0,73 s** (0,58 / 0,33 / 0,68 / 0,73) | 0,92 – 1,04 s (1,04 / 0,92) |
| Intervalo animando, media / p95 | 16,66 – 16,75 / 16,9 – 17,7 ms (*) | 16,67 – 17,09 / 16,8 – 17,2 ms |
| CPU de la interfaz por fotograma animando, media / p95 | 0,33 – 0,47 / 0,41 – 0,70 ms | 0,35 – 0,42 / 0,41 – 0,61 ms |
| CPU en reposo | **0,000 %** (las 4 corridas) | 0,08 – 0,16 % de un núcleo (0,004 – 0,008 % del equipo) |
| Memoria en reposo al minuto: conjunto de trabajo | **142 – 155 MB** (y 202 MB en la 1.ª corrida) | 339 – 359 MB |
| Memoria en reposo al minuto: privada (commit) | **352 – 384 MB** (412 MB en la 1.ª) | 585 – 601 MB |

(*) Dos corridas de glow tuvieron un tirón aislado (p95 32 ms y un máximo de 253 ms con 173 ms de CPU en
un fotograma): coincide con la carga de las fotos / otro proceso del equipo; las otras dos, máximo 17–31 ms.
El ejecutable con los dos renderizadores (lo que da `cargo build` por defecto) pesa 11 746 304 B.

La memoria privada incluye la que el controlador gráfico reserva dentro del proceso (copias de texturas y
búferes). Sin fotos el número baja en proporción a los 91 MB de texturas.

### Decisión: **glow**

A igualdad de fluidez (los dos van clavados a 60 Hz y la interfaz gasta < 0,5 ms por fotograma), glow
gana en todo lo que nota el usuario y en lo que pide el proyecto: arranca en la mitad de tiempo, ocupa
**la mitad de memoria** (≈ 150 MB frente a ≈ 350 MB de conjunto de trabajo), el ejecutable pesa 4,6 MiB
menos y en reposo no gasta **nada** de CPU (wgpu deja algo de actividad residual de DX12, aunque ínfima).
egui no necesita nada de lo que ofrece wgpu (sombreadores propios, cómputo).

Riesgo conocido de glow y cómo cubrirlo: depende del OpenGL del controlador. En equipos con controladores
viejos de Intel, máquinas virtuales o Escritorio remoto puede no haber OpenGL 3.3 (wgpu tendría DX12 o WARP).
Propuesta para la fase 5: compilar solo glow y, si `run_native` falla al crear el contexto, mostrar un error
claro; si eso resultara frecuente, compilar los dos y reintentar con wgpu (coste: +5,2 MiB de ejecutable).

## Fidelidad frente al panel actual

Comparado con las capturas del panel Node (Edge, 1440 px) y con `AXAR-Admin/public/estilos.css`.
**Exacto** = mismas medidas, colores, curvas y comportamiento; **aproximado** = se ve y funciona igual a simple
vista pero hay una diferencia concreta; **imposible / no hecho** = no se reproduce, con el motivo.

| Elemento | Resultado | Detalle |
|---|---|---|
| Colores (marco del editor y paletas oscura/clara del lienzo) | Exacto | Copiados del CSS; el tema claro solo cambia el lienzo, como en el panel |
| Fuente Jost y pesos 200–600 | Exacto | Misma fuente variable y mismos pesos; ver «Decisiones», 1 |
| Rasterizado del texto | Aproximado | egui rasteriza con su propio motor (sin ClearType ni hinting de DirectWrite): las letras se ven algo más suaves/gruesas que en Edge a 100 % |
| Paralelogramo `polygon(13px 0,100% 0,calc(100% - 13px) 100%,0 100%)` | Exacto | Misma geometría en chips, botones, filtros y tarjetas; borde suavizado a mano (1 px) |
| Barra fija: marca, sello, revisión, Borradores (n), Registro (rojo con errores), Recargar | Exacto | Pasa a 3 filas por debajo de 1100 px |
| Enlaces a secciones con la actual resaltada | Exacto | Se resalta la sección que está en pantalla al desplazarse |
| Ver como / Tema / Idioma | Exacto | Solo cambian la vista previa, en memoria |
| Aviso fijo «Cuándo se ve en la web» | Exacto | |
| Lienzo virtual 1440/390 que se reduce (cqw) | Exacto | Nunca amplía; en teléfono, una columna |
| Rótulo, ayuda y contador de cada sección | Exacto | |
| Portada: 4 paneles con recorte exacto | Exacto | Malla con textura recortada al polígono, no rectángulos |
| Portada: gris + brillo 0,45 de los inactivos | Exacto | `grayscale()` es lineal: color teñido + copia en gris con opacidad (ver «Decisiones», 3) |
| Portada: flex 0,7 s `cubic-bezier(0.7,0,0.2,1)` | Exacto | La misma curva resuelta como en el navegador; probado |
| Portada: rótulo con retardo 0,25 s, degradados `::after`, rayas de huecos vacíos | Exacto | |
| Rótulo AXAR GALLERY, fichas de panel con su nota de origen y aviso de orden | Exacto | |
| Destacadas: 3 tarjetas inclinadas + «Añadir a Destacadas» rayada | Exacto | |
| Galería: filtros que funcionan y filas justificadas | Exacto | Mismo algoritmo que flexbox con `::after` de crecimiento 100000; probado |
| Galería: controles al pasar el ratón o con el foco de teclado dentro | Exacto | |
| Sello «Destacada» sobre los controles | Aproximado | En el CSS tapa «← →»; aquí se oculta mientras se ven los controles |
| Equipo: logo al pasar el ratón | Aproximado | Siempre visible al 55 % y a color al pasar (en la web, oculto hasta pasar) |
| Equipo: subir/cambiar/quitar logo, ordenar, añadir integrante | Exacto | |
| Marca: rejilla `auto-fill minmax(220px)`, logo con contain, ficha de tamaño | Exacto | |
| Cajón de 500 px con sombra | Aproximado | La sombra es un degradado propio, no `box-shadow` con desenfoque gaussiano |
| Arrastrar y soltar sobre la ventana | Aproximado | Funciona, pero winit 0.30 no da la posición del cursor mientras se arrastra desde el Explorador: se usa la última posición conocida del ratón y, si no cae en una zona, el destino del cajón |
| Selector de archivos | Exacto | Diálogo nativo de Windows (`rfd`), como el `<input type=file>` |
| Informe de compresión (tamaños, formato, SSIM, PSNR, veredicto) | Exacto en forma | Los números son simulados; la tabla «Ver los N intentos» es un desplegable con datos ficticios |
| Título, autor, tipo, destacada, texto alternativo ES/EN obligatorio | Exacto | Publicar desactivado sin ambos textos; aviso «falta» bajo cada uno |
| Áreas de texto redimensionables | Aproximado | Alto fijo de 3 líneas; sin el asa de redimensionar del navegador |
| Borrador visible en su sitio de la vista previa | Exacto | Con sello «Borrador · sin publicar» |
| Error persistente rojo con Reintentar y Cerrar | Exacto | En el aviso y dentro de la tarjeta; el cajón se desplaza hasta el error |
| Confirmación de borrado | Exacto | Ventana modal con el foco en «Cancelar» |
| Registro con contador de errores | Exacto | |
| Avisos abajo a la izquierda | Exacto | Los informativos se van solos a los 8 s; los errores no |
| Desenfoque de fondo (`backdrop-filter`): barra al 94 % + `blur(10px)`, fondo de diálogos `blur(3px)` | Imposible sin sombreador propio | egui no puede leer lo ya pintado para desenfocarlo. Barra opaca (con 94 % apenas se nota) y fondo de diálogo oscuro sin desenfoque |
| Sombras de avisos y diálogos (`box-shadow` 40–60 px) | Aproximado | Sombra de egui (`Shadow`), de forma y caída parecidas pero no gaussiana exacta |
| Aviso de actualización arriba a la derecha | Nuevo | No existe en el panel Node; mismo lenguaje visual que los avisos |
| Seleccionar y copiar texto de la vista previa | No hecho | Los textos se pintan como gráficos; los campos sí permiten seleccionar y copiar |
| Buscar en la página (Ctrl+F) | Imposible sin trabajo propio | No hay buscador de página en egui |
| «Editar» una pieza | No hecho | Llega en la fase 6; avisa al pulsarlo |
| Mezcla de colores | Exacto a efectos prácticos | egui mezcla en espacio gamma, igual que los navegadores en CSS |
| Desplazamiento suave | Aproximado | El de egui, no el del navegador (inercia distinta) |
| Teclado: Tab/Mayús+Tab, Intro/Espacio, Esc cierra cajón y diálogos | Exacto | Anillo de foco visible propio (paralelogramo en chips) |
| Lector de pantalla | Aproximado | AccessKit con nombre y papel de cada control; sin las regiones `aria-live` del panel para avisos |
| «Reducir animaciones» de Windows | Exacto | `SPI_GETCLIENTAREAANIMATION` → todas las transiciones saltan al final (como `prefers-reduced-motion`) |

## Pruebas

`cargo test -p axar-ui --lib` → `test result: ok. 22 passed; 0 failed` (15-12-2026). Cubren: curvas, transiciones con retardo y cambio a mitad,
«reducir animaciones», lienzo virtual y `clamp`/`cqw`, paralelogramo exacto y punto dentro, recortes de
segmentos y franjas, `object-fit: cover`, reparto de paneles con solape, filas justificadas como flexbox en
PC y teléfono, i18n completo y marcadores, regla de texto alternativo, canales, fuentes TTF válidas, gris.

## Capturas (`docs/capturas/`, generadas con `AXAR_GUION=capturas`, `ViewportCommand::Screenshot`)

| Archivo | Qué muestra |
|---|---|
| `01-oscuro-pc.png` | Tema oscuro, vista PC: barra, aviso fijo, portada con el panel activo a color y los demás en gris |
| `01b-oscuro-pc-galeria-controles.png` | Galería con filtros y los controles de dos piezas (como al pasar el ratón) |
| `01c-oscuro-pc-equipo-marca.png` | Equipo: integrantes, logos atenuados, controles, «Añadir integrante» |
| `02-claro-pc-ingles.png` | Tema claro e inglés (solo cambia el lienzo; el editor sigue oscuro, como en el panel) |
| `03-oscuro-telefono.png` | «Ver como teléfono»: lienzo de 390 en una columna |
| `04-cajon-subida.png` | Cajón con un borrador: informe de compresión y campos; el borrador en su sitio en Destacadas; chip «Borradores (1)» |
| `05-aviso-actualizacion.png` | Aviso de actualización disponible (versiones, novedades, botones) |
| `05b-actualizacion-descargando.png` | Actualización descargando con progreso |
| `06-error-persistente.png` | Publicación fallida: error rojo persistente en la tarjeta y en los avisos, con Reintentar y Cerrar |

## Limitaciones del prototipo

- Todo lo que hay detrás está simulado (sin red, sin claves, sin ImageKit, sin compresión real).
- El simulador solo decodifica JPG y PNG (WebP/AVIF/TIFF dan un error claro en la tarjeta).
- «Editar» y la tabla real de intentos llegan en fases posteriores.
- Sin desenfoque de fondo; sombras aproximadas; arrastrar y soltar sin posición del cursor (ver tabla).
- La hora del registro del simulador es UTC (la app real usará la hora local).
