import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
// node tools/yt_coverage.mjs [папка-вывода]   по умолчанию во временной папке: чужой код в репозиторий не кладём
const OUT = process.argv[2] || join(tmpdir(), 'ytcode');
mkdirSync(OUT, { recursive: true });
const prof = mkdtempSync('/tmp/cv-');
const ch = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  ['--headless=new', `--user-data-dir=${prof}`, '--remote-debugging-port=0', '--window-size=1100,800', 'about:blank'], { stdio: 'ignore' });
const portFile = join(prof, 'DevToolsActivePort');
for (let i = 0; i < 100 && !existsSync(portFile); i++) await new Promise(r => setTimeout(r, 200));
const port = readFileSync(portFile, 'utf8').split('\n')[0];
await new Promise(r => setTimeout(r, 500));
const list = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
const ws = new WebSocket(list.find(t => t.type === 'page').webSocketDebuggerUrl);
await new Promise(r => ws.onopen = r);
let id = 0; const pend = {}; const scripts = {};
ws.onmessage = e => { const m = JSON.parse(e.data); if (m.id) pend[m.id]?.(m.result);
  if (m.method === 'Debugger.scriptParsed' && m.params.url.startsWith('https://')) scripts[m.params.scriptId] = m.params.url; };
const send = (method, params = {}) => new Promise(r => { const i = ++id; pend[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
await send('Debugger.enable'); await send('Profiler.enable');
await send('Profiler.startPreciseCoverage', { callCount: true, detailed: true });
await send('Page.navigate', { url: 'https://www.youtube.com/' });
await new Promise(r => setTimeout(r, 15000));
// немного «пользования»: прокрутка
await send('Runtime.evaluate', { expression: 'window.scrollBy(0,3000)' });
await new Promise(r => setTimeout(r, 4000));
const cov = (await send('Profiler.takePreciseCoverage')).result;
let n = 0, total = 0, used = 0;
for (const s of cov) { if (!scripts[s.scriptId]) continue;
  const src = (await send('Debugger.getScriptSource', { scriptId: s.scriptId })).scriptSource;
  if (src.length < 20000) continue;
  // карта байтов: 1 = выполнялось. Диапазоны вложены, внутренние перекрывают внешние.
  const mark = new Uint8Array(src.length);
  for (const f of s.functions) for (const r of f.ranges) mark.fill(r.count > 0 ? 1 : 0, r.startOffset, r.endOffset);
  const u = mark.reduce((a, b) => a + b, 0);
  writeFileSync(join(OUT, `${n}.js`), src); writeFileSync(join(OUT, `${n}.used`), mark);
  console.log(n, (src.length/1048576).toFixed(2), 'MB, выполнялось', (100*u/src.length).toFixed(0)+'%', scripts[s.scriptId].slice(0, 70));
  total += src.length; used += u; n++; }
console.log('ИТОГО', (total/1048576).toFixed(1), 'MB кода, выполнялось', (used/1048576).toFixed(1), 'MB =', (100*used/total).toFixed(0)+'%');
ws.close(); ch.kill(); await new Promise(r => setTimeout(r, 800)); rmSync(prof, { recursive: true, force: true });
console.log('код и карты выполнения:', OUT);
