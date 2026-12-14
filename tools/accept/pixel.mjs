// Пиксельная часть сравнителя (этап 4, задача 4C). Без зависимостей: PNG читаем и пишем сами через node:zlib.
//
// Что считаем (всё от Chrome: знаменатель = размер эталона, чего у нас нет = промах):
//   M1  fuzzy: доля точек, где хоть один канал RGB отличается больше чем на `chan` (16, как fuzzy в WPT).
//       Точки за пределами нашего кадра (мы ниже/уже эталона) считаются отличающимися.
//   M3  плитки `tile`x`tile` (16): оба кадра размываются гауссом sigma (1.2), плитка «ок», если средний ΔE76
//       (CIE Lab, D65) по плитке < `tileDe` (3). Плитки вне нашего кадра не «ок». Размытие убирает разницу
//       в сглаживании шрифта (сдвиг 0.3 px), но не убирает сдвиг блока.
//   ΔE95  95-й перцентиль среднего ΔE76 по «активным» плиткам (где у нас или у Chrome есть чернила).
//   SSIM  средний по блокам 8x8 по яркости (только отчёт; формулу не сверяли с эталонной реализацией).
//   «Не пусто»: доля чернил (точки, отличные от фона больше чем на `chan`) и доля не-фоновых плиток у нас
//       должны быть в пределах ±inkTolPct % от Chrome. Иначе пустая страница дала бы зелёный там, где эталон почти фон.
import zlib from 'node:zlib';

const SIG = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);
const CRC = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; t[n] = c >>> 0; }
  return t;
})();
function crc32(buf) { let c = 0xffffffff; for (let i = 0; i < buf.length; i++) c = CRC[(c ^ buf[i]) & 255] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; }

/** PNG → {w,h,rgb:Uint8Array(w*h*3)} (прозрачность кладётся на белый). Глубина 8/16, без чересстрочности. */
export function decodePng(buf) {
  if (!Buffer.isBuffer(buf)) buf = Buffer.from(buf);
  if (buf.length < 8 || !buf.subarray(0, 8).equals(SIG)) throw new Error('не PNG (нет подписи)');
  let p = 8, w = 0, h = 0, bd = 0, ct = 0, il = 0, plte = null, trns = null;
  const idat = [];
  while (p + 8 <= buf.length) {
    const n = buf.readUInt32BE(p), type = buf.toString('latin1', p + 4, p + 8), c = buf.subarray(p + 8, p + 8 + n);
    p += 12 + n;
    if (type === 'IHDR') { w = c.readUInt32BE(0); h = c.readUInt32BE(4); bd = c[8]; ct = c[9]; il = c[12]; }
    else if (type === 'PLTE') plte = c;
    else if (type === 'tRNS') trns = c;
    else if (type === 'IDAT') idat.push(c);
    else if (type === 'IEND') break;
  }
  if (!w || !h) throw new Error('PNG без IHDR');
  if (il) throw new Error('PNG с чересстрочностью не поддерживается');
  if (bd !== 8 && bd !== 16) throw new Error('глубина PNG ' + bd + ' не поддерживается');
  const chn = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 }[ct];
  if (!chn) throw new Error('тип цвета PNG ' + ct + ' не поддерживается');
  if (ct === 3 && bd !== 8) throw new Error('палитра только 8 бит');
  const bpp = (chn * bd) >> 3, stride = w * bpp;
  const raw = zlib.inflateSync(Buffer.concat(idat));
  if (raw.length < (stride + 1) * h) throw new Error('PNG обрезан');
  const px = new Uint8Array(stride * h);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)], src = y * (stride + 1) + 1, dst = y * stride, up = dst - stride;
    for (let i = 0; i < stride; i++) {
      const a = i >= bpp ? px[dst + i - bpp] : 0, b = y ? px[up + i] : 0, c = i >= bpp && y ? px[up + i - bpp] : 0;
      let v = raw[src + i];
      if (f === 1) v += a; else if (f === 2) v += b; else if (f === 3) v += (a + b) >> 1;
      else if (f === 4) { const pa = Math.abs(b - c), pb = Math.abs(a - c), pc = Math.abs(a + b - 2 * c); v += pa <= pb && pa <= pc ? a : pb <= pc ? b : c; }
      else if (f !== 0) throw new Error('фильтр PNG ' + f);
      px[dst + i] = v & 255;
    }
  }
  const step = bd >> 3, rgb = new Uint8Array(w * h * 3);
  const at = (i, k) => px[i * bpp + k * step]; // старший байт канала
  for (let i = 0; i < w * h; i++) {
    let r, g, b, a = 255;
    if (ct === 0) { r = g = b = at(i, 0); if (trns && bd === 8 && at(i, 0) === trns[1]) a = 0; }
    else if (ct === 2) { r = at(i, 0); g = at(i, 1); b = at(i, 2); }
    else if (ct === 3) { const k = at(i, 0); r = plte[k * 3]; g = plte[k * 3 + 1]; b = plte[k * 3 + 2]; if (trns && k < trns.length) a = trns[k]; }
    else if (ct === 4) { r = g = b = at(i, 0); a = at(i, 1); }
    else { r = at(i, 0); g = at(i, 1); b = at(i, 2); a = at(i, 3); }
    if (a !== 255) { r = (r * a + 255 * (255 - a)) / 255; g = (g * a + 255 * (255 - a)) / 255; b = (b * a + 255 * (255 - a)) / 255; }
    rgb[i * 3] = r; rgb[i * 3 + 1] = g; rgb[i * 3 + 2] = b;
  }
  return { w, h, rgb };
}

/** {w,h,rgb} → PNG (RGB, 8 бит). */
export function encodePng({ w, h, rgb }) {
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) { raw[y * (w * 3 + 1)] = 0; Buffer.from(rgb.buffer, rgb.byteOffset + y * w * 3, w * 3).copy(raw, y * (w * 3 + 1) + 1); }
  const chunk = (type, data) => {
    const b = Buffer.alloc(12 + data.length);
    b.writeUInt32BE(data.length, 0); b.write(type, 4, 'latin1'); data.copy(b, 8);
    b.writeUInt32BE(crc32(b.subarray(4, 8 + data.length)), 8 + data.length); return b;
  };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  return Buffer.concat([SIG, chunk('IHDR', ihdr), chunk('IDAT', zlib.deflateSync(raw, { level: 6 })), chunk('IEND', Buffer.alloc(0))]);
}

function kernel(sigma) {
  const r = Math.max(1, Math.ceil(sigma * 3)), k = new Float32Array(2 * r + 1);
  let s = 0;
  for (let i = -r; i <= r; i++) { k[i + r] = Math.exp(-(i * i) / (2 * sigma * sigma)); s += k[i + r]; }
  for (let i = 0; i < k.length; i++) k[i] /= s;
  return { k, r };
}

/** Гауссово размытие RGB (края — повтор крайней точки) → Float32Array(w*h*3). */
export function blurRgb(rgb, w, h, sigma) {
  const { k, r } = kernel(sigma), tmp = new Float32Array(w * h * 3), out = new Float32Array(w * h * 3);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) for (let c = 0; c < 3; c++) {
    let a = 0;
    for (let i = -r; i <= r; i++) { const xx = x + i < 0 ? 0 : x + i >= w ? w - 1 : x + i; a += k[i + r] * rgb[(y * w + xx) * 3 + c]; }
    tmp[(y * w + x) * 3 + c] = a;
  }
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) for (let c = 0; c < 3; c++) {
    let a = 0;
    for (let i = -r; i <= r; i++) { const yy = y + i < 0 ? 0 : y + i >= h ? h - 1 : y + i; a += k[i + r] * tmp[(yy * w + x) * 3 + c]; }
    out[(y * w + x) * 3 + c] = a;
  }
  return out;
}

const LIN = new Float64Array(256);
for (let i = 0; i < 256; i++) { const v = i / 255; LIN[i] = v <= 0.04045 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }
const lin = v => { const i = v < 0 ? 0 : v > 255 ? 255 : v, f = Math.floor(i), c = Math.min(255, f + 1); return LIN[f] + (LIN[c] - LIN[f]) * (i - f); };
const F = t => (t > 216 / 24389 ? Math.cbrt(t) : ((24389 / 27) * t + 16) / 116);
function lab(r, g, b, o) {
  const R = lin(r), G = lin(g), B = lin(b);
  const fx = F((0.4124564 * R + 0.3575761 * G + 0.1804375 * B) / 0.95047), fy = F(0.2126729 * R + 0.7151522 * G + 0.072175 * B),
    fz = F((0.0193339 * R + 0.119192 * G + 0.9503041 * B) / 1.08883);
  o[0] = 116 * fy - 16; o[1] = 500 * (fx - fy); o[2] = 200 * (fy - fz);
}

/** Самый частый цвет кадра (фон). */
function background(img) {
  const m = new Map(), { w, h, rgb } = img;
  for (let i = 0; i < w * h; i++) { const k = (rgb[i * 3] << 16) | (rgb[i * 3 + 1] << 8) | rgb[i * 3 + 2]; m.set(k, (m.get(k) || 0) + 1); }
  let best = 0, bc = -1;
  for (const [k, c] of m) if (c > bc) { bc = c; best = k; }
  return [(best >> 16) & 255, (best >> 8) & 255, best & 255];
}

const percentile = (arr, q) => { if (!arr.length) return 0; const s = Float64Array.from(arr).sort(); return s[Math.min(s.length - 1, Math.floor(q * s.length))]; };

/**
 * Сравнить наш кадр с эталоном. ours = decodePng(...) или null. Размер результата привязан к эталону.
 * opts: chan, sigma, tile, tileDe, wantDiff.
 */
export function pixelCompare(ours, ref, opts = {}) {
  const chan = opts.chan ?? 16, sigma = opts.sigma ?? 1.2, T = opts.tile ?? 16, tileDe = opts.tileDe ?? 3;
  const W = ref.w, H = ref.h, N = W * H, tx = Math.ceil(W / T), ty = Math.ceil(H / T), nt = tx * ty;
  if (!ours) throw new Error('нет нашего кадра');
  const wo = Math.min(ours.w, W), ho = Math.min(ours.h, H);
  // наш кадр, приведённый к размеру эталона: чего нет — белое, но помечено «вне кадра»
  const o = new Uint8Array(N * 3).fill(255);
  for (let y = 0; y < ho; y++) o.set(ours.rgb.subarray(y * ours.w * 3, y * ours.w * 3 + wo * 3), y * W * 3);
  const inside = (x, y) => x < wo && y < ho;
  const r = ref.rgb;

  // M1 + чернила
  const bgR = background(ref), bgO = ours.w * ours.h ? background({ w: wo, h: ho, rgb: cropRgb(ours, wo, ho) }) : [255, 255, 255];
  let m1 = 0, inkR = 0, inkO = 0;
  const tInkR = new Uint32Array(nt), tInkO = new Uint32Array(nt);
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    const i = y * W + x, a = i * 3, t = ((y / T) | 0) * tx + ((x / T) | 0);
    const rr = r[a], rg = r[a + 1], rb = r[a + 2];
    const ar = Math.max(Math.abs(rr - bgR[0]), Math.abs(rg - bgR[1]), Math.abs(rb - bgR[2]));
    if (ar > chan) { inkR++; tInkR[t]++; }
    if (inside(x, y)) {
      const ao = Math.max(Math.abs(o[a] - bgO[0]), Math.abs(o[a + 1] - bgO[1]), Math.abs(o[a + 2] - bgO[2]));
      if (ao > chan) { inkO++; tInkO[t]++; }
      if (Math.max(Math.abs(o[a] - rr), Math.abs(o[a + 1] - rg), Math.abs(o[a + 2] - rb)) > chan) m1++;
    } else m1++;
  }
  const MIN_INK = Math.max(1, (T * T) >> 6); // плитка «не фон», если в ней ≥ 1/64 точек — чернила
  let nbR = 0, nbO = 0;
  for (let t = 0; t < nt; t++) { if (tInkR[t] >= MIN_INK) nbR++; if (tInkO[t] >= MIN_INK) nbO++; }

  // M3, ΔE95
  const bo = blurRgb(o, W, H, sigma), br = blurRgb(r, W, H, sigma);
  const tDe = new Float64Array(nt), tCnt = new Uint32Array(nt), L1 = [0, 0, 0], L2 = [0, 0, 0];
  for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
    const a = (y * W + x) * 3, t = ((y / T) | 0) * tx + ((x / T) | 0);
    let de = 100;
    if (inside(x, y)) { lab(br[a], br[a + 1], br[a + 2], L1); lab(bo[a], bo[a + 1], bo[a + 2], L2); de = Math.hypot(L1[0] - L2[0], L1[1] - L2[1], L1[2] - L2[2]); }
    tDe[t] += de; tCnt[t]++;
  }
  let tilesOk = 0; const active = [];
  for (let t = 0; t < nt; t++) {
    tDe[t] /= tCnt[t];
    if (tDe[t] < tileDe) tilesOk++;
    if (tInkR[t] >= MIN_INK || tInkO[t] >= MIN_INK) active.push(tDe[t]);
  }

  // SSIM по яркости, блоки 8x8
  const C1 = 6.5025, C2 = 58.5225, B = 8;
  let ss = 0, nb = 0;
  for (let by = 0; by < H; by += B) for (let bx = 0; bx < W; bx += B) {
    nb++;
    if (bx >= wo || by >= ho) continue; // блок целиком вне нашего кадра = 0
    let n = 0, sx = 0, sy = 0, sxx = 0, syy = 0, sxy = 0;
    for (let y = by; y < Math.min(H, by + B); y++) for (let x = bx; x < Math.min(W, bx + B); x++) {
      const a = (y * W + x) * 3, p = 0.299 * r[a] + 0.587 * r[a + 1] + 0.114 * r[a + 2], q = 0.299 * o[a] + 0.587 * o[a + 1] + 0.114 * o[a + 2];
      n++; sx += p; sy += q; sxx += p * p; syy += q * q; sxy += p * q;
    }
    const mx = sx / n, my = sy / n, vx = sxx / n - mx * mx, vy = syy / n - my * my, cv = sxy / n - mx * my;
    ss += ((2 * mx * my + C1) * (2 * cv + C2)) / ((mx * mx + my * my + C1) * (vx + vy + C2));
  }

  const res = {
    size_ours: [ours.w, ours.h], size_chrome: [W, H],
    m1_diff_px: m1, m1_pct: (100 * m1) / N,
    m3_tiles_ok_pct: (100 * tilesOk) / nt, m3_tiles: nt, m3_tiles_ok: tilesOk,
    de95: percentile(active, 0.95), active_tiles: active.length,
    ssim: ss / nb,
    ink_ours_pct: (100 * inkO) / N, ink_chrome_pct: (100 * inkR) / N,
    nonbg_tiles_ours_pct: (100 * nbO) / nt, nonbg_tiles_chrome_pct: (100 * nbR) / nt,
  };
  if (opts.wantDiff) {
    const d = new Uint8Array(N * 3);
    for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
      const a = (y * W + x) * 3, bad = !inside(x, y) || Math.max(Math.abs(o[a] - r[a]), Math.abs(o[a + 1] - r[a + 1]), Math.abs(o[a + 2] - r[a + 2])) > chan;
      if (bad) { d[a] = 255; d[a + 1] = 0; d[a + 2] = 0; }
      else { const g = 191 + 0.25 * (0.299 * r[a] + 0.587 * r[a + 1] + 0.114 * r[a + 2]); d[a] = d[a + 1] = d[a + 2] = g; }
    }
    res.diff_png = encodePng({ w: W, h: H, rgb: d });
  }
  return res;
}

function cropRgb(img, w, h) {
  const out = new Uint8Array(w * h * 3);
  for (let y = 0; y < h; y++) out.set(img.rgb.subarray(y * img.w * 3, y * img.w * 3 + w * 3), y * w * 3);
  return out;
}
