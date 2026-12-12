// Двоичные тела: fetch/Response/Blob/TextEncoder/TextDecoder без порчи байтов.
var Q = Promise.resolve();
function ta(name, fn) { Q = Q.then(fn).catch(function (e) { console.log('[' + name + '] THROW ' + (e && e.name)); }); }
function all256() { var u = new Uint8Array(256); for (var i = 0; i < 256; i++) u[i] = i; return u; }
function same(a, b) { if (a.length !== b.length) return false; for (var i = 0; i < a.length; i++) if (a[i] !== b[i]) return false; return true; }

ta('data-base64', async function () {
  var r = await fetch('data:application/octet-stream;base64,AAECAwT//g==');
  p(r.status, r.ok, r.headers.get('content-type'));
  var u = new Uint8Array(await r.arrayBuffer());
  p(u.length, Array.from(u), r.bodyUsed);
});
ta('data-percent', async function () {
  var r = await fetch('data:text/plain;charset=utf-8,h%C3%A9llo%20%E2%82%AC');
  p(r.headers.get('content-type'), await r.text());
  var r2 = await fetch('data:,a%FFb');
  var u = new Uint8Array(await r2.arrayBuffer());
  p(Array.from(u), r2.headers.get('content-type'));
});
ta('все-256-байт', async function () {
  var src = all256();
  var r = new Response(src);
  p(r.headers.get('content-type'), r.bodyUsed);
  var back = new Uint8Array(await r.arrayBuffer());
  p(same(src, back), back.length, r.bodyUsed);
  var b = await new Response(src).blob();
  p(b.size, same(src, new Uint8Array(await b.arrayBuffer())));
  var s = String.fromCharCode.apply(null, src);
  p(btoa(s).length, atob(btoa(s)) === s);
});
ta('Blob', async function () {
  var b = new Blob(['aé', new Uint8Array([255, 0]), new Blob(['Z'])], { type: 'Text/PLAIN' });
  p(b.size, b.type, Object.prototype.toString.call(b));
  p(Array.from(new Uint8Array(await b.slice(1, 4).arrayBuffer())), b.slice(-2).size, b.slice(2, 1).size, b.slice(1, 3, 'x/y').type);
  p(await new Blob(['héllo']).text(), await new Blob([]).text() === '', new Blob().size);
  var f = new File(['abc'], 'a.txt', { type: 'text/plain', lastModified: 5 });
  p(f.name, f.size, f.type, f.lastModified, f instanceof Blob);
});
ta('content-type-по-умолчанию', async function () {
  p(new Response('x').headers.get('content-type'));
  p(new Response(new URLSearchParams('a=1')).headers.get('content-type'));
  p(new Response(new Blob(['x'], { type: 'image/png' })).headers.get('content-type'));
  p(new Response('x', { headers: { 'Content-Type': 'foo/bar' } }).headers.get('content-type'));
  p(new Response(null).headers.get('content-type'), new Response(null).body);
  var rj = Response.json({ a: [1, 2] }); p(rj.headers.get('content-type'), await rj.text());
  var rq = new Request('http://x.test/', { method: 'POST', body: 'тест' });
  p(rq.headers.get('content-type'), new Uint8Array(await rq.arrayBuffer()).length);
});
ta('повторное-чтение', async function () {
  var r = new Response('abc');
  p(await r.text(), r.bodyUsed);
  try { await r.text(); p('нет ошибки'); } catch (e) { p(e.name); }
  var r2 = new Response('{"k":[1,2,3]}');
  var c = r2.clone();
  p((await r2.json()).k.length, await c.text());
  try { r2.clone(); p('нет ошибки'); } catch (e) { p(e.name); }
});
ta('статусы', async function () {
  try { new Response('x', { status: 99 }); } catch (e) { p(e.name); }
  try { new Response('x', { status: 204 }); } catch (e) { p(e.name); }
  var e = Response.error(); p(e.status, e.type, e.ok);
  var rd = Response.redirect('http://x.test/y', 301); p(rd.status, rd.headers.get('location'));
});
ta('TextEncoder', async function () {
  var te = new TextEncoder();
  p(te.encoding, Array.from(te.encode('héllo €')), te.encode().length);
  var dst = new Uint8Array(5); var rr = te.encodeInto('a€€', dst);
  p(rr.read, rr.written, Array.from(dst));
  p(Array.from(te.encode('\ud800')), Array.from(te.encode('😀')));
});
ta('TextDecoder', async function () {
  var td = new TextDecoder();
  p(td.encoding, td.fatal, td.ignoreBOM, td.decode(new Uint8Array([0xef, 0xbb, 0xbf, 104, 105])).length);
  p(new TextDecoder('utf-8', { ignoreBOM: true }).decode(new Uint8Array([0xef, 0xbb, 0xbf, 104, 105])).length);
  p(td.decode(new Uint8Array([0xff, 104])), new TextDecoder('latin1').encoding, new TextDecoder('latin1').decode(new Uint8Array([0xe9, 0x80])));
  p(new TextDecoder('utf-16le').decode(new Uint8Array([104, 0, 105, 0])), new TextDecoder('utf-16be').decode(new Uint8Array([0, 104, 0, 105])));
  try { new TextDecoder('utf-8', { fatal: true }).decode(new Uint8Array([0xff])); p('нет ошибки'); } catch (e) { p(e.name); }
  try { new TextDecoder('нет-такой'); } catch (e) { p(e.name); }
  var s = new TextDecoder(); var a = s.decode(new Uint8Array([0xe2, 0x82]), { stream: true }); var b = s.decode(new Uint8Array([0xac]), { stream: true });
  p(a.length, b, s.decode().length);
  p(td.decode(new Uint8Array([0xe2, 0x82, 0xac]).buffer), td.decode(new DataView(new Uint8Array([104, 105]).buffer)));
});
ta('FormData-многочастное', async function () {
  var fd = new FormData(); fd.append('a', '1'); fd.append('f', new Blob([new Uint8Array([0, 255, 10])], { type: 'application/x-bin' }), 'z.bin');
  var r = new Response(fd);
  p(/^multipart\/form-data; boundary=/.test(r.headers.get('content-type')));
  var back = await r.formData();
  var f = back.get('f');
  p(back.get('a'), f.name, f.type, Array.from(new Uint8Array(await f.arrayBuffer())), f instanceof File);
});
ta('Request-тело', async function () {
  var r = new Request('http://x.test/', { method: 'POST', body: new Uint8Array([1, 2, 3]) });
  p(r.headers.get('content-type'), Array.from(new Uint8Array(await r.arrayBuffer())));
  try { new Request('http://x.test/', { body: 'x' }); } catch (e) { p(e.name); }
  var r2 = new Request('http://x.test/', { method: 'PUT', body: 'abc' });
  var c = r2.clone(); p(await r2.text(), await c.text());
});
Q.then(function () { p('конец'); });
