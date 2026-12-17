// Замер моста геометрии «до/после» и сверка с Chrome (tools/geom_perf).
// Без зависимостей, Node 22+. Страницы генерирует gen.mjs, поднимать их по http (python3 -m http.server).
//   node tools/geom_perf/run.mjs ours   <browser> <адрес-папки> <папка-вывода>   замер нашим браузером (--test + --report-json)
//   node tools/geom_perf/run.mjs chrome <chrome>  <адрес-папки> <папка-вывода>   замер Chrome (headless --dump-dom, тот же скрипт)
//   node tools/geom_perf/run.mjs table   <папка-вывода-ours> <папка-вывода-chrome>   таблица скорости для REPORT.md
//   node tools/geom_perf/run.mjs compare <папка-вывода-ours> <папка-вывода-chrome>   расхождения координат с Chrome
//   node tools/geom_perf/run.mjs form <browser> <папка-вывода> <фактор> <прогонов>   синтетическая страница формы YouTube (form.mjs)
//        фактор: full | nocss | noscripts | noreads; пишет <папка>/<фактор>.json (по каждому прогону и медиана)
//   node tools/geom_perf/run.mjs form-table <папка-вывода>   таблица «до по фактору» для REPORT.md
// Сверка (layout/tests/geometry20.html): ours берёт текст из report-json, chrome — из --dump-dom.
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync, rmSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { SIZES } from './gen.mjs';
import { formPage, cssFile, CSS_FILES, NODE_GROUPS, ITEMS, READS } from './form.mjs';

const [mode, a1, a2, a3, a4] = process.argv.slice(2);

function perfResult(html) {
  const m = /<title>GEOPERF (.*?)<\/title>/s.exec(html);
  if (!m) return null;
  return JSON.parse(m[1]);
}

function ours(bin, base, out) {
  mkdirSync(out, { recursive: true });
  for (const n of SIZES) {
    const rep = join(out, `perf_${n}.json`);
    spawnSync(bin, ['--test', `${base}/perf_${n}.html`, '--viewport', '800x600', '--report-json', rep], { stdio: 'ignore', timeout: 1800000 });
    const j = JSON.parse(readFileSync(rep, 'utf8'));
    const r = /^GEOPERF (.*)$/.exec(j.title || '');
    if (!r) throw new Error(`нет результата на perf_${n}: title=${String(j.title).slice(0, 120)}`);
    writeFileSync(join(out, `perf_${n}.result.json`), r[1]);
    console.log(`ours perf_${n}: ок`);
  }
  // сверка: текст #geo из первого экрана (строки pre группируются по y)
  const rep = join(out, 'geometry20.json');
  spawnSync(bin, ['--test', `${base}/geometry20.html`, '--viewport', '1280x800', '--report-json', rep], { stdio: 'ignore', timeout: 600000 });
  const j = JSON.parse(readFileSync(rep, 'utf8'));
  const byY = new Map();
  for (const t of j.text_first_viewport || []) {
    const k = Math.round(t.y);
    byY.set(k, (byY.get(k) || '') + t.t);
  }
  const text = [...byY.keys()].sort((x, y) => x - y).map((k) => byY.get(k)).join('\n');
  if (!Object.keys(parseGeo(text)).length) throw new Error('в geometry20 нет ни одной строки геометрии (лежит ли geometry20.html в папке страниц?)');
  writeFileSync(join(out, 'geometry20.txt'), text);
  console.log('ours geometry20: ок');
}

function chrome(chromeBin, base, out) {
  mkdirSync(out, { recursive: true });
  for (const n of SIZES) {
    const prof = join(out, `.profile-${n}`);
    const html = execFileSync(chromeBin, ['--headless=new', '--no-sandbox', '--disable-gpu', '--window-size=800,600', `--user-data-dir=${prof}`, '--dump-dom', `${base}/perf_${n}.html`], { encoding: 'utf8', maxBuffer: 64 << 20, timeout: 600000, stdio: ['ignore', 'pipe', 'ignore'] });   // служебный шум Chrome в stderr не нужен
    rmSync(prof, { recursive: true, force: true });
    const r = perfResult(html);
    if (!r) throw new Error(`Chrome: нет результата на perf_${n}`);
    writeFileSync(join(out, `perf_${n}.result.json`), JSON.stringify(r));
    console.log(`chrome perf_${n}: ок`);
  }
  const prof = join(out, '.profile-geo');
  const html = execFileSync(chromeBin, ['--headless=new', '--no-sandbox', '--disable-gpu', `--user-data-dir=${prof}`, '--window-size=1280,800', '--dump-dom', `${base}/geometry20.html`], { encoding: 'utf8', maxBuffer: 64 << 20, timeout: 600000, stdio: ['ignore', 'pipe', 'ignore'] });   // служебный шум Chrome в stderr не нужен
  rmSync(prof, { recursive: true, force: true });
  const m = /<pre id="geo"[^>]*>(.*?)<\/pre>/s.exec(html);
  if (!m) throw new Error('Chrome: нет #geo в geometry20');
  writeFileSync(join(out, 'geometry20.txt'), m[1].replace(/&quot;/g, '"').replace(/&amp;/g, '&'));
  console.log('chrome geometry20: ок');
}

function load(dir, n) {
  return JSON.parse(readFileSync(join(dir, `perf_${n}.result.json`), 'utf8'));
}

function table(dirOurs, dirChrome) {
  const lines = ['| N | чтение | вызовов | наш, мс | Chrome, мс | наш: сериализаций | наш: смен html |', '|---|---|---|---|---|---|---|'];
  for (const n of SIZES) {
    const o = load(dirOurs, n), c = existsSync(join(dirChrome, `perf_${n}.result.json`)) ? load(dirChrome, n) : null;
    o.rows.forEach((row, i) => {
      const cr = c ? c.rows[i] : null;
      lines.push(`| ${n} | ${row.read} | ${row.calls} | ${row.ms} | ${cr ? cr.ms : '—'} | ${row.ser} | ${row.html} |`);
    });
    lines.push(`| ${n} | бомба (стиль + offsetWidth) | ${o.bomb ? 100 : 0} | ${o.bomb.ms} | ${c ? c.bomb.ms : '—'} | ${o.bomb.ser} | ${o.bomb.html} |`);
  }
  console.log(lines.join('\n'));
}

// разбор строк геометрии: «e1 bcr x,y,w,h off t,l,w,h op X cli t,l,w,h scr sw,sh»
function parseGeo(text) {
  const map = {};
  for (const line of text.split('\n')) {
    const m = /^(\S+) bcr (\S+) off (\S+) op (\S+) cli (\S+) scr (\S+)$/.exec(line.trim());
    if (m) map[m[1]] = { bcr: m[2].split(',').map(Number), off: m[3].split(',').map(Number), cli: m[5].split(',').map(Number) };
  }
  return map;
}

function compare(dirOurs, dirChrome) {
  const ours = parseGeo(readFileSync(join(dirOurs, 'geometry20.txt'), 'utf8'));
  const chr = parseGeo(readFileSync(join(dirChrome, 'geometry20.txt'), 'utf8'));
  const rows = ['| элемент | поле | Chrome | наш | разница |', '|---|---|---|---|---|'];
  const names = ['x', 'y', 'w', 'h'];
  for (const id of Object.keys(chr)) {
    const c = chr[id], o = ours[id];
    if (!o) { rows.push(`| ${id} | — | есть | нет в нашем выводе | — |`); continue; }
    const fields = [
      ...c.bcr.map((v, i) => [`bcr.${names[i]}`, v, o.bcr[i]]),
      ['offsetTop', c.off[0], o.off[0]], ['offsetLeft', c.off[1], o.off[1]],
      ['offsetWidth', c.off[2], o.off[2]], ['offsetHeight', c.off[3], o.off[3]],
      ['clientWidth', c.cli[2], o.cli[2]], ['clientHeight', c.cli[3], o.cli[3]],
    ];
    for (const [f, cv, ov] of fields) {
      const d = ov - cv;
      if (Math.abs(d) > 1) rows.push(`| ${id} | ${f} | ${cv} | ${ov} | ${d > 0 ? '+' : ''}${d} |`);
    }
  }
  console.log(rows.length > 2 ? rows.join('\n') : 'все поля в пределах 1 px');
}

// Синтетическая страница формы YouTube. Каждый прогон: отдельный HOME (свой engine.log, без общего кэша),
// шрифты bundled, GEO_TRACE=1: число строк «пересчёт раскладки» в engine.log = сколько раз окно строило раскладку.
const FACTORS = {
  full: { css: true, scripts: true, reads: true },
  nocss: { css: false, scripts: true, reads: true },
  noscripts: { css: true, scripts: false, reads: true },
  noreads: { css: true, scripts: true, reads: false },
};
function median(xs) {
  const v = [...xs].sort((a, b) => a - b);
  return v[v.length >> 1];
}
function formRun(bin, out, factor, runs) {
  const f = FACTORS[factor];
  if (!f) throw new Error(`фактор: full | nocss | noscripts | noreads, получено «${factor}»`);
  mkdirSync(out, { recursive: true });
  const dir = join(out, `.page-${factor}`);
  mkdirSync(join(dir, 'css'), { recursive: true });
  writeFileSync(join(dir, 'page.html'), formPage(f));
  for (let k = 0; k < CSS_FILES; k++) writeFileSync(join(dir, 'css', `s${k}.css`), cssFile(k));
  const bytes = { html: readFileSync(join(dir, 'page.html')).length, css: f.css ? CSS_FILES * readFileSync(join(dir, 'css', 's0.css')).length : 0 };
  const res = [];
  for (let r = 0; r < runs; r++) {
    const home = join(out, `.home-${factor}-${r}`);
    mkdirSync(home, { recursive: true });
    const rep = join(out, `.rep-${factor}-${r}.json`);
    const t0 = Date.now();
    const sp = spawnSync(bin, ['--test', `file://${join(dir, 'page.html')}`, '--viewport', '800x600', '--fonts', 'bundled', '--report-json', rep], {
      stdio: 'ignore', timeout: 600000, env: { ...process.env, HOME: home, GEO_TRACE: '1' },
    });
    const wall = Date.now() - t0;
    const j = existsSync(rep) ? JSON.parse(readFileSync(rep, 'utf8')) : null;
    const log = join(home, 'Library/Caches/rust-browser/engine.log');
    const recomputes = existsSync(log) ? readFileSync(log, 'utf8').split('\n').filter((l) => l.includes('пересчёт раскладки')).length : -1;
    const m = j && /^GEOPERF (.*)$/.exec(j.title || '');
    if (!m) throw new Error(`прогон ${r} (${factor}): нет GEOPERF в title, status=${sp.status} signal=${sp.signal} title=${String(j && j.title).slice(0, 120)}`);
    const script = JSON.parse(m[1]);
    res.push({ run: r, status: sp.status, wall_ms: wall, load_ms: j.load_ms, first_frame_ms: j.first_frame_ms, nodes: j.nodes, recomputes, ...script });
    rmSync(home, { recursive: true, force: true });
    rmSync(rep, { force: true });
    console.log(`form ${factor} прогон ${r}: load ${j.load_ms} мс, скрипт ${script.script_ms} мс, пересчётов ${recomputes}`);
  }
  rmSync(dir, { recursive: true, force: true });
  const summary = {
    factor, bytes, runs: res,
    median: {
      load_ms: median(res.map((x) => x.load_ms)), script_ms: median(res.map((x) => x.script_ms)),
      recomputes: median(res.map((x) => x.recomputes)), rb: median(res.map((x) => x.rb)), ser: median(res.map((x) => x.ser)), html: median(res.map((x) => x.html)),
    },
  };
  writeFileSync(join(out, `${factor}.json`), JSON.stringify(summary, null, 2));
  return summary;
}
function formTable(out) {
  const lines = ['| фактор | загрузка, мс (медиана) | скрипт с 47 изменениями, мс | пересчётов раскладки | геометрия, вызовов | сериализаций | смен html |', '|---|---|---|---|---|---|---|'];
  for (const factor of Object.keys(FACTORS)) {
    const p = join(out, `${factor}.json`);
    if (!existsSync(p)) { lines.push(`| ${factor} | не замерено | | | | | |`); continue; }
    const m = JSON.parse(readFileSync(p, 'utf8')).median;
    lines.push(`| ${factor} | ${m.load_ms} | ${m.script_ms} | ${m.recomputes} | ${m.rb} | ${m.ser} | ${m.html} |`);
  }
  console.log(lines.join('\n'));
}

if (mode === 'ours') ours(a1, a2, a3);
else if (mode === 'form') formRun(a1, a2, a3, Number(a4 || 3));
else if (mode === 'form-table') formTable(a1);
else if (mode === 'chrome') chrome(a1, a2, a3);
else if (mode === 'table') table(a1, a2);
else if (mode === 'compare') compare(a1, a2);
else { console.error('режимы: ours | chrome | table | compare'); process.exit(2); }
