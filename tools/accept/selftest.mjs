#!/usr/bin/env node
// Самопроверка сравнителя (ворота этапа 4). Без сборки Rust и без Chrome: страницы рисуем тут же, синтетически.
//   node tools/accept/selftest.mjs        код возврата 0 = все проверки прошли
//
// Что обязано быть так (из плана):
//  1. одинаковые отчёты и кадры -> 0 расхождений, PASS;
//  2. сдвиг блока на 20 px -> FAIL;
//  3. сдвиг текста на 1 px ловится M1 (M2 с допуском ±1 его по определению пропускает), на 2 px ловится и M2;
//  4. сдвиг на 0.3 px ловится M1 и не ловится M3;
//  5. пустая страница -> FAIL (в том числе по проверке «не пусто»);
//  6. знаменатель от Chrome: пропавшие элементы и строки не выпадают из доли.
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { compareAll, loadThresholds, parseToml, validate } from './compare.mjs';
import { decodePng, encodePng } from './pixel.mjs';

const HERE = dirname(fileURLToPath(import.meta.url));
const schema = JSON.parse(readFileSync(join(HERE, 'corpus', 'schema.json'), 'utf8'));
const TOML = join(HERE, 'thresholds.toml');
let fails = 0, n = 0;
const ok = (cond, msg) => { n++; if (!cond) { fails++; console.log('  НЕ ПРОШЛО: ' + msg); } else console.log('  ок: ' + msg); };

// ---------- синтетическая страница: шапка, боковая панель, карточки с «текстом» (штрихи с дробным покрытием)
const W = 1280, H = 800;
let seed = 12345; const rnd = () => ((seed = (seed * 1664525 + 1013904223) >>> 0) / 4294967296);
const WORDS = 'the quick brown fox jumps over lazy dog and runs into forest near river where small bridge crosses water slowly'.split(' ');
function blend(rgb, x, y, c, cov) { if (x < 0 || y < 0 || x >= W || y >= H || cov <= 0) return; const i = (y * W + x) * 3; for (let k = 0; k < 3; k++) rgb[i + k] = rgb[i + k] * (1 - cov) + c[k] * cov; }
function rect(rgb, x0, y0, x1, y1, c) { // площадное сглаживание на дробных координатах
  for (let y = Math.floor(y0); y < Math.ceil(y1); y++) for (let x = Math.floor(x0); x < Math.ceil(x1); x++)
    blend(rgb, x, y, c, Math.max(0, Math.min(x1, x + 1) - Math.max(x0, x)) * Math.max(0, Math.min(y1, y + 1) - Math.max(y0, y)));
}
const GLYPH = [[[0, 0, 1.3, 9]], [[0, 0, 1.3, 9], [0, 0, 5, 1.3], [4, 0, 5.3, 9]], [[0, 2, 1.3, 9], [4, 2, 5.3, 9], [0, 2, 5, 3.3], [0, 8, 5, 9.3]], [[0, 0, 1.3, 9], [0, 0, 5, 1.3], [0, 4, 5, 5.3], [0, 8, 5, 9.3]], [[1, 0, 2.3, 1.3], [1, 3, 2.3, 9]], [[0, 3, 5, 4.3], [0, 3, 1.3, 9], [4, 3, 5.3, 9]]];
function drawText(rgb, x, y, text, c, bold) {
  for (let i = 0; i < text.length; i++) {
    if (text[i] === ' ') continue;
    for (const [a, b, c2, d] of GLYPH[text.charCodeAt(i) % GLYPH.length]) rect(rgb, x + i * 7 + a, y + 3 + b, x + i * 7 + c2 + (bold ? 1 : 0), y + 3 + d, c);
  }
}
/** opt: tdx,tdy сдвиг всего текста; blockDy сдвиг второй карточки вместе с текстом; empty пустая страница; drop сколько строк/карточек убрать */
function page(opt = {}) {
  seed = 12345;
  const rgb = new Uint8Array(W * H * 3).fill(255), lines = [], sel = { header: [], aside: [], '.card': [], h2: [], p: [] };
  if (!opt.empty) {
    rect(rgb, 0, 0, W, 56, [26, 58, 110]); sel.header.push({ x: 0, y: 0, w: W, h: 56 });
    rect(rgb, 0, 56, 220, H, [242, 242, 242]); sel.aside.push({ x: 0, y: 56, w: 220, h: H - 56 });
    let ci = 0;
    for (let row = 0; row < 2; row++) for (let col = 0; col < 3; col++, ci++) {
      if (opt.dropCards && ci >= 6 - opt.dropCards) continue;
      const by = ci === 1 ? (opt.blockDy || 0) : 0, x0 = 250 + col * 340, y0 = 80 + row * 360 + by;
      rect(rgb, x0, y0, x0 + 320, y0 + 340, [204, 204, 204]); rect(rgb, x0 + 1, y0 + 1, x0 + 319, y0 + 339, [250, 250, 250]);
      sel['.card'].push({ x: x0, y: y0, w: 320, h: 340 });
      const title = WORDS[(ci * 3) % WORDS.length] + ' ' + WORDS[(ci * 5 + 1) % WORDS.length];
      const put = (txt, lx, ly, color, bold, kind) => {
        drawText(rgb, lx + (opt.tdx || 0), ly + (opt.tdy || 0), txt, color, bold);
        lines.push({ x: lx + (opt.tdx || 0), y: ly + (opt.tdy || 0), w: txt.length * 7, h: 16, t: txt });
        return kind;
      };
      put(title, x0 + 16, y0 + 16, [10, 10, 10], true); sel.h2.push({ x: x0 + 16, y: y0 + 16, w: title.length * 7, h: 16 });
      for (let l = 0; l < 7; l++) {
        if (opt.dropLines && l >= 7 - opt.dropLines) continue;
        let t = ''; while (t.length < 36) t += (t ? ' ' : '') + WORDS[Math.floor(rnd() * WORDS.length)];
        t = t.slice(0, 40).trim();
        put(t, x0 + 16, y0 + 48 + l * 20, [32, 32, 32], false); sel.p.push({ x: x0 + 16, y: y0 + 48 + l * 20, w: t.length * 7, h: 16 });
      }
    }
  }
  const sels = {}; for (const [k, v] of Object.entries(sel)) sels[k] = { count: v.length, rects: v };
  const report = {
    schema_version: 1, engine: 'chrome', url_final: 'about:selftest', viewport: { w: W, h: H }, dpr: 1, doc_h: H, doc_w: W,
    nodes: 40, selectors: sels, text_first_viewport: lines.map(l => l.t).join(' '), text_lines: lines,
    js_errors: { count: 0, items: [] },
  };
  return { report, png: decodePng(encodePng({ w: W, h: H, rgb })) };
}
const run = (ours, chrome, tier, spec) => compareAll({ ours: ours.report, chrome: chrome.report, oursPng: ours.png, chromePng: chrome.png, P: { ...loadThresholds(TOML, tier), __tier: tier }, spec });
const chk = (res, id) => res.result.checks.find(c => c.id === id);
const failedIds = res => res.result.checks.filter(c => c.status === 'fail').map(c => c.id).join(',');

console.log('0. файлы и формат');
{
  const t = parseToml(readFileSync(TOML, 'utf8'));
  ok(['tier0', 'tier1', 'frozen', 'live', 'fixture', 'noise'].every(k => t[k]), 'thresholds.toml: все ярусы на месте');
  const rt = decodePng(encodePng({ w: 3, h: 2, rgb: Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18]) }));
  ok(rt.w === 3 && rt.h === 2 && rt.rgb[17] === 18 && rt.rgb[4] === 5, 'PNG: запись и чтение возвращают те же точки');
  const base = page();
  ok(validate(base.report, schema).length === 0, 'схема: эталонный отчёт валиден');
  const bad = JSON.parse(JSON.stringify(base.report)); delete bad.doc_h; bad.viewport.w = 'x'; bad.selectors['.card'].rects.push(...Array(60).fill({ x: 0, y: 0, w: 1, h: 1 }));
  const errs = validate(bad, schema);
  ok(errs.length >= 3, 'схема: пропавшее поле, неверный тип и >50 прямоугольников отвергаются (' + errs.length + ' ошибок)');
}

const chrome = page();
console.log('1. одинаковые отчёты');
for (const tier of ['fixture', 'noise']) {
  const r = compareAll({ ours: chrome.report, chrome: chrome.report, oursPng: chrome.png, chromePng: chrome.png, P: { ...loadThresholds(TOML, tier), __tier: tier } });
  const d = r.result.discrepancies;
  ok(r.result.verdict === 'PASS', `ярус ${tier}: вердикт PASS`);
  ok(d.pixels_diff === 0 && d.lines_missed === 0 && d.rects_missed === 0 && d.count_diffs === 0 && d.words_missing === 0 && d.words_extra === 0 && d.doc_h_px === 0 && d.failed_checks === 0, `ярус ${tier}: ноль расхождений ${JSON.stringify(d)}`);
}

console.log('2. сдвиг блока на 20 px');
{
  const r = run(page({ blockDy: 20 }), chrome, 'fixture');
  ok(r.result.verdict === 'FAIL', 'вердикт FAIL, провалены: ' + failedIds(r));
  console.log(`     M1 = ${chk(r, 'm1').value} %, M3 = ${chk(r, 'm3').value} %, IoU = ${chk(r, 'iou_ok').value} %, M2 = ${chk(r, 'm2_lines').value} %`);
  ok(['iou_ok', 'm2_lines', 'm1', 'm3'].every(id => chk(r, id).status === 'fail'), 'ловят геометрия (IoU), M2, M1 и M3 (на светлой странице M1/M3 слабее: порог fixture подобран так, чтобы блок был виден)');
}

console.log('3. сдвиг текста на 1 px и на 2 px (рамки блоков на месте)');
for (const [lbl, o] of [['по y на 1 px', { tdy: 1 }], ['по x на 1 px', { tdx: 1 }]]) {
  const r = run(page(o), chrome, 'fixture');
  ok(r.result.verdict === 'FAIL' && chk(r, 'm1').status === 'fail', `${lbl}: FAIL, M1 = ${chk(r, 'm1').value} % (порог ${chk(r, 'm1').limit}); M2 = ${chk(r, 'm2_lines').value} % (на ±1 px проходит по определению)`);
}
{
  const r = run(page({ tdy: 2 }), chrome, 'fixture');
  ok(r.result.verdict === 'FAIL' && chk(r, 'm2_lines').status === 'fail', `по y на 2 px: M2 = ${chk(r, 'm2_lines').value} % -> ловит M2, M1 = ${chk(r, 'm1').value} %`);
}

console.log('4. сдвиг на 0.3 px: M1 ловит, M3 не ловит');
for (const [lbl, o] of [['по x', { tdx: 0.3 }], ['по y', { tdy: 0.3 }]]) {
  const r = run(page(o), chrome, 'fixture');
  const m1 = chk(r, 'm1'), m3 = chk(r, 'm3'), de = chk(r, 'de95');
  ok(m1.status === 'fail', `${lbl}: M1 = ${m1.value} % > ${m1.limit} % -> провал`);
  ok(m3.status === 'pass', `${lbl}: M3 = ${m3.value} % >= ${m3.limit} % -> проходит (ΔE95 = ${de.value}, порог ${de.limit})`);
  ok(chk(r, 'm2_lines').status === 'pass', `${lbl}: M2 на месте (${chk(r, 'm2_lines').value} %)`);
}
{
  const r = run(page({ tdx: 0.3 }), chrome, 'noise');
  ok(r.result.verdict === 'FAIL' && chk(r, 'm1').status === 'fail', `ярус noise (M1 < 0.05 %): сдвиг 0.3 px отвергается, M1 = ${chk(r, 'm1').value} %`);
}

console.log('5. пустая страница');
{
  const empty = page({ empty: true });
  const r = run(empty, chrome, 'fixture');
  ok(r.result.verdict === 'FAIL', 'fixture: FAIL, провалены: ' + failedIds(r));
  ok(chk(r, 'ink').status === 'fail', `«не пусто»: чернил ${chk(r, 'ink').note}`);
  for (const tier of ['tier0', 'tier1']) { // в ярусах 0-1 пиксели «только отчёт», но пустая страница всё равно не зелёная
    const q = run(empty, chrome, tier);
    ok(q.result.verdict === 'FAIL' && chk(q, 'ink').status === 'fail', `${tier}: FAIL, M1 в ярусе не ворота, но «не пусто» и текст проваливают`);
  }
  const blank = { report: { ...empty.report }, png: empty.png };
  const rb = run(blank, blank, 'fixture');
  ok(rb.result.verdict === 'FAIL' && chk(rb, 'nonempty').status === 'fail', 'пустой эталон против пустого кадра тоже не зелёный');
  const noPng = compareAll({ ours: chrome.report, chrome: chrome.report, oursPng: null, chromePng: chrome.png, P: { ...loadThresholds(TOML, 'fixture'), __tier: 'fixture' } });
  ok(noPng.result.verdict === 'FAIL', 'нет нашего PNG -> FAIL, а не пропуск');
}

console.log('6. знаменатель от Chrome: чего нет у нас, то промах');
{
  const r = run(page({ dropCards: 2 }), chrome, 'fixture');
  const cr = chk(r, 'count_ratio'), io = chk(r, 'iou_ok'), j = chk(r, 'jaccard');
  ok(r.result.verdict === 'FAIL' && io.value < 100 && cr.value < 100, `нет двух карточек из шести: доля IoU ${io.value} %, число элементов ${cr.value} % (пропавшие считаются промахом)`);
  const rl = run(page({ dropLines: 2 }), chrome, 'fixture');
  const m2 = chk(rl, 'm2_lines'), cnt = chk(rl, 'm2_count');
  ok(m2.value < 100 && m2.status === 'fail' && cnt.value > 0, `нет 2 строк из 7 в каждой карточке: M2 ${m2.value} %, число строк отличается на ${cnt.value} %`);
  // отдельно: у нас вообще нет text_lines
  const nl = page(); delete nl.report.text_lines;
  ok(run(nl, chrome, 'fixture').result.verdict === 'FAIL', 'нет text_lines у нас -> M2 не проверен -> FAIL');
  // кадр ниже эталона: недостающие точки считаются отличающимися
  const short = { report: chrome.report, png: decodePng(encodePng({ w: W, h: 400, rgb: chrome.png.rgb.subarray(0, W * 400 * 3) })) };
  const rs = run(short, chrome, 'fixture');
  ok(chk(rs, 'm1').value >= 50 && rs.result.verdict === 'FAIL', `наш кадр вдвое ниже: M1 = ${chk(rs, 'm1').value} % (нижняя половина = отличается)`);
  // другое окно: сравнение отказывается
  const w2 = page(); w2.report.viewport = { w: 1024, h: 768 };
  ok(run(w2, chrome, 'fixture').result.verdict === 'FAIL', 'другое окно у нас -> FAIL');
  // обязательные фразы
  const sp = run(chrome, chrome, 'tier0', { must_phrases: ['quick brown', 'такой фразы нет'] });
  ok(chk(sp, 'phrases').status === 'fail', 'обязательная фраза, которой нет, проваливает ярус');
}

console.log('7. командная строка');
{
  const dir = mkdtempSync(join(tmpdir(), 'cmp-selftest-'));
  try {
    const wr = (name, o) => writeFileSync(join(dir, name), o);
    const shifted = page({ blockDy: 20 });
    wr('c.json', JSON.stringify(chrome.report)); wr('o.json', JSON.stringify(shifted.report));
    wr('c.png', encodePng({ w: W, h: H, rgb: chrome.png.rgb })); wr('o.png', encodePng({ w: W, h: H, rgb: shifted.png.rgb }));
    const cli = (ours, png) => spawnSync(process.execPath, [join(HERE, 'compare.mjs'), '--ours', join(dir, ours), '--chrome', join(dir, 'c.json'), '--ours-png', join(dir, png), '--chrome-png', join(dir, 'c.png'), '--tier', 'fixture', '--out', join(dir, 'r.json'), '--md', join(dir, 'r.md'), '--diff', join(dir, 'd.png')], { encoding: 'utf8' });
    let p = cli('c.json', 'c.png');
    ok(p.status === 0 && JSON.parse(readFileSync(join(dir, 'r.json'), 'utf8')).verdict === 'PASS', 'CLI: одинаковые -> код 0, PASS в pix-report.json');
    p = cli('o.json', 'o.png');
    const rep = JSON.parse(readFileSync(join(dir, 'r.json'), 'utf8'));
    ok(p.status === 1 && rep.verdict === 'FAIL' && /\| метрика \|/.test(readFileSync(join(dir, 'r.md'), 'utf8')), 'CLI: сдвиг блока -> код 1, md-таблица записана');
    ok(decodePng(readFileSync(join(dir, 'd.png'))).w === W && 'm1_pct' in rep && 'm3_tiles_ok_pct' in rep && 'de95' in rep && 'iou_geometry_pct' in rep && 'ssim' in rep, 'CLI: diff-PNG и поля pix-report.json (m1_pct, m3_tiles_ok_pct, ssim, de95, iou_geometry_pct)');
    wr('bad.json', '{"schema_version":1}');
    p = spawnSync(process.execPath, [join(HERE, 'compare.mjs'), '--ours', join(dir, 'bad.json'), '--chrome', join(dir, 'c.json')], { encoding: 'utf8' });
    ok(p.status === 2, 'CLI: отчёт не по схеме -> код 2');
  } finally { rmSync(dir, { recursive: true, force: true }); }
}

console.log(fails ? `\nИТОГ: НЕ ПРОШЛО ${fails} из ${n}` : `\nИТОГ: все ${n} проверок прошли`);
process.exit(fails ? 1 : 0);
