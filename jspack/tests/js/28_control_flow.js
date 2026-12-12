t('switch-fallthrough-default', function () {
  function f(x) {
    var out = [];
    switch (x) {
      case 1: out.push('one');
      case 2: out.push('two'); break;
      default: out.push('def');
      case 3: out.push('three'); break;
      case 4: out.push('four');
    }
    return out.join(',');
  }
  p(f(1), f(2), f(3), f(4), f(99));
});
t('switch-strict-equality-and-expr', function () {
  var o = [];
  switch ('1') { case 1: o.push('num'); break; case '1': o.push('str'); break; }
  var n = 0;
  switch (true) { case n > 5: o.push('big'); break; case n === 0: o.push('zero'); break; }
  switch (NaN) { case NaN: o.push('nan'); break; default: o.push('nan-default'); }
  p(o);
});
t('switch-eval-order', function () {
  var log = [];
  function c(v) { log.push(v); return v; }
  switch (c(2)) { case c(1): break; case c(2): break; case c(3): break; }
  p(log);
});
t('loops', function () {
  var s = '';
  for (var i = 0; i < 3; i++) s += i;
  var j = 5; while (j-- > 3) s += 'w' + j;
  var k = 0; do { s += 'd' + k; } while (++k < 2);
  for (var a = 0, b = 10; a < b; a += 4, b -= 1) s += '[' + a + b + ']';
  for (;;) { s += 'inf'; break; }
  p(s);
});
t('for-in-for-of-on-things', function () {
  var o = []; for (var k in 'ab') o.push(k); for (var c of 'ab') o.push(c); for (var q in null) o.push('null'); for (var u in undefined) o.push('u'); for (var n in 5) o.push('n');
  p(o);
});
t('comma-ternary-void', function () {
  var x = (1, 2, 3);
  var y = x > 2 ? x < 4 ? 'mid' : 'high' : 'low';
  p(x, y, void 0, typeof void 0, (function () { return (1, 2); })());
});
t('short-circuit-values', function () {
  p(0 || 'a', 1 && 'b', null ?? 'c', '' || 0 || null, 1 && 2 && 3, 0 && x_undefined_never_evaluated);
});
t('if-else-chains', function () {
  function g(n) { if (n < 0) return 'neg'; else if (n === 0) return 'zero'; else if (n < 10) return 'small'; else return 'big'; }
  p([-1, 0, 5, 50].map(g));
});
t('nested-break-continue', function () {
  var out = [];
  for (var i = 0; i < 4; i++) { if (i === 1) continue; for (var j = 0; j < 4; j++) { if (j === 2) break; out.push(i + '' + j); } if (i === 2) break; }
  p(out);
});
t('with-and-delete-var', function () {
  var x = 1; var r = delete x;
  p(r, typeof x);
  globalThis.gprop = 1; p(delete globalThis.gprop, typeof gprop);
});
t('empty-statements', function () {
  var n = 0;
  for (; n < 3; n++);
  ;;;
  if (n) ; else n = 99;
  p(n);
});
t('exceptions-in-loops-state', function () {
  var i = 0;
  try { for (; i < 10; i++) { if (i === 3) throw 'x'; } } catch (e) { }
  p(i);
});
t('deep-recursion-ok', function () {
  function sum(n) { return n === 0 ? 0 : n + sum(n - 1); }
  p(sum(5000));
});
t('hoisted-function-in-loop', function () {
  var r = [];
  for (var i = 0; i < 3; i++) { r.push(h(i)); function h(x) { return 'h' + x; } }
  p(r);
});
