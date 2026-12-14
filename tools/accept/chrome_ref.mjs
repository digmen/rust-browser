#!/usr/bin/env node
// Эталон Chrome: снимает страницу headless Chrome и пишет JSON (того же вида, что наш --report-json) + PNG.
// Без зависимостей, Node >= 22 (встроенные WebSocket и fetch). Основа: tools/yt_coverage.mjs.
//
//   node chrome_ref.mjs <адрес|файл.html>... --out <папка> [опции]
//   node chrome_ref.mjs --compare <папкаA> <папкаB>          (шум стенда: Chrome против Chrome)
//
// Chrome владельца и его вкладки не трогаются: свой временный профиль, порт выбирает Chrome сам
// (--remote-debugging-port=0, порт читается из DevToolsActivePort профиля), открывается только своя вкладка,
// при выходе завершается только свой процесс. Подробности и поля JSON: tools/accept/README.md.
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync, readFileSync, existsSync, mkdirSync, readdirSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { tmpdir } from 'node:os';
import { join, resolve, basename } from 'node:path';
import { pathToFileURL } from 'node:url';

const sleep = ms => new Promise(r => setTimeout(r, ms));

// ───────────────────────── разбор аргументов ─────────────────────────
const DEFAULT_SELECTORS = ['a', 'img', 'h1,h2,h3,h4,h5,h6', 'p', 'li', 'button', 'input', 'div'];
const MAX_TEXT_NODES = 20000;

function parseArgs(argv) {
  const o = {
    out: null, viewport: [1280, 800], dpr: 1, selectors: DEFAULT_SELECTORS, fullPage: false,
    flagset: 'A', chrome: null, maxWait: 15000, netQuiet: 1000, domQuiet: 500, noSandbox: false,
    compare: null, urls: [], names: null, fonts: [],
  };
  const a = argv.slice(2);
  for (let i = 0; i < a.length; i++) {
    const k = a[i];
    const val = () => { if (i + 1 >= a.length) die(`после ${k} нужно значение`); return a[++i]; };
    if (k === '--out') o.out = val();
    else if (k === '--viewport') {
      const m = /^(\d+)x(\d+)$/.exec(val()); if (!m) die('--viewport WxH, например 1280x800');
      o.viewport = [+m[1], +m[2]];
    } else if (k === '--dpr') { o.dpr = +val(); if (!(o.dpr > 0)) die('--dpr: число > 0'); }
    else if (k === '--selectors') o.selectors = val().split(';;').map(s => s.trim()).filter(Boolean);
    else if (k === '--full-page') o.fullPage = true;
    else if (k === '--flagset') { o.flagset = val(); if (!['A', 'B'].includes(o.flagset)) die('--flagset A|B'); }
    else if (k === '--chrome') o.chrome = val();
    else if (k === '--max-wait') o.maxWait = +val();
    else if (k === '--net-quiet') o.netQuiet = +val();
    else if (k === '--dom-quiet') o.domQuiet = +val();
    else if (k === '--font') { const m = /^([^:]+):(\d+):(.+)$/.exec(val()); if (!m) die('--font Семейство:вес:путь.ttf'); o.fonts.push({ family: m[1], weight: +m[2], path: m[3] }); }
    else if (k === '--no-sandbox') o.noSandbox = true;
    else if (k === '--compare') { o.compare = [val(), val()]; }
    else if (k === '--help' || k === '-h') { usage(); process.exit(0); }
    else if (k.startsWith('--')) die(`неизвестная опция ${k}`);
    else o.urls.push(k);
  }
  return o;
}
function usage() {
  console.log(`использование:
  chrome_ref.mjs <адрес|файл>... --out <папка> [--viewport 1280x800] [--dpr 1] [--selectors 'a;;img;;.x > p']
                 [--full-page] [--font Roboto:400:файл.ttf]... [--flagset A|B] [--chrome <путь>] [--max-wait 15000] [--no-sandbox]
  chrome_ref.mjs --compare <папкаA> <папкаB>`);
}
function die(msg) { console.error('chrome_ref: ' + msg); process.exit(2); }

function findChrome(o) {
  const cands = [o.chrome, process.env.CHROME_BIN,
    '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
    '/Applications/Chromium.app/Contents/MacOS/Chromium',
    '/usr/bin/google-chrome', '/usr/bin/google-chrome-stable', '/usr/bin/chromium', '/usr/bin/chromium-browser'];
  for (const c of cands) if (c && existsSync(c)) return c;
  die('Chrome не найден (укажите --chrome или CHROME_BIN)');
}

// ───────────────────────── запуск Chrome и CDP ─────────────────────────
// Набор A — основной; B — другие флаги рендера, для замера шума «Chrome против Chrome».
function chromeFlags(o, profile) {
  const f = [
    '--headless=new', `--user-data-dir=${profile}`, '--remote-debugging-port=0',
    '--no-first-run', '--no-default-browser-check', '--hide-scrollbars', '--mute-audio',
    '--force-color-profile=srgb', '--font-render-hinting=none', '--disable-extensions',
    '--disable-background-networking', '--disable-component-update', '--disable-sync',
    '--disable-features=Translate,OptimizationHints,MediaRouter',
    `--window-size=${o.viewport[0]},${o.viewport[1]}`, `--force-device-scale-factor=${o.dpr}`,
    '--lang=en-US', 'about:blank',
  ];
  if (o.flagset === 'B') f.push('--disable-gpu', '--disable-lcd-text', '--disable-renderer-backgrounding');
  if (o.noSandbox || (process.platform === 'linux' && (process.env.CI || process.getuid?.() === 0))) f.push('--no-sandbox');
  return f;
}

class Cdp {
  constructor(ws) {
    this.ws = ws; this.id = 0; this.pend = new Map(); this.handlers = [];
    ws.onmessage = e => {
      const m = JSON.parse(e.data);
      if (m.id) { const p = this.pend.get(m.id); if (p) { this.pend.delete(m.id); m.error ? p.rej(new Error(`${p.method}: ${m.error.message}`)) : p.res(m.result); } }
      else for (const h of this.handlers) h(m);
    };
    ws.onclose = () => { for (const p of this.pend.values()) p.rej(new Error('соединение закрыто')); this.pend.clear(); };
  }
  send(method, params = {}, sessionId) {
    return new Promise((res, rej) => {
      const id = ++this.id; this.pend.set(id, { res, rej, method });
      this.ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    });
  }
  on(h) { this.handlers.push(h); }
}

async function launch(o) {
  const exe = findChrome(o);
  const profile = mkdtempSync(join(tmpdir(), 'chrome-ref-'));
  const proc = spawn(exe, chromeFlags(o, profile), { stdio: 'ignore' });
  let dead = false; proc.on('exit', () => { dead = true; });
  const cleanup = () => { try { if (!dead) proc.kill('SIGKILL'); } catch {} try { rmSync(profile, { recursive: true, force: true }); } catch {} };
  process.on('exit', cleanup);
  for (const s of ['SIGINT', 'SIGTERM']) process.on(s, () => { cleanup(); process.exit(130); });
  // порт и путь выбирает Chrome: ждём файл DevToolsActivePort в нашем профиле
  const file = join(profile, 'DevToolsActivePort');
  let info = null;
  for (let i = 0; i < 100 && !info; i++) {
    if (dead) { cleanup(); die('Chrome завершился при запуске'); }
    if (existsSync(file)) { const t = readFileSync(file, 'utf8').trim().split('\n'); if (t.length >= 2) info = t; }
    else await sleep(100);
  }
  if (!info) { cleanup(); die('Chrome не открыл отладочный порт за 10 с'); }
  const ws = new WebSocket(`ws://127.0.0.1:${info[0]}${info[1]}`);
  await new Promise((r, j) => { ws.onopen = r; ws.onerror = () => j(new Error('не подключиться к Chrome')); });
  const cdp = new Cdp(ws);
  const version = await cdp.send('Browser.getVersion');
  return { cdp, proc, cleanup, version, exe };
}

// ───────────────────────── скрипты в странице ─────────────────────────
// До любых скриптов страницы: следим за изменениями DOM (для правила «DOM не менялся ≥500 мс»).
const PRE_SCRIPT = `(() => {
  if (window.__cref) return;
  const s = window.__cref = { last: performance.now(), n: 0 };
  const start = () => {
    const mo = new MutationObserver(l => { s.last = performance.now(); s.n += l.length; });
    mo.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
  };
  start();
})();`;

// Одна функция в странице: всё, что измеряется. Принимает { selectors, vw, vh, maxText }.
const EXTRACT = `(opts => {
  const r2 = v => Math.round(v * 100) / 100;
  const sx = window.scrollX, sy = window.scrollY;
  const rect = r => ({ x: r2(r.left + sx), y: r2(r.top + sy), w: r2(r.width), h: r2(r.height) });
  const de = document.documentElement, body = document.body;
  // число узлов: #document + элементы + текстовые (как дерево нашего движка; комментарии не считаем)
  let elements = 0, texts = 0;
  const all = document.createTreeWalker(document, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
  for (let n = all.nextNode(); n; n = all.nextNode()) n.nodeType === 1 ? elements++ : texts++;
  const selectors = {};
  for (const sel of opts.selectors) {
    try {
      const list = document.querySelectorAll(sel);
      const rects = [];
      for (let i = 0; i < list.length && i < 50; i++) { const e = list[i]; rects.push({ tag: e.tagName.toLowerCase(), ...rect(e.getBoundingClientRect()) }); }
      selectors[sel] = { count: list.length, rects };
    } catch (e) { selectors[sel] = { count: 0, rects: [], error: String(e.message || e) }; }
  }
  // текстовые узлы (кроме script/style/…): прямоугольники строк по Range.getClientRects
  const skip = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'HEAD', 'TITLE', 'META', 'LINK']);
  const tw = document.createTreeWalker(body || de, NodeFilter.SHOW_TEXT, {
    acceptNode: n => (n.parentElement && skip.has(n.parentElement.tagName)) || !/\\S/.test(n.nodeValue) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT });
  const textRects = []; const first = []; let truncated = false;
  const rg = document.createRange();
  // слова текста первого окна (для M2 по словам): {t,x,y,w,h}, одна запись на слово и на строку
  const words = [];
  const wordRects = n => {
    const re = /\\S+/g; const v = n.nodeValue; let m;
    while ((m = re.exec(v)) && words.length < 5000) {
      rg.setStart(n, m.index); rg.setEnd(n, m.index + m[0].length);
      for (const r of rg.getClientRects()) {
        if (r.width <= 0 || r.height <= 0) continue;
        const q = rect(r);
        if (q.y < opts.vh && q.y + q.h > 0 && q.x < opts.vw && q.x + q.w > 0) words.push({ t: m[0], ...q });
        break;
      }
    }
  };
  for (let n = tw.nextNode(); n; n = tw.nextNode()) {
    if (textRects.length >= opts.maxText) { truncated = true; break; }
    rg.selectNodeContents(n);
    const rs = [...rg.getClientRects()].filter(r => r.width > 0 && r.height > 0).map(rect);
    if (!rs.length) continue;
    const text = n.nodeValue.replace(/\\s+/g, ' ').trim();
    textRects.push({ text, rects: rs });
    // видимое в первом окне: любой из прямоугольников пересекает [0, vh) от верха документа
    if (rs.some(r => r.y < opts.vh && r.y + r.h > 0 && r.x < opts.vw && r.x + r.w > 0)) { first.push(text); wordRects(n); }
  }
  const imgs = [...document.images];
  const nav = performance.getEntriesByType('navigation')[0];
  return {
    url_final: location.href, title: document.title,
    nodes: 1 + elements + texts, nodes_elements: elements, nodes_text: texts,
    doc_h: de.scrollHeight, doc_w: de.scrollWidth,
    selectors, text_first_viewport: first.join(' '),
    text_rects: textRects, text_rects_truncated: truncated, text_words_first_viewport: words,
    img: { total: imgs.length, decoded: imgs.filter(i => i.complete && i.naturalWidth > 0).length, failed: imgs.filter(i => i.complete && i.naturalWidth === 0 && i.src).length },
    load_ms: nav ? Math.round(nav.loadEventEnd) : null,
    mutations: window.__cref ? window.__cref.n : null,
  };
})`;

// ───────────────────────── снимок одной страницы ─────────────────────────
function toUrl(a) {
  if (/^[a-z][a-z0-9+.-]*:/i.test(a) && !/^[a-z]:[\\/]/i.test(a)) return a;
  const p = resolve(a);
  if (!existsSync(p)) die(`нет файла: ${a}`);
  return pathToFileURL(p).href;
}
function nameFor(a, used) {
  let n;
  try { const u = new URL(toUrl(a)); n = u.protocol === 'file:' ? basename(u.pathname).replace(/\.[^.]*$/, '') : (u.host + u.pathname).replace(/[^\w.-]+/g, '_').replace(/_+$/, ''); }
  catch { n = 'page'; }
  n = n.slice(0, 80) || 'page';
  let k = n, i = 2; while (used.has(k)) k = `${n}_${i++}`; used.add(k);
  return k;
}

async function snapshot(br, o, url, outBase) {
  const { cdp } = br;
  const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  const S = (m, p) => cdp.send(m, p, sessionId);
  const jsErrors = []; const net = { requests: 0, failed: 0, bytes: 0 };
  const inflight = new Map(); let lastNet = Date.now(); let loaded = false;
  const handler = m => {
    if (m.sessionId !== sessionId) return;
    const p = m.params || {};
    switch (m.method) {
      case 'Network.requestWillBeSent':
        if (['WebSocket', 'EventSource', 'Ping'].includes(p.type)) break;
        if (!inflight.has(p.requestId)) net.requests++;
        inflight.set(p.requestId, p.request?.url); lastNet = Date.now(); break;
      case 'Network.loadingFinished': inflight.delete(p.requestId); net.bytes += p.encodedDataLength || 0; lastNet = Date.now(); break;
      case 'Network.loadingFailed': if (inflight.delete(p.requestId)) net.failed++; lastNet = Date.now(); break;
      case 'Page.loadEventFired': loaded = true; break;
      case 'Runtime.exceptionThrown': {
        const d = p.exceptionDetails || {};
        jsErrors.push({ text: d.exception?.description?.split('\n')[0] || d.text || 'исключение', url: d.url || '', line: d.lineNumber ?? null });
        break;
      }
    }
  };
  cdp.on(handler);
  try {
    await S('Page.enable'); await S('Network.enable'); await S('Runtime.enable'); await S('DOM.enable');
    await S('Page.addScriptToEvaluateOnNewDocument', { source: PRE_SCRIPT });
    // --font: те же файлы шрифтов, что читает наш браузер, подключаются в Chrome как @font-face из data: (страница не меняется на диске).
    // Без них у Chrome нет Roboto и он рисует запасной sans-serif: разница шрифтов смешивается с ошибками движка.
    if (o.fonts.length) {
      const css = o.fonts.map(f => `@font-face{font-family:'${f.family}';font-weight:${f.weight};font-display:block;src:url(data:font/ttf;base64,${readFileSync(f.path).toString('base64')})}`).join('');
      await S('Page.addScriptToEvaluateOnNewDocument', { source: `(() => { const add = () => { const st = document.createElement('style'); st.textContent = ${JSON.stringify(css)}; (document.head || document.documentElement).appendChild(st); }; if (document.documentElement) add(); else new MutationObserver((_, mo) => { if (document.documentElement) { mo.disconnect(); add(); } }).observe(document, { childList: true }); })();` });
    }
    // единые условия показа: размер окна, dpr, светлая тема, скрытые полосы
    await S('Emulation.setDeviceMetricsOverride', { width: o.viewport[0], height: o.viewport[1], deviceScaleFactor: o.dpr, mobile: false });
    await S('Emulation.setEmulatedMedia', { media: 'screen', features: [{ name: 'prefers-color-scheme', value: 'light' }, { name: 'prefers-reduced-motion', value: 'reduce' }] });
    await S('Emulation.setScrollbarsHidden', { hidden: true });
    await S('Network.setCacheDisabled', { cacheDisabled: true });
    const t0 = Date.now();
    const nav = await S('Page.navigate', { url });
    if (nav.errorText) throw new Error(`переход не удался: ${nav.errorText}`);
    // правило готовности: load, сеть тиха ≥ netQuiet, DOM не менялся ≥ domQuiet, максимум maxWait
    let reason = 'ok';
    for (;;) {
      await sleep(50);
      const now = Date.now();
      if (now - t0 >= o.maxWait) { reason = 'timeout'; break; }
      if (!loaded || inflight.size > 0 || now - lastNet < o.netQuiet) continue;
      let sinceDom = 0;
      try { sinceDom = (await S('Runtime.evaluate', { expression: 'window.__cref ? performance.now() - window.__cref.last : 1e9', returnByValue: true })).result.value; } catch { continue; }
      if (sinceDom >= o.domQuiet) break;
    }
    if (o.fonts.length) { try { await S('Runtime.evaluate', { expression: 'document.fonts.ready.then(() => 1)', awaitPromise: true }); } catch {} await sleep(100); }
    const waited = Date.now() - t0;
    await S('Runtime.evaluate', { expression: 'window.scrollTo(0,0)' });
    const ev = await S('Runtime.evaluate', {
      expression: `(${EXTRACT})(${JSON.stringify({ selectors: o.selectors, vw: o.viewport[0], vh: o.viewport[1], maxText: MAX_TEXT_NODES })})`,
      returnByValue: true,
    });
    if (ev.exceptionDetails) throw new Error('сбор данных в странице упал: ' + (ev.exceptionDetails.exception?.description || ev.exceptionDetails.text));
    const data = ev.result.value;
    // PNG: первое окно, либо вся страница
    const shot = { format: 'png', fromSurface: true };
    let pngW = o.viewport[0], pngH = o.viewport[1];
    if (o.fullPage) {
      shot.captureBeyondViewport = true; shot.clip = { x: 0, y: 0, width: data.doc_w, height: data.doc_h, scale: 1 };
      pngW = data.doc_w; pngH = data.doc_h;
    }
    const png = Buffer.from((await S('Page.captureScreenshot', shot)).data, 'base64');
    writeFileSync(outBase + '.png', png);
    const report = {
      meta: {
        tool: 'chrome_ref.mjs', chrome_version: br.version.product, user_agent: br.version.userAgent,
        flagset: o.flagset, viewport: { w: o.viewport[0], h: o.viewport[1] }, dpr: o.dpr, color_scheme: 'light',
        full_page: o.fullPage, platform: process.platform,
        ready: { reason, waited_ms: waited, net_quiet_ms: o.netQuiet, dom_quiet_ms: o.domQuiet, max_wait_ms: o.maxWait },
      },
      url_final: data.url_final, title: data.title, nodes: data.nodes, nodes_elements: data.nodes_elements, nodes_text: data.nodes_text,
      doc_h: data.doc_h, doc_w: data.doc_w, load_ms: data.load_ms,
      selectors: data.selectors, text_first_viewport: data.text_first_viewport,
      text_rects: data.text_rects, text_rects_truncated: data.text_rects_truncated, text_words_first_viewport: data.text_words_first_viewport, img: data.img,
      js_errors: jsErrors, net,
      png: { file: basename(outBase) + '.png', width_px: Math.round(pngW * o.dpr), height_px: Math.round(pngH * o.dpr), sha256: createHash('sha256').update(png).digest('hex') },
    };
    writeFileSync(outBase + '.json', JSON.stringify(report, null, 1) + '\n');
    return report;
  } finally {
    cdp.handlers = cdp.handlers.filter(h => h !== handler);
    try { await cdp.send('Target.closeTarget', { targetId }); } catch {}
  }
}

// ───────────────────────── сравнение двух папок (шум стенда) ─────────────────────────
function compareDirs(da, db) {
  const names = readdirSync(da).filter(f => f.endsWith('.json')).sort();
  let bad = 0;
  const rep = [];
  for (const f of names) {
    if (!existsSync(join(db, f))) { rep.push(`${f}: нет во второй папке`); bad++; continue; }
    const A = JSON.parse(readFileSync(join(da, f), 'utf8')), B = JSON.parse(readFileSync(join(db, f), 'utf8'));
    const issues = []; let maxd = 0;
    if (A.doc_h !== B.doc_h) issues.push(`doc_h ${A.doc_h} != ${B.doc_h}`);
    if (A.doc_w !== B.doc_w) issues.push(`doc_w ${A.doc_w} != ${B.doc_w}`);
    if (A.nodes !== B.nodes) issues.push(`nodes ${A.nodes} != ${B.nodes}`);
    if (A.text_first_viewport !== B.text_first_viewport) issues.push('text_first_viewport различается');
    const cmp = (ra, rb, what) => {
      if (ra.length !== rb.length) { issues.push(`${what}: число прямоугольников ${ra.length} != ${rb.length}`); return; }
      ra.forEach((x, i) => { for (const k of ['x', 'y', 'w', 'h']) { const d = Math.abs(x[k] - rb[i][k]); maxd = Math.max(maxd, d); if (d > 1) issues.push(`${what}[${i}].${k} разница ${d.toFixed(2)}`); } });
    };
    for (const sel of new Set([...Object.keys(A.selectors), ...Object.keys(B.selectors)])) {
      const x = A.selectors[sel], y = B.selectors[sel];
      if (!x || !y) { issues.push(`selector ${sel}: нет у одного`); continue; }
      if (x.count !== y.count) issues.push(`selector ${sel}: count ${x.count} != ${y.count}`);
      else cmp(x.rects, y.rects, `selector ${sel}`);
    }
    if (A.text_rects.length !== B.text_rects.length) issues.push(`text_rects: узлов ${A.text_rects.length} != ${B.text_rects.length}`);
    else A.text_rects.forEach((t, i) => { if (t.text !== B.text_rects[i].text) issues.push(`text_rects[${i}] текст различается`); else cmp(t.rects, B.text_rects[i].rects, `text_rects[${i}]`); });
    const samePng = A.png.sha256 === B.png.sha256;
    rep.push(`${issues.length ? 'FAIL' : 'ok  '} ${f.replace(/\.json$/, '')}: doc_h ${A.doc_h}/${B.doc_h}, макс. разница rect ${maxd.toFixed(2)} px, PNG ${samePng ? 'совпал побайтно' : 'отличается'}${issues.length ? '\n      ' + issues.slice(0, 8).join('\n      ') + (issues.length > 8 ? `\n      … ещё ${issues.length - 8}` : '') : ''}`);
    if (issues.length) bad++;
  }
  console.log(rep.join('\n'));
  console.log(`итого: ${names.length - bad}/${names.length} страниц в допуске (doc_h, count, rect ≤ 1 px)`);
  return bad ? 1 : 0;
}

// ───────────────────────── main ─────────────────────────
const o = parseArgs(process.argv);
if (o.compare) process.exit(compareDirs(...o.compare));
if (!o.urls.length || !o.out) { usage(); process.exit(2); }
mkdirSync(o.out, { recursive: true });
const br = await launch(o);
console.log(`Chrome ${br.version.product}, набор флагов ${o.flagset}, окно ${o.viewport.join('x')}, dpr ${o.dpr}`);
let failed = 0; const used = new Set();
try {
  for (const a of o.urls) {
    const name = nameFor(a, used);
    try {
      const r = await snapshot(br, o, toUrl(a), join(o.out, name));
      console.log(`${name}: doc_h ${r.doc_h}, узлов ${r.nodes}, готово: ${r.meta.ready.reason} за ${r.meta.ready.waited_ms} мс, js-ошибок ${r.js_errors.length}`);
    } catch (e) { failed++; console.error(`${name}: ОШИБКА ${e.message}`); }
  }
} finally { br.cleanup(); }
process.exit(failed ? 1 : 0);
