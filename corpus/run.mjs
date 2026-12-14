#!/usr/bin/env node
// Прогон имитаторов сайтов: эталон Chrome, отчёт нашего браузера, сравнение. Этап 5, задача 5C.
// Node 22, без зависимостей. Сборку Rust не запускает: берёт готовый браузер (см. --art).
//
//   node corpus/run.mjs --ref                      снять эталон Chrome в corpus/fixtures/ref/<имя>.json и .png (+ refs.lock.json)
//   node corpus/run.mjs --ours --art <папка>       снять отчёты нашего браузера в <out>/ours
//   node corpus/run.mjs --compare                  сравнить <out>/ours с corpus/fixtures/ref, вывести таблицу
//   (флаги можно совмещать)  --only имя  --out <папка, по умолчанию ../corpus-out рядом с репозиторием>
//   --md файл  сохранить таблицу
//
// --art: папка готовой сборки (в ней jspack/target/release/jsvm и layout/target/release/browser) или переменные
// RB_BROWSER и RB_JSVM. Окон не открывает (режим --test). Chrome запускается отдельным процессом chrome_ref.mjs.
//
// Отчёты chrome_ref.mjs и нашего --report-json не совпадают с corpus-схемой, которую требует compare.mjs
// (нет schema_version/engine/viewport/dpr, nodes у Chrome считает и текстовые узлы, у нас text_first_viewport
// массив, js_errors массив). Приведение в adaptChrome/adaptOurs: поля только переименовываются и собираются,
// чисел не придумывают; чего у нас нет (text_lines, PNG), того и нет в приведённом отчёте.
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync, mkdirSync, existsSync, readdirSync, rmSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { compareAll, loadThresholds, validate } from '../tools/accept/compare.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(HERE, '..');
const ACCEPT = join(ROOT, 'tools', 'accept');

export function adaptChrome(raw) {
  const m = raw.meta || {};
  const selectors = {};
  for (const [k, v] of Object.entries(raw.selectors || {})) selectors[k] = { count: v.count, rects: (v.rects || []).map(({ x, y, w, h }) => ({ x, y, w, h })) };
  const text_lines = [];
  for (const t of raw.text_rects || []) for (const r of t.rects || []) text_lines.push({ x: r.x, y: r.y, w: r.w, h: r.h, t: t.text });
  return {
    schema_version: 1, engine: 'chrome', engine_version: m.chrome_version, url_final: raw.url_final, title: raw.title,
    viewport: m.viewport, dpr: m.dpr, full_page: !!m.full_page, doc_h: raw.doc_h, doc_w: raw.doc_w,
    nodes: raw.nodes_elements, load_ms: raw.load_ms, selectors, text_first_viewport: raw.text_first_viewport,
    text_lines: text_lines.slice(0, 20000),
    js_errors: { count: (raw.js_errors || []).length, items: (raw.js_errors || []).slice(0, 50).map(e => String(e.text ?? e)) },
    net: raw.net,
  };
}

export function adaptOurs(raw, { viewport, dpr }) {
  const tfv = Array.isArray(raw.text_first_viewport) ? raw.text_first_viewport.map(x => x.t).join(' ') : String(raw.text_first_viewport ?? '');
  const errs = Array.isArray(raw.js_errors) ? raw.js_errors : [];
  const o = { ...raw, schema_version: 1, engine: 'rust-browser', viewport, dpr, text_first_viewport: tfv, js_errors: { count: errs.length, items: errs.slice(0, 50).map(String) } };
  if (raw.net && typeof raw.net === 'object') o.net = { requests: raw.net.requests };
  return o;
}

/** Убирает из эталона путь к репозиторию на этой машине (репозиторий публичный). */
function scrub(text) { return text.split(pathToFileURL(ROOT).href).join('file:///REPO').split(ROOT).join('/REPO'); }

function parseArgs(argv) {
  const a = { out: resolve(ROOT, '..', 'corpus-out') };
  for (let i = 0; i < argv.length; i++) {
    const k = argv[i];
    if (['--ref', '--ours', '--compare', '--bundled'].includes(k)) a[k.slice(2)] = true;
    else if (['--art', '--out', '--only', '--md'].includes(k)) a[k.slice(2)] = argv[++i];
    else { console.error('непонятный аргумент ' + k); process.exit(2); }
  }
  return a;
}

function fixtures(only) {
  const idx = JSON.parse(readFileSync(join(HERE, 'fixtures', 'index.json'), 'utf8'));
  return idx.filter(s => !only || s.name === only);
}
const fileUrl = spec => pathToFileURL(join(ROOT, spec.url)).href;

function runChromeRef(spec, outDir) {
  mkdirSync(outDir, { recursive: true });
  const r = spawnSync('node', [join(ACCEPT, 'chrome_ref.mjs'), join(ROOT, spec.url), '--out', outDir,
    '--viewport', `${spec.viewport.w}x${spec.viewport.h}`, '--dpr', String(spec.dpr), '--selectors', spec.check.selectors.join(';;'),
    '--max-wait', String(spec.ready.max_wait_ms), '--net-quiet', String(spec.ready.net_quiet_ms), '--dom-quiet', String(spec.ready.dom_quiet_ms)],
  { encoding: 'utf8' });
  if (r.status !== 0) throw new Error(`chrome_ref ${spec.name}: код ${r.status}\n${r.stderr}${r.stdout}`);
  return r.stdout.trim().split('\n').pop();
}

function doRef(args, list) {
  const dir = join(HERE, 'fixtures', 'ref');
  mkdirSync(dir, { recursive: true });
  const tmp = join(args.out, 'ref-tmp');
  const lock = { note: 'sha256 эталонов Chrome; снято corpus/run.mjs --ref', files: {} };
  for (const s of list) {
    console.log(runChromeRef(s, tmp));
    const raw = scrub(readFileSync(join(tmp, s.name + '.json'), 'utf8'));
    writeFileSync(join(dir, s.name + '.json'), raw);
    writeFileSync(join(dir, s.name + '.png'), readFileSync(join(tmp, s.name + '.png')));
    const j = JSON.parse(raw);
    lock.files[s.name] = { json_sha256: createHash('sha256').update(raw).digest('hex'), png_sha256: j.png.sha256, chrome: j.meta.chrome_version, flagset: j.meta.flagset, viewport: j.meta.viewport, dpr: j.meta.dpr };
  }
  const lockPath = join(dir, 'refs.lock.json');
  const old = existsSync(lockPath) ? JSON.parse(readFileSync(lockPath, 'utf8')) : { files: {} };
  lock.files = { ...old.files, ...lock.files };
  writeFileSync(lockPath, JSON.stringify(lock, null, 2) + '\n');
  rmSync(tmp, { recursive: true, force: true });
}

function doOurs(args, list) {
  const art = args.art;
  const browser = process.env.RB_BROWSER || (art && join(art, 'layout/target/release/browser'));
  const jsvm = process.env.RB_JSVM || (art && join(art, 'jspack/target/release/jsvm'));
  if (!browser || !existsSync(browser)) { console.error('нужен --art <папка сборки> или RB_BROWSER/RB_JSVM'); process.exit(2); }
  const dir = join(args.out, 'ours');
  mkdirSync(dir, { recursive: true });
  for (const s of list) {
    const argv = ['--test', fileUrl(s), '--report-json', join(dir, s.name + '.json'), '--viewport', `${s.viewport.w}x${s.viewport.h}`, '--dpr', String(s.dpr)];
    if (args.bundled) argv.push('--fonts', 'bundled');
    for (const sel of s.check.selectors) argv.push('--selector', sel);
    const r = spawnSync(browser, argv, { encoding: 'utf8', env: { ...process.env, RB_JSVM: jsvm } });
    writeFileSync(join(dir, s.name + '.log'), (r.stdout || '') + (r.stderr || ''));
    console.log(`${s.name}: наш браузер, код ${r.status}`);
  }
}

const f1 = x => (x === null || x === undefined ? '—' : String(Math.round(x * 10) / 10));

export function doCompare(args, list) {
  const schema = JSON.parse(readFileSync(join(ACCEPT, 'corpus', 'schema.json'), 'utf8'));
  const rows = [], nums = [];
  for (const s of list) {
    const refPath = join(HERE, 'fixtures', 'ref', s.name + '.json'), oursPath = join(args.out, 'ours', s.name + '.json');
    if (!existsSync(refPath) || !existsSync(oursPath)) { rows.push({ name: s.name, ok: false, why: 'нет ' + (!existsSync(refPath) ? 'эталона Chrome' : 'отчёта нашего браузера') }); continue; }
    const chrome = adaptChrome(JSON.parse(readFileSync(refPath, 'utf8')));
    const ours = adaptOurs(JSON.parse(readFileSync(oursPath, 'utf8')), { viewport: s.viewport, dpr: s.dpr });
    const bad = [...validate(chrome, schema), ...validate(ours, schema)];
    if (bad.length) { rows.push({ name: s.name, ok: false, why: 'отчёт не по схеме: ' + bad.slice(0, 3).join('; ') }); continue; }
    const P = { ...loadThresholds(join(ACCEPT, 'thresholds.toml'), s.gate || 'fixture'), __tier: s.gate || 'fixture' };
    const { result } = compareAll({ ours, chrome, P, spec: { must_phrases: s.check.must_phrases }, noPixels: true });
    // «нет данных» (у нас нет text_lines, нет кадра) не считаем расхождением страницы: это отсутствие измерения
    const unmeasured = result.checks.filter(c => c.status === 'fail' && c.value === null);
    const failed = result.checks.filter(c => c.status === 'fail' && c.value !== null);
    const why = failed.map(c => `${c.name}: ${c.value}${c.unit ? ' ' + c.unit : ''}${c.note ? ' (' + c.note + ')' : ''}`);
    rows.push({ name: s.name, ok: failed.length === 0, why: why.join('; '), unmeasured: unmeasured.map(c => c.id), result });
    const M = result.metrics;
    nums.push({ name: s.name, doc_h: `${M.doc_h.ours} / ${M.doc_h.chrome}`, nodes: `${M.nodes.ours} / ${M.nodes.chrome}`, iou: f1(result.iou_geometry_pct), rects: `${M.selectors.rects_ok}/${M.selectors.rects_ref}`, count: f1(M.selectors.count_exact_pct), jac: result.jaccard, ours_js: ours.js_errors.count, chrome_js: chrome.js_errors.count });
  }
  const L = ['| fixture | совпало/нет | причина |', '|---|---|---|'];
  for (const r of rows) L.push(`| ${r.name} | ${r.ok ? 'совпало' : 'нет'} | ${r.ok ? 'все измеряемые проверки в пороге' : r.why} |`);
  L.push('', '| fixture | высота документа (наш / Chrome) | элементов DOM (наш / Chrome) | прямоугольники селекторов совпали, % | селекторов с тем же числом, % | Jaccard текста | ошибки JS (наш / Chrome) |', '|---|---|---|---|---|---|---|');
  for (const n of nums) L.push(`| ${n.name} | ${n.doc_h} | ${n.nodes} | ${n.iou} (${n.rects}) | ${n.count} | ${n.jac} | ${n.ours_js} / ${n.chrome_js} |`);
  const md = L.join('\n') + '\n';
  if (args.md) writeFileSync(args.md, md);
  writeFileSync(join(args.out, 'compare-results.json'), JSON.stringify(rows.map(r => ({ name: r.name, ok: r.ok, why: r.why, unmeasured: r.unmeasured, result: r.result })), null, 1));
  console.log(md);
  return rows;
}

function main() {
  const args = parseArgs(process.argv.slice(2));
  if (!args.ref && !args.ours && !args.compare) { console.error('нужен хотя бы один из флагов --ref --ours --compare (см. шапку файла)'); process.exit(2); }
  mkdirSync(args.out, { recursive: true });
  const list = fixtures(args.only);
  if (!list.length) { console.error('нет такого имитатора'); process.exit(2); }
  if (args.ref) doRef(args, list);
  if (args.ours) doOurs(args, list);
  if (args.compare) { const rows = doCompare(args, list); process.exit(rows.every(r => r.ok) ? 0 : 1); }
}
if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) main();
