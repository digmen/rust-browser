#!/usr/bin/env node
// Что Chrome запрашивает на сценариях сетевого стенда (tools/nettest/srv.py). Node 22, CDP без зависимостей.
//
//   node tools/nettest/chrome_net.mjs --base http://127.0.0.1:8765 --out chrome.json [--only a,b] [--timeout 20000]
//                                     [--chrome "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"]
//
// Запускает ОТДЕЛЬНЫЙ headless Chrome со своим временным профилем и свободным портом отладки (Chrome владельца
// не трогается), по очереди открывает /s/<имя>, ждёт «RESULT …» в document.title и тишины сети, снимает:
//   requests    по данным CDP: url, method, request_headers (с extra-info: реальные заголовки, куки), type, status,
//               response_headers, mime, protocol, encoded (байт по сети), decoded (байт после распаковки), failed
//   server_log  журнал самого сервера (/__log): что реально пришло и что он ответил
//   title, final_url, charset, elapsed_ms
// Между сценариями: куки и кэш очищаются, журнал сервера сбрасывается.
import { spawn } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync, readFileSync, existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const args = process.argv.slice(2);
const opt = (n, d) => { const i = args.indexOf('--' + n); return i >= 0 ? args[i + 1] : d; };
const base = opt('base', 'http://127.0.0.1:8765');
const out = opt('out', 'chrome_net.json');
const only = opt('only', '') ? opt('only', '').split(',') : null;
const perScenario = +opt('timeout', 20000);
const chromeBin = opt('chrome', '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome');
const QUIET = +opt('quiet', 1200);
const sleep = ms => new Promise(r => setTimeout(r, ms));

const prof = mkdtempSync(join(tmpdir(), 'nettest-chrome-'));
const ch = spawn(chromeBin, ['--headless=new', `--user-data-dir=${prof}`, '--remote-debugging-port=0', '--no-first-run',
  '--no-default-browser-check', '--disable-background-networking', '--disable-sync', '--window-size=1280,800', 'about:blank'],
  { stdio: 'ignore' });
let wsPort = 0;
for (let i = 0; i < 100 && !wsPort; i++) {
  await sleep(100);
  const f = join(prof, 'DevToolsActivePort');
  if (existsSync(f)) wsPort = +readFileSync(f, 'utf8').split('\n')[0];
}
if (!wsPort) { console.error('Chrome не поднял порт отладки'); ch.kill(); process.exit(2); }
const list = await (await fetch(`http://127.0.0.1:${wsPort}/json`)).json();
const version = (await (await fetch(`http://127.0.0.1:${wsPort}/json/version`)).json()).Browser;
const ws = new WebSocket(list.find(t => t.type === 'page').webSocketDebuggerUrl);
await new Promise(r => ws.onopen = r);
let id = 0; const pend = {}; let onEvent = () => {};
ws.onmessage = e => { const m = JSON.parse(e.data); if (m.id) pend[m.id]?.(m); else onEvent(m); };
const send = (method, params = {}) => new Promise(r => { const i = ++id; pend[i] = m => r(m.result ?? { error: m.error }); ws.send(JSON.stringify({ id: i, method, params })); });

await send('Page.enable'); await send('Network.enable'); await send('Runtime.enable');
await send('Network.setCacheDisabled', { cacheDisabled: false });

const names = (await (await fetch(base + '/__scenarios')).json()).scenarios.map(s => s.name).filter(n => !only || only.includes(n));
const result = { chrome: version, base, scenarios: {} };

for (const name of names) {
  await fetch(base + '/__reset');
  await send('Network.clearBrowserCookies'); await send('Network.clearBrowserCache');
  await send('Page.navigate', { url: 'about:blank' }); await sleep(150);
  const reqs = new Map(); const order = []; let lastNet = Date.now();
  const start = (rid, p) => { const r = { id: rid, ...p }; reqs.set(rid, r); order.push(r); return r; };
  onEvent = m => {
    const p = m.params; lastNet = Date.now();
    if (m.method === 'Network.requestWillBeSent') {
      const prev = reqs.get(p.requestId);
      if (p.redirectResponse && prev) {  // предыдущее звено цепочки закрываем ответом-редиректом
        prev.status = p.redirectResponse.status; prev.response_headers = p.redirectResponse.headers; prev.protocol = p.redirectResponse.protocol;
      }
      start(p.requestId, { url: p.request.url, method: p.request.method, request_headers: p.request.headers, type: p.type,
        initiator: p.initiator?.type, has_post: !!p.request.postData, post_len: p.request.postData?.length ?? 0, decoded: 0, encoded: 0 });
    } else if (m.method === 'Network.requestWillBeSentExtraInfo') {
      // заголовки, как ушли по проводу (куки, sec-fetch-*); последнее звено цепочки по этому id
      const r = [...order].reverse().find(x => x.id === p.requestId && !x.extra);
      if (r) { r.extra = true; r.request_headers = { ...r.request_headers, ...p.headers }; }
    } else if (m.method === 'Network.responseReceived') {
      const r = reqs.get(p.requestId); if (r) { r.status = p.response.status; r.response_headers = p.response.headers; r.mime = p.response.mimeType; r.protocol = p.response.protocol; }
    } else if (m.method === 'Network.dataReceived') {
      const r = reqs.get(p.requestId); if (r) r.decoded += p.dataLength;
    } else if (m.method === 'Network.loadingFinished') {
      const r = reqs.get(p.requestId); if (r) r.encoded = p.encodedDataLength;
    } else if (m.method === 'Network.loadingFailed') {
      const r = reqs.get(p.requestId); if (r) { r.failed = p.errorText; r.blocked = p.blockedReason || null; }
    }
  };
  const t0 = Date.now();
  await send('Page.navigate', { url: `${base}/s/${name}` });
  let title = '', timedOut = false, resultMs = null;
  while (true) {
    await sleep(150);
    const t = await send('Runtime.evaluate', { expression: 'document.title' });
    title = t.result?.value ?? '';
    if (title.startsWith('RESULT') && resultMs === null) resultMs = Date.now() - t0;
    if (title.startsWith('RESULT') && Date.now() - lastNet > QUIET) break;
    if (Date.now() - t0 > perScenario) { timedOut = true; break; }
  }
  const info = await send('Runtime.evaluate', { returnByValue: true, expression: '({u: location.href, t: document.title, cs: document.characterSet})' });
  const v = info.result?.value ?? {};
  const slog = await (await fetch(base + '/__log')).json();
  result.scenarios[name] = {
    url: `${base}/s/${name}`, title: v.t ?? title, final_url: v.u, charset: v.cs, timed_out: timedOut,
    elapsed_ms: resultMs ?? (Date.now() - t0),  // до первого «RESULT» в заголовке (с шагом опроса 150 мс)
    requests: order.map(({ id: _i, extra: _e, ...r }) => r), server_log: slog.entries, counters: slog.counters,
  };
  console.error(`${name}: ${order.length} запросов, ${timedOut ? 'ТАЙМАУТ' : 'ok'}, ${(v.t ?? '').slice(0, 70)}`);
}
onEvent = () => {};
writeFileSync(out, JSON.stringify(result, null, 1));
ws.close(); ch.kill();
await sleep(600);
rmSync(prof, { recursive: true, force: true });
process.exit(0);
