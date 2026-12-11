t('map-basic', function () {
  var m = new Map([['a', 1], ['b', 2]]);
  m.set('c', 3).set('a', 10);
  p(m, m.size, m.get('a'), m.has('z'), m.delete('b'), m.delete('b'), [...m.keys()], [...m.values()], [...m.entries()]);
});
t('map-key-types', function () {
  var m = new Map(), o = {}, f = function () {};
  m.set(NaN, 'nan').set(0, 'zero').set(o, 'obj').set(f, 'fn').set('1', 's1').set(1, 'n1');
  p(m.get(NaN), m.get(-0), m.get(o), m.get({}), m.get(f), m.get('1'), m.get(1), m.size);
});
t('map-iter-order-mutation', function () {
  var m = new Map([[1, 'a'], [2, 'b'], [3, 'c']]);
  var seen = [];
  m.forEach(function (v, k) { seen.push(k); if (k === 1) { m.delete(2); m.set(4, 'd'); } });
  p(seen);
});
t('set-basic', function () {
  var s = new Set([1, 2, 2, 3, NaN, NaN, 0, -0]);
  p(s, s.size, s.has(NaN), s.has(0), s.add(5) === s, s.delete(1), [...s]);
});
t('set-ops', function () {
  var a = new Set([1, 2, 3]), b = new Set([2, 3, 4]);
  p([...a].filter(function (x) { return b.has(x); }), [...new Set([...a, ...b])]);
});
t('set-entries', function () {
  var s = new Set(['x']);
  p([...s.entries()], [...s.keys()], [...s.values()]);
});
t('weakmap', function () {
  var wm = new WeakMap(), k = {};
  wm.set(k, 'v');
  p(wm.get(k), wm.has(k), wm.has({}), wm.delete(k), wm.has(k));
  try { wm.set('str', 1); } catch (e) { p(e.name); }
});
t('weakset', function () {
  var ws = new WeakSet(), k = {};
  ws.add(k);
  p(ws.has(k), ws.has({}));
});
t('map-from-object', function () {
  var m = new Map(Object.entries({ x: 1, y: 2 }));
  p(Object.fromEntries(m), m.size);
});
t('map-clear-and-groupBy', function () {
  var m = new Map([[1, 1]]); m.clear();
  p(m.size);
  var g = Map.groupBy([1, 2, 3, 4, 5], function (x) { return x % 2 ? 'odd' : 'even'; });
  p(g);
});
t('map-for-of-destructure', function () {
  var out = [];
  for (var [k, v] of new Map([['a', 1], ['b', 2]])) out.push(k + '=' + v);
  p(out);
});
t('set-large', function () {
  var s = new Set();
  for (var i = 0; i < 20000; i++) s.add(i % 1000);
  var m = new Map();
  for (var j = 0; j < 20000; j++) m.set('k' + (j % 500), j);
  p(s.size, m.size, m.get('k499'));
});
t('map-toStringTag', function () {
  p(Object.prototype.toString.call(new Map()), Object.prototype.toString.call(new Set()), String(new Map()));
});
