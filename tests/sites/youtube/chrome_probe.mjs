// Зонд YouTube на отдельном headless Chrome (свой временной профиль, порт выбирает Chrome, окон нет).
// Печатает ТОЛЬКО имена и числа (содержимое страниц в git и логи не попадает).
// node tests/sites/youtube/chrome_probe.mjs [--url U] [--ua СТРОКА] [--cookie имя=значение]... [--wait мс] [--out файл.json] [--sw 0|1]
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const sleep = ms => new Promise(r => setTimeout(r, ms));
const a = process.argv.slice(2); const o = { url: 'https://www.youtube.com/', ua: null, cookies: [], wait: 14000, out: null, lang: 'en-US', geo: null, js: null };
for (let i = 0; i < a.length; i++) {
  if (a[i] === '--url') o.url = a[++i]; else if (a[i] === '--ua') o.ua = a[++i]; else if (a[i] === '--cookie') o.cookies.push(a[++i]);
  else if (a[i] === '--wait') o.wait = +a[++i]; else if (a[i] === '--out') o.out = a[++i]; else if (a[i] === '--lang') o.lang = a[++i]; else if (a[i] === '--js') o.js = a[++i];
}
const exe = process.env.CHROME_BIN || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
const profile = mkdtempSync(join(tmpdir(), 'yt-probe-'));
const proc = spawn(exe, ['--headless=new', `--user-data-dir=${profile}`, '--remote-debugging-port=0', '--no-first-run', '--no-default-browser-check',
  '--mute-audio', '--disable-extensions', '--disable-sync', '--window-size=1280,800', `--lang=${o.lang}`, 'about:blank'], { stdio: 'ignore' });
const cleanup = () => { try { proc.kill('SIGKILL'); } catch {} try { rmSync(profile, { recursive: true, force: true }); } catch {} };
process.on('exit', cleanup);
let info = null; for (let i = 0; i < 100 && !info; i++) { const f = join(profile, 'DevToolsActivePort'); if (existsSync(f)) { const t = readFileSync(f, 'utf8').trim().split('\n'); if (t.length >= 2) info = t; } else await sleep(100); }
if (!info) { console.error('нет порта'); process.exit(2); }
const ws = new WebSocket(`ws://127.0.0.1:${info[0]}${info[1]}`); await new Promise(r => ws.onopen = r);
let id = 0; const pend = new Map(); const handlers = [];
ws.onmessage = e => { const m = JSON.parse(e.data); if (m.id) { const p = pend.get(m.id); if (p) { pend.delete(m.id); p(m.result ?? { error: m.error }); } } else handlers.forEach(h => h(m)); };
const send = (method, params = {}, sessionId) => new Promise(r => { const i = ++id; pend.set(i, r); ws.send(JSON.stringify({ id: i, method, params, ...(sessionId ? { sessionId } : {}) })); });
const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
const S = (m, p) => send(m, p, sessionId);
const reqs = new Map(); const exc = [];
handlers.push(m => {
  if (m.sessionId !== sessionId) return; const p = m.params || {};
  if (m.method === 'Network.requestWillBeSent') reqs.set(p.requestId, { url: p.request.url, method: p.request.method, type: p.type, t: p.timestamp, hasPost: !!p.request.postData, postLen: (p.request.postData || '').length });
  if (m.method === 'Network.responseReceived') { const r = reqs.get(p.requestId); if (r) { r.status = p.response.status; r.mime = p.response.mimeType; r.fromCache = p.response.fromDiskCache; } }
  if (m.method === 'Network.loadingFinished') { const r = reqs.get(p.requestId); if (r) { r.bytes = p.encodedDataLength; r.done = true; } }
  if (m.method === 'Network.loadingFailed') { const r = reqs.get(p.requestId); if (r) { r.failed = p.errorText; } }
  if (m.method === 'Runtime.exceptionThrown') { const d = p.exceptionDetails || {}; exc.push((d.exception?.description || d.text || '').split('\n')[0].slice(0, 160)); }
});
await S('Page.enable'); await S('Network.enable'); await S('Runtime.enable');
if (o.ua) await S('Network.setUserAgentOverride', { userAgent: o.ua, acceptLanguage: o.lang });
for (const c of o.cookies) { const [n, ...v] = c.split('='); await S('Network.setCookie', { name: n, value: v.join('='), domain: '.youtube.com', path: '/', secure: true }); }
await S('Network.setCacheDisabled', { cacheDisabled: true });
await S('Emulation.setDeviceMetricsOverride', { width: 1280, height: 800, deviceScaleFactor: 1, mobile: false });
await S('Page.navigate', { url: o.url });
await sleep(o.wait);
const ev = async expr => (await S('Runtime.evaluate', { expression: expr, returnByValue: true, awaitPromise: true })).result?.value;
// общий зонд (тот же файл выполняется в нашем движке, см. ours_probe.py)
const probeSrc = readFileSync(new URL('./probe_page.js', import.meta.url), 'utf8');
const probe = (await S('Runtime.evaluate', { expression: probeSrc, returnByValue: true, awaitPromise: true })).result?.value;
const extra = o.js ? (await S('Runtime.evaluate', { expression: `(function(){${o.js}})()`, returnByValue: true, awaitPromise: true })).result?.value : null;
const ck = (await S('Network.getCookies', { urls: ['https://www.youtube.com/'] })).cookies?.map(c => c.name) || [];
const apis = [];
for (const [rid, r] of reqs) {
  let u; try { u = new URL(r.url); } catch { continue; }
  if (!/youtubei\/v1\//.test(u.pathname)) continue;
  const e = { path: u.pathname, method: r.method, status: r.status, bytes: r.bytes, postLen: r.postLen, failed: r.failed || null };
  if (r.status && r.done) { const b = await S('Network.getResponseBody', { requestId: rid }); if (b.body) { try { const j = JSON.parse(b.body); e.keys = Object.keys(j); const s = b.body; e.richItem = (s.match(/"richItemRenderer"/g) || []).length; e.videoId = (s.match(/"videoId"/g) || []).length; e.nudge = (s.match(/"feedNudgeRenderer"/g) || []).length; e.len = s.length; } catch { e.len = b.body.length; e.nonjson = true; } } }
  apis.push(e);
}
const byHost = {}; const imgs = { total: 0, ok: 0, fail: 0, hosts: {} };
for (const r of reqs.values()) { let u; try { u = new URL(r.url); } catch { continue; } const k = u.hostname; byHost[k] = (byHost[k] || { n: 0, s: {} }); byHost[k].n++; byHost[k].s[r.status ?? (r.failed ? 'fail' : '?')] = (byHost[k].s[r.status ?? (r.failed ? 'fail' : '?')] || 0) + 1;
  if (r.type === 'Image') { imgs.total++; if (r.status === 200) imgs.ok++; else imgs.fail++; imgs.hosts[u.hostname] = (imgs.hosts[u.hostname] || 0) + 1; } }
const req_list = [...reqs.values()].map(r => { try { const u = new URL(r.url); return { m: r.method, host: u.hostname, path: u.pathname.slice(0, 90), type: r.type, status: r.status ?? (r.failed ? 'fail' : null) }; } catch { return null; } }).filter(Boolean);
const doc = [...reqs.values()].filter(r => r.type === 'Document').map(r => ({ url: r.url.slice(0, 60), status: r.status, bytes: r.bytes }));
const res = { extra, opts: { ua: o.ua ? 'свой' : 'по умолчанию', cookies: o.cookies.map(c => c.split('=')[0]), lang: o.lang, url: o.url }, doc, probe, cookies_after: ck, req_list, youtubei: apis, requests_total: reqs.size, by_host: byHost, images: imgs, js_exceptions: exc.slice(0, 20) };
if (o.out) writeFileSync(o.out, JSON.stringify(res, null, 1)); else console.log(JSON.stringify(res, null, 1));
ws.close(); cleanup(); process.exit(0);
