// Замер моста геометрии «до/после» и сверка с Chrome (tools/geom_perf).
// Без зависимостей, Node 22+. Страницы генерирует gen.mjs, поднимать их по http (python3 -m http.server).
//   node tools/geom_perf/run.mjs ours   <browser> <адрес-папки> <папка-вывода>   замер нашим браузером (--test + --report-json)
//   node tools/geom_perf/run.mjs chrome <chrome>  <адрес-папки> <папка-вывода>   замер Chrome (headless --dump-dom, тот же скрипт)
//   node tools/geom_perf/run.mjs table   <папка-вывода-ours> <папка-вывода-chrome>   таблица скорости для REPORT.md
//   node tools/geom_perf/run.mjs compare <папка-вывода-ours> <папка-вывода-chrome>   расхождения координат с Chrome
// Сверка (layout/tests/geometry20.html): ours берёт текст из report-json, chrome — из --dump-dom.
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync, rmSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { SIZES } from './gen.mjs';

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

if (mode === 'ours') ours(a1, a2, a3);
else if (mode === 'chrome') chrome(a1, a2, a3);
else if (mode === 'table') table(a1, a2);
else if (mode === 'compare') compare(a1, a2);
else { console.error('режимы: ours | chrome | table | compare'); process.exit(2); }
