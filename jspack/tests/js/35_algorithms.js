// Небольшие «настоящие» программы: ловят ошибки компиляции и интерпретации в общем потоке.
t('sieve', function () {
  var n = 200000, s = new Uint8Array(n + 1), c = 0;
  for (var i = 2; i <= n; i++) { if (!s[i]) { c++; for (var j = i * 2; j <= n; j += i) s[j] = 1; } }
  p(c);
});
t('fib-recursive', function () { function f(n) { return n < 2 ? n : f(n - 1) + f(n - 2); } p(f(24)); });
t('sort-algorithms', function () {
  function qs(a) { if (a.length < 2) return a; var p0 = a[0], l = [], r = []; for (var i = 1; i < a.length; i++) (a[i] < p0 ? l : r).push(a[i]); return qs(l).concat([p0], qs(r)); }
  var seed = 12345, arr = []; for (var i = 0; i < 2000; i++) { seed = (seed * 1103515245 + 12345) & 0x7fffffff; arr.push(seed % 1000); }
  var s1 = qs(arr), s2 = arr.slice().sort(function (a, b) { return a - b; });
  p(s1.join() === s2.join(), s1[0], s1[1999]);
});
t('string-building', function () {
  var s = ''; for (var i = 0; i < 20000; i++) s += String.fromCharCode(97 + i % 26);
  var counts = {}; for (var k = 0; k < s.length; k++) counts[s[k]] = (counts[s[k]] || 0) + 1;
  p(s.length, counts.a, counts.z, s.slice(0, 30));
});
t('event-emitter', function () {
  class Emitter { constructor() { this.h = {}; } on(e, f) { (this.h[e] = this.h[e] || []).push(f); return this; } emit(e, ...a) { (this.h[e] || []).forEach(f => f(...a)); return this; } }
  var log = [], em = new Emitter();
  em.on('x', a => log.push('1:' + a)).on('x', (a, b) => log.push('2:' + a + b)).emit('x', 'A', 'B').emit('none');
  p(log);
});
t('lru-cache', function () {
  class LRU { constructor(n) { this.n = n; this.m = new Map(); } get(k) { if (!this.m.has(k)) return -1; var v = this.m.get(k); this.m.delete(k); this.m.set(k, v); return v; } put(k, v) { this.m.delete(k); this.m.set(k, v); if (this.m.size > this.n) this.m.delete(this.m.keys().next().value); } }
  var c = new LRU(2); c.put(1, 1); c.put(2, 2); c.get(1); c.put(3, 3);
  p(c.get(2), c.get(1), c.get(3));
});
t('tokenizer', function () {
  function tok(s) { var out = [], re = /\s*(?:(\d+\.?\d*)|(.))/g, m; while ((m = re.exec(s)) && m[0] !== '') out.push(m[1] ? Number(m[1]) : m[2]); return out; }
  function ev(t) { var i = 0; function expr() { var v = term(); while (t[i] === '+' || t[i] === '-') { var o = t[i++]; var r = term(); v = o === '+' ? v + r : v - r; } return v; } function term() { var v = atom(); while (t[i] === '*' || t[i] === '/') { var o = t[i++]; var r = atom(); v = o === '*' ? v * r : v / r; } return v; } function atom() { if (t[i] === '(') { i++; var v = expr(); i++; return v; } return t[i++]; } return expr(); }
  p(tok('1 + 2.5*(3-1)'), ev(tok('1 + 2.5*(3-1)')), ev(tok('2*(3+4)*5/7')));
});
t('matrix', function () {
  function mul(a, b) { var n = a.length, r = []; for (var i = 0; i < n; i++) { r.push(new Array(n).fill(0)); for (var j = 0; j < n; j++) for (var k = 0; k < n; k++) r[i][j] += a[i][k] * b[k][j]; } return r; }
  var m = [[1, 1], [1, 0]], r = [[1, 0], [0, 1]];
  for (var i = 0; i < 30; i++) r = mul(r, m);
  p(r);
});
t('json-big-roundtrip', function () {
  var o = []; for (var i = 0; i < 2000; i++) o.push({ id: i, name: 'item' + i, tags: ['a', 'b', i % 3], nested: { x: i / 2, ok: i % 2 === 0, n: null } });
  var s = JSON.stringify(o), back = JSON.parse(s);
  p(s.length, back.length, back[1999].nested.x, JSON.stringify(back) === s);
});
t('closure-heavy-reduce', function () {
  var compose = function () { var fs = arguments; return function (x) { for (var i = fs.length - 1; i >= 0; i--) x = fs[i](x); return x; }; };
  var inc = function (x) { return x + 1; }, dbl = function (x) { return x * 2; };
  var f = compose(inc, dbl, inc);
  var s = 0; for (var i = 0; i < 100000; i++) s += f(i) % 7;
  p(s);
});
t('collatz-bigloop', function () {
  var best = 0, bi = 0;
  for (var i = 1; i < 30000; i++) { var n = i, c = 0; while (n !== 1) { n = n % 2 ? 3 * n + 1 : n / 2; c++; } if (c > best) { best = c; bi = i; } }
  p(bi, best);
});
t('object-churn', function () {
  var live = []; for (var i = 0; i < 100000; i++) { var o = { a: i, b: [i], c: 'x' + i }; if (i % 10000 === 0) live.push(o); }
  p(live.length, live[3].c);
});
t('getter-heavy-class-hierarchy', function () {
  class Shape { area() { return 0; } get label() { return this.constructor.name + ':' + this.area(); } }
  class Sq extends Shape { constructor(s) { super(); this.s = s; } area() { return this.s * this.s; } }
  class Ci extends Shape { constructor(r) { super(); this.r = r; } area() { return Math.round(Math.PI * this.r * this.r); } }
  var shapes = [new Sq(2), new Ci(1), new Sq(3), new Shape()];
  p(shapes.map(function (s) { return s.label; }), shapes.reduce(function (a, s) { return a + s.area(); }, 0));
});
