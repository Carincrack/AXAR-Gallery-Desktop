// Genera los FIXTURES DORADOS de axar-core ejecutando el código del panel Node (SOLO LECTURA).
//
// Uso (desde la raíz del workspace):
//   node crates/axar-core/tests/fixtures/generar.mjs F:/GitProyects/AXAR-Admin
//
// No escribe nada en AXAR-Admin: solo importa src/manifest.js, src/nombres.js y src/firma.js
// y guarda los resultados en esta carpeta. La hora se fija para que el resultado sea estable.
import { writeFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';
import path from 'node:path';

const raiz = process.argv[2] ?? 'F:/GitProyects/AXAR-Admin';
const destino = path.dirname(new URL(import.meta.url).pathname.replace(/^\/([A-Za-z]:)/, '$1'));

// Hora fija: new Date() y Date.now() devuelven siempre 2026-12-15T08:00:00.000Z
const AHORA = Date.UTC(2026, 11, 15, 8, 0, 0);
const DateReal = Date;
class DateFija extends DateReal {
  constructor(...a) { if (a.length === 0) super(AHORA); else super(...a); }
  static now() { return AHORA; }
}
globalThis.Date = DateFija;

const imp = (f) => import(pathToFileURL(path.join(raiz, 'src', f)).href);
const M = await imp('manifest.js');
const N = await imp('nombres.js');
const F = await imp('firma.js');

const ISO = new Date().toISOString();
const guardar = (nombre, datos) => writeFileSync(path.join(destino, nombre), JSON.stringify(datos, null, 2) + '\n');

// ---------------------------------------------------------------- orden canónico de claves
const ORDEN = {
  manifest: ['schemaVersion', 'revision', 'actualizado', 'equipo', 'piezas', 'portada', 'marca'],
  integrante: ['id', 'nombre', 'orden', 'imagen', 'alt', 'creado', 'actualizado'],
  pieza: ['id', 'titulo', 'alt', 'imagen', 'creado', 'actualizado', 'tipo', 'autor', 'destacada', 'orden'],
  elemento: ['id', 'titulo', 'alt', 'imagen', 'creado', 'actualizado', 'orden'],
  imagen: ['ruta', 'fileId', 'ancho', 'alto', 'bytes', 'formato', 'calidad'],
  calidad: ['decision', 'ssim', 'psnr'],
  alt: ['es', 'en'],
};
function reordenar(o, claves) {
  if (!o || typeof o !== 'object' || Array.isArray(o)) return o;
  const r = {};
  for (const k of claves) if (k in o) r[k] = o[k];
  for (const k of Object.keys(o).filter((k) => !claves.includes(k)).sort()) r[k] = o[k];
  return r;
}
function canon(m) {
  const img = (i) => (i && typeof i === 'object' ? reordenar({ ...i, calidad: reordenar(i.calidad, ORDEN.calidad) }, ORDEN.imagen) : i);
  const el = (e, claves) => reordenar({ ...e, alt: reordenar(e.alt, ORDEN.alt), imagen: img(e.imagen) }, claves);
  return reordenar({
    ...m,
    equipo: m.equipo.map((e) => el(e, ORDEN.integrante)),
    piezas: m.piezas.map((e) => el(e, ORDEN.pieza)),
    portada: m.portada.map((e) => el(e, ORDEN.elemento)),
    marca: m.marca.map((e) => el(e, ORDEN.elemento)),
  }, ORDEN.manifest);
}
const texto = (m) => JSON.stringify(m, null, 2);

// ---------------------------------------------------------------- validación
const ALT = { es: 'Degradado de violeta a verde', en: 'Purple to green gradient' };
const base = M.manifestVacio();
const img = (ruta, extra = {}) => ({ ruta, fileId: 'f', ancho: 10, alto: 10, bytes: 100, formato: 'webp', calidad: { decision: 'webp' }, ...extra });
const pieza = { id: 'abc', titulo: 'T', tipo: 'arte', autor: 'integrante-1', alt: ALT, destacada: false, orden: 0, creado: ISO, actualizado: ISO, imagen: img('/axar-gallery/piezas/arte/t-abc.webp') };
const portada = (id, orden, extra = {}) => ({ id, titulo: '', alt: ALT, imagen: img(`/axar-gallery/portada/${id}.webp`), orden, creado: ISO, actualizado: ISO, ...extra });
const marca = (id, orden, extra = {}) => ({ id, titulo: 'Logo', alt: ALT, imagen: img(`/axar-gallery/marca/${id}.png`, { formato: 'png' }), orden, creado: ISO, actualizado: ISO, ...extra });
const conFoto = { ...base.equipo[0], imagen: img('/axar-gallery/equipo/ana-1.webp'), alt: ALT };

const casos = {
  'vacío': base,
  'schemaVersion 2': { ...base, schemaVersion: 2 },
  'schemaVersion texto': { ...base, schemaVersion: '1' },
  'revision -1': { ...base, revision: -1 },
  'revision 1.5': { ...base, revision: 1.5 },
  'revision 3.0 (entero en JS)': { ...base, revision: 3.0 },
  'actualizado mal': { ...base, actualizado: 'ayer' },
  'actualizado ISO': { ...base, actualizado: ISO },
  'sin listas': { schemaVersion: 1, revision: 0, actualizado: null },
  'piezas no es lista': { ...base, piezas: {} },
  'una lista': [],
  'texto': 'hola',
  'null': null,
  'número': 7,
  'pieza válida': { ...base, piezas: [pieza] },
  'alt en vacío': { ...base, piezas: [{ ...pieza, alt: { es: 'x', en: '' } }] },
  'alt null': { ...base, piezas: [{ ...pieza, alt: null }] },
  'alt solo espacios JS': { ...base, piezas: [{ ...pieza, alt: { es: '\u3000\ufeff', en: 'x' } }] },
  'alt 300 y 301': { ...base, piezas: [{ ...pieza, alt: { es: 'a'.repeat(300), en: 'b'.repeat(301) } }] },
  'alt emoji UTF-16': { ...base, piezas: [{ ...pieza, alt: { es: '😀'.repeat(150), en: '😀'.repeat(151) } }] },
  'autor nadie': { ...base, piezas: [{ ...pieza, autor: 'nadie' }] },
  'carpeta equivocada': { ...base, piezas: [{ ...pieza, imagen: { ...pieza.imagen, ruta: '/axar-gallery/piezas/edits/t-abc.webp' } }] },
  'ruta con ..': { ...base, piezas: [{ ...pieza, imagen: { ...pieza.imagen, ruta: '/axar-gallery/../secreto.webp' } }] },
  'ruta jpeg': { ...base, piezas: [{ ...pieza, imagen: { ...pieza.imagen, ruta: '/axar-gallery/piezas/arte/t.jpeg' } }] },
  'id repetido': { ...base, piezas: [pieza, { ...pieza }] },
  'id repetido entre secciones': { ...base, marca: [marca('integrante-1', 0)] },
  'id no válido': { ...base, piezas: [{ ...pieza, id: 'ABC' }] },
  'id 65': { ...base, piezas: [{ ...pieza, id: 'a'.repeat(65) }] },
  'tipo otros': { ...base, piezas: [{ ...pieza, tipo: 'otros' }] },
  'destacada texto': { ...base, piezas: [{ ...pieza, destacada: 'sí' }] },
  'título vacío pieza': { ...base, piezas: [{ ...pieza, titulo: '   ' }] },
  'título 121': { ...base, piezas: [{ ...pieza, titulo: 'x'.repeat(121) }] },
  'orden negativo': { ...base, piezas: [{ ...pieza, orden: -1 }] },
  'fechas mal': { ...base, piezas: [{ ...pieza, creado: 'no', actualizado: ISO }] },
  'fecha corta válida': { ...base, piezas: [{ ...pieza, creado: '2026-12-15', actualizado: '2026-02-30T10:00:00+02:00' }] },
  'imagen sin medidas': { ...base, piezas: [{ ...pieza, imagen: { ...pieza.imagen, ancho: 0, alto: 1.5, bytes: '100' } }] },
  'imagen sin fileId ni calidad': { ...base, piezas: [{ ...pieza, imagen: { ...pieza.imagen, fileId: '', calidad: null } }] },
  'calidad decision número': { ...base, piezas: [{ ...pieza, imagen: { ...pieza.imagen, calidad: { decision: 5 } } }] },
  'formato jpg': { ...base, piezas: [{ ...pieza, imagen: { ...pieza.imagen, formato: 'jpg' } }] },
  'imagen null': { ...base, piezas: [{ ...pieza, imagen: null }] },
  'imagen texto': { ...base, piezas: [{ ...pieza, imagen: 'x' }] },
  'equipo con foto': { ...base, equipo: [conFoto, base.equipo[1]] },
  'equipo foto sin alt': { ...base, equipo: [{ ...conFoto, alt: null }, base.equipo[1]] },
  'equipo foto en otra carpeta': { ...base, equipo: [{ ...conFoto, imagen: img('/axar-gallery/marca/ana-1.webp') }, base.equipo[1]] },
  'equipo sin clave imagen': { ...base, equipo: [{ id: 'x', nombre: 'X', orden: 0, creado: ISO, actualizado: ISO }] },
  'equipo nombre 61': { ...base, equipo: [{ ...base.equipo[0], nombre: 'n'.repeat(61) }] },
  'equipo nombre vacío': { ...base, equipo: [{ ...base.equipo[0], nombre: ' ' }] },
  'portada válida': { ...base, portada: [portada('p0', 0), portada('p2', 2)] },
  'portada panel 4': { ...base, portada: [portada('p4', 4)] },
  'portada panel repetido': { ...base, portada: [portada('a1', 1), portada('b1', 1)] },
  'portada panel 1.5 repetido': { ...base, portada: [portada('a1', 1.5), portada('b1', 1.5)] },
  'portada sin orden repetido': { ...base, portada: [portada('a1', undefined), portada('b1', undefined)] },
  'portada título largo': { ...base, portada: [portada('p0', 0, { titulo: 't'.repeat(121) })] },
  'portada título espacios': { ...base, portada: [portada('p0', 0, { titulo: '  ' })] },
  'portada en carpeta de marca': { ...base, portada: [{ ...portada('p0', 0), imagen: img('/axar-gallery/marca/p0.webp') }] },
  'marca válida': { ...base, marca: [marca('m1', 0), marca('m2', 1)] },
  'marca sin alt': { ...base, marca: [marca('m1', 0, { alt: { es: 'a' } })] },
  'campos desconocidos': { ...base, extra: 1, piezas: [{ ...pieza, nuevo: true }] },
  'calidad con métricas': { ...base, piezas: [{ ...pieza, imagen: { ...pieza.imagen, calidad: { decision: 'avif', ssim: 0.9927, psnr: 41.02 } } }] },
  'calidad idéntica': { ...base, piezas: [{ ...pieza, imagen: { ...pieza.imagen, calidad: { decision: 'original-limpio', ssim: 1, psnr: null } } }] },
  'muchos errores': { ...base, piezas: [{ id: 'X', orden: 'a' }], portada: [{ orden: 9 }], marca: [{}] },
};
// JSON.parse(JSON.stringify()) quita los undefined, como al leerlo de ImageKit
guardar('validacion.json', Object.entries(casos).map(([nombre, m]) => {
  const leido = m === undefined ? null : JSON.parse(JSON.stringify(m));
  return { nombre, manifest: leido, errores: M.validarManifest(leido) };
}));

// ---------------------------------------------------------------- cambios + serialización
// Mismos pasos que replica la prueba de Rust (tests/fixtures_node.rs).
const imagen = (carpeta, nombre, formato = 'webp', calidad = { decision: 'webp', ssim: 0.9931, psnr: 42.5 }) =>
  ({ ruta: `${carpeta}/${nombre}`, fileId: `id-${nombre}`, ancho: 1600, alto: 1000, bytes: 263796, formato, calidad });
// orden de claves igual que en galeria.js (publicar)
const nuevaPieza = (id, titulo, tipo, destacada) => {
  const e = { id, titulo, alt: ALT, imagen: imagen(`/axar-gallery/piezas/${tipo}`, `${id}.webp`), creado: ISO, actualizado: ISO };
  Object.assign(e, { tipo, autor: 'integrante-1', destacada });
  return e;
};
const nuevoElemento = (id, carpeta, formato = 'webp', calidad) =>
  ({ id, titulo: '', alt: ALT, imagen: imagen(carpeta, `${id}.${formato === 'jpeg' ? 'jpg' : formato}`, formato, calidad), creado: ISO, actualizado: ISO });

const pasos = [];
let m = M.manifestVacio();
const paso = (nombre, nuevo) => {
  m = nuevo;
  const t = texto(m);
  pasos.push({ nombre, texto: t, ordenCanonico: texto(canon(m)) === t, errores: M.validarManifest(m) });
};
paso('vacío', m);
paso('agregar pieza a', M.agregar(m, 'piezas', nuevaPieza('pieza-a', 'Cañón', 'arte', false)));
paso('agregar pieza b', M.agregar(m, 'piezas', nuevaPieza('pieza-b', 'Ñandú «azul»', 'modelos', true)));
paso('portada hueco 2', M.colocarEnHueco(m, 2, nuevoElemento('por-1', '/axar-gallery/portada')).manifest);
paso('portada hueco 0', M.colocarEnHueco(m, 0, nuevoElemento('por-2', '/axar-gallery/portada', 'avif', { decision: 'avif', ssim: 1, psnr: null })).manifest);
paso('portada hueco 2 sustituye', M.colocarEnHueco(m, 2, nuevoElemento('por-3', '/axar-gallery/portada', 'jpeg', { decision: 'original-limpio', ssim: 1, psnr: null })).manifest);
paso('agregar marca', M.agregar(m, 'marca', nuevoElemento('mar-1', '/axar-gallery/marca', 'png', { decision: 'webp-sin-perdida', ssim: 1, psnr: null })));
paso('editar pieza a', M.editar(m, 'piezas', 'pieza-a', { titulo: 'Cañón bis', destacada: true, alt: { es: 'Nuevo', en: 'New' } }, '2026-12-15T09:00:00.000Z'));
paso('ordenar piezas', M.ordenar(m, 'piezas', ['pieza-b', 'pieza-a']));
paso('quitar pieza a', M.quitar(m, 'piezas', 'pieza-a').manifest);
paso('quitar portada hueco 0', M.quitar(m, 'portada', 'por-2').manifest);
paso('foto integrante-1', M.editar(m, 'equipo', 'integrante-1', { imagen: imagen('/axar-gallery/equipo', 'integrante-1-abc.webp'), alt: { es: 'Logo', en: 'Logo' } }, '2026-12-15T10:00:00.000Z'));
paso('agregar integrante', M.agregar(m, 'equipo', { id: 'tercera-persona', nombre: 'Tercera Persona', imagen: null, alt: null, creado: ISO, actualizado: ISO }));
paso('quitar foto integrante-1', M.editar(m, 'equipo', 'integrante-1', { imagen: null, alt: null }, '2026-12-15T11:00:00.000Z'));
paso('quitar integrante-2', M.quitar(m, 'equipo', 'integrante-2').manifest);
paso('sellar', M.sellar(m, 7));
guardar('cambios.json', {
  ordenar_incompleto: M.ordenar(m, 'piezas', []) === null,
  editar_inexistente: M.editar(m, 'piezas', 'nadie', { titulo: 'x' }) === null,
  quitar_inexistente: M.quitar(m, 'marca', 'nadie').manifest === null,
  rutas_usadas: [...M.rutasUsadas(m)].sort(),
  pasos,
});

// ---------------------------------------------------------------- nombres
const entradas = ['Atardecer en la Montaña!.jpg', '../../etc/passwd', '..\\..\\win.ini', '', '....', 'Ñandú', 'ÀÉÎÕÜ çß', 'İstanbul', 'K Kelvin', 'foto.JPEG', 'foto.tar.gz', 'archivo.abcdef',
  'こんにちは', '😀 sonrisa 😀', 'a'.repeat(60), 'ab-'.repeat(30), '-x-', 'Título   con\tespacios\n', 'Œuvre ﬁnale', 'ǅemal', 'Σίσυφος', 'mañana.PNG', 'x.', '.oculto', 'portada-Conceptos', 'Tercera Persona', 'a/b\\c:d*e?f"g<h>i|j'];
guardar('nombres.json', entradas.map((e) => ({ entrada: e, saneado: N.sanearNombre(e), idValido: N.esIdValido(e) })));

// ---------------------------------------------------------------- firma
const hex = (b) => Buffer.from(b).toString('hex');
const muestras = [
  [0xff, 0xd8, 0xff, 0xe0, 0, 0x10, 0x4a, 0x46, 0x49, 0x46, 0, 1],
  [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d],
  [...Buffer.from('RIFF'), 0, 0, 0, 0, ...Buffer.from('WEBP')],
  [...Buffer.from('GIF89a'), 1, 0, 1, 0, 0, 0],
  [...Buffer.from('GIF87a'), 1, 0, 1, 0, 0, 0],
  [0x49, 0x49, 0x2a, 0, 8, 0, 0, 0, 0, 0, 0, 0],
  [0x4d, 0x4d, 0, 0x2a, 0, 0, 0, 8, 0, 0, 0, 0],
  [0, 0, 0, 0x1c, ...Buffer.from('ftypavif'), 0, 0, 0, 0],
  [0, 0, 0, 0x1c, ...Buffer.from('ftypavis'), 0, 0, 0, 0],
  [0, 0, 0, 0x1c, ...Buffer.from('ftypmif1miafavif'), 0, 0, 0, 0],
  [0, 0, 0, 0x1c, ...Buffer.from('ftypheic'), 0, 0, 0, 0],
  [...Buffer.from('<svg xmlns="http://www.w3.org/2000/svg">')],
  [...Buffer.from('<?xml version="1.0"?>')],
  [...Buffer.from('hola, no soy una imagen')],
  [0xff, 0xd8, 0xff],
  [...Buffer.from('RIFF'), 0, 0, 0, 0, ...Buffer.from('WAVE')],
  [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0b, 0x1a, 0x0a, 0, 0, 0, 0x0d],
];
guardar('firma.json', muestras.map((b) => ({ hex: hex(b), firma: F.detectarFirma(Buffer.from(b)) })));

// ---------------------------------------------------------------- fechas
globalThis.Date = DateReal;
const fechas = ['2026', '2026-12', '2026-12-15', '2026-02-30', '2026-02-31', '2026-13-01', '2026-00-10', '2026-12-32', '2026-12-15T08:00:00.000Z', '2026-12-15T08:00:00Z',
  '2026-12-15T08:00Z', '2026-12-15T08:00:00.1234567Z', '2026-12-15t08:00:00Z', '2026-12-15T24:00:00Z', '2026-12-15T24:00:01Z', '2026-12-15T08:00:00+02:00',
  '2026-12-15T08:00:00+0200', '+002026-12-15T00:00:00Z', '-000001-01-01T00:00:00Z', '-000000-01-01T00:00:00Z', '2026-12-15T08:60:00Z', '', 'hola', '2026-12-15T8:00:00Z',
  '2026-12-15T08:00:00.Z', '20261215', '2026-12-15T08:00:00.000+25:00'];
guardar('fechas.json', fechas.map((f) => ({ texto: f, ms: Number.isNaN(Date.parse(f)) ? null : (/[zZ]|[+-]\d\d:?\d\d$/.test(f) || !f.includes('T') && !f.includes('t') ? Date.parse(f) : 'local') })));

console.log('fixtures generados en', destino);
