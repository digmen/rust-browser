// эталон вручную: MediaSource Extensions есть только в браузере (по стандарту W3C MSE); в node 22 их нет
function u32(n) { return [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255]; }
function box(t, body) { const b = []; for (const part of body) for (const x of part) b.push(x); return [].concat(u32(8 + b.length), [t.charCodeAt(0), t.charCodeAt(1), t.charCodeAt(2), t.charCodeAt(3)], b); }
function initSeg(ts) { return new Uint8Array(box('moov', [box('trak', [box('mdia', [box('mdhd', [u32(0), u32(0), u32(0), u32(ts), u32(0), u32(0)])])])])); }
function media(baseTime, durs) {
  const trun = box('trun', [u32(0x100), u32(durs.length), [].concat.apply([], durs.map(u32))]);
  const tfdt = box('tfdt', [u32(0), u32(baseTime)]);
  const tfhd = box('tfhd', [u32(0), u32(1)]);
  return new Uint8Array(box('moof', [box('traf', [tfhd, tfdt, trun])]));
}
function ranges(r) { const o = []; for (let i = 0; i < r.length; i++) o.push(r.start(i) + '-' + r.end(i)); return '[' + o.join(',') + ']'; }
function wait(ms) { return new Promise(r => setTimeout(r, ms)); }
function once(t, n) { return new Promise(r => t.addEventListener(n, r, { once: true })); }

console.log(typeof MediaSource, typeof SourceBuffer, typeof SourceBufferList);
console.log(MediaSource.isTypeSupported('video/mp4; codecs="avc1.42E01E, mp4a.40.2"'), MediaSource.isTypeSupported('audio/webm; codecs="opus"'), MediaSource.isTypeSupported('video/x-unknown'), MediaSource.isTypeSupported(''));
const ms = new MediaSource();
console.log(ms.readyState, ms.duration, ms.sourceBuffers.length, ms.activeSourceBuffers.length);
try { ms.addSourceBuffer('video/mp4'); } catch (e) { console.log('закрыт:', e.name); }
const v = document.createElement('video');
console.log(ranges(v.buffered), v.duration);
const url = URL.createObjectURL(ms);
console.log(url.slice(0, 5));
(async () => {
  v.src = url;
  console.log('src выставлен:', ms.readyState);
  await once(ms, 'sourceopen');
  console.log('sourceopen:', ms.readyState);
  try { ms.addSourceBuffer('video/x-unknown'); } catch (e) { console.log('тип:', e.name); }
  const sb = ms.addSourceBuffer('video/mp4; codecs="avc1.42E01E"');
  console.log(ms.sourceBuffers.length, ms.sourceBuffers[0] === sb, sb.updating, sb.mode, ranges(sb.buffered), sb.timestampOffset);
  const log = [];
  for (const n of ['updatestart', 'update', 'updateend', 'abort', 'error']) sb.addEventListener(n, () => log.push(n + '/' + sb.updating));
  sb.appendBuffer(initSeg(1000));
  console.log('сразу после append:', sb.updating);
  try { sb.appendBuffer(new ArrayBuffer(8)); } catch (e) { console.log('второй append:', e.name); }
  try { sb.timestampOffset = 1; } catch (e) { console.log('смещение во время работы:', e.name); }
  await once(sb, 'updateend');
  console.log(log.join(' '), sb.updating, ranges(sb.buffered));
  log.length = 0;
  sb.appendBuffer(media(0, [2000, 2000]));
  await once(sb, 'updateend');
  sb.appendBuffer(media(4000, [1000, 1000]));
  await once(sb, 'updateend');
  console.log('после двух кусков:', ranges(sb.buffered), ranges(v.buffered));
  sb.appendBuffer(media(10000, [1500]));
  await once(sb, 'updateend');
  console.log('с дырой:', ranges(sb.buffered));
  ms.duration = 20;
  console.log('длительность:', ms.duration, v.duration);
  sb.remove(1, 3);
  console.log('remove:', sb.updating);
  await once(sb, 'updateend');
  console.log('после remove:', ranges(sb.buffered));
  try { ms.duration = -1; } catch (e) { console.log('отриц.:', e.name); }
  log.length = 0;
  sb.appendBuffer(new Uint8Array(4));
  sb.abort();
  console.log('abort:', sb.updating);
  await wait(5);
  console.log(log.filter(x => x.slice(0, 5) !== 'updat' || x.slice(0, 9) === 'updateend').join(' '));
  try { sb.appendBuffer({}); } catch (e) { console.log('не буфер:', e.name); }
  sb.appendBuffer(new DataView(new ArrayBuffer(4)));
  await once(sb, 'updateend');
  const sb2 = ms.addSourceBuffer('audio/mp4; codecs="mp4a.40.2"');
  console.log(ms.sourceBuffers.length, ranges(v.buffered));
  ms.removeSourceBuffer(sb2);
  console.log(ms.sourceBuffers.length);
  try { sb2.appendBuffer(new ArrayBuffer(1)); } catch (e) { console.log('удалён:', e.name); }
  try { ms.removeSourceBuffer(sb2); } catch (e) { console.log('повторно:', e.name); }
  ms.endOfStream();
  console.log(ms.readyState);
  await once(ms, 'sourceended');
  console.log('sourceended', ms.duration);
  sb.remove(0, 1);
  console.log('открылся снова:', ms.readyState);
  await once(sb, 'updateend');
  ms.endOfStream('network');
  console.log(ms.readyState);
  v.removeAttribute('src'); v.src = 'about:blank';
  await once(ms, 'sourceclose');
  console.log('sourceclose', ms.readyState, ms.sourceBuffers.length, ms.duration);
})();
