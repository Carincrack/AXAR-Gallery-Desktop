# Compresión: motor Rust (`axar-imaging`) frente a sharp (panel Node)

Fase 3. Referencia: AXAR-Admin, etiqueta `node-final-pre-rust` (`src/compresion.js`, `calidad.js`,
`metadatos.js`, `firma.js`; sharp 0.35.6 con libvips 8.18.8, libwebp 1.6.0, libaom 3.15.3 vía libheif 1.23.7).
Máquina: i9-10900K, 20 hilos, Windows 11. Fecha de las medidas: 2026-12-15.

## 1. Qué se mantiene igual (criterios, sin cambios)

| Criterio | Node | Rust |
|---|---|---|
| SSIM global (luma BT.601, gaussiana 11×11 σ 1,5) | ≥ 0,99 | ≥ 0,99 — mismo algoritmo, portado operación a operación |
| SSIM de la peor zona 64×64 | ≥ 0,97 | ≥ 0,97 |
| PSNR RGB (compuesto sobre gris 128 si hay alfa) / PSNR del alfa | ≥ 40 dB / ≥ 40 dB | igual |
| Lado máximo, sin ampliar | 3840 px | 3840 px (alto = `round(h·3840/w)`) |
| Nunca mayor que el original | sí | sí (original limpio o tal cual) |
| Limpieza de metadatos sin recodificar | JPEG y PNG bloque a bloque; solo orientación si venía girada | igual (`metadatos.rs`) |
| Formato por firma real | jpeg, png, webp, avif, tiff, gif | igual (`firma.rs`) |
| Rechazos | SVG, animaciones, corruptos | igual + APNG (ver PARIDAD-imaging.md) |
| Límites | 120 MP; 60 MB en el servidor | 120 MP (comprobado en la cabecera) y 60 MB en la propia función |
| WebP con pérdida | q 60–98, esfuerzo 5, `smartSubsample`, alfa 100 | idéntico (mismo libwebp, misma configuración) |
| WebP sin pérdida (plana ≤ 256 colores, alfa, o nada pasa) | esfuerzo 6 si plana, 4 si no | idéntico |
| AVIF 4:4:4, 8 bits | q 40–92 (escala libaom) | **q 56–97 (escala ravif, recalibrada: ver §4)** |
| Búsqueda | máximo + 4 pasos binarios (`Math.round`) | igual |
| Decisión, veredicto, informe | — | mismos textos y mismos campos JSON (`final`, `calidadCodec`, `ssimPeorZona`…) |

## 2. Crates elegidos y por qué

| Necesidad | Crate | Motivo |
|---|---|---|
| Decodificar JPEG, PNG, GIF, TIFF | `image` 0.25.10 (sin funciones por defecto; JPEG con zune-jpeg) | Rust puro, límites de memoria (`Limits`), expone ICC, EXIF y orientación. |
| WebP (codificar **y** decodificar) | `libwebp-sys` 0.14.5 → **libwebp 1.6.0**, compilada estática con `cc` | Es la misma versión que sharp: con los mismos píxeles de entrada los bytes salen **idénticos** a los de sharp (comprobado: los 6 candidatos WebP de `muestra-01-png`, de `transparencia.png` y los sin pérdida coinciden byte a byte). El crate `webp` 0.3 se descartó: trae un libwebp viejo (0.9.x) y no expone `use_sharp_yuv`/`alpha_quality`. El códec WebP en Rust puro (`image-webp`) codifica solo sin pérdida. |
| AVIF (codificar) | `ravif` 0.13 → rav1e 0.8 (Rust + ensamblador nasm) | Única opción madura sin CMake. libaom/SVT-AV1 piden CMake, que no está en el entorno de compilación (ver §6). Siempre 4:4:4. |
| AVIF (decodificar) | `avif-decode` 3.0 → rav1d 1.1 (port a Rust de dav1d) | Sin biblioteca C; decodificación AV1 conforme (bit exacta respecto a dav1d/libaom). |
| Reducir | `fast_image_resize` 6.2 (Lanczos3, alfa premultiplicado) | Mismo núcleo que sharp por defecto, SIMD, y premultiplica el alfa como libvips (sin halos). |
| Color | `moxcms` 0.8.2 (la misma versión que usa `image`, no se duplica) | Gestión de color en Rust puro; perfil ICC RGB incrustado → sRGB, intención perceptual (como sharp). |
| Orientación | lectura con `image` (EXIF de JPEG/PNG/TIFF) y propia para WebP; giro propio | Sin `kamadak-exif`: solo hace falta la etiqueta 0x0112. |
| Paralelismo | `rayon` | Búsquedas WebP y AVIF (y el sin pérdida cuando ya se sabe que hará falta) a la vez; franjas del SSIM en paralelo. Resultado idéntico al de la versión en serie. |
| Informe | `serde` (derive) | Mismos nombres de campo que el JSON de Node. |

## 3. Equivalencia de las métricas (calidad.js ↔ calidad.rs)

`calidad.rs` reproduce `calidad.js` operación a operación: luma, núcleo gaussiano y desenfoques horizontales
guardados en `f32` (allí son `Float32Array`) y toda la aritmética en `f64`, en el mismo orden. La única diferencia
es que las franjas se procesan en paralelo (64 filas en lugar de 128; el valor de cada píxel no cambia porque el
desenfoque de cada fila es el mismo) y la suma global se hace por franjas.

Resultado sobre **58 pares** (los 56 pares referencia/candidato decodificado del banco, medidos por Node y por
Rust sobre los MISMOS bytes, más 2 sintéticos de ruido RGB y RGBA):

| Métrica | Diferencia máxima Node − Rust |
|---|---|
| SSIM medio | 8,8·10⁻¹⁴ (solo por el orden de la suma global) |
| SSIM peor zona | **0** (bit a bit: cada zona cabe entera en una franja) |
| PSNR | 3,6·10⁻¹⁵ |
| PSNR del alfa | **0** |

Muy por debajo de 10⁻⁶. La prueba `tests/calidad.rs` fija además los valores de Node (`toPrecision(17)`) para un
par RGBA y uno RGB: peor zona y PSNR deben ser **exactamente** iguales y el SSIM medio a < 10⁻¹².

## 4. Recalibración del rango AVIF (no del umbral)

La escala de calidad de `ravif` no es la de libaom: ravif q70 → cuantizador 134/255, mientras que sharp q70 →
`cq-level` 19 (≈ qindex 76). Con el rango de Node (40–92) la búsqueda de ravif caía casi siempre por debajo del
umbral salvo en el máximo. Se tradujo el rango de Node a la escala de ravif por equivalencia de cuantizador
(sharp q40 ≈ qindex 152 ≈ ravif q56; sharp q92 ≈ qindex 20 ≈ ravif q97): **RANGO_AVIF = 56–97**. Con él, las
fotos pasan en ravif q85–q87 (sharp: q66–q70). El umbral no se tocó.

## 5. Banco de comparación (números reales)

Cómo se mide: `examples/banco-sharp.mjs` (solo lee AXAR-Admin) comprime cada imagen con `compresion.js` y con
`comparar.exe comprimir` (este crate). Después mide **los dos archivos finales con la misma función**
(`calidad.js`) contra **la misma referencia** (la de sharp: `rotate` + `resize 3840 inside` + sRGB), decodificando
ambos con sharp. Los tiempos son de una ejecución cada uno, en serie, con otros agentes compilando en la máquina
(±20 % de ruido). Datos completos: `F:\build-cache\axar-banco\resultados.json` (fuera del repositorio).

Repetir:
```
cargo build -p axar-imaging --release --example comparar
node crates/axar-imaging/examples/banco-sharp.mjs F:/build-cache/axar-banco <target>/release/examples/comparar.exe
```

### Tabla (velocidad rav1e 4, la elegida)

| Imagen | Original KB | Motor | Decisión | KB | Ahorro | SSIM | Peor zona | PSNR | Tiempo |
|---|---|---|---|---|---|---|---|---|---|
| muestra-01.jpg | 280,2 | sharp | avif q70 | 257,6 | 8,1 % | 0,9927 | 0,9852 | 41,02 | 3,71 s |
|  |  | rust | avif q87 | 267,1 | 4,7 % | 0,9926 | 0,9838 | 42,03 | 3,43 s |
| muestra-02.jpg | 176,8 | sharp | avif q70 | 153,0 | 13,5 % | 0,9913 | 0,9835 | 43,28 | 2,77 s |
|  |  | rust | avif q87 | 157,4 | 11,0 % | 0,9919 | 0,9859 | 43,93 | 2,56 s |
| muestra-03.jpg | 121,7 | sharp | avif q70 | 100,8 | 17,2 % | 0,9920 | 0,9776 | 46,77 | 2,92 s |
|  |  | rust | avif q87 | 101,6 | 16,5 % | 0,9929 | 0,9823 | 47,18 | 2,07 s |
| muestra-04.jpg | 328,2 | sharp | avif q70 | 307,0 | 6,5 % | 0,9928 | 0,9851 | 40,36 | 3,40 s |
|  |  | rust | avif q87 | 318,2 | 3,0 % | 0,9930 | 0,9846 | 40,96 | 3,21 s |
| muestra-05.jpg | 175,5 | sharp | avif q70 | 158,3 | 9,8 % | 0,9932 | 0,9842 | 43,70 | 2,89 s |
|  |  | rust | avif q85 | 149,7 | 14,7 % | 0,9904 | 0,9823 | 42,99 | 2,63 s |
| muestra-06.jpg | 95,6 | sharp | avif q70 | 64,2 | 32,8 % | 0,9913 | 0,9830 | 47,52 | 3,12 s |
|  |  | rust | avif q87 | 68,3 | 28,5 % | 0,9934 | 0,9860 | 48,41 | 2,45 s |
| muestra-07.jpg | 103,4 | sharp | avif q66 | 78,9 | 23,7 % | 0,9900 | 0,9765 | 43,44 | 1,90 s |
|  |  | rust | avif q85 | 81,4 | 21,3 % | 0,9913 | 0,9770 | 44,58 | 1,97 s |
| muestra-08.jpg | 78,8 | sharp | avif q70 | 68,8 | 12,7 % | 0,9935 | 0,9785 | 44,95 | 2,13 s |
|  |  | rust | avif q87 | 74,6 | 5,3 % | 0,9943 | 0,9813 | 46,01 | 1,86 s |
| muestra-09.jpg | 265,0 | sharp | avif q70 | 233,6 | 11,8 % | 0,9923 | 0,9863 | 40,81 | 3,42 s |
|  |  | rust | avif q87 | 250,8 | 5,3 % | 0,9927 | 0,9878 | 41,41 | 2,77 s |
| muestra-10.jpg | 53,2 | sharp | avif q70 | 32,2 | 39,6 % | 0,9943 | 0,9814 | 49,74 | 2,75 s |
|  |  | rust | avif q85 | 28,4 | 46,6 % | 0,9929 | 0,9806 | 48,77 | 1,91 s |
| muestra-11.jpg | 115,6 | sharp | avif q66 | 86,5 | 25,1 % | 0,9906 | 0,9757 | 45,12 | 3,22 s |
|  |  | rust | avif q85 | 84,2 | 27,1 % | 0,9905 | 0,9789 | 45,46 | 2,60 s |
| muestra-12.jpg | 366,9 | sharp | avif q70 | 341,3 | 7,0 % | 0,9928 | 0,9884 | 41,01 | 3,94 s |
|  |  | rust | avif q87 | 350,5 | 4,5 % | 0,9926 | 0,9864 | 41,10 | 3,56 s |
| muestra-01 como PNG | 3246,5 | sharp | avif q70 | 257,6 | 92,1 % | 0,9927 | 0,9852 | 41,02 | 3,56 s |
|  |  | rust | avif q87 | 267,0 | 91,8 % | 0,9926 | 0,9827 | 42,12 | 3,43 s |
| muestra-02 como PNG | 2715,7 | sharp | avif q70 | 153,0 | 94,4 % | 0,9913 | 0,9835 | 43,28 | 2,65 s |
|  |  | rust | avif q87 | 157,4 | 94,2 % | 0,9919 | 0,9871 | 44,04 | 2,57 s |
| muestra-03 como PNG | 2241,3 | sharp | avif q70 | 100,8 | 95,5 % | 0,9920 | 0,9776 | 46,77 | 2,68 s |
|  |  | rust | avif q87 | 101,6 | 95,5 % | 0,9929 | 0,9844 | 47,26 | 2,10 s |
| muestra-04 como PNG | 3569,6 | sharp | avif q70 | 307,0 | 91,4 % | 0,9928 | 0,9851 | 40,36 | 3,20 s |
|  |  | rust | avif q87 | 318,2 | 91,1 % | 0,9930 | 0,9845 | 41,07 | 3,29 s |
| muestra-05 como PNG | 2126,4 | sharp | avif q70 | 158,3 | 92,6 % | 0,9932 | 0,9842 | 43,70 | 2,75 s |
|  |  | rust | avif q85 | 149,9 | 93,0 % | 0,9904 | 0,9823 | 43,09 | 2,66 s |
| muestra-06 como PNG | 1608,7 | sharp | avif q70 | 64,2 | 96,0 % | 0,9913 | 0,9830 | 47,52 | 2,81 s |
|  |  | rust | avif q87 | 68,5 | 95,7 % | 0,9934 | 0,9860 | 48,47 | 2,43 s |
| muestra-07 como PNG | 1274,0 | sharp | avif q66 | 78,9 | 93,8 % | 0,9900 | 0,9765 | 43,44 | 1,87 s |
|  |  | rust | avif q85 | 81,4 | 93,6 % | 0,9913 | 0,9784 | 44,66 | 1,92 s |
| muestra-08 como PNG | 1279,3 | sharp | avif q70 | 68,8 | 94,6 % | 0,9935 | 0,9785 | 44,95 | 2,15 s |
|  |  | rust | avif q87 | 74,5 | 94,2 % | 0,9943 | 0,9811 | 46,14 | 1,87 s |
| muestra-09 como PNG | 3948,1 | sharp | avif q70 | 233,6 | 94,1 % | 0,9923 | 0,9863 | 40,81 | 3,47 s |
|  |  | rust | avif q87 | 250,5 | 93,7 % | 0,9928 | 0,9876 | 41,55 | 2,74 s |
| muestra-10 como PNG | 475,8 | sharp | avif q70 | 32,2 | 93,2 % | 0,9943 | 0,9814 | 49,74 | 2,73 s |
|  |  | rust | avif q85 | 28,5 | 94,0 % | 0,9929 | 0,9809 | 48,78 | 1,84 s |
| muestra-11 como PNG | 1903,8 | sharp | avif q66 | 86,5 | 95,5 % | 0,9906 | 0,9757 | 45,12 | 3,16 s |
|  |  | rust | avif q85 | 84,3 | 95,6 % | 0,9905 | 0,9789 | 45,57 | 2,57 s |
| muestra-12 como PNG | 4196,3 | sharp | avif q70 | 341,3 | 91,9 % | 0,9928 | 0,9884 | 41,01 | 3,89 s |
|  |  | rust | avif q87 | 350,6 | 91,6 % | 0,9926 | 0,9865 | 41,23 | 3,56 s |
| muestra-01 a 4800 px, JPEG q95 | 2856,9 | sharp | avif q70, a 3840 | 647,0 | 77,4 % | 0,9907 | 0,9802 | 42,86 | 17,66 s |
|  |  | rust | avif q87, a 3840 | 677,8 | 76,3 % | 0,9910 | 0,9833 | 43,05 | 15,24 s |
| transparencia.png (foto 900 px, máscara suave) | 2448,7 | sharp | webp q89 | 214,5 | 91,2 % | 0,9933 | 0,9802 | 40,91 | 3,69 s |
|  |  | rust | avif q90 | 190,7 | 92,2 % | 0,9934 | 0,9785 | 41,61 | 2,87 s |
| logo-plano.png (1200×600, alfa) | 9,5 | sharp | webp sin pérdida | 1,5 | 84,6 % | 1 | 1 | ∞ | 1,17 s |
|  |  | rust | webp sin pérdida | 1,5 | 84,6 % | 1 | 1 | ∞ | 1,56 s |
| pixel-art.png (256×256, 8 colores) | 2,0 | sharp | webp sin pérdida | 0,3 | 86,8 % | 1 | 1 | ∞ | 0,17 s |
|  |  | rust | webp sin pérdida | 0,3 | 86,8 % | 1 | 1 | ∞ | 0,46 s |

(SSIM/PSNR de esta tabla: `calidad.js` sobre el archivo final decodificado por sharp contra la referencia de sharp,
para los dos motores. «q» de Rust está en escala ravif.)

### Resumen

| | sharp | Rust (rav1e vel. 4) | Diferencia |
|---|---|---|---|
| Casos por debajo del umbral (medidos con la misma función) | 0 | **0** | — |
| Bytes totales de las 27 salidas | 4 627,7 KB | 4 734,6 KB | **Rust +2,3 %** |
| Ahorro medio de las 12 JPEG de muestra | 12,9 % | 10,6 % | Rust +2,7 % de peso |
| Fotos como PNG | 1 882,2 KB | 1 932,2 KB | Rust +2,7 % |
| Fotos donde Rust pesa menos | — | 6 de 25 (muestras 05, 10 y 11, en JPEG y en PNG) + transparencia (−11 %) | — |
| Peor caso de Rust | — | muestra-08 (+8,4 %) y muestra-09 (+7,4 %) | — |
| Tiempo total | 93,8 s | 82,2 s | Rust 1,14× más rápido |
| Foto 4800 px | 17,7 s | 15,2 s | |
| Logo y pixel art (WebP sin pérdida) | idénticos byte a byte | | Rust algo más lento en imágenes diminutas (arranque del decodificador AVIF y de los hilos de rav1e) |

### Compromiso velocidad/peso de rav1e (mismas 25 fotos)

| Velocidad rav1e | Peso total vs sharp | Tiempo total Rust | Notas |
|---|---|---|---|
| 3 | (solo muestra-01: 265,6 KB, −0,6 % frente a vel. 4) | ~2,1× la de vel. 4 | no compensa |
| **4 (elegida)** | **+3,0 %** (+2,3 % con las 27) | 84,8 s (sharp: 88,8 s en la tanda final) | ninguna JPEG queda sin ahorro |
| 6 | +9,0 % | 55,4 s | 4 de las 12 JPEG (02, 04, 09, 12) acaban en «original-limpio» con 0,1 % de ahorro, donde sharp ahorra 6,5–13,5 % |
| 8 | (solo 4800 px: +8,8 % frente a sharp) | 6,6 s en 4800 px | |

AVIF de 10 bits (`BitDepth::Ten`) se probó y no ayuda: más lento y +0,5 % de peso (`muestra-01`). El primer
candidato (q97) es el más caro: en 4800 px ocupa 2,1 MB y tarda casi lo mismo que los otros cuatro juntos; es lo
que exige el algoritmo de Node (probar primero el máximo) y no se ha cambiado.

## 6. Conclusión honesta

- **Calidad: aprobado.** El umbral es el mismo y se mide con el mismo algoritmo (diferencias < 10⁻¹³). Ninguna
  salida de Rust queda por debajo del umbral medida con `calidad.js` sobre el archivo final. En SSIM/PSNR Rust
  queda igual o algo por encima de sharp en casi todas (elige una calidad que da PSNR +0,5–1 dB).
- **WebP: paridad total.** Mismo libwebp y misma configuración: bytes idénticos con los mismos píxeles.
  Hubo un fallo en la primera versión (la importación en YUV ignoraba `use_sharp_yuv`) que el banco detectó
  (pixel art: 9 852 B en sharp frente a 2 232 B en Rust); corregido (`pic.use_argb = 1`).
- **Peso: Rust es un 2–3 % más pesado de media** (hasta +8 % en alguna foto, −11 % en la de transparencia).
  Causa: rav1e comprime peor que libaom a igual calidad medida. No hay caso en que Rust sea más grande que el
  original (regla 5 intacta).
- **Velocidad: Rust es algo más rápido** (1,1–1,5× según la carga de la máquina) con velocidad 4; con velocidad 6
  sería ~1,7× más rápido pero +9 % de peso, que se considera demasiado.
- **Diferencias de referencia:** JPEG se decodifica con zune-jpeg (sharp: mozjpeg/libjpeg-turbo), la reducción
  es Lanczos3 de `fast_image_resize` (sharp: `vips_reduce`) y el color con moxcms (sharp: lcms2). Por eso las
  métricas que calcula cada motor para su propio candidato difieren algo de las de la tabla (que usa la referencia
  de sharp para los dos); en el banco nunca cambió el veredicto «pasa/no pasa».

**Recomendación: aprobar el motor Rust** para sustituir a sharp en la app de escritorio, con velocidad rav1e 4,
aceptando un +2–3 % de peso medio en AVIF. Lo que falta para la paridad completa de peso (no bloquea):
1. Probar libaom como codificador AVIF (`aom-encode`/`libaom-sys`) cuando haya CMake en el entorno de
   compilación (F:\BuildTools no lo trae). Con libaom los bytes AVIF deberían acercarse a los de sharp como ya
   ocurre con WebP.
2. Alternativa sin C: afinar la búsqueda AVIF (un sexto paso o rango 70–97) para encontrar q86 cuando q85 falla
   y q87 pasa; se dejó igual que Node (5 codificaciones) a propósito.

## 7. Riesgos y limitaciones conocidas

- **AVIF de entrada:** no se aplican `irot`/`imir` (rotación HEIF) ni el perfil ICC de la caja `colr`; la
  detección de EXIF/XMP en AVIF es por búsqueda en la cabecera (conservadora). Un AVIF secuencia (`avis` como
  marca principal) se rechaza como animación.
- **Perfiles ICC no RGB** (CMYK, gris) se ignoran: el JPEG CMYK se convierte con la fórmula ingenua de zune-jpeg.
  sharp los gestiona con lcms2. Raro en fotos para la galería, pero existe.
- **16 bits** se reducen a 8 antes de procesar (sharp también entrega 8 bits para WebP/AVIF).
- **Cancelación:** se comprueba antes de cada codificación y medida; la latencia máxima es una codificación AVIF
  (≈ 1–3 s en 4K a velocidad 4).
- **`panic = "abort"` en release:** un pánico tumbaría la app. Se mitiga con lecturas acotadas en todo el código
  propio y 600 casos de proptest (bytes al azar y archivos válidos mutados); las bibliotecas C (libwebp) no
  provocan pánicos, pero un fallo de memoria dentro de ellas no está cubierto por las pruebas.
- **Compilación:** libwebp necesita el compilador de C de F:\BuildTools (vcvars64) y rav1e el `nasm` de
  F:\RustEnv\cargo\bin; sin nasm rav1e compila pero es mucho más lento.
- **Memoria:** el SSIM usa ~5,5 MB por hilo en 4K (franjas de 64 filas) y la reducción mantiene original y
  destino a la vez (hasta ~120 MP × 4 B = 480 MB en el peor caso permitido).

## 8. API para la interfaz

```rust
let (tx, rx) = std::sync::mpsc::channel();          // progreso → leer en cada fotograma de egui
let control = axar_imaging::Control::nuevo().con_canal(tx);
let boton_cancelar = control.clone();                // boton_cancelar.cancelar()
std::thread::spawn(move || axar_imaging::comprimir_con(&bytes, &control));
// Progreso { fraccion: 0..1, etapa: Leyendo | Candidato { formato, calidad, bytes, pasa } | Hecho }
// Error: ErrorImagen { codigo: Formato | Corrupta | Animada | DemasiadoGrande | Cancelada | Interno, mensaje }
// Resultado { buffer, extension, mime, informe } — informe serializable a JSON con los campos de Node.
```
`Control::velocidad_avif` permite elegir otra velocidad de rav1e (1–10).
