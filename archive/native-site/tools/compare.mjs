// Сравнение с Chrome: тот же сайт в отдельном невидимом Chrome (свой профиль,
// браузер пользователя не трогаем) → координаты каждого блока → сверка с нашим движком.
// Запуск: node tools/compare.mjs [ширина]
import { spawn, execFileSync } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const W = +(process.argv[2] || 900);
const root = path.resolve(path.dirname(new URL(import.meta.url).pathname), '..');
const url = 'file://' + path.join(root, 'site/index.html');
const prof = mkdtempSync(path.join(tmpdir(), 'rb-chrome-'));
const port = 9333;
const chrome = spawn('/Applications/Google Chrome.app/Contents/MacOS/Google Chrome',
  ['--headless=new', `--remote-debugging-port=${port}`, `--user-data-dir=${prof}`, '--hide-scrollbars', 'about:blank'],
  { stdio: 'ignore' });
const sleep = ms => new Promise(r => setTimeout(r, ms));
try {
  let pages;
  for (let i = 0; i < 50 && !pages; i++) {
    try { pages = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json(); } catch { await sleep(200); }
  }
  const ws = new WebSocket(pages.find(p => p.type === 'page').webSocketDebuggerUrl);
  await new Promise(r => ws.onopen = r);
  let id = 0; const wait = new Map();
  ws.onmessage = e => { const m = JSON.parse(e.data); if (wait.has(m.id)) { wait.get(m.id)(m.result); wait.delete(m.id); } };
  const send = (method, params = {}) => new Promise(r => { wait.set(++id, r); ws.send(JSON.stringify({ id, method, params })); });
  await send('Emulation.setDeviceMetricsOverride', { width: W, height: 800, deviceScaleFactor: 1, mobile: false });
  await send('Page.navigate', { url });
  await sleep(1500);
  const res = await send('Runtime.evaluate', { returnByValue: true, expression:
    `[...document.querySelectorAll('body *')].filter(e => e.tagName !== 'SCRIPT').map(e => { const r = e.getBoundingClientRect(); return [e.tagName.toLowerCase(), r.x, r.y, r.width, r.height, (e.className||'')]; })` });
  const ch = res.result.value;
  const ours = JSON.parse(execFileSync(path.join(root, 'target/release/rust-browser'), ['--dump', String(W)]).toString());
  if (ch.length !== ours.length) console.log(`! разное число элементов: Chrome ${ch.length}, наш ${ours.length}`);
  let worst = 0, exact = 0;
  const rows = [];
  for (let i = 0; i < Math.min(ch.length, ours.length); i++) {
    const c = ch[i], o = ours[i];
    const d = Math.max(...[1, 2, 3, 4].map(k => Math.abs(c[k] - o[k])));
    worst = Math.max(worst, d);
    if (d <= 1) exact++;
    rows.push(`${d <= 1 ? '  ok' : d <= 4 ? '   ~' : ' !!!'} ${(c[0] + (c[5] ? '.' + c[5].split(' ').join('.') : '')).padEnd(22)} Chrome ${[1,2,3,4].map(k => c[k].toFixed(0).padStart(5)).join('')}   наш ${[1,2,3,4].map(k => o[k].toFixed(0).padStart(5)).join('')}   расхождение ${d.toFixed(1)}px`);
  }
  console.log(`ширина окна ${W}px; колонки: x y ширина высота`);
  console.log(rows.join('\n'));
  console.log(`\nсовпало (до 1px): ${exact} из ${rows.length}; худшее расхождение: ${worst.toFixed(1)}px`);
  ws.close();
} finally {
  chrome.kill();
  await sleep(300);
  rmSync(prof, { recursive: true, force: true });
}
