#!/usr/bin/env node
// Сравнитель двух отчётов (наш и Chrome) и двух PNG. Этап 4, задача 4C. Node 22, без зависимостей и без сборки Rust.
//
//   node compare.mjs --ours ours.json --chrome chrome.json [--ours-png a.png --chrome-png b.png]
//        [--tier tier0|tier1|frozen|live|fixture|noise] [--thresholds thresholds.toml] [--spec spec.json]
//        [--viewport WxH --dpr N]  (окно и dpr нашего снимка, если --ours сырой отчёт `browser --report-json`; см. adaptReport)
//        [--out pix-report.json] [--md table.md] [--diff diff.png] [--no-pixels]
//   код возврата: 0 PASS, 1 FAIL, 2 неверные входные данные
//
// Правила (план, этап 4, «правила честности метрик»):
//  * знаменатель всегда от Chrome: строка, прямоугольник, слово, плитка, точка, которых нет у нас, = промах;
//  * чего нет у нас в отчёте (text_lines, кадр) = «нет данных» = FAIL, а не пропуск;
//  * пустая или частичная страница не даёт зелёного пикселя (проверка «не пусто» по чернилам);
//  * ворота только те, что записаны в ярусе thresholds.toml; остальное идёт в отчёт как «инфо».
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { decodePng, pixelCompare } from './pixel.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const EPS = 1e-6;

// ---------------------------------------------------------------- TOML (только то, что нужно файлу порогов)
export function parseToml(src) {
  const out = {}; let cur = out;
  src.split('\n').forEach((raw, n) => {
    let s = '', q = false;
    for (const ch of raw) { if (ch === '"') q = !q; if (ch === '#' && !q) break; s += ch; }
    s = s.trim(); if (!s) return;
    let m;
    if ((m = s.match(/^\[([A-Za-z0-9_.-]+)\]$/))) { cur = out[m[1]] = out[m[1]] || {}; return; }
    if ((m = s.match(/^([A-Za-z0-9_]+)\s*=\s*(.+)$/))) {
      const v = m[2].trim();
      cur[m[1]] = v === 'true' ? true : v === 'false' ? false : /^".*"$/.test(v) ? v.slice(1, -1) : Number.isFinite(Number(v)) ? Number(v) : (() => { throw new Error(`toml: строка ${n + 1}: не понял значение «${v}»`); })();
      return;
    }
    throw new Error(`toml: строка ${n + 1}: не понял «${s}»`);
  });
  return out;
}
export function loadThresholds(path, tier) {
  const t = parseToml(readFileSync(path, 'utf8'));
  if (!t[tier]) throw new Error(`в ${path} нет яруса [${tier}]; есть: ${Object.keys(t).filter(k => k !== 'base').join(', ')}`);
  return { ...t.base, ...t[tier] };
}

// ---------------------------------------------------------------- проверка JSON по схеме (подмножество draft-07)
export function validate(value, schema, root = schema, path = '$') {
  const errs = [];
  if (schema.$ref) { const t = schema.$ref.replace(/^#\//, '').split('/').reduce((a, k) => a?.[k], root); if (!t) return [`${path}: нет ${schema.$ref}`]; return validate(value, t, root, path); }
  const typeOf = v => (v === null ? 'null' : Array.isArray(v) ? 'array' : Number.isInteger(v) ? 'integer' : typeof v);
  if ('const' in schema && value !== schema.const) errs.push(`${path}: должно быть ${JSON.stringify(schema.const)}`);
  if (schema.enum && !schema.enum.includes(value)) errs.push(`${path}: должно быть одно из ${JSON.stringify(schema.enum)}`);
  if (schema.type) {
    const ts = [].concat(schema.type), t = typeOf(value);
    if (!ts.some(x => x === t || (x === 'number' && t === 'integer'))) { errs.push(`${path}: тип ${t}, нужен ${ts.join('|')}`); return errs; }
  }
  if (typeof value === 'number') {
    if (schema.minimum !== undefined && value < schema.minimum) errs.push(`${path}: ${value} < ${schema.minimum}`);
    if (schema.maximum !== undefined && value > schema.maximum) errs.push(`${path}: ${value} > ${schema.maximum}`);
  }
  if (Array.isArray(value)) {
    if (schema.maxItems !== undefined && value.length > schema.maxItems) errs.push(`${path}: ${value.length} элементов, не больше ${schema.maxItems}`);
    if (schema.minItems !== undefined && value.length < schema.minItems) errs.push(`${path}: меньше ${schema.minItems} элементов`);
    if (schema.items) for (let i = 0; i < value.length && errs.length < 20; i++) errs.push(...validate(value[i], schema.items, root, `${path}[${i}]`));
  }
  if (value && typeof value === 'object' && !Array.isArray(value)) {
    for (const k of schema.required || []) if (!(k in value)) errs.push(`${path}: нет обязательного поля «${k}»`);
    for (const k of Object.keys(value)) {
      if (schema.properties?.[k]) errs.push(...validate(value[k], schema.properties[k], root, `${path}.${k}`));
      else if (schema.additionalProperties === false) errs.push(`${path}: лишнее поле «${k}»`);
      else if (schema.additionalProperties && typeof schema.additionalProperties === 'object') errs.push(...validate(value[k], schema.additionalProperties, root, `${path}.${k}`));
    }
  }
  return errs.slice(0, 20);
}

// ---------------------------------------------------------------- метрики по отчётам
const norm = s => String(s).normalize('NFKC').toLowerCase().replace(/\s+/g, ' ').trim();
const words = s => new Set(norm(s).match(/[\p{L}\p{N}]+/gu) || []);

function iou(a, b) {
  const ix = Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)), iy = Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y));
  const inter = ix * iy, uni = a.w * a.h + b.w * b.h - inter;
  if (uni <= EPS) return Math.abs(a.x - b.x) <= 1 && Math.abs(a.y - b.y) <= 1 ? 1 : 0; // обе пустые: точка на месте или нет
  return inter / uni;
}

/** M2: строки текста. Знаменатель = строки Chrome. */
export function linesMetric(oursLines, refLines, tol) {
  const keep = l => norm(l.t) !== '';
  const ours = oursLines.filter(keep), ref = refLines.filter(keep).sort((a, b) => a.y - b.y || a.x - b.x);
  const by = new Map();
  for (const o of ours) { const k = norm(o.t); if (!by.has(k)) by.set(k, []); by.get(k).push({ o, used: false }); }
  let ok = 0; const misses = [];
  for (const r of ref) {
    const cands = by.get(norm(r.t)) || [];
    let best = null, bd = Infinity, near = null, nd = Infinity;
    for (const c of cands) {
      const dx = Math.abs(c.o.x - r.x), dy = Math.abs(c.o.y - r.y), d = dx * dx + dy * dy;
      if (d < nd) { nd = d; near = { dx: +(c.o.x - r.x).toFixed(2), dy: +(c.o.y - r.y).toFixed(2) }; }
      if (!c.used && dx <= tol + EPS && dy <= tol + EPS && d < bd) { bd = d; best = c; }
    }
    if (best) { best.used = true; ok++; }
    else misses.push({ t: norm(r.t).slice(0, 60), x: +r.x.toFixed(1), y: +r.y.toFixed(1), nearest: near });
  }
  return {
    ref: ref.length, ours: ours.length, ok, ok_pct: ref.length ? (100 * ok) / ref.length : (ours.length ? 0 : 100),
    count_diff_pct: ref.length ? (100 * Math.abs(ours.length - ref.length)) / ref.length : (ours.length ? 100 : 0), misses,
  };
}

/** Геометрия и счётчики по селекторам Chrome. */
export function selectorsMetric(oursSel, refSel, P) {
  const rectOk = (a, b) => (P.rect_mode === 'px'
    ? Math.abs(a.x - b.x) <= P.rect_tol_px + EPS && Math.abs(a.y - b.y) <= P.rect_tol_px + EPS && Math.abs(a.w - b.w) <= P.rect_tol_px + EPS && Math.abs(a.h - b.h) <= P.rect_tol_px + EPS
    : iou(a, b) >= P.iou_rect_min - EPS);
  let total = 0, ok = 0, sumRef = 0, sumMin = 0, exact = 0, nsel = 0;
  const misses = [], countDiffs = [];
  for (const [sel, r] of Object.entries(refSel)) {
    nsel++;
    const o = oursSel[sel], oc = o ? o.count : 0;
    if (oc === r.count) exact++; else countDiffs.push({ selector: sel, ours: oc, chrome: r.count });
    if (r.count > 0) { sumRef += r.count; sumMin += Math.min(oc, r.count); }
    const pool = (o?.rects || []).map(rc => ({ rc, used: false }));
    for (const rr of r.rects) {
      total++;
      let best = null, bs = -1;
      for (const c of pool) { if (c.used) continue; const s = iou(rr, c.rc); if (s > bs) { bs = s; best = c; } }
      if (best && rectOk(rr, best.rc)) { best.used = true; ok++; }
      else if (misses.length < 15) misses.push({ selector: sel, chrome: rr, iou_best: bs < 0 ? null : +bs.toFixed(3) });
    }
  }
  return {
    selectors: nsel, rects_ref: total, rects_ok: ok, iou_ok_pct: total ? (100 * ok) / total : null,
    count_exact_pct: nsel ? (100 * exact) / nsel : null, count_ratio_pct: sumRef ? (100 * sumMin) / sumRef : null,
    count_diffs: countDiffs, misses,
  };
}

// У Chrome слов нет: пустое против пустого = совпало (1 / 100 %), лишний текст у нас = 0. Раньше было «нет данных» = FAIL у каждой
// страницы без текста (фоны, градиенты, SVG), хотя сравнивать нечего. От пустой страницы защищают проверки «не пусто» (чернила, плитки).
export function textMetric(oursText, refText, phrases = []) {
  const a = words(oursText), b = words(refText);
  let inter = 0; for (const w of a) if (b.has(w)) inter++;
  const uni = a.size + b.size - inter;
  const missing = [...b].filter(w => !a.has(w)), extra = [...a].filter(w => !b.has(w));
  const on = norm(oursText);
  const hit = phrases.filter(p => on.includes(norm(p)));
  return {
    words_ref: b.size, words_ours: a.size, jaccard: b.size ? (uni ? inter / uni : 1) : (a.size ? 0 : 1),
    words_missing: missing.length, words_extra: extra.length, missing_sample: missing.slice(0, 15), extra_sample: extra.slice(0, 15),
    phrases: phrases.length, phrases_ok: hit.length, phrases_ok_pct: phrases.length ? (100 * hit.length) / phrases.length : null,
    phrases_missing: phrases.filter(p => !hit.includes(p)),
  };
}

// ---------------------------------------------------------------- свод и вердикт
export function compareAll({ ours, chrome, oursPng, chromePng, P, spec = {}, wantDiff = false, noPixels = false }) {
  const checks = []; const gated = k => P[k] !== undefined;
  const add = (id, name, value, op, limit, unit = '', note = '') => {
    const isG = limit !== undefined && limit !== null;
    let status = 'info';
    if (isG) {
      if (value === null || value === undefined || Number.isNaN(value)) status = 'fail';
      else status = (op === '<=' ? value <= limit + EPS : op === '>=' ? value >= limit - EPS : value === limit) ? 'pass' : 'fail';
      if (value === null || value === undefined) note = note || 'нет данных';
    }
    checks.push({ id, name, value: value ?? null, op: isG ? op : null, limit: isG ? limit : null, unit, status, note });
  };
  const r2 = x => (x === null || x === undefined ? null : Math.round(x * 1000) / 1000);
  const M = {}, D = {}; // метрики, расхождения

  // 0. одинаковые условия съёмки
  const same = ours.viewport.w === chrome.viewport.w && ours.viewport.h === chrome.viewport.h && ours.dpr === chrome.dpr;
  if (P.same_setup_required) add('setup', 'окно и dpr совпадают', same ? 1 : 0, '>=', 1, '', same ? '' : `у нас ${ours.viewport.w}x${ours.viewport.h}@${ours.dpr}, у Chrome ${chrome.viewport.w}x${chrome.viewport.h}@${chrome.dpr}`);

  // 1. высота документа, число элементов
  const dh = chrome.doc_h > 0 ? (100 * Math.abs(ours.doc_h - chrome.doc_h)) / chrome.doc_h : null;
  M.doc_h = { ours: ours.doc_h, chrome: chrome.doc_h, diff_pct: r2(dh) };
  add('doc_h', 'высота документа, отличие от Chrome', r2(dh), '<=', P.doc_h_diff_max_pct, '%');
  const nd = chrome.nodes > 0 ? (100 * Math.abs(ours.nodes - chrome.nodes)) / chrome.nodes : null;
  M.nodes = { ours: ours.nodes, chrome: chrome.nodes, diff_pct: r2(nd) };
  add('nodes', 'число элементов DOM, отличие', r2(nd), '<=', P.nodes_diff_max_pct, '%', gated('nodes_diff_max_pct') ? '' : `у нас ${ours.nodes}, у Chrome ${chrome.nodes}`);
  D.doc_h_px = Math.abs(ours.doc_h - chrome.doc_h);

  // 2. селекторы: счётчики и геометрия
  const sm = selectorsMetric(ours.selectors, chrome.selectors, P);
  M.selectors = { ...sm, misses: undefined, count_diffs: undefined };
  if (sm.rects_ref === 0 && sm.selectors === 0) {
    if (gated('iou_ok_min_pct') || gated('count_exact_required') || gated('count_ratio_min_pct')) add('selectors', 'селекторы в эталоне', 0, '>=', 1, '', 'у Chrome нет ни одного селектора: нечего сравнивать');
  } else {
    add('iou_ok', `прямоугольники с ${P.rect_mode === 'px' ? `краями в ${P.rect_tol_px} px` : 'IoU >= ' + P.iou_rect_min}`, r2(sm.iou_ok_pct), '>=', P.iou_ok_min_pct, '%', `${sm.rects_ok} из ${sm.rects_ref} у Chrome`);
    add('count_exact', 'селекторы с тем же числом элементов', r2(sm.count_exact_pct), '>=', P.count_exact_required ? 100 : undefined, '%', `${sm.selectors - sm.count_diffs.length} из ${sm.selectors}`);
    add('count_ratio', 'элементов по селекторам относительно Chrome', r2(sm.count_ratio_pct), '>=', P.count_ratio_min_pct, '%', 'сумма min(у нас, у Chrome) / сумма Chrome');
  }
  D.rects_missed = sm.rects_ref - sm.rects_ok; D.count_diffs = sm.count_diffs.length;

  // 3. текст первого экрана
  const tm = textMetric(ours.text_first_viewport, chrome.text_first_viewport, spec.must_phrases || []);
  M.text = { ...tm, missing_sample: undefined, extra_sample: undefined, phrases_missing: undefined };
  add('jaccard', 'текст первого экрана, Jaccard по словам', r2(tm.jaccard), '>=', P.jaccard_min, '', tm.words_ref ? `слов у Chrome ${tm.words_ref}, у нас ${tm.words_ours}` : 'у Chrome текст пуст');
  if (tm.phrases) add('phrases', 'обязательные фразы найдены', r2(tm.phrases_ok_pct), '>=', P.must_phrases_min_pct ?? 100, '%', tm.phrases_missing.length ? 'нет: ' + tm.phrases_missing.join('; ') : '');
  D.words_missing = tm.words_missing; D.words_extra = tm.words_extra;

  // 4. M2: строки текста
  let lm = null;
  if (!ours.text_lines) {
    if (gated('m2_lines_ok_min_pct') || gated('m2_lines_count_diff_max_pct')) add('m2_lines', 'M2: строки текста на месте (±' + P.text_pos_tol_px + ' px)', null, '>=', P.m2_lines_ok_min_pct ?? 100, '%', 'в нашем отчёте нет text_lines');
    M.m2 = null;
  } else if (!chrome.text_lines) {
    add('m2_lines', 'M2: строки текста', null, '>=', P.m2_lines_ok_min_pct ?? 100, '%', 'в отчёте Chrome нет text_lines (эталон негоден)');
    M.m2 = null;
  } else {
    lm = linesMetric(ours.text_lines, chrome.text_lines, P.text_pos_tol_px);
    M.m2 = { ...lm, misses: undefined };
    add('m2_lines', `M2: строки текста на месте (±${P.text_pos_tol_px} px)`, r2(lm.ok_pct), '>=', P.m2_lines_ok_min_pct, '%', `${lm.ok} из ${lm.ref} у Chrome`);
    add('m2_count', 'M2: число строк, отличие от Chrome', r2(lm.count_diff_pct), '<=', P.m2_lines_count_diff_max_pct, '%', `у нас ${lm.ours}, у Chrome ${lm.ref}`);
    D.lines_missed = lm.ref - lm.ok;
  }

  // 5. ошибки JS
  if (ours.js_errors && chrome.js_errors) add('js_errors', 'необработанные ошибки JS, лишние против Chrome', ours.js_errors.count - chrome.js_errors.count, '<=', P.js_errors_max_extra, '', `у нас ${ours.js_errors.count}, у Chrome ${chrome.js_errors.count}`);
  else add('js_errors', 'необработанные ошибки JS', null, '<=', undefined, '', 'не измерено (нет js_errors в отчёте)');

  // 6. пиксели
  let px = null;
  const wantPx = !noPixels;
  if (wantPx) {
    if (!chromePng) add('pixels', 'пиксели', null, '>=', 1, '', 'нет PNG Chrome');
    else if (!oursPng) add('pixels', 'пиксели', null, '>=', 1, '', 'нет нашего PNG: без кадра пиксельные метрики не засчитываются');
    else {
      px = pixelCompare(oursPng, chromePng, { chan: P.fuzzy_channel, sigma: P.blur_sigma, tile: P.tile_px, tileDe: P.tile_de_max, wantDiff });
      M.pixels = { ...px, diff_png: undefined };
      // «не пусто» (всегда): чернила и не-фоновые плитки в пределах ±ink_tol_pct от Chrome
      const tol = P.ink_tol_pct / 100;
      if (px.ink_chrome_pct <= 0) add('nonempty', 'эталон не пуст', 0, '>=', 1, '', 'у Chrome кадр одноцветный: пиксельная метрика не принимается');
      else {
        const a = px.ink_ours_pct / px.ink_chrome_pct, b = px.nonbg_tiles_ours_pct / px.nonbg_tiles_chrome_pct;
        add('ink', 'не пусто: доля чернил, у нас / у Chrome', r2(a), '>=', 1 - tol, '', `${r2(px.ink_ours_pct)} % против ${r2(px.ink_chrome_pct)} %`);
        add('ink_hi', 'не пусто: доля чернил, не больше', r2(a), '<=', 1 + tol);
        add('tiles_nonbg', 'не пусто: не-фоновые плитки, у нас / у Chrome', r2(b), '>=', 1 - tol, '', `${r2(px.nonbg_tiles_ours_pct)} % против ${r2(px.nonbg_tiles_chrome_pct)} %`);
        add('tiles_nonbg_hi', 'не пусто: не-фоновые плитки, не больше', r2(b), '<=', 1 + tol);
      }
      add('m1', `M1: точки с отличием канала > ${P.fuzzy_channel}`, r2(px.m1_pct), '<=', P.m1_max_pct, '%', `${px.m1_diff_px} точек`);
      add('m3', `M3: плитки ${P.tile_px}x${P.tile_px} с ΔE < ${P.tile_de_max} после размытия ${P.blur_sigma}`, r2(px.m3_tiles_ok_pct), '>=', P.m3_tiles_ok_min_pct, '%', `${px.m3_tiles_ok} из ${px.m3_tiles}`);
      add('de95', 'ΔE95 по плиткам с чернилами', r2(px.de95), '<=', P.de95_max, '', `плиток ${px.active_tiles}`);
      add('ssim', 'SSIM (только отчёт)', r2(px.ssim), '>=', P.ssim_min);
      D.pixels_diff = px.m1_diff_px;
      if (px.size_ours[0] !== px.size_chrome[0] || px.size_ours[1] !== px.size_chrome[1]) add('png_size', 'размер PNG совпадает', 0, '>=', undefined, '', `у нас ${px.size_ours.join('x')}, у Chrome ${px.size_chrome.join('x')}`);
    }
  }

  const failed = checks.filter(c => c.status === 'fail');
  D.failed_checks = failed.length;
  const result = {
    verdict: failed.length ? 'FAIL' : 'PASS',
    tier: P.__tier, url: chrome.url_final, chrome_version: chrome.engine_version || null,
    pixels_measured: !!px,
    m1_pct: px ? r2(px.m1_pct) : null, m2_lines_ok_pct: lm ? r2(lm.ok_pct) : null, m3_tiles_ok_pct: px ? r2(px.m3_tiles_ok_pct) : null,
    ssim: px ? r2(px.ssim) : null, de95: px ? r2(px.de95) : null, iou_geometry_pct: r2(sm.iou_ok_pct), jaccard: r2(tm.jaccard),
    discrepancies: D, checks, metrics: M,
    misses: { lines: lm ? lm.misses.slice(0, 15) : [], rects: sm.misses, count_diffs: sm.count_diffs.slice(0, 15), words_missing: tm.missing_sample, words_extra: tm.extra_sample },
  };
  return { result, diffPng: px?.diff_png };
}

export function renderMd(res) {
  const ic = { pass: 'ок', fail: 'ПРОВАЛ', info: 'инфо' };
  const f = v => (v === null || v === undefined ? '—' : v);
  const L = [`### ${res.verdict === 'PASS' ? 'PASS' : 'FAIL'}: ${res.url || ''} (ярус ${res.tier})`, ''];
  if (!res.pixels_measured) L.push('Пиксели не измерялись.', '');
  L.push('| метрика | значение | порог | итог | пояснение |', '|---|---|---|---|---|');
  for (const c of res.checks) L.push(`| ${c.name} | ${f(c.value)}${c.unit && c.value !== null ? ' ' + c.unit : ''} | ${c.op ? c.op + ' ' + c.limit + (c.unit ? ' ' + c.unit : '') : '—'} | ${ic[c.status]} | ${c.note || ''} |`);
  const m = res.misses;
  if (m.lines.length) L.push('', 'Строки Chrome без пары у нас (до 15): ' + m.lines.map(x => `«${x.t}» (${x.x},${x.y})${x.nearest ? ' ближайшая сдвинута на ' + x.nearest.dx + ',' + x.nearest.dy : ' у нас такой строки нет'}`).join('; '));
  if (m.rects.length) L.push('', 'Прямоугольники Chrome без пары у нас (до 15): ' + m.rects.map(x => `${x.selector} ${Math.round(x.chrome.x)},${Math.round(x.chrome.y)} ${Math.round(x.chrome.w)}x${Math.round(x.chrome.h)}`).join('; '));
  if (m.count_diffs.length) L.push('', 'Число элементов не равно: ' + m.count_diffs.map(x => `${x.selector} (у нас ${x.ours}, у Chrome ${x.chrome})`).join('; '));
  L.push('');
  return L.join('\n');
}

// ---------------------------------------------------------------- командная строка
function parseArgs(argv) {
  const a = { tier: 'tier1' };
  for (let i = 0; i < argv.length; i++) {
    const k = argv[i];
    if (k === '--no-pixels') a.noPixels = true;
    else if (k.startsWith('--')) a[k.slice(2).replace(/-([a-z])/g, (_, c) => c.toUpperCase())] = argv[++i];
    else throw new Error('непонятный аргумент ' + k);
  }
  return a;
}

// Сырые отчёты обоих инструментов (chrome_ref.mjs и `browser --report-json`) приводятся к схеме corpus/schema.json:
// у них другие имена и виды полей (у Chrome nodes = все узлы, у нас js_errors массив строк, text_first_viewport массив надписей).
// Отчёт, у которого уже есть schema_version, не трогается. Окно и dpr нашего браузера в его отчёте не пишутся, их задаёт opt.
// M2 здесь по СЛОВАМ первого окна: у нас надпись = слово, у Chrome слова берутся из text_words_first_viewport; y сравнивается
// по середине строки (у нас высота = строка с line-height, у Chrome = область шрифта, верхние края не равны даже при той же раскладке).
export function adaptReport(j, opt = {}) {
  if (j.schema_version !== undefined) return j;
  const rects = rs => (rs || []).map(({ x, y, w, h }) => ({ x, y, w, h }));
  const sels = Object.fromEntries(Object.entries(j.selectors || {}).map(([k, v]) => [k, { count: v.count, rects: rects(v.rects) }]));
  const mid = a => a.map(t => ({ t: t.t, x: t.x, y: t.y + t.h / 2, w: t.w, h: 0 }));
  if (j.meta && j.meta.tool === 'chrome_ref.mjs') {
    const r = {
      schema_version: 1, engine: 'chrome', engine_version: j.meta.chrome_version, url_final: j.url_final, title: j.title,
      viewport: j.meta.viewport, dpr: j.meta.dpr, doc_h: j.doc_h, doc_w: j.doc_w, nodes: j.nodes_elements, selectors: sels,
      text_first_viewport: j.text_first_viewport, js_errors: { count: j.js_errors.length, items: j.js_errors.slice(0, 50).map(e => String(e.text).slice(0, 300)) },
      net: { requests: j.net.requests, failed: j.net.failed, bytes: j.net.bytes },
    };
    if (j.load_ms != null) r.load_ms = j.load_ms;
    if (j.img) r.img = j.img;
    if (j.text_words_first_viewport) r.text_lines = mid(j.text_words_first_viewport);
    return r;
  }
  const tx = Array.isArray(j.text_first_viewport) ? j.text_first_viewport : [];
  const r = {
    schema_version: 1, engine: 'rust-browser', url_final: j.url_final, title: j.title,
    viewport: opt.viewport || { w: 1280, h: 800 }, dpr: opt.dpr || 1, doc_h: j.doc_h, doc_w: j.doc_w, nodes: j.nodes, selectors: sels,
    text_first_viewport: tx.map(t => t.t).join(' '), text_lines: mid(tx),
    js_errors: { count: (j.js_errors || []).length, items: (j.js_errors || []).slice(0, 50) },
    net: { requests: j.net ? j.net.requests : 0 },
  };
  if (j.first_frame_ms != null) r.first_frame_ms = j.first_frame_ms;
  if (j.load_ms != null) r.load_ms = j.load_ms;
  if (j.ink_bands) r.ink_bands = j.ink_bands;
  if (j.img) r.img = { total: j.img.total, decoded: j.img.decoded };
  return r;
}

export function loadReport(path, schema, opt) {
  const j = adaptReport(JSON.parse(readFileSync(path, 'utf8')), opt);
  const errs = validate(j, schema);
  if (errs.length) throw new Error(`${path} не по схеме:\n  ` + errs.join('\n  '));
  return j;
}

async function main() {
  const a = parseArgs(process.argv.slice(2));
  if (!a.ours || !a.chrome) { console.error('нужно: --ours ours.json --chrome chrome.json (см. шапку compare.mjs)'); process.exit(2); }
  try {
    const schema = JSON.parse(readFileSync(a.schema || join(HERE, 'corpus', 'schema.json'), 'utf8'));
    const P = { ...loadThresholds(a.thresholds || join(HERE, 'thresholds.toml'), a.tier), __tier: a.tier };
    const spec = a.spec ? JSON.parse(readFileSync(a.spec, 'utf8')) : {};
    const vp = /^(\d+)x(\d+)$/.exec(a.viewport || '');
    const ours = loadReport(a.ours, schema, { viewport: vp ? { w: +vp[1], h: +vp[2] } : undefined, dpr: a.dpr ? +a.dpr : undefined }), chrome = loadReport(a.chrome, schema);
    const { result, diffPng } = compareAll({
      ours, chrome, P, spec, noPixels: !!a.noPixels, wantDiff: !!a.diff,
      oursPng: a.oursPng ? decodePng(readFileSync(a.oursPng)) : null, chromePng: a.chromePng ? decodePng(readFileSync(a.chromePng)) : null,
    });
    if (a.out) writeFileSync(a.out, JSON.stringify(result, null, 2));
    const md = renderMd(result);
    if (a.md) writeFileSync(a.md, md);
    if (a.diff && diffPng) writeFileSync(a.diff, diffPng);
    console.log(md);
    process.exit(result.verdict === 'PASS' ? 0 : 1);
  } catch (e) { console.error('compare: ' + e.message); process.exit(2); }
}
if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main();
