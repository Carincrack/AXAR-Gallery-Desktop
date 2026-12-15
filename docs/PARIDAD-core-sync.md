# Paridad de axar-core, axar-imagekit y axar-sync con el panel Node

Referencia: `F:\GitProyects\AXAR-Admin` en el tag `node-final-pre-rust` (solo lectura).

Leyenda: 🟦 = **SIMULADA** y pasando (ImageKit falso en memoria o servidor HTTP local de
prueba). ⬜ = prueba REAL preparada (`#[ignore]`), **sin ejecutar**: no hay claves en esta fase.
Ninguna prueba de esta tabla ha tocado ImageKit real.

Resultado de la última ejecución: `cargo test -p axar-core -p axar-imagekit -p axar-sync` →
79 pasan, 0 fallan, 6 ignoradas (las REALES). `cargo clippy … --all-targets --all-features
-- -D warnings` sin avisos. `cargo fmt --check` limpio.

## axar-core (fase 2)

| Origen Node | Prueba Rust | Estado |
|---|---|---|
| `galeria.test.js` · «validación del esquema: detecta lo que falta o sobra» | `axar-core/tests/fixtures_node.rs::validacion_igual_que_node_caso_a_caso` (60+ casos generados con `validarManifest` real: mismos mensajes, mismo orden) y `axar-sync/tests/paridad_galeria.rs::g13_…` (port directo) | 🟦 |
| `manifest.js` · funciones puras + `JSON.stringify(m, null, 2)` | `fixtures_node.rs::cambios_puros_y_serializacion_iguales_que_node` (16 pasos; idénticos byte a byte donde el orden de claves coincide, por valor en todos) | 🟦 |
| `nombres.js` | `fixtures_node.rs::nombres_iguales_que_node` + `nombres::pruebas` | 🟦 |
| `firma.js` | `fixtures_node.rs::firma_igual_que_node` + `firma::pruebas` | 🟦 |
| `Date.parse` (validez de fechas) | `fixtures_node.rs::fechas_iguales_que_date_parse` | 🟦 |

Los fixtures se regeneran con `node crates/axar-core/tests/fixtures/generar.mjs F:/GitProyects/AXAR-Admin`
(solo importa módulos de AXAR-Admin; no escribe en él).

Diferencias declaradas con Node (deliberadas):
- `firma`: además de GIF/WebP/AVIF animados, se rechaza **APNG** (Node lo dejaba pasar).
- `validar`: un elemento `null` dentro de una sección da «sección[i]: no es un objeto» (Node se caía).
- `Date.parse`: se aceptan los formatos ECMAScript (ISO y variantes); los formatos «de prosa»
  heredados de V8 se rechazan (el manifest solo usa `toISOString`).
- Editar con un autor inexistente: igual que Node, lo rechaza la validación (`Invalido`, 400).

## axar-sync: `pruebas/galeria.test.js` (13) → `axar-sync/tests/paridad_galeria.rs`

Cada caso se ejecuta dos veces: modo `Node` (solo la capa 1, `ConfigConcurrencia::panel_node()`)
y modo `Multiusuario` (capas 1–4, turno por sondeo de capacidades). Mismo resultado esperado.

| Caso Node | Prueba Rust | Estado |
|---|---|---|
| publicar: sube la imagen a su carpeta y escribe un manifest válido | `g01_…` | 🟦 |
| sin texto alternativo en los dos idiomas no se publica (y no se sube nada) | `g02_…` | 🟦 |
| revisión vieja: 409 y no se pisa nada | `g03_…` | 🟦 |
| si alguien guarda mientras se sube la imagen, se retira y se avisa | `g04_…` | 🟦 |
| si falla la escritura del manifest, la imagen se retira y la galería queda como estaba | `g05_…` | 🟦 |
| si falla el manifest Y la retirada: mensaje accionable y nada roto | `g06_…` | 🟦 |
| respuesta perdida al guardar el manifest: si se guardó, no se retira la imagen | `g07_…` | 🟦 |
| un archivo que ya existe con el mismo nombre no se sobrescribe nunca | `g08_…` (+ multipart real en `axar-imagekit/tests/cliente_local.rs`) | 🟦 |
| editar, destacar, ordenar y borrar (borrar: primero el manifest) | `g09_…` | 🟦 |
| borrar: si el archivo no se puede borrar, la pieza sale igual y se avisa | `g10_…` | 🟦 |
| equipo: añadir, foto, reemplazar (borra la anterior); portada y marca | `g11_…` | 🟦 |
| un manifest remoto roto no se sobrescribe | `g12_…` | 🟦 |
| validación del esquema: detecta lo que falta o sobra | `g13_…` (+ fixtures de axar-core) | 🟦 |

## axar-sync: `pruebas/secciones.test.js` (9) → `axar-sync/tests/paridad_secciones.rs`

| Caso Node | Prueba Rust | Estado |
|---|---|---|
| Destacadas: publica la pieza ya destacada y se puede quitar | `s01_…` | 🟦 |
| Galería: carpeta del tipo y reordenar dentro de Destacadas | `s02_…` | 🟦 |
| Portada: cada imagen a su panel; sustituir borra y lo dice | `s03_…` | 🟦 |
| Logo de un integrante: quitarlo borra el archivo y lo dice | `s04_…` | 🟦 |
| Lectura vieja del manifest: no se pierde ni se sube nada, y lo dice | `s05_…` | 🟦 |
| Lectura vieja pasajera: se reintenta sola y publica | `s06_…` | 🟦 |
| Lectura vieja justo después de subir la imagen: se retira y lo dice con el nombre | `s07_…` | 🟦 |
| Si alguien guarda mientras se sube, el 409 dice qué imagen se retiró | `s08_…` | 🟦 |
| Si el manifest desaparece tras guardarlo, no se empieza uno vacío encima | `s09_…` | 🟦 |

## Pruebas NUEVAS

### axar-imagekit
| Prueba | Qué comprueba | Estado |
|---|---|---|
| `tests/cliente_local.rs` (6) | cliente real contra servidor HTTP local: multipart + Basic `clave:`, `overwriteFile`, errores 4xx/5xx con detalle saneado y sin la clave, tiempo agotado / conexión cerrada / rechazada → estado 0, lectura pública sin credencial y con `?v=` única, listado paginado no recursivo, purga | 🟦 |
| `tests/falso.rs` (7) | el falso: duplicados (3 modos), fallos inyectados, lecturas viejas, compuertas, ganchos | 🟦 |
| `src/lib.rs` (2) | saneado de detalles; `encodeURIComponent` | 🟦 |
| `tests/contrato_real.rs` (6) | contrato contra ImageKit REAL (subida, rechazo de duplicado, lectura con `?v=`, listado, borrado, purga). Instrucciones en el archivo (`AXAR_IK_CLAVE`, `AXAR_IK_ENDPOINT`, carpeta `/axar-pruebas-contrato/…`) | ⬜ |

### axar-sync: `tests/concurrencia.rs` (18)
| Prueba | Intercalación / fallo | Estado |
|---|---|---|
| `c01` | B escribe encima de A entre su escritura y su verificación → A reaplica; los dos cambios quedan | 🟦 |
| `c02` | escritura de B con base vieja llega tarde → la vigilancia de A reaplica | 🟦 |
| `c03` | publicación de A pisada tarde por un borrado de B → vuelve, sin enlaces rotos | 🟦 |
| `c04` | los dos cambian el MISMO campo → no se pisa a B; A recibe «Pisado» explícito | 🟦 |
| `c05` | dos imágenes al mismo panel de portada → la de A queda en «Archivos sueltos» y se dice con su nombre | 🟦 |
| `c06` | respuesta perdida + relectura sin conexión → «Incierto», no se borra ningún archivo | 🟦 |
| `c07` | respuesta perdida en una edición → se confirma releyendo, sin escritura duplicada | 🟦 |
| `c08` | lecturas viejas en la verificación → ninguna reaplicación falsa | 🟦 |
| `c09` | cola: 40 publicaciones desde 4 hilos → 40 piezas, revisión 40, ninguna huérfana | 🟦 |
| `c10` | con turno: la segunda persona espera; conflicto explícito y luego éxito | 🟦 |
| `c11` | turno ocupado → se rinde con el nombre de quien lo tiene (423) | 🟦 |
| `c12` | turno caducado tomado por dos a la vez (los dos llegan al borrado) → gana exactamente uno | 🟦 |
| `c13` | almacén con rechazo NO atómico → la relectura deja un solo propietario | 🟦 |
| `c14` | almacén que sobrescribe → turno desactivado y registrado; la sonda se borra | 🟦 |
| `c15` | turno perdido antes de escribir → no se escribe y la imagen se retira | 🟦 |
| `c16` | latido, caducidad por margen, retirada del propio turno caducado, pérdida ante otro | 🟦 |
| `c17` | **todas las intercalaciones sin turno**: A detenida en 5 puntos de su publicación × B publica / destaca / borra (15 casos). Invariantes: nunca enlaces rotos, lo que se dijo hecho está, nada suelto sin decirlo | 🟦 |
| `c18` | lo mismo **con turno** (15 casos): B nunca escribe mientras A tiene el turno; sin cruces | 🟦 |

### axar-sync: unitarias (3)
`registro` (anillo, contadores, ocultar `private_…`), `identidad` (limpieza del nombre),
`borradores` (caducidad, límite de cantidad y de bytes). 🟦

## Lo que NO está verificado

- Todo lo que depende del ImageKit real: si rechaza el duplicado con `overwriteFile=false`
  (y si lo hace de forma atómica), los tiempos de propagación de la CDN, el formato exacto de
  los errores, la paginación real y la purga. Las 6 pruebas `#[ignore]` de `contrato_real.rs`
  lo comprueban cuando haya clave.
- Comportamiento con relojes de dos PCs desfasados (el turno usa caducidad absoluta + margen).
