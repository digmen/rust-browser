#!/usr/bin/env node
// Сравнение микро-страниц L1 с эталоном Chrome. Node 22, без зависимостей, без сборки Rust.
// chrome_ref.mjs и --report-json нашего браузера пишут чуть разные поля, а compare.mjs ждёт общую схему
// (tools/accept/corpus/schema.json); здесь оба отчёта приводятся к схеме и отдаются compare.mjs (compareAll).
//
//   node tests/px/L1/l1_compare.mjs --ours <папка с json нашего браузера> --chrome <папка с json chrome_ref> \
//        [--chrome2 <вторая папка Chrome: шум стенда, тогда «ours» не нужна>] [--md таблица.md] [--json итог.json]
//   node tests/px/L1/l1_compare.mjs --chrome <папка chrome_ref> --save-ref tests/px/L1/ref   (только числа и прямоугольники в git)
//
// Вердикт «совпало» по странице (строго, как просит план для L1): doc_h и doc_w равны, число элементов по
// селекторам (#c и .t) равно, каждый прямоугольник .t/#c в порядке документа отличается от Chrome не больше чем на 1 px по
// всем четырём краям. Вместе печатается вердикт compare.mjs по ярусу fixture (IoU, Jaccard текста, высота документа);
// пиксели и построчный текст (M1, M2, M3) в нём не участвуют: у нашего браузера нет вывода кадра и text_lines.
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { compareAll, loadThresholds, validate } from '../../../tools/accept/compare.mjs';
import { decodePng } from '../../../tools/accept/pixel.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ACC = resolve(HERE, '../../../tools/accept');
const schema = JSON.parse(readFileSync(join(ACC, 'corpus', 'schema.json'), 'utf8'));
const a = {};
for (let i = 2; i < process.argv.length; i += 2) a[process.argv[i].replace(/^--/, '')] = process.argv[i + 1];
const TOL = 1;

// эталон для git: только числа, прямоугольники и текст самих страниц; без PNG, без путей машины, без user agent
if (a['save-ref']) {
  mkdirSync(a['save-ref'], { recursive: true });
  for (const f of readdirSync(a.chrome).filter(f => /^a_.*\.json$/.test(f))) {
    const j = JSON.parse(readFileSync(join(a.chrome, f), 'utf8'));
    const out = {
      meta: { chrome_version: j.meta.chrome_version, flagset: j.meta.flagset, viewport: j.meta.viewport, dpr: j.meta.dpr, platform: j.meta.platform, ready: j.meta.ready.reason },
      url_final: 'tests/px/L1/' + f.replace(/\.json$/, '.html'), title: j.title,
      nodes: j.nodes, nodes_elements: j.nodes_elements, nodes_text: j.nodes_text, doc_h: j.doc_h, doc_w: j.doc_w,
      selectors: j.selectors, text_first_viewport: j.text_first_viewport, text_rects: j.text_rects, js_errors: j.js_errors,
    };
    writeFileSync(join(a['save-ref'], f), JSON.stringify(out, null, 1) + '\n');
  }
  process.exit(0);
}

const rectsOf = r => (r || []).map(({ x, y, w, h }) => ({ x, y, w, h }));
function fromChrome(j) {
  return {
    schema_version: 1, engine: 'chrome', engine_version: j.meta.chrome_version, url_final: j.url_final, title: j.title,
    viewport: j.meta.viewport, dpr: j.meta.dpr, doc_h: j.doc_h, doc_w: j.doc_w, nodes: j.nodes_elements,
    selectors: Object.fromEntries(Object.entries(j.selectors).map(([k, v]) => [k, { count: v.count, rects: rectsOf(v.rects) }])),
    text_first_viewport: j.text_first_viewport, js_errors: { count: j.js_errors.length },
  };
}
function fromOurs(j) {
  return {
    schema_version: 1, engine: 'rust-browser', url_final: j.url_final, title: j.title,
    viewport: { w: 800, h: 600 }, dpr: 1, doc_h: j.doc_h, doc_w: j.doc_w, nodes: j.nodes,
    selectors: Object.fromEntries(Object.entries(j.selectors).map(([k, v]) => [k, { count: v.count, rects: rectsOf(v.rects) }])),
    text_first_viewport: (j.text_first_viewport || []).map(t => t.t).join(' '), js_errors: { count: (j.js_errors || []).length },
  };
}
const load = (dir, f, conv) => {
  const r = conv(JSON.parse(readFileSync(join(dir, f), 'utf8')));
  const errs = validate(r, schema);
  if (errs.length) throw new Error(`${dir}/${f} не по схеме: ${errs.join('; ')}`);
  return r;
};

// пороги: ярус fixture без ворот, которым нужны кадр и построчный текст
const P = { ...loadThresholds(join(ACC, 'thresholds.toml'), 'fixture'), __tier: 'fixture' };
for (const k of ['m1_max_pct', 'm3_tiles_ok_min_pct', 'm2_lines_ok_min_pct', 'm2_lines_count_diff_max_pct', 'de95_max']) delete P[k];

// шум стенда по пикселям: ярус noise (M1 < 0.05 %, плитки 100 %), без ворот по строкам, их у Chrome в этом виде нет
const PN = { ...loadThresholds(join(ACC, 'thresholds.toml'), 'noise'), __tier: 'noise' };
delete PN.m2_lines_ok_min_pct; delete PN.m2_lines_count_diff_max_pct;
const dirA = a.chrome2 ? a.chrome : a.ours, dirB = a.chrome2 || a.chrome;
const convA = a.chrome2 ? fromChrome : fromOurs;
const files = readdirSync(dirB).filter(f => /^a_.*\.json$/.test(f)).sort();
const rows = [];
for (const f of files) {
  const ours = load(dirA, f, convA), chrome = load(dirB, f, fromChrome);
  const { result } = compareAll({ ours, chrome, P, noPixels: true });
  let rect = 0, rectOk = 0, countBad = [], first = null; const bad = [];
  for (const [sel, c] of Object.entries(chrome.selectors)) {
    const o = ours.selectors[sel] || { count: 0, rects: [] };
    if (o.count !== c.count) countBad.push(`${sel}: ${o.count} вместо ${c.count}`);
    c.rects.forEach((cr, i) => {
      rect++;
      const or = o.rects[i];
      const d = or ? { dx: or.x - cr.x, dy: or.y - cr.y, dw: or.w - cr.w, dh: or.h - cr.h } : null;
      if (d && Math.max(...Object.values(d).map(Math.abs)) <= TOL + 1e-6) rectOk++;
      else { bad.push({ sel, i, chrome: cr, ours: or || null, d }); if (!first) first = bad[0]; }
    });
  }
  const dH = ours.doc_h - chrome.doc_h, dW = ours.doc_w - chrome.doc_w;
  const same = bad.length === 0 && !countBad.length && Math.abs(dH) <= TOL && Math.abs(dW) <= TOL;
  const iou = result.checks.find(c => c.id === 'iou_ok');
  let pix = null;
  if (a.chrome2) {
    const r = compareAll({ ours, chrome, P: PN, oursPng: decodePng(readFileSync(join(dirA, f.replace(/\.json$/, '.png')))), chromePng: decodePng(readFileSync(join(dirB, f.replace(/\.json$/, '.png')))) }).result;
    pix = { m1_pct: r.m1_pct, m3_tiles_ok_pct: r.m3_tiles_ok_pct, de95: r.de95, verdict: r.verdict, failed: r.checks.filter(c => c.status === 'fail').map(c => c.id) };
  }
  rows.push({
    page: f.replace(/\.json$/, ''), same, rect, rectOk, countBad, doc_h: [ours.doc_h, chrome.doc_h], doc_w: [ours.doc_w, chrome.doc_w],
    nodes: [ours.nodes, chrome.nodes], iou_pct: iou ? iou.value : null, compare_verdict: result.verdict,
    jaccard: result.jaccard, pix, failed: result.checks.filter(c => c.status === 'fail').map(c => c.id), first_bad: first, bad: bad.slice(0, 8),
  });
}
const nOk = rows.filter(r => r.same).length;
const md = ['| страница | совпало | прямоугольники ±1 px | IoU>=0.9 | doc_h наш/Chrome | doc_w наш/Chrome | элементов наш/Chrome |', '|---|---|---|---|---|---|---|',
  ...rows.map(r => `| ${r.page} | ${r.same ? 'да' : 'нет'} | ${r.rectOk}/${r.rect} | ${r.iou_pct === null ? '-' : r.iou_pct + ' %'} | ${r.doc_h.join('/')} | ${r.doc_w.join('/')} | ${r.nodes.join('/')} |`),
  '', `Итого: совпало ${nOk} из ${rows.length}.`].join('\n');
console.log(md);
if (a.chrome2) {
  const px = rows.map(r => r.pix);
  console.log(`\nПиксели, набор флагов A против B (ярус noise): страниц ${px.length}, вердикт PASS у ${px.filter(p => p.verdict === 'PASS').length}; максимум M1 ${Math.max(...px.map(p => p.m1_pct))} %, минимум M3 ${Math.min(...px.map(p => p.m3_tiles_ok_pct))} %, максимум ΔE95 ${Math.max(...px.map(p => p.de95))}`);
  for (const r of rows) if (r.pix.verdict !== 'PASS') console.log(`  ${r.page}: M1 ${r.pix.m1_pct} %, ${r.pix.failed.join(',')}`);
}
if (a.md) writeFileSync(a.md, md + '\n');
if (a.json) writeFileSync(a.json, JSON.stringify(rows, null, 1));
process.exit(nOk === rows.length ? 0 : 1);
