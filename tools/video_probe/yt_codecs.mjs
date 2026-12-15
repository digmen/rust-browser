// Какие кодеки YouTube отдаёт браузеру. Запуск: node yt_codecs.mjs <url> > result.json
// Нужен ОТДЕЛЬНЫЙ headless Chrome на порту 9333 со своим временным профилем (не основной Chrome):
//   "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless=new --remote-debugging-port=9333 --user-data-dir=$(mktemp -d) about:blank
// Пишет только: какие типы MSE поддерживаются, какие SourceBuffer плеер создал (= какой кодек он реально берёт),
// список форматов из ytInitialPlayerResponse (itag и mimeType). Содержимое видео и заголовки не сохраняются.
// Node 22+ (глобальный WebSocket). Порт IPv6: Chrome слушает [::1].
const base = 'http://[::1]:9333';
const ver = await (await fetch(base + '/json/version')).json();
// Убираем HeadlessChrome из UA, чтобы сервер не выбирал форматы для другого клиента.
const ua = ver['User-Agent'].replace('HeadlessChrome', 'Chrome');
const ws = new WebSocket(ver.webSocketDebuggerUrl);
let id = 0;
const pend = new Map();
ws.onmessage = (m) => {
  const msg = JSON.parse(m.data);
  if (msg.id && pend.has(msg.id)) { pend.get(msg.id)(msg); pend.delete(msg.id); }
};
await new Promise((r) => (ws.onopen = r));
const send = (method, params = {}, sessionId) => new Promise((res) => {
  const i = ++id;
  pend.set(i, res);
  ws.send(JSON.stringify({ id: i, method, params, sessionId }));
});
const pages = (await (await fetch(base + '/json/list')).json()).filter((t) => t.type === 'page');
const { result: { sessionId: sid } } = await send('Target.attachToTarget', { targetId: pages[0].id, flatten: true });
await send('Network.enable', {}, sid);
await send('Network.setUserAgentOverride', { userAgent: ua }, sid);
await send('Page.enable', {}, sid);
await send('Page.addScriptToEvaluateOnNewDocument', { source: `(() => {
  window.__sb = [];
  const o = MediaSource.prototype.addSourceBuffer;
  MediaSource.prototype.addSourceBuffer = function (t) { window.__sb.push(t); return o.call(this, t); };
})();` }, sid);
await send('Page.navigate', { url: process.argv[2] }, sid);
await new Promise((r) => setTimeout(r, 15000));
await send('Runtime.evaluate', { expression: `(() => { const v = document.querySelector('video'); if (v) { v.muted = true; v.play().catch(() => {}); } })()` }, sid);
await new Promise((r) => setTimeout(r, 30000));
const { result: { result: out } } = await send('Runtime.evaluate', { returnByValue: true, expression: `(() => {
  const types = ['video/mp4; codecs="avc1.640028"', 'video/webm; codecs="vp9"', 'video/mp4; codecs="av01.0.08M.08"', 'audio/mp4; codecs="mp4a.40.2"', 'audio/webm; codecs="opus"'];
  const isType = Object.fromEntries(types.map((t) => [t, MediaSource.isTypeSupported(t)]));
  let fmts = [];
  try {
    const sd = window.ytInitialPlayerResponse.streamingData;
    fmts = [...(sd.adaptiveFormats || []), ...(sd.formats || [])].map((f) => [f.itag, f.mimeType]);
  } catch (e) { fmts = []; }
  const v = document.querySelector('video');
  return { sourceBuffers: window.__sb, isTypeSupported: isType, offeredFormats: fmts,
    player: v ? { paused: v.paused, readyState: v.readyState, currentTime: v.currentTime, errorCode: v.error ? v.error.code : null } : null };
})()` }, sid);
console.log(JSON.stringify(out.value, null, 1));
ws.close();
process.exit(0);
