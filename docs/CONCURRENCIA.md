# Concurrencia: varias personas administrando la misma galería

Diseño de `axar-sync` (fases 2 y 4). Todo lo descrito está implementado y probado **solo con el
ImageKit FALSO** (pruebas SIMULADAS). Lo que depende del comportamiento real de ImageKit está
marcado como hipótesis y tiene su prueba de contrato preparada (`#[ignore]`) en
`crates/axar-imagekit/tests/contrato_real.rs`.

## Punto de partida: qué NO ofrece ImageKit

- No hay «escribir solo si no cambió» (ni ETag condicional ni CAS) en la subida.
- La lectura del manifest pasa por la CDN; con la marca única `?v=` se pide una copia nueva, pero la
  propagación tras escribir no está garantizada al instante.
- El listado de la API puede ir con retraso respecto a lo subido.
- No sabemos aún si una subida con `overwriteFile=false` sobre un archivo existente se **rechaza**
  (lo que hace el falso del panel Node), se **sobrescribe**, o se rechaza de forma **no atómica**
  (dos subidas simultáneas pasan las dos). El falso implementa los tres modos.

Por eso el diseño no supone ninguna operación atómica y se organiza en capas, configurables
(`ConfigConcurrencia`): `panel_node()` = solo la capa 1 (comportamiento idéntico al panel Node);
`multiusuario()` (por defecto en la app) = capas 1–4.

## Capas

### 1. Revisión optimista (heredada del panel Node)
- Cada acción lleva la `revision_base` que veía la persona. Antes de escribir se relee el manifest
  (marca `?v=`); si la revisión no coincide → **conflicto** (409 en Node), no se escribe.
- El servicio recuerda la revisión más alta vista o escrita; una lectura anterior se reintenta
  (800 ms, 2 s) y, si sigue vieja, se para **sin escribir** («desfasado»). Un manifest que
  «desaparece» tras haberlo escrito no se sustituye por uno vacío.
- Publicar = subir imagen → releer y comprobar → escribir manifest; si el manifest no se escribe,
  la imagen se retira (y se dice). Borrar = primero el manifest, luego el archivo.
- Ventana residual: entre la relectura y la escritura (≈ la duración de la subida del manifest).

### 2. Turno de edición cooperativo (`/axar-gallery/_control/turno.json`)
- Se activa solo si al iniciar `sondear_capacidades()` demuestra que el almacén **rechaza** la
  segunda subida con `overwriteFile=false` (sube dos veces un archivo de sonda y lo borra). Si no
  lo demuestra (sobrescribe o no se sabe), la capa se **desactiva y se anota en el registro**;
  `Galeria::capas()` dice qué capas están activas de verdad.
- Contenido: propietario (id de instalación y nombre visible), `token` aleatorio, `adquirido`,
  `latido`, `caduca` (por defecto 60 s; latido cada 20 s; margen 10 s; espera máx. 20 s).
- Tomar = subir con `overwriteFile=false` y **releer exigiendo el propio token** (detecta un
  rechazo no atómico). Renovar = releer, comprobar el token, reescribir con caducidad nueva.
- Antes de cada escritura del manifest se **confirma** releyendo el token; si no es el propio o
  está a punto de caducar → no se escribe («turno perdido»; si había imagen nueva, se retira).
- Turno ajeno caducado (caducidad + margen): se toma el `fileId` del listado **antes** de releer
  el contenido; si sigue caducado se borra **ese fileId** y se vuelve a intentar crear. De dos que
  lo retiran a la vez, uno borra (el otro recibe 404) y solo uno consigue crear (el otro recibe
  el rechazo y ve el turno fresco del ganador).
- Se suelta tras 5 s sin operaciones en la cola y al cerrar.
- No es seguridad: es cooperación entre apps AXAR (cualquiera con la clave puede ignorarlo).

### 3. Verificación tras escribir y reconciliación por intención
- Cada operación se modela como una **intención** pura (`axar_core::intencion::Intencion`):
  añadir pieza/marca, colocar en panel de portada, poner imagen de integrante, editar campos,
  ordenar, quitar, quitar imagen de integrante, añadir integrante. Cada intención sabe
  `aplicar(version)` y `presente(version)`.
- Tras guardar se relee (por defecto a los 250 ms y a 1,25 s más). Si la relectura muestra otra
  escritura encima (**misma revisión con contenido distinto**, o **revisión mayor sin nuestra
  intención**), se REAPLICA la intención sobre la versión nueva con la revisión siguiente (hasta 3
  veces). Si ya estaba presente, no se duplica.
- Para no pisar cambios ajenos, cada intención recuerda lo que había en su versión base y se
  **rechaza** en vez de sobrescribir si otra persona cambió eso mismo: editar exige que los
  campos sigan con su valor anterior (o ya con el nuevo); colocar en un panel exige que el panel
  siga con el mismo ocupante; reemplazar una foto exige que siga la misma foto anterior;
  ordenar exige el mismo conjunto de elementos.
- Respuesta perdida o 5xx al escribir: se relee; si la intención está → éxito; si no → no se
  escribió (en publicar, la imagen se retira, como en Node); si no se puede leer → «incierto»
  y no se borra nada.
- **Vigilancia posterior** (60 s tras cada escritura; en reposo cada 2 s, o con `vigilar()`):
  detecta escrituras ajenas que llegan TARDE (otra persona que comprobó antes de nuestra
  escritura y escribió después). Reaplica solo ante señales fuertes de pisotón: misma revisión
  con contenido distinto, o una «vuelta atrás» de revisión que persiste más de 10 s. Una revisión
  mayor sin nuestra intención se trata como cambio deliberado de otra persona: no se deshace,
  se avisa. Los avisos tardíos se recogen con `tomar_avisos_tardios()`.
- Los archivos sustituidos o borrados se eliminan **después** de confirmar el manifest.

### 4. Nada se pierde en silencio
- Si una publicación queda pisada y no se puede reaplicar sin pisar a otra persona, su imagen
  **no se retira** (pudo verla otra persona); queda en «Archivos sueltos» y el error lo dice con
  el nombre del archivo.
- Todo borrado se cuenta en `avisos`; todo fallo se anota en el registro (sin secretos).
- «Archivos sueltos» marca como `reciente` (y no deja borrar) lo subido hace menos de 10 min:
  puede ser una publicación de otra persona en curso (imagen subida, manifest aún no escrito).
- `revisar_integridad()` lista rutas del manifest que el listado no muestra (debería ser vacío).

## Garantías REALES y límites

Con el turno activo (almacén que rechaza duplicados de forma atómica) y relojes razonablemente
sincronizados (desfase < margen de 10 s), las escrituras al manifest de las apps AXAR quedan
serializadas. Sin turno:

| Garantía | Estado |
|---|---|
| Nunca escribir sobre una lectura más vieja que la conocida | Sí (capa 1) |
| Nunca crear un manifest vacío encima de uno que desapareció | Sí |
| Un manifest remoto roto no se sobrescribe | Sí |
| Publicar no deja enlaces rotos si falla la escritura | Sí (se retira la imagen o queda suelta) |
| Un pisotón detectado en la verificación o la vigilancia se reaplica | Sí, si la intención sigue siendo aplicable sin pisar a nadie |
| Ningún cambio ajeno se sobrescribe al reaplicar | Sí, a nivel de campo/panel/foto/orden |

**Lo que NO se puede garantizar sin CAS** (límites declarados):
1. Si otra escritura con base vieja llega DESPUÉS de que termine nuestra ventana de vigilancia
   (60 s), nuestro cambio puede perderse; el archivo de una publicación queda como suelto (visible).
2. Al borrar, el archivo se elimina tras confirmar el manifest; si otra persona con base vieja
   reescribe el elemento justo después, el manifest puede apuntar unos segundos a un archivo
   borrado hasta que la vigilancia reaplique el borrado (o indefinidamente si la vigilancia ya
   terminó: `revisar_integridad()` lo detecta).
3. La vigilancia no distingue «otra persona deshizo mi cambio a propósito» de «me pisaron con
   revisión mayor»: en ese caso avisa y no actúa.
4. El turno depende de que el rechazo de duplicados sea atómico y de lecturas frescas de
   `turno.json`; con relojes desfasados más que el margen, dos apps podrían creer tenerlo
   (la capa 3 sigue activa como red).
5. La purga de la CDN es asíncrona: la galería pública puede tardar en mostrar lo último.

## Estados de una operación (lo que ve la persona)

| Código (`axar_sync::Codigo`) | Significado | ¿Cambió algo? |
|---|---|---|
| éxito + `avisos` | guardado; cada archivo borrado o que no se pudo borrar se nombra | sí |
| `Conflicto` (409) | otra persona guardó antes; «Recargar» | no (imagen nueva retirada) |
| `Desfasado` (503) | ImageKit entrega una versión anterior | no (imagen nueva retirada) |
| `TurnoOcupado` (423) | otra persona (nombrada) está guardando | no |
| `TurnoPerdido` (409) | el turno se perdió antes de escribir | no (imagen nueva retirada) |
| `Pisado` (409) | se guardó, otra persona escribió encima y no se puede reaplicar sin pisarla | lo de la otra persona queda; la imagen nueva queda en «Archivos sueltos» (nombrada) |
| `Incierto` (502) | no se pudo saber si llegó; no se borró nada | quizá: «Recargar» |
| `AMedias` (502) | el manifest no se escribió y la imagen no se pudo retirar | queda un archivo suelto (nombrado) |
| `Retirada` (502) | el manifest no se escribió; la imagen se retiró | no |
| `ManifestRoto` (502) | el índice remoto no es válido; no se toca | no |
| `SinConexion` / `Clave` / `Imagekit` / `Invalido` / `Datos` / `NoExiste` / `Reciente` | como en Node (`Reciente`: suelto de menos de 10 min, no se deja borrar) | no |

Los cruces detectados después de responder llegan por `Galeria::tomar_avisos_tardios()`.

## Hilos

Cada `Galeria` tiene UN hilo de cola; la interfaz encola y consulta `Tarea::probar()` sin
bloquear. El turno tiene un hilo de latido (se para y suelta el turno al soltar la `Galeria`).
La purga de la CDN se hace en el hilo de cola **después** de responder.

## Pruebas

Todas SIMULADAS, con intercalaciones deterministas por compuertas en el falso (A se detiene en
un punto exacto; B hace su operación completa; A sigue). Tabla completa en
`docs/PARIDAD-core-sync.md` (`axar-sync/tests/concurrencia.rs`, c01–c18, incluidas 15 + 15
intercalaciones de dos escritores sin y con turno).

## Qué hay que verificar con ImageKit real (antes de confiar en la capa 2)

1. `overwriteFile=false` sobre un archivo existente → ¿400/409 siempre? ¿atómico ante dos
   subidas simultáneas? (`contrato_real.rs`; la app lo sondea sola al arrancar y, si no lo ve,
   desactiva el turno).
2. Tiempo hasta que `?v=` devuelve lo último tras escribir (ajustar `esperas_verificacion` y
   `tolerancia_lectura_vieja`).
3. Retraso del listado (afecta a «Archivos sueltos» y a la retirada de turnos caducados).
