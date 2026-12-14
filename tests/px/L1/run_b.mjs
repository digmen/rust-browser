#!/usr/bin/env node
// Прогон страниц b_*.html (L1, часть B): эталон Chrome, наш браузер, сравнение. Без зависимостей, Node 22.
// Сборку Rust этот скрипт не запускает: нужен готовый браузер (--art <папка>, где layout/target/release/browser и jspack/target/release/jsvm).
//
//   node tests/px/L1/run_b.mjs ref   --work <папка>           Chrome, два набора флагов (A и B): шум; JSON эталонов -> tests/px/L1/ref/ (без путей машины), PNG -> <папка>/ref
//   node tests/px/L1/run_b.mjs ours  --work <папка> --art <папка сборки>      наш отчёт и кадр (PIX_OUT) -> <папка>/ours
//   node tests/px/L1/run_b.mjs compare --work <папка> [--tier fixture]        compare.mjs по каждой странице + таблица -> <папка>/table.md
//
// dpr: страница с именем b_dpr2_*.html снимается с dpr 2, остальные с dpr 1. Окно 800x600.
import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '../../..');
const ACCEPT = join(ROOT, 'tools/accept');
const SELECTORS = ['div', 'p', 'span', 'h1', 'svg', 'img', 'rect', 'circle', 'ellipse', 'path', 'line', 'text', 'i'];
const args = process.argv.slice(2);
const mode = args[0];
const opt = k => { const i = args.indexOf(k); return i > 0 ? args[i + 1] : undefined; };
const work = resolve(opt('--work') || join(ROOT, 'out/l1b'));
const pages = readdirSync(HERE).filter(f => /^b_.+\.html$/.test(f)).sort().map(f => f.replace(/\.html$/, ''));
const dprOf = n => (n.startsWith('b_dpr2_') ? 2 : 1);
const sh = (cmd, a, o = {}) => spawnSync(cmd, a, { encoding: 'utf8', timeout: 180000, ...o });
const need = (d) => mkdirSync(d, { recursive: true });

// Приведение отчёта к схеме tools/accept/corpus/schema.json (на момент 5B ни chrome_ref.mjs, ни наш --report-json
// ей не соответствуют: нет schema_version/engine/viewport/dpr, js_errors массивом, в прямоугольниках лишнее поле tag).
// Только механическое: значения не меняются.
function toSchema(j, engine, n) {
  const o = JSON.parse(JSON.stringify(j));
  o.schema_version = 1; o.engine = engine;
  o.viewport = { w: 800, h: 600 }; o.dpr = dprOf(n);
  if (engine === 'chrome') o.engine_version = j.meta.chrome_version;
  for (const v of Object.values(o.selectors)) { v.rects = v.rects.map(({ x, y, w, h }) => ({ x, y, w, h })); delete v.error; }
  const e = Array.isArray(o.js_errors) ? o.js_errors : null;
  if (e) o.js_errors = { count: e.length, items: e.slice(0, 50).map(x => (typeof x === 'string' ? x : x.text || '')) };
  if (Array.isArray(o.text_first_viewport)) { o.text_words = o.text_first_viewport; o.text_first_viewport = o.text_words.map(w => w.t).join(' '); }
  return o;
}

// Своя метрика «строки на месте» (в compare.mjs M2 ждёт text_lines, которых в нашем отчёте нет: у нас слова, у Chrome строки узлов).
// Строка Chrome (прямоугольник Range.getClientRects) на месте, если есть наше слово с тем же верхом (±1) и левым краем в пределах ±1
// от левого края строки (для center/right/justify левое слово строки у нас стоит там же, если раскладка верна).
function linesMetric(ours, chrome) {
  const words = ours.text_words || [];
  let ref = 0, ok = 0;
  for (const t of chrome.text_rects || []) for (const r of t.rects) {
    ref++;
    if (words.some(w => Math.abs(w.y - r.y) <= 1 && Math.abs(w.x - r.x) <= 1)) ok++;
  }
  return { ref, ok };
}

if (mode === 'ref') {
  // Roboto в системе Chrome нет (на этом Mac «Roboto, sans-serif» даёт Helvetica), а у нас буквы Roboto. Чтобы шрифт у обоих был один,
  // Chrome открывает КОПИИ страниц (<папка>/pages/) с добавленным @font-face на layout/tests/fonts (400/500/700 как в Roboto 2). Сами страницы остаются без @font-face.
  const FONTS = pathToFileURL(join(ROOT, 'layout/tests/fonts')).href;
  const face = (w, f) => `@font-face{font-family:Roboto;font-weight:${w};src:url(${FONTS}/${f})}`;
  const faces = [face(400, 'Roboto-Regular.ttf'), face(500, 'Roboto-Medium.ttf'), face(700, 'Roboto-Bold.ttf')].join('\n');
  need(join(work, 'pages'));
  for (const n of pages) writeFileSync(join(work, 'pages', n + '.html'), readFileSync(join(HERE, n + '.html'), 'utf8').replace('<style>', '<style>\n' + faces));
  for (const set of ['A', 'B']) for (const dpr of [1, 2]) {
    const list = pages.filter(n => dprOf(n) === dpr).map(n => join(work, 'pages', n + '.html'));
    const out = join(work, 'ref' + set); need(out);
    const r = sh('node', [join(ACCEPT, 'chrome_ref.mjs'), ...list, '--out', out, '--viewport', '800x600', '--dpr', String(dpr), '--flagset', set, '--selectors', SELECTORS.join(';;')]);
    process.stdout.write(r.stdout); if (r.status) { process.stderr.write(r.stderr); process.exit(1); }
  }
  const r = sh('node', [join(ACCEPT, 'chrome_ref.mjs'), '--compare', join(work, 'refA'), join(work, 'refB')]);
  process.stdout.write(r.stdout);
  // эталон = набор A; из JSON убираем путь машины (репозиторий публичный)
  need(join(HERE, 'ref')); need(join(work, 'ref'));
  for (const n of pages) {
    const j = JSON.parse(readFileSync(join(work, 'refA', n + '.json'), 'utf8'));
    const o = toSchema(j, 'chrome', n);
    o.url_final = `tests/px/L1/${n}.html`;
    writeFileSync(join(HERE, 'ref', n + '.json'), JSON.stringify(o, null, 1) + '\n');
    copyFileSync(join(work, 'refA', n + '.png'), join(work, 'ref', n + '.png'));
  }
  process.exit(r.status);
}

if (mode === 'ours') {
  const art = resolve(opt('--art') || '');
  const bin = join(art, 'layout/target/release/browser'), jsvm = join(art, 'jspack/target/release/jsvm');
  if (!existsSync(bin)) { console.error('нет ' + bin); process.exit(2); }
  const out = join(work, 'ours'); need(out);
  for (const n of pages) {
    const a = ['--test', pathToFileURL(join(HERE, n + '.html')).href, '--report-json', join(out, n + '.json'), '--viewport', '800x600', '--dpr', String(dprOf(n))];
    for (const s of SELECTORS) a.push('--selector', s);
    const r = sh(bin, a, { env: { ...process.env, RB_JSVM: jsvm, PIX_OUT: join(out, n + '.png') } });
    console.log(`${n}: код ${r.status}${existsSync(join(out, n + '.json')) ? '' : ' (отчёта нет)'}`);
  }
  process.exit(0);
}

if (mode === 'compare') {
  const tier = opt('--tier') || 'fixture';
  const rows = [];
  for (const n of pages) {
    const src = join(work, 'ours', n + '.json'), op = join(work, 'ours', n + '.png');
    const oj = join(work, 'oursA', n + '.json');
    if (existsSync(src)) { need(join(work, 'oursA')); writeFileSync(oj, JSON.stringify(toSchema(JSON.parse(readFileSync(src, 'utf8')), 'rust-browser', n))); }
    if (!existsSync(oj)) { rows.push({ n, verdict: 'НЕТ ОТЧЁТА', why: 'наш браузер не записал отчёт' }); continue; }
    const res = join(work, 'cmp'); need(res);
    const a = [join(ACCEPT, 'compare.mjs'), '--ours', oj, '--chrome', join(HERE, 'ref', n + '.json'), '--tier', tier, '--out', join(res, n + '.json')];
    if (existsSync(op)) a.push('--ours-png', op, '--chrome-png', join(work, 'ref', n + '.png'), '--diff', join(res, n + '_diff.png'));
    else a.push('--no-pixels');
    const r = sh('node', a);
    if (r.status === 2) { rows.push({ n, verdict: 'ОШИБКА', why: (r.stderr || r.stdout).trim().split('\n')[0] }); continue; }
    const c = JSON.parse(readFileSync(join(res, n + '.json'), 'utf8'));
    c.lines = linesMetric(JSON.parse(readFileSync(oj, 'utf8')), JSON.parse(readFileSync(join(HERE, 'ref', n + '.json'), 'utf8')));
    rows.push({ n, verdict: c.verdict, c });
  }
  const f = v => (v === null || v === undefined ? '—' : v);
  const L = ['| страница | итог | M1 % | M3 % | IoU % | строки на месте | doc_h ours/chrome | проваленные проверки |', '|---|---|---|---|---|---|---|---|'];
  for (const r of rows) {
    if (!r.c) { L.push(`| ${r.n} | ${r.verdict} | | | | | | ${r.why} |`); continue; }
    const c = r.c, dh = c.metrics.doc_h;
    L.push(`| ${r.n} | ${r.verdict} | ${f(c.m1_pct)} | ${f(c.m3_tiles_ok_pct)} | ${f(c.iou_geometry_pct)} | ${c.lines.ref ? `${c.lines.ok}/${c.lines.ref}` : '—'} | ${dh.ours}/${dh.chrome} | ${c.checks.filter(x => x.status === 'fail').map(x => x.id).join(', ')} |`);
  }
  writeFileSync(join(work, 'table.md'), L.join('\n') + '\n');
  console.log(L.join('\n'));
  process.exit(0);
}
console.error('режимы: ref | ours | compare (см. шапку файла)');
process.exit(2);
