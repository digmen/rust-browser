t('array', function () {
  var [a, b, ...rest] = [1, 2, 3, 4, 5];
  p(a, b, rest);
  var [x, , z = 'dz', w = 'dw'] = [10, 20, undefined];
  p(x, z, w);
});
t('object', function () {
  var { a, b: { c, d = 4 }, ...others } = { a: 1, b: { c: 3 }, e: 5, f: 6 };
  p(a, c, d, others);
});
t('rename-default', function () {
  var { p: q = 'dq', r: s = 'ds' } = { p: undefined, r: null };
  p(q, s);
});
t('computed-key', function () {
  var k = 'dyn';
  var { [k]: v, [k + '2']: v2 = 'none' } = { dyn: 'D' };
  p(v, v2);
});
t('params', function () {
  function f({ a, b = 2 } = {}, [c, d] = [3, 4], ...r) { return [a, b, c, d, r]; }
  p(f(), f({ a: 1 }, [9], 'x', 'y'));
});
t('swap', function () {
  var a = 1, b = 2;
  [a, b] = [b, a];
  p(a, b);
});
t('assign-targets', function () {
  var o = {}, arr = [];
  ({ x: o.px, y: arr[0] } = { x: 'X', y: 'Y' });
  [o.q, arr[1]] = ['Q', 'R'];
  p(o, arr);
});
t('for-of', function () {
  var out = [];
  for (var [k, v] of Object.entries({ a: 1, b: 2 })) out.push(k + v);
  for (var { id, tag = 't' } of [{ id: 1 }, { id: 2, tag: 'x' }]) out.push(id + tag);
  p(out);
});
t('nested-mixed', function () {
  var [{ a: [first, ...more] }, [[deep]]] = [{ a: [1, 2, 3] }, [[9]]];
  p(first, more, deep);
});
t('string-iter', function () {
  var [c1, c2, ...cs] = 'héllo';
  p(c1, c2, cs);
});
t('null-throws', function () {
  try { var { a } = null; } catch (e) { p(e.name); }
  try { var [b] = undefined; } catch (e) { p(e.name); }
  try { var [c] = {}; } catch (e) { p(e.name); }
});
t('catch-param', function () {
  try { throw { code: 7, info: ['i'] }; } catch ({ code, info: [i0] }) { p(code, i0); }
});
t('default-eval-order', function () {
  var log = [];
  function d(n) { log.push(n); return n; }
  var { a = d('a'), b = d('b') } = { a: 1 };
  p(a, b, log);
});
t('rest-object-order', function () {
  var { b, ...r } = { z: 1, b: 2, a: 3, 1: 'one' };
  p(b, Object.keys(r));
});
