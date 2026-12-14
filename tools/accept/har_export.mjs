#!/usr/bin/env node
// Выгрузка сети страницы из ОТДЕЛЬНОГО headless Chrome в архив, который читает `NET_MODE=replay` (net/src/replay.rs,
// ветка swarm6/net-replay). Этап 5, задача 5E. Node >= 22, без зависимостей, без сборки Rust.
//
//   node har_export.mjs <адрес> --out <папка-архива> [--append] [--viewport 1280x800] [--dpr 1]
//                       [--max-wait 15000] [--net-quiet 1000] [--ua "строка"] [--chrome путь] [--no-sandbox]
//
// Потом: NET_MODE=replay NET_ARCHIVE=<папка-архива> browser --test <адрес> ...
//
// Формат архива (как в replay.rs):
//   index.jsonl      по строке на ответ: {v:1, key, method, url, [ua], [req_body_sha256], final_url, status, headers:[[имя,значение]], body_sha256, body_len}
//   blobs/<sha256>   тела ответов и запросов, имя = SHA-256 содержимого
// Один исходный запрос = одна строка: url = адрес, как запрошен, final_url/status/headers/тело = последний ответ цепочки
// переадресаций (так пишет и Rust-клиент: переадресации он проходит сам). Ключ `key` справочный: браузер пересчитывает его
// при загрузке архива (убирает #фрагмент и изменчивые параметры по archive_volatile.json), поэтому здесь он упрощён.
// Из заголовков убираются content-encoding, content-length, transfer-encoding: CDP отдаёт тело уже РАСПАКОВАННЫМ, а что
// кладёт в архив Rust-клиент (до или после распаковки), на сборках без net-replay не проверено.
// Не пишутся: data:, blob:, file:, ws:, неудавшиеся запросы (как и у Rust-клиента: сетевые ошибки в архив не идут).
//
// Chrome владельца не трогается: свой временный профиль, порт выбирает Chrome (DevToolsActivePort), окон на экране нет.
// Содержимое чужих страниц оседает ТОЛЬКО в папке архива; в git её не класть (репозиторий открытый).
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, readFileSync, existsSync, mkdirSync, appendFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const sleep = ms => new Promise(r => setTimeout(r, ms));
const die = m => { console.error('har_export: ' + m); process.exit(2); };

function parseArgs(argv) {
  const o = { url: null, out: null, append: false, viewport: [1280, 800], dpr: 1, maxWait: 15000, netQuiet: 1000, ua: null, chrome: null, noSandbox: false };
  for (let i = 0; i < argv.length; i++) {
    const k = argv[i];
    const val = () => { if (i + 1 >= argv.length) die(`после ${k} нужно значение`); return argv[++i]; };
    if (k === '--out') o.out = val();
    else if (k === '--append') o.append = true;
    else if (k === '--viewport') { const m = /^(\d+)x(\d+)$/.exec(val()); if (!m) die('--viewport ШxВ'); o.viewport = [+m[1], +m[2]]; }
    else if (k === '--dpr') o.dpr = +val();
    else if (k === '--max-wait') o.maxWait = +val();
    else if (k === '--net-quiet') o.netQuiet = +val();
    else if (k === '--ua') o.ua = val();
    else if (k === '--chrome') o.chrome = val();
    else if (k === '--no-sandbox') o.noSandbox = true;
    else if (k === '-h' || k === '--help') { console.log(readFileSync(new URL(import.meta.url), 'utf8').split('\n').slice(1, 22).map(l => l.replace(/^\/\/ ?/, '')).join('\n')); process.exit(0); }
    else if (k.startsWith('--')) die('неизвестная опция ' + k);
    else if (!o.url) o.url = k;
    else die('адрес один');
  }
  if (!o.url || !o.out) die('нужны адрес и --out (см. --help)');
  return o;
}

function findChrome(o) {
  for (const c of [o.chrome, process.env.CHROME_BIN, '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium',
    '/usr/bin/google-chrome', '/usr/bin/google-chrome-stable', '/usr/bin/chromium', '/usr/bin/chromium-browser']) if (c && existsSync(c)) return c;
  die('Chrome не найден (укажите --chrome или CHROME_BIN)');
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
  const profile = mkdtempSync(join(tmpdir(), 'har-export-'));
  const flags = ['--headless=new', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--no-first-run', '--no-default-browser-check',
    '--hide-scrollbars', '--mute-audio', '--force-color-profile=srgb', '--disable-extensions', '--disable-background-networking', '--disable-component-update',
    '--disable-sync', '--disable-features=Translate,OptimizationHints,MediaRouter', `--window-size=${o.viewport[0]},${o.viewport[1]}`,
    `--force-device-scale-factor=${o.dpr}`, '--lang=en-US', 'about:blank'];
  if (o.noSandbox || (process.platform === 'linux' && (process.env.CI || process.getuid?.() === 0))) flags.push('--no-sandbox');
  const proc = spawn(findChrome(o), flags, { stdio: 'ignore' });
  let dead = false; proc.on('exit', () => { dead = true; });
  const cleanup = () => { try { if (!dead) proc.kill('SIGKILL'); } catch {} try { rmSync(profile, { recursive: true, force: true }); } catch {} };
  process.on('exit', cleanup);
  for (const s of ['SIGINT', 'SIGTERM']) process.on(s, () => { cleanup(); process.exit(130); });
  const file = join(profile, 'DevToolsActivePort');
  let info = null;
  for (let i = 0; i < 100 && !info; i++) {
    if (dead) { cleanup(); die('Chrome завершился при запуске'); }
    if (existsSync(file)) { const t = readFileSync(file, 'utf8').trim().split('\n'); if (t.length >= 2) info = t; } else await sleep(100);
  }
  if (!info) { cleanup(); die('Chrome не открыл отладочный порт за 10 с'); }
  const ws = new WebSocket(`ws://127.0.0.1:${info[0]}${info[1]}`);
  await new Promise((r, j) => { ws.onopen = r; ws.onerror = () => j(new Error('не подключиться к Chrome')); });
  const cdp = new Cdp(ws);
  return { cdp, cleanup, version: await cdp.send('Browser.getVersion') };
}

const o = parseArgs(process.argv.slice(2));
const startUrl = /^[a-z][a-z0-9+.-]*:/i.test(o.url) && !/^[a-z]:[\\/]/i.test(o.url) ? o.url : pathToFileURL(resolve(o.url)).href;
const out = resolve(o.out);
if (!o.append && existsSync(join(out, 'index.jsonl'))) die(`${out} уже содержит архив: уберите его или добавьте --append`);
mkdirSync(join(out, 'blobs'), { recursive: true });

const br = await launch(o);
const { cdp } = br;
let exitCode = 0;
try {
  const { targetId } = await cdp.send('Target.createTarget', { url: 'about:blank' });
  const { sessionId } = await cdp.send('Target.attachToTarget', { targetId, flatten: true });
  const S = (m, p) => cdp.send(m, p, sessionId);
  // цепочки: requestId -> { method, url, postData, hops[], resp, finished, failed }
  const reqs = new Map(); let inflight = 0, lastNet = Date.now(), loaded = false;
  cdp.on(m => {
    if (m.sessionId !== sessionId) return;
    const p = m.params;
    if (m.method === 'Network.requestWillBeSent') {
      let c = reqs.get(p.requestId);
      if (p.redirectResponse && c) { c.hops.push(p.redirectResponse.url); c.url2 = p.request.url; }
      else { reqs.set(p.requestId, { method: p.request.method, url: p.request.url, postData: p.request.postData ?? null, hasPost: !!p.request.hasPostData, hops: [], resp: null, finished: false, failed: false }); inflight++; }
      lastNet = Date.now();
    } else if (m.method === 'Network.responseReceived') {
      const c = reqs.get(p.requestId); if (c) c.resp = p.response; lastNet = Date.now();
    } else if (m.method === 'Network.responseReceivedExtraInfo') {
      // Set-Cookie в responseReceived Chrome прячет, он есть только здесь (последний не-переадресационный ответ цепочки)
      const c = reqs.get(p.requestId); if (c && !(p.statusCode >= 300 && p.statusCode < 400)) c.extra = p.headers;
    } else if (m.method === 'Network.loadingFinished') {
      const c = reqs.get(p.requestId); if (c && !c.finished) { c.finished = true; inflight--; } lastNet = Date.now();
    } else if (m.method === 'Network.loadingFailed') {
      const c = reqs.get(p.requestId); if (c && !c.finished) { c.finished = true; c.failed = true; inflight--; } lastNet = Date.now();
    } else if (m.method === 'Page.loadEventFired') loaded = true;
  });
  await S('Page.enable'); await S('Network.enable');
  await S('Network.setCacheDisabled', { cacheDisabled: true });
  await S('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }, { name: 'prefers-reduced-motion', value: 'reduce' }] });
  if (o.ua) await S('Emulation.setUserAgentOverride', { userAgent: o.ua });
  const t0 = Date.now();
  await S('Page.navigate', { url: startUrl });
  // готовность: load, в сети тихо >= --net-quiet и нет запросов в полёте, но не дольше --max-wait
  let reason = 'max-wait';
  while (Date.now() - t0 < o.maxWait) {
    await sleep(100);
    if (loaded && inflight <= 0 && Date.now() - lastNet >= o.netQuiet) { reason = 'quiet'; break; }
  }
  await sleep(200);
  const archive = [];
  const lines = []; const skipped = { scheme: 0, failed: 0, nobody: 0, noresp: 0 };
  for (const [id, c] of reqs) {
    if (!/^https?:/i.test(c.url)) { skipped.scheme++; continue; }
    if (c.failed) { skipped.failed++; continue; }
    if (!c.resp) { skipped.noresp++; continue; }
    let body;
    try {
      const r = await S('Network.getResponseBody', { requestId: id });
      body = Buffer.from(r.body, r.base64Encoded ? 'base64' : 'utf8');
    } catch { if (c.resp.status >= 300 && c.resp.status < 400) body = Buffer.alloc(0); else { skipped.nobody++; continue; } }
    let reqBody = null;
    if (c.method !== 'GET' && c.method !== 'HEAD') {
      if (c.postData != null) reqBody = Buffer.from(c.postData, 'utf8');
      else if (c.hasPost) { try { reqBody = Buffer.from((await S('Network.getRequestPostData', { requestId: id })).postData, 'utf8'); } catch {} }
    }
    archive.push({ c, body, reqBody });
  }
  const put = b => {
    const sha = createHash('sha256').update(b).digest('hex');
    const f = join(out, 'blobs', sha);
    if (!existsSync(f)) writeFileSync(f, b);
    return sha;
  };
  const DROP = new Set(['content-encoding', 'content-length', 'transfer-encoding']);
  let n = 0, bytes = 0;
  for (const { c, body, reqBody } of archive) {
    const headers = [];
    for (const [k, v] of Object.entries(c.resp.headers || {})) {
      if (DROP.has(k.toLowerCase())) continue;
      // CDP склеивает повторяющиеся заголовки через \n: Set-Cookie и прочие снова разделяем
      for (const part of String(v).split('\n')) headers.push([k, part]);
    }
    if (c.extra) for (const [k, v] of Object.entries(c.extra)) if (k.toLowerCase() === 'set-cookie' && !headers.some(h => h[0].toLowerCase() === 'set-cookie')) for (const part of String(v).split('\n')) headers.push([k, part]);
    const e = { v: 1, key: `${c.method.toUpperCase()} ${c.url.split('#')[0]}`, method: c.method.toUpperCase(), url: c.url };
    if (o.ua) e.ua = o.ua;
    if (reqBody && reqBody.length) e.req_body_sha256 = put(reqBody);
    e.final_url = c.resp.url || c.url; e.status = c.resp.status; e.headers = headers;
    e.body_sha256 = put(body); e.body_len = body.length;
    lines.push(JSON.stringify(e)); n++; bytes += body.length;
  }
  if (lines.length) appendFileSync(join(out, 'index.jsonl'), lines.join('\n') + '\n');
  console.log(JSON.stringify({ chrome: br.version.product, url: startUrl, ready: reason, waited_ms: Date.now() - t0, entries: n, body_bytes: bytes, skipped, archive: out }));
} catch (e) { console.error('har_export: ОШИБКА ' + e.message); exitCode = 1; }
finally { br.cleanup(); }
process.exit(exitCode);
