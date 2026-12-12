// эталон вручную: в node нет XMLHttpRequest и FileReader; ожидаемый вывод написан по стандартам XHR и File API (порядок событий — как в Chrome)
var Q = Promise.resolve();
function ta(name, fn) { Q = Q.then(fn).catch(function (e) { console.log('[' + name + '] THROW ' + (e && e.name)); }); }
function xhr(url, type, body, method) {
  return new Promise(function (res) {
    var x = new XMLHttpRequest(), ev = [];
    ['loadstart', 'progress', 'load', 'loadend', 'error', 'abort'].forEach(function (n) { x.addEventListener(n, function (e) { ev.push(n); }); });
    x.addEventListener('readystatechange', function () { ev.push('rs' + x.readyState); });
    x.open(method || 'GET', url); if (type) x.responseType = type;
    x.addEventListener('loadend', function () { res({ x: x, ev: ev.join(' ') }); });
    x.send(body === undefined ? null : body);
  });
}
ta('arraybuffer', async function () {
  var r = await xhr('data:application/octet-stream;base64,AAECAwT//g==', 'arraybuffer');
  var u = new Uint8Array(r.x.response);
  p(r.x.status, r.x.readyState, r.x.response instanceof ArrayBuffer, Array.from(u));
  p(r.ev);
  p(r.x.getResponseHeader('content-type'));
});
ta('blob', async function () {
  var r = await xhr('data:image/png;base64,iVBORw0KGgo=', 'blob');
  var b = r.x.response;
  p(b instanceof Blob, b.size, b.type, Array.from(new Uint8Array(await b.arrayBuffer())));
});
ta('text-json', async function () {
  var r = await xhr('data:text/plain,h%C3%A9llo', '');
  p(r.x.responseText, r.x.response, r.x.status);
  var j = await xhr('data:application/json,%7B%22a%22%3A%5B1%2C2%5D%7D', 'json');
  p(j.x.response.a, typeof j.x.response);
  var bad = await xhr('data:text/plain,not%20json', 'json');
  p(bad.x.response);
});
ta('responseText-при-arraybuffer', async function () {
  var r = await xhr('data:,x', 'arraybuffer');
  try { r.x.responseText; p('нет ошибки'); } catch (e) { p(e.name); }
});
ta('blob-url', async function () {
  var u = URL.createObjectURL(new Blob([new Uint8Array([7, 8, 9])], { type: 'application/x-t' }));
  var r = await xhr(u, 'arraybuffer');
  p(r.x.status, Array.from(new Uint8Array(r.x.response)), r.x.getResponseHeader('content-type'), r.x.getResponseHeader('content-length'));
  var f = await fetch(u); p(f.status, f.headers.get('content-type'), Array.from(new Uint8Array(await f.arrayBuffer())));
  URL.revokeObjectURL(u);
  try { await fetch(u); p('нет ошибки'); } catch (e) { p(e.name); }
});
ta('до-отправки', async function () {
  var x = new XMLHttpRequest();
  p(x.readyState, x.status, x.responseText, x.response, x.getResponseHeader('a'), x.getAllResponseHeaders() === '');
  x.open('GET', 'data:,a'); p(x.readyState);
});
ta('FileReader-текст', async function () {
  var fr = new FileReader(), ev = [];
  ['loadstart', 'progress', 'load', 'loadend'].forEach(function (n) { fr.addEventListener(n, function (e) { ev.push(n + ':' + e.loaded + '/' + e.total); }); });
  p(fr.readyState, fr.result);
  await new Promise(function (r) { fr.onloadend = r; fr.readAsText(new Blob(['héllo'])); });
  p(fr.readyState, fr.result, ev.join(' '));
});
ta('FileReader-двоичное', async function () {
  var b = new Blob([new Uint8Array([0, 128, 255, 10])], { type: 'application/x-b' });
  function rd(m) { return new Promise(function (r) { var fr = new FileReader(); fr.onload = function () { r(fr.result); }; fr[m](b); }); }
  var ab = await rd('readAsArrayBuffer'); p(ab instanceof ArrayBuffer, Array.from(new Uint8Array(ab)));
  p(await rd('readAsDataURL'));
  var bs = await rd('readAsBinaryString'); p(bs.length, bs.charCodeAt(1), bs.charCodeAt(2));
  var e = new Blob([]); p(await new Promise(function (r) { var fr = new FileReader(); fr.onload = function () { r(fr.result); }; fr.readAsDataURL(e); }));
});
ta('FileReader-abort-и-занят', async function () {
  var fr = new FileReader(), ev = [];
  ['abort', 'load', 'loadend'].forEach(function (n) { fr.addEventListener(n, function () { ev.push(n); }); });
  fr.readAsText(new Blob(['x']));
  try { fr.readAsText(new Blob(['y'])); p('нет ошибки'); } catch (e) { p(e.name); }
  fr.abort(); p(fr.readyState, fr.result, ev.join(' '));
  await new Promise(function (r) { setTimeout(r, 5); });
  p(ev.join(' '));
  try { fr.readAsText('строка'); } catch (e) { p(e.name); }
});
ta('FormData-файл', async function () {
  var fd = new FormData(); fd.append('b', new Blob(['zz']));
  var f = fd.get('b'); p(f instanceof File, f.name, f.size);
  fd.append('c', new Blob(['q']), 'n.txt'); p(fd.get('c').name);
  fd.set('b', 's'); p(fd.get('b'), fd.getAll('b').length);
});
ta('XHR-отправка-двоичного', async function () {
  var fd = new FormData(); fd.append('k', 'v');
  var x = new XMLHttpRequest(); x.open('POST', 'data:,ok'); var up = [];
  ['loadstart', 'progress', 'load', 'loadend'].forEach(function (n) { x.upload.addEventListener(n, function () { up.push(n); }); });
  await new Promise(function (r) { x.onloadend = r; x.send(new Uint8Array([1, 2, 3])); });
  p(up.join(' '), x.responseText);
});
Q.then(function () { p('конец'); });
