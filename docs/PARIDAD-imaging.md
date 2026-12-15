# Paridad de pruebas: `pruebas/compresion.test.js` → `axar-imaging`

Referencia: AXAR-Admin, etiqueta `node-final-pre-rust`. Las imágenes de prueba se generan por código
(`crates/axar-imaging/tests/ayudantes/mod.rs`, port de `pruebas/ayudantes.js` sin sharp).
Estado: ✅ portada y pasando · ⚠️ portada con diferencia anotada.

Todas comprueban las mismas propiedades comunes que `comprobarPropiedades` de Node: nunca más grande que el
original, bytes del informe coherentes, métricas ≥ umbral si hay pérdida, el resultado se puede abrir y mide
lo que dice el informe (con la orientación aplicada), veredicto y al menos un candidato.

| # | Prueba original (Node) | Prueba Rust (`tests/compresion.rs`) | Estado |
|---|---|---|---|
| 1 | calidad: imágenes idénticas → SSIM 1 y PSNR infinito; con ruido baja | `calidad_identicas_ssim_1_psnr_infinito_y_con_ruido_baja` | ✅ |
| 2 | degradado suave: comprime y pasa el umbral | `degradado_suave_comprime_y_pasa_el_umbral` (ahorro > 50 %) | ✅ |
| 3 | ruido aleatorio: no crece y no hace trampas con el umbral | `ruido_aleatorio_no_crece_y_no_hace_trampas_con_el_umbral` | ✅ |
| 4 | texto y bordes nítidos: pasa el umbral (también en la peor zona) | `texto_y_bordes_nitidos_pasa_el_umbral_tambien_en_la_peor_zona` | ⚠️ en Node el texto lo rasteriza sharp desde un SVG; aquí una tipografía de mapa de bits 5×7 con bordes suavizados (4×4 submuestras), raya fina y línea oblicua de 3 px. Mismas propiedades. |
| 5 | plano con transparencia: sin pérdida, conserva el alfa exacto | `plano_con_transparencia_sin_perdida_conserva_el_alfa_exacto` | ✅ |
| 6 | imagen muy grande: se limita a 3840 px de lado largo; una pequeña no se amplía | `imagen_muy_grande_se_limita_a_3840_y_una_pequena_no_se_amplia` (5000×2800 → 3840×2150) | ✅ |
| 7 | EXIF rotado: se aplica el giro y desaparece el EXIF (privacidad) | `exif_rotado_se_aplica_el_giro_y_desaparece_el_exif` (orientación 6 + Artist, Copyright y GPS escritos a mano) | ✅ |
| 8 | archivo corrupto, falso o SVG: error claro, sin fallo del proceso | `archivo_corrupto_falso_o_svg_error_claro_sin_fallo_del_proceso` | ✅ |
| 9 | grande con mucho grano: si ninguna versión reducida ocupa menos, se conserva el original | `grande_con_mucho_grano_si_nada_reducido_ocupa_menos_se_conserva_el_original` (4200×2400 q80) | ✅ |
| 10 | JPEG ya muy comprimido: nunca devuelve algo más grande que el original | `jpeg_ya_muy_comprimido_nunca_devuelve_algo_mas_grande` (q30) | ✅ |
| 11 | quitar metadatos sin recodificar: JPEG y PNG siguen siendo idénticos a la vista | `quitar_metadatos_sin_recodificar_jpeg_y_png_identicos_a_la_vista` (PNG con `tEXt`, `tIME` y `eXIf`) | ✅ |
| 12 | pixel art: pocos colores → incluye candidato sin pérdida | `pixel_art_pocos_colores_incluye_candidato_sin_perdida` | ✅ |

## Pruebas nuevas (`tests/robustez.rs`)

| Prueba | Qué comprueba |
|---|---|
| `firmas_de_cada_formato` | JPEG, PNG, WebP, GIF87a/89a, TIFF II/MM, AVIF (`avif`/`avis`); rechaza HEIC, SVG, BMP, PDF y < 12 bytes |
| `los_resultados_de_cada_formato_se_releen` | un WebP/AVIF propio vuelve a entrar y no crece |
| `limite_de_60_mb` | > 60 MB → `demasiado-grande` (texto del 413 del panel) |
| `limite_de_120_megapixeles_sin_decodificar` | cabecera de 140 MP → `demasiado-grande` sin reservar memoria |
| `gif_animado_rechazado_y_gif_de_un_fotograma_aceptado` | 2 fotogramas → `animada`; 1 fotograma → se comprime |
| `png_animado_y_webp_animado_rechazados` | APNG (`acTL` > 1) y WebP con VP8X animado → `animada` |
| `svg_disfrazado_rechazado` | SVG con cabecera XML → `formato` |
| `cancelar_antes_de_empezar` | `Control::cancelar()` → `cancelada` |
| `cancelar_a_mitad_desde_otro_hilo_y_progreso` | se cancela desde el aviso del primer candidato; para en ≤ 3 candidatos |
| `progreso_por_canal_llega_a_1` | canal mpsc: empieza en «Leyendo», un aviso por candidato, termina en 1,0 |
| `informe_con_los_mismos_campos_que_node` | nombres de campos JSON idénticos (`final`, `calidadCodec`, `ssimPeorZona`…) y `psnr: null` si idéntica |
| `a_fijo_igual_que_tofixed_de_javascript` | redondeo de `toFixed` (empates hacia arriba sobre el valor binario exacto) |
| `bytes_al_azar_no_provocan_panico` (proptest, 300 casos) | entradas aleatorias de hasta 2 KB: error o resultado, nunca pánico |
| `archivos_mutados_no_provocan_panico` (proptest, 300 casos) | PNG/JPEG/PNG con alfa/WebP-AVIF válidos con bytes cambiados o cortados |

## Diferencias de comportamiento deliberadas (anotadas)

- **Límite de 120 MP**: en Node sharp lo detecta al decodificar y sale como `corrupta`; aquí se comprueba en
  la cabecera y sale como `demasiado-grande` (código que ya existía en `ErrorImagen`).
- **60 MB**: en Node lo aplicaba el servidor HTTP (413); aquí lo aplica la propia función.
- **APNG**: sharp (libspng) mostraría solo el primer fotograma; aquí se rechaza como animación.
- **JPEG mal formado al limpiar metadatos**: en Node lanzaba una excepción genérica; aquí se cae a
  «original-sin-cambios», sin fallo del proceso.
- **Cancelación y progreso**: nuevos (`CodigoError::Cancelada`).
