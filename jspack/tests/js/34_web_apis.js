// Веб-API, которые страницы ждут прямо в глобальной области (не DOM).
t('URL', function () {
  var u = new URL('https://user:pw@example.com:8080/a/b/../c?x=1&y=two#frag');
  p(u.protocol, u.host, u.hostname, u.port, u.pathname, u.search, u.hash, u.origin, u.username, u.href);
  p(new URL('../z?q', 'https://e.com/a/b/c').href, new URL('//cdn.x/y', 'https://e.com').href, new URL('/p', 'http://h:80').href);
  try { new URL('not a url'); } catch (e) { p(e.name); }
});
t('URLSearchParams', function () {
  var sp = new URLSearchParams('a=1&b=2&a=3&c=%20x+y');
  p(sp.get('a'), sp.getAll('a'), sp.has('b'), sp.get('c'), sp.get('zz'), sp.toString());
  sp.append('d', 'é&='); sp.set('a', 'only'); sp.delete('b');
  p(sp.toString(), [...sp.keys()], [...sp].length, new URLSearchParams({ k: 'v', n: 1 }).toString(), new URLSearchParams([['a', 'b']]).toString());
  var u = new URL('http://h/?q=1'); u.searchParams.set('r', '2'); p(u.href);
});
t('TextEncoder-Decoder', function () {
  var enc = new TextEncoder().encode('héllo €😀');
  p(enc.length, Array.from(enc.slice(0, 4)), new TextDecoder().decode(enc), new TextDecoder('utf-8').decode(new Uint8Array([0xe2, 0x82, 0xac])), new TextEncoder().encoding);
});
t('base64', function () {
  p(btoa('Hello, World!'), atob('SGVsbG8sIFdvcmxkIQ=='), btoa(''), atob(''));
  try { btoa('€'); } catch (e) { p(e.name); }
  try { atob('***'); } catch (e) { p(e.name); }
});
t('performance-and-timers', function () {
  var a = performance.now(), b = performance.now();
  p(typeof a, b >= a, typeof performance.timeOrigin, typeof performance.mark);
});
t('structuredClone-and-queueMicrotask', function () {
  p(typeof structuredClone, typeof queueMicrotask, typeof setTimeout, typeof clearTimeout, typeof setInterval, typeof requestAnimationFrame, typeof cancelAnimationFrame, typeof globalThis.fetch, typeof AbortController, typeof Event, typeof EventTarget, typeof crypto);
});
t('EventTarget', function () {
  var et = new EventTarget(), log = [];
  var h = function (e) { log.push(e.type + ':' + (e.detail || '')); };
  et.addEventListener('ping', h);
  et.addEventListener('ping', h);
  et.dispatchEvent(new CustomEvent('ping', { detail: 'D' }));
  et.removeEventListener('ping', h);
  et.dispatchEvent(new Event('ping'));
  p(log);
});
t('AbortController', function () {
  var ac = new AbortController(), log = [];
  ac.signal.addEventListener('abort', function () { log.push('aborted'); });
  p(ac.signal.aborted); ac.abort(); p(ac.signal.aborted, log);
});
t('encodeURI-family', function () {
  p(encodeURIComponent("a b!'()*~"), encodeURI('a b#c?d=é'), decodeURI('%41%20%E2%82%AC'), escape('é€'), unescape('%E9'));
});
t('crypto-random', function () {
  var a = new Uint8Array(8); crypto.getRandomValues(a);
  p(a.length, typeof crypto.randomUUID === 'function' ? crypto.randomUUID().length : 'nouuid');
});
t('Blob-and-misc', function () {
  var b = new Blob(['ab', 'c'], { type: 'text/plain' });
  p(b.size, b.type, typeof FormData, typeof Headers, typeof Request, typeof Response);
});
t('Headers', function () {
  var h = new Headers({ 'Content-Type': 'text/x', 'X-A': '1' });
  h.append('x-a', '2');
  p(h.get('content-type'), h.get('x-a'), h.has('X-A'), [...h.keys()].sort());
});
