# Matriz de paridad: las 56 pruebas del panel Node → AXAR Gallery Desktop

Especificación funcional de partida (commit `c466490`, etiqueta `node-final-pre-rust` de AXAR-Admin).
Estado: ⬜ pendiente · 🟦 portada con ImageKit falso · 🟩 portada y comprobada también en real.

Notas:
- Las 9 pruebas de `entrega` pertenecen a la galería pública (URLs y reescalador del navegador): **se quedan en JavaScript** y no se migran.
- Las pruebas de servidor HTTP local (127.0.0.1, Host, token, Origin, CSRF, rutas estáticas, cabeceras, 413/415) **no tienen equivalente**: la app nativa no abre puertos. Su objetivo de seguridad se cubre con pruebas nuevas (sin superficie de red, validación de archivos, credenciales fuera de la interfaz y de los registros).
- Se añadirán pruebas nuevas: concurrencia con varios escritores, credenciales, paquete de acceso, actualizaciones (firma, `sha256`, degradación).

| # | Prueba original | Destino en Rust | Estado |
|---|---|---|---|
| 1 | `compresion`: calidad: imágenes idénticas → SSIM 1 y PSNR infinito; con ruido baja | axar-imaging | 🟦 |
| 2 | `compresion`: degradado suave: comprime y pasa el umbral | axar-imaging | 🟦 |
| 3 | `compresion`: ruido aleatorio: no crece y no hace trampas con el umbral | axar-imaging | 🟦 |
| 4 | `compresion`: texto y bordes nítidos: pasa el umbral (también en la peor zona) | axar-imaging | 🟦 |
| 5 | `compresion`: plano con transparencia: sin pérdida, conserva el alfa exacto | axar-imaging | 🟦 |
| 6 | `compresion`: imagen muy grande: se limita a 3840 px de lado largo; una pequeña no se amplía | axar-imaging | 🟦 |
| 7 | `compresion`: EXIF rotado: se aplica el giro y desaparece el EXIF (privacidad) | axar-imaging | 🟦 |
| 8 | `compresion`: archivo corrupto, falso o SVG: error claro, sin fallo del proceso | axar-imaging | 🟦 |
| 9 | `compresion`: grande con mucho grano: si ninguna versión reducida ocupa menos, se conserva el original (más pequeño) | axar-imaging | 🟦 |
| 10 | `compresion`: JPEG ya muy comprimido: nunca devuelve algo más grande que el original | axar-imaging | 🟦 |
| 11 | `compresion`: quitar metadatos sin recodificar: JPEG y PNG siguen siendo idénticos a la vista | axar-imaging | 🟦 |
| 12 | `compresion`: pixel art: pocos colores → incluye candidato sin pérdida | axar-imaging | 🟦 |
| 13 | `entrega`: urlImagen: transformaciones correctas y nunca amplía | (se queda en JavaScript: es de la galería pública, no del panel) | ⬜ |
| 14 | `entrega`: srcset: escalera hasta el ancho real, sin pasarse | (se queda en JavaScript: es de la galería pública, no del panel) | ⬜ |
| 15 | `entrega`: atributos de <img>: alt por idioma, tamaño reservado, sizes por diseño | (se queda en JavaScript: es de la galería pública, no del panel) | ⬜ |
| 16 | `entrega`: urlManifest: misma URL dentro del bloque de 5 minutos, otra al cambiar | (se queda en JavaScript: es de la galería pública, no del panel) | ⬜ |
| 17 | `entrega`: Lanczos-3: núcleo y pesos normalizados | (se queda en JavaScript: es de la galería pública, no del panel) | ⬜ |
| 18 | `entrega`: reescalado: un color plano sigue plano; mismo tamaño ≈ identidad | (se queda en JavaScript: es de la galería pública, no del panel) | ⬜ |
| 19 | `entrega`: transparencia: sin halo oscuro en los bordes (alfa premultiplicado) | (se queda en JavaScript: es de la galería pública, no del panel) | ⬜ |
| 20 | `entrega`: enfoque con halo limitado: ningún píxel se sale de sus vecinos más que el margen | (se queda en JavaScript: es de la galería pública, no del panel) | ⬜ |
| 21 | `entrega`: el trabajo se trocea: el generador cede varias veces en una imagen mediana | (se queda en JavaScript: es de la galería pública, no del panel) | ⬜ |
| 22 | `galeria`: publicar: sube la imagen a su carpeta y escribe un manifest válido | axar-sync + axar-core | ⬜ |
| 23 | `galeria`: sin texto alternativo en los dos idiomas no se publica (y no se sube nada) | axar-sync + axar-core | ⬜ |
| 24 | `galeria`: comprobación de revisión: con una revisión vieja → 409 y no se pisa nada | axar-sync + axar-core | ⬜ |
| 25 | `galeria`: si alguien guarda MIENTRAS se sube la imagen: la imagen se retira y se avisa | axar-sync + axar-core | ⬜ |
| 26 | `galeria`: si falla la escritura del manifest: la imagen se retira y la galería queda como estaba | axar-sync + axar-core | ⬜ |
| 27 | `galeria`: si falla el manifest Y la retirada: mensaje accionable y el manifest no apunta a nada roto | axar-sync + axar-core | ⬜ |
| 28 | `galeria`: respuesta perdida al guardar el manifest: si en realidad se guardó, NO se retira la imagen | axar-sync + axar-core | ⬜ |
| 29 | `galeria`: un archivo que ya existe con el mismo nombre no se sobrescribe nunca | axar-sync + axar-core | ⬜ |
| 30 | `galeria`: editar, destacar, ordenar y borrar (con el manifest primero) | axar-sync + axar-core | ⬜ |
| 31 | `galeria`: borrar: si el archivo no se puede borrar, la pieza sale del manifest igual y se avisa | axar-sync + axar-core | ⬜ |
| 32 | `galeria`: equipo: añadir integrante, ponerle foto, reemplazarla (la vieja se borra) y portada/marca | axar-sync + axar-core | ⬜ |
| 33 | `galeria`: un manifest remoto roto no se sobrescribe | axar-sync + axar-core | ⬜ |
| 34 | `galeria`: validación del esquema: detecta lo que falta o sobra | axar-sync + axar-core | ⬜ |
| 35 | `secciones`: Destacadas: «+ Añadir a Destacadas» publica la pieza ya destacada y se puede quitar de Destacadas | axar-sync + axar-core | ⬜ |
| 36 | `secciones`: Galería: la pieza va a la carpeta del tipo del filtro activo; reordenar dentro de Destacadas | axar-sync + axar-core | ⬜ |
| 37 | `secciones`: Portada: cada imagen va a su panel (orden = panel) y sustituye a la anterior, borrando el archivo viejo y diciéndolo | axar-sync + axar-core | ⬜ |
| 38 | `secciones`: logo de un integrante: quitarlo borra el archivo y lo dice | axar-sync + axar-core | ⬜ |
| 39 | `secciones`: lectura vieja del manifest (caché): no se pierde nada, no se sube nada y el error lo dice | axar-sync + axar-core | ⬜ |
| 40 | `secciones`: lectura vieja pasajera: se reintenta sola y publica | axar-sync + axar-core | ⬜ |
| 41 | `secciones`: lectura vieja justo después de subir la imagen: se retira y el mensaje lo dice con el nombre | axar-sync + axar-core | ⬜ |
| 42 | `secciones`: si alguien guarda mientras se sube: el 409 dice qué imagen se retiró y que el borrador sigue | axar-sync + axar-core | ⬜ |
| 43 | `secciones`: si el manifest desaparece tras haberlo guardado, no se empieza uno vacío encima | axar-sync + axar-core | ⬜ |
| 44 | `seguridad`: escucha solo en 127.0.0.1 | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 45 | `seguridad`: Host falso (DNS rebinding) → 421, también en la API | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 46 | `seguridad`: sin token o con token incorrecto → 403 | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 47 | `seguridad`: peticiones que cambian algo exigen Origin propio (y Sec-Fetch-Site same-origin) | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 48 | `seguridad`: JSON con tipo de contenido de formulario (CSRF clásico) → 415 | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 49 | `seguridad`: archivo disfrazado: texto o SVG con nombre .jpg → 415 con mensaje claro | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 50 | `seguridad`: rutas con ../ o codificadas no salen de la carpeta pública → 404 | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 51 | `seguridad`: nombres de archivo saneados: sin rutas, sin ".." | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 52 | `seguridad`: demasiado grande → 413 (declarado y real) | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 53 | `seguridad`: cabeceras de seguridad en página, API y errores; sin CORS | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 54 | `seguridad`: la clave privada no aparece nunca: ni en la página, ni en la API, ni en errores, ni en la consola | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 55 | `seguridad`: subida válida funciona con todos los controles en su sitio | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
| 56 | `seguridad`: .env: se lee sin dependencias y se rechazan errores típicos sin mostrar valores | axar-core + axar-app (las de servidor HTTP desaparecen: ver nota) | ⬜ |
