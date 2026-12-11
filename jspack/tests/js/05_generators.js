t('basic', function () {
  function* g() { yield 1; yield 2; return 3; }
  var it = g();
  p(it.next(), it.next(), it.next(), it.next());
});
t('send-values', function () {
  function* g() { var a = yield 'first'; var b = yield a + 1; return a + b; }
  var it = g();
  p(it.next('ignored'), it.next(10), it.next(20));
});
t('return-throw', function () {
  function* g() { try { yield 1; yield 2; } finally { console.log('cleanup'); } }
  var it = g(); it.next();
  p(it.return('bye'), it.next());
  var it2 = g(); it2.next();
  try { it2.throw(new Error('inj')); } catch (e) { p('thrown', e.message); }
});
t('catch-inside', function () {
  function* g() { while (true) { try { yield 'ok'; } catch (e) { yield 'caught ' + e; } } }
  var it = g(); it.next();
  p(it.throw('E1').value, it.next().value);
});
t('yield-star', function () {
  function* inner() { var x = yield 'a'; yield 'b' + x; return 'ret'; }
  function* outer() { var r = yield* inner(); yield r; yield* [7, 8]; }
  var it = outer();
  p(it.next().value, it.next('X').value, it.next().value, it.next().value, it.next().value, it.next().done);
});
t('spread-and-destructure', function () {
  function* g() { yield 1; yield 2; yield 3; }
  p([...g()], Array.from(g()), Math.max(...g()));
  var [a, , c] = g();
  p(a, c);
});
t('infinite-take', function () {
  function* nat() { var n = 0; while (true) yield n++; }
  function* take(n, it) { for (var x of it) { if (n-- <= 0) return; yield x; } }
  p([...take(5, nat())]);
});
t('for-of-break-return', function () {
  var closed = false;
  function* g() { try { yield 1; yield 2; yield 3; } finally { closed = true; } }
  for (var x of g()) { if (x === 2) break; }
  p(closed);
});
t('generator-method', function () {
  var o = { *items() { yield 'i1'; yield 'i2'; }, [Symbol.iterator]: function* () { yield 'it'; } };
  p([...o.items()], [...o]);
});
t('fib', function () {
  function* fib() { var a = 0, b = 1; for (;;) { yield a; [a, b] = [b, a + b]; } }
  var out = [];
  for (var v of fib()) { if (v > 100) break; out.push(v); }
  p(out);
});
t('generator-this-arguments', function () {
  function* g() { yield arguments.length; yield this.v; }
  var o = { v: 'ov', g: g };
  p([...o.g(1, 2, 3)]);
});
t('generator-already-running', function () {
  var it;
  function* g() { it.next(); yield 1; }
  it = g();
  try { it.next(); } catch (e) { p(e.name); }
});
t('lazy-order', function () {
  var log = [];
  function* g() { log.push('start'); yield 1; log.push('end'); }
  var it = g();
  log.push('created');
  it.next(); it.next();
  p(log);
});
t('symbol-toStringTag', function () {
  function* g() {}
  p(Object.prototype.toString.call(g()), typeof g().next, g()[Symbol.iterator]() !== undefined);
});
