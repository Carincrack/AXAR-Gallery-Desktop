// Banco de comparación Rust vs sharp (parte Node). SOLO LEE AXAR-Admin: importa su
// compresion.js y calidad.js originales (etiqueta node-final-pre-rust) y su sharp.
//
// Uso (desde cualquier carpeta):
//   node crates/axar-imaging/examples/banco-sharp.mjs <carpeta_banco> <comparar.exe>
//
// 1. Prepara las imágenes del banco en <carpeta_banco>/entrada (si no existen):
//    las 12 fotos de muestra, las mismas como PNG, una de 4800 px (JPEG q95), una con
//    transparencia, un logo plano y pixel art.
// 2. Comprime cada una con sharp (compresion.js) y con Rust (comparar.exe comprimir).
// 3. Mide AMBOS resultados con la MISMA función (calidad.js) contra la MISMA referencia
//    (la de sharp: rotate + resize 3840 inside + sRGB), decodificando con sharp.
// 4. Equivalencia de métricas: guarda los pares (referencia, candidato decodificado)
//    en crudo, los mide con calidad.rs (comparar.exe medir) y compara con calidad.js.
// Escribe <carpeta_banco>/resultados.json y una tabla en Markdown por la salida.

import { createRequire } from 'node:module';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const ADMIN = 'F:/GitProyects/AXAR-Admin';
const require = createRequire(`${ADMIN}/package.json`);
const sharp = require('sharp');
const { comprimir, LADO_MAXIMO } = await import(pathToFileURL(`${ADMIN}/src/compresion.js`).href);
const { medirCalidad } = await import(pathToFileURL(`${ADMIN}/src/calidad.js`).href);

const [banco, exe] = process.argv.slice(2);
if (!banco || !exe) { console.error('uso: banco-sharp.mjs <carpeta_banco> <comparar.exe>'); process.exit(2); }
const PIEZAS = 'F:/GitProyects/AXAR-Gallery/src/assets/piezas';
const dirEntrada = path.join(banco, 'entrada');
const dirSharp = path.join(banco, 'sharp');
const dirRust = path.join(banco, 'rust');
const dirPares = path.join(banco, 'pares');
for (const d of [dirEntrada, dirSharp, dirRust, dirPares]) fs.mkdirSync(d, { recursive: true });

// --- 1. Imágenes del banco ------------------------------------------------------
async function preparar() {
  const lista = [];
  const fotos = fs.readdirSync(PIEZAS).filter((f) => f.endsWith('.jpg')).sort();
  for (const f of fotos) {
    const destino = path.join(dirEntrada, f);
    if (!fs.existsSync(destino)) fs.copyFileSync(path.join(PIEZAS, f), destino);
    lista.push(destino);
  }
  for (const f of fotos) {
    const destino = path.join(dirEntrada, f.replace('.jpg', '-png.png'));
    if (!fs.existsSync(destino)) await sharp(path.join(PIEZAS, f)).png().toFile(destino);
    lista.push(destino);
  }
  const grande = path.join(dirEntrada, 'muestra-01-4800.jpg');
  if (!fs.existsSync(grande)) {
    await sharp(path.join(PIEZAS, 'muestra-01.jpg')).resize({ width: 4800 }).jpeg({ quality: 95 }).toFile(grande);
  }
  lista.push(grande);
  // Foto con transparencia: muestra-04 a 900 px con una máscara redonda de borde suave.
  const alfa = path.join(dirEntrada, 'transparencia.png');
  if (!fs.existsSync(alfa)) {
    const base = await sharp(path.join(PIEZAS, 'muestra-04.jpg')).resize({ width: 900, height: 900, fit: 'cover' }).raw().toBuffer();
    const n = 900;
    const rgba = Buffer.alloc(n * n * 4);
    for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
      const i = y * n + x;
      const d = Math.hypot(x - n / 2, y - n / 2);
      const a = Math.max(0, Math.min(1, (400 - d) / 40));
      rgba[i * 4] = base[i * 3]; rgba[i * 4 + 1] = base[i * 3 + 1]; rgba[i * 4 + 2] = base[i * 3 + 2];
      rgba[i * 4 + 3] = Math.round(a * 255);
    }
    await sharp(rgba, { raw: { width: n, height: n, channels: 4 } }).png().toFile(alfa);
  }
  lista.push(alfa);
  // Logo plano con fondo transparente (pocos colores, bordes sin suavizar).
  const logo = path.join(dirEntrada, 'logo-plano.png');
  if (!fs.existsSync(logo)) {
    const w = 1200, h = 600;
    const d = Buffer.alloc(w * h * 4);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const p = (y * w + x) * 4;
      const circulo = (x - 300) ** 2 + (y - 300) ** 2 < 220 ** 2;
      const hueco = (x - 300) ** 2 + (y - 300) ** 2 < 120 ** 2;
      const barra = x > 580 && x < 1140 && ((y > 200 && y < 260) || (y > 340 && y < 400));
      let c = [0, 0, 0, 0];
      if (circulo && !hueco) c = [107, 53, 231, 255];
      else if (barra) c = [13, 11, 18, 255];
      d.set(c, p);
    }
    await sharp(d, { raw: { width: w, height: h, channels: 4 } }).png().toFile(logo);
  }
  lista.push(logo);
  // Pixel art 256 × 256 con 8 colores (bloques de 16 px).
  const pixel = path.join(dirEntrada, 'pixel-art.png');
  if (!fs.existsSync(pixel)) {
    const pal = [[13, 11, 18], [107, 53, 231], [248, 247, 251], [231, 76, 60], [46, 204, 113], [241, 196, 15], [52, 152, 219], [149, 165, 166]];
    const n = 256;
    const d = Buffer.alloc(n * n * 3);
    for (let y = 0; y < n; y++) for (let x = 0; x < n; x++) {
      const bx = x >> 4, by = y >> 4;
      const c = pal[(bx * 7 + by * 3 + ((bx * by) >> 2)) % 8];
      d.set(c, (y * n + x) * 3);
    }
    await sharp(d, { raw: { width: n, height: n, channels: 3 } }).png().toFile(pixel);
  }
  lista.push(pixel);
  return lista;
}

// Referencia de sharp (paso 2 de compresion.js) con los canales que usaría.
async function referenciaSharp(buf) {
  const r = await sharp(buf, { limitInputPixels: 120_000_000 })
    .rotate()
    .resize({ width: LADO_MAXIMO, height: LADO_MAXIMO, fit: 'inside', withoutEnlargement: true })
    .toColourspace('srgb').raw().toBuffer({ resolveWithObject: true });
  let datos = r.data;
  let canales = r.info.channels;
  if (canales === 4) {
    let usa = false;
    for (let p = 3; p < datos.length; p += 4) if (datos[p] !== 255) { usa = true; break; }
    if (!usa) { datos = await sharp(datos, { raw: { width: r.info.width, height: r.info.height, channels: 4 } }).removeAlpha().raw().toBuffer(); canales = 3; }
  }
  return { datos, ancho: r.info.width, alto: r.info.height, canales };
}

async function decodificarComo(buf, ref) {
  let d = sharp(buf).rotate();
  d = ref.canales === 4 ? d.ensureAlpha() : d.removeAlpha();
  const r = await d.raw().toBuffer({ resolveWithObject: true });
  return r;
}

const redondear = (n, d) => (Number.isFinite(n) ? Number(n.toFixed(d)) : null);

// --- 2-4. Comprimir, medir, comparar ----------------------------------------------
const lista = await preparar();
const resultados = [];
const pares = [];
for (const archivo of lista) {
  const nombre = path.basename(archivo).replace(/\.[^.]+$/, '');
  const original = fs.readFileSync(archivo);
  // sharp
  const t0 = performance.now();
  const rs = await comprimir(original);
  const msSharp = Math.round(performance.now() - t0);
  const extS = rs.extension;
  fs.writeFileSync(path.join(dirSharp, `${nombre}.sharp.${extS}`), rs.buffer);
  fs.writeFileSync(path.join(dirSharp, `${nombre}.sharp.json`), JSON.stringify(rs.informe, null, 2));
  // Rust
  const linea = execFileSync(exe, ['comprimir', dirRust, archivo], { encoding: 'utf8', maxBuffer: 64 << 20 }).trim();
  const rr = JSON.parse(linea);
  if (rr.error) throw new Error(`Rust falló con ${nombre}: ${rr.error}`);
  const bufRust = fs.readFileSync(rr.archivo);

  // Medida común: referencia de sharp, ambos decodificados por sharp, calidad.js.
  const ref = await referenciaSharp(original);
  const medir = async (buf, motor) => {
    const dec = await decodificarComo(buf, ref);
    if (dec.info.width !== ref.ancho || dec.info.height !== ref.alto) {
      // Se conservó el original a tamaño completo (> 3840 px): idéntico al original.
      return { ssim: 1, ssimPeorZona: 1, psnr: Infinity, psnrAlfa: null, nota: 'original a tamaño completo' };
    }
    const m = medirCalidad(ref.datos, dec.data, ref.ancho, ref.alto, ref.canales);
    const base = path.join(dirPares, `${nombre}.${motor}`);
    fs.writeFileSync(`${base}.ref.raw`, ref.datos);
    fs.writeFileSync(`${base}.cand.raw`, dec.data);
    pares.push({ nombre: `${nombre}.${motor}`, ref: `${base}.ref.raw`, cand: `${base}.cand.raw`, ancho: ref.ancho, alto: ref.alto, canales: ref.canales, js: m });
    return m;
  };
  const mS = await medir(rs.buffer, 'sharp');
  const mR = await medir(bufRust, 'rust');
  const fila = (inf, m, ms, bytes) => ({
    decision: inf.decision,
    formato: inf.final.formato,
    calidad: inf.final.calidadCodec,
    bytes,
    ahorro: redondear((1 - bytes / original.length) * 100, 1),
    ssim: redondear(m.ssim, 4), ssimPeorZona: redondear(m.ssimPeorZona, 4), psnr: redondear(m.psnr, 2),
    psnrAlfa: m.psnrAlfa == null ? null : redondear(m.psnrAlfa, 2),
    ms,
    ancho: inf.final.ancho, alto: inf.final.alto,
  });
  const r = {
    imagen: path.basename(archivo), bytesOriginal: original.length,
    sharp: fila(rs.informe, mS, msSharp, rs.buffer.length),
    rust: fila(rr.informe, mR, rr.ms, bufRust.length),
  };
  resultados.push(r);
  console.error(`${r.imagen}: sharp ${r.sharp.formato} ${r.sharp.bytes} B ${r.sharp.ms} ms | rust ${r.rust.formato} ${r.rust.bytes} B ${r.rust.ms} ms`);
}

// Equivalencia calidad.js vs calidad.rs sobre los mismos pares.
// Se añaden pares sintéticos: ruido fuerte y RGBA con alfa distinto.
{
  const w = 333, h = 211;
  const a = Buffer.alloc(w * h * 4), b = Buffer.alloc(w * h * 4);
  let s = 12345;
  const rnd = () => { s = (s * 1664525 + 1013904223) >>> 0; return s / 2 ** 32; };
  for (let i = 0; i < a.length; i++) { a[i] = Math.floor(rnd() * 256); b[i] = Math.max(0, Math.min(255, a[i] + Math.floor(rnd() * 41) - 20)); }
  for (const [nombre, canales] of [['sintetico-rgba', 4], ['sintetico-rgb', 3]]) {
    const ra = canales === 4 ? a : a.subarray(0, w * h * 3);
    const rb = canales === 4 ? b : b.subarray(0, w * h * 3);
    const base = path.join(dirPares, nombre);
    fs.writeFileSync(`${base}.ref.raw`, ra); fs.writeFileSync(`${base}.cand.raw`, rb);
    pares.push({ nombre, ref: `${base}.ref.raw`, cand: `${base}.cand.raw`, ancho: w, alto: h, canales, js: medirCalidad(ra, rb, w, h, canales) });
  }
}
const listaPares = path.join(banco, 'pares.json');
fs.writeFileSync(listaPares, JSON.stringify(pares.map(({ js, ...p }) => p), null, 2));
const rustM = JSON.parse(execFileSync(exe, ['medir', listaPares], { encoding: 'utf8', maxBuffer: 64 << 20 }));
let maxDif = { ssim: 0, ssimPeorZona: 0, psnr: 0, psnrAlfa: 0 };
const equivalencia = pares.map((p, i) => {
  const r = rustM[i];
  const dif = (x, y) => (x === y || (x == null && !Number.isFinite(y)) || (!Number.isFinite(x) && y == null) ? 0 : Math.abs(x - y));
  const d = { ssim: dif(p.js.ssim, r.ssim), ssimPeorZona: dif(p.js.ssimPeorZona, r.ssimPeorZona), psnr: dif(p.js.psnr, r.psnr), psnrAlfa: p.js.psnrAlfa == null ? 0 : dif(p.js.psnrAlfa, r.psnrAlfa) };
  for (const k of Object.keys(maxDif)) maxDif[k] = Math.max(maxDif[k], d[k]);
  return { nombre: p.nombre, js: p.js, rust: r, dif: d };
});
fs.writeFileSync(path.join(banco, 'resultados.json'), JSON.stringify({ resultados, equivalencia, maxDif }, null, 2));

// Tabla
const kb = (b) => (b / 1024).toFixed(1).replace('.', ',');
const n = (x, d) => (x == null ? '∞' : x.toFixed(d).replace('.', ','));
console.log('| Imagen | Original | Motor | Decisión | KB | Ahorro | SSIM | Peor zona | PSNR | Tiempo |');
console.log('|---|---|---|---|---|---|---|---|---|---|');
for (const r of resultados) {
  for (const motor of ['sharp', 'rust']) {
    const f = r[motor];
    const dec = f.calidad != null ? `${f.formato} q${f.calidad}` : f.decision;
    console.log(`| ${motor === 'sharp' ? r.imagen : ''} | ${motor === 'sharp' ? kb(r.bytesOriginal) : ''} | ${motor} | ${dec} | ${kb(f.bytes)} | ${n(f.ahorro, 1)} % | ${n(f.ssim, 4)} | ${n(f.ssimPeorZona, 4)} | ${n(f.psnr, 2)} | ${(f.ms / 1000).toFixed(2).replace('.', ',')} s |`);
  }
}
console.log(`\nEquivalencia calidad.js ↔ calidad.rs en ${equivalencia.length} pares: diferencia máxima ${JSON.stringify(maxDif)}`);
