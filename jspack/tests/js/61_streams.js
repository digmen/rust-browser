// Потоки: ReadableStream, WritableStream, TransformStream, pipeThrough, tee, тело ответа fetch.
var Q = Promise.resolve();
function ta(name, fn) { Q = Q.then(fn).catch(function (e) { console.log('[' + name + '] THROW ' + (e && e.name)); }); }
function rs(chunks) { var i = 0; return new ReadableStream({ pull: function (c) { if (i < chunks.length) c.enqueue(chunks[i++]); else c.close(); } }); }
async function drain(stream) { var r = stream.getReader(), out = []; for (;;) { var x = await r.read(); if (x.done) return out; out.push(x.value); } }

ta('читатель', async function () {
  var s = rs([1, 2, 3]); p(s.locked);
  var r = s.getReader(); p(s.locked);
  p(await r.read(), await r.read(), await r.read(), await r.read());
  r.releaseLock(); p(s.locked);
  try { s.getReader().releaseLock(); s.getReader(); var t = s.getReader(); p('ещё можно'); } catch (e) { p(e.name); }
});
ta('start-pull-очередь', async function () {
  var ev = [];
  var s = new ReadableStream({ start: function (c) { ev.push('start'); c.enqueue('a'); c.enqueue('b'); }, pull: function (c) { ev.push('pull'); } }, { highWaterMark: 2 });
  await Promise.resolve(); await Promise.resolve();
  var r = s.getReader(); p(ev.join(','));
  p((await r.read()).value, (await r.read()).value);
});
ta('ошибка-и-отмена', async function () {
  var s = new ReadableStream({ start: function (c) { c.error(new Error('бум')); } });
  try { await s.getReader().read(); } catch (e) { p(e.message); }
  var cancelled = null;
  var s2 = new ReadableStream({ cancel: function (r) { cancelled = r; } });
  await s2.cancel('нет'); p(cancelled);
  var s3 = rs([1]); var r3 = s3.getReader(); await r3.read(); await r3.read(); await r3.closed; p('closed ok');
});
ta('tee', async function () {
  var parts = rs(['x', 'y', 'z']).tee();
  var a = await drain(parts[0]), b = await drain(parts[1]);
  p(a, b, parts[0] !== parts[1]);
});
ta('async-итератор', async function () {
  var out = [];
  for await (var c of rs(['q', 'w', 'e'])) out.push(c);
  p(out);
});
ta('TransformStream', async function () {
  var up = new TransformStream({ transform: function (ch, c) { c.enqueue(String(ch).toUpperCase()); c.enqueue(ch + '!'); }, flush: function (c) { c.enqueue('end'); } });
  var res = await drain(rs(['a', 'b']).pipeThrough(up));
  p(res);
  var id = new TransformStream();
  var w = id.writable.getWriter(); w.write('1'); w.write('2'); w.close();
  p(await drain(id.readable));
});
ta('WritableStream', async function () {
  var got = [], closed = false;
  var ws = new WritableStream({ write: function (c) { got.push(c); }, close: function () { closed = true; } });
  var w = ws.getWriter(); p(w.desiredSize);
  await w.write('a'); await w.write('b'); await w.close();
  p(got, closed, ws.locked);
  await rs([10, 20]).pipeTo(new WritableStream({ write: function (c) { got.push(c); } }));
  p(got);
});
ta('pipeTo-ошибка', async function () {
  var ws = new WritableStream({ write: function () { throw new Error('не пишется'); } });
  try { await rs([1]).pipeTo(ws); p('нет ошибки'); } catch (e) { p(e.message); }
});
ta('байты-в-текст', async function () {
  var enc = new TextEncoder().encode('привет, мир €😀');
  var chunks = []; for (var i = 0; i < enc.length; i += 3) chunks.push(enc.slice(i, i + 3));
  var text = (await drain(rs(chunks).pipeThrough(new TextDecoderStream()))).join('');
  p(text, text === 'привет, мир €😀');
  var back = await drain(rs(['при', 'вет']).pipeThrough(new TextEncoderStream()));
  p(back.length, back[0].constructor.name, Array.from(back[0]));
});
ta('тело-ответа', async function () {
  var big = new Uint8Array(200000); for (var i = 0; i < big.length; i++) big[i] = i % 251;
  var r = new Response(big); p(r.body instanceof ReadableStream, r.bodyUsed);
  var total = 0, sum = 0, rd = r.body.getReader();
  for (;;) { var x = await rd.read(); if (x.done) break; total += x.value.length; for (var j = 0; j < x.value.length; j++) sum += x.value[j]; }
  var want = 0; for (var k = 0; k < big.length; k++) want += big[k];
  p(total, sum === want, r.bodyUsed);
  var r2 = new Response('abc'); r2.body.getReader();
  try { await r2.text(); } catch (e) { p(e.name); }
  var r3 = new Response(rs([new Uint8Array([104, 105]), new Uint8Array([33])]));
  p(await r3.text());
  var r4 = await fetch('data:text/plain,abcdef'); p(r4.body instanceof ReadableStream);
  var parts = await drain(r4.body.pipeThrough(new TextDecoderStream())); p(parts.join(''));
});
ta('Blob.stream', async function () {
  var b = new Blob(['héllo ', 'мир']);
  var parts = await drain(b.stream().pipeThrough(new TextDecoderStream())); p(parts.join(''));
});
ta('Response.clone-с-потоком', async function () {
  var r = new Response(rs([new Uint8Array([97]), new Uint8Array([98])]));
  var c = r.clone(); p(await r.text(), await c.text());
});
ta('стратегии', async function () {
  var s = new CountQueuingStrategy({ highWaterMark: 3 }); p(s.highWaterMark, s.size('x'));
  var b = new ByteLengthQueuingStrategy({ highWaterMark: 10 }); p(b.highWaterMark, b.size(new Uint8Array(4)));
  var w = new WritableStream({}, { highWaterMark: 2 }).getWriter(); p(w.desiredSize);
});
ta('ReadableStream.from', async function () {
  p(await drain(ReadableStream.from([1, 2, 3])));
  async function* g() { yield 'a'; yield 'b'; }
  p(await drain(ReadableStream.from(g())));
});
Q.then(function () { p('конец'); });
