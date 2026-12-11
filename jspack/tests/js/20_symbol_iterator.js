t('custom-iterable', function () {
  var range = { from: 1, to: 4, [Symbol.iterator]() { var c = this.from, t = this.to; return { next: function () { return c <= t ? { value: c++, done: false } : { value: undefined, done: true }; } }; } };
  p([...range], Array.from(range), Math.max(...range));
  var [a, b] = range;
  p(a, b);
});
t('return-called-on-break', function () {
  var log = [];
  var it = { [Symbol.iterator]() { var i = 0; return { next() { return { value: i++, done: false }; }, return(v) { log.push('return'); return { done: true }; } }; } };
  for (var x of it) { if (x === 2) break; }
  var [q, r] = it;
  try { for (var y of it) { throw new Error('t'); } } catch (e) { log.push('caught'); }
  p(log);
});
t('builtin-iterators', function () {
  var a = ['x', 'y'];
  var it = a[Symbol.iterator]();
  p(it.next(), it.next(), it.next(), typeof it[Symbol.iterator], it[Symbol.iterator]() === it);
  p(Object.prototype.toString.call(it), Object.prototype.toString.call('s'[Symbol.iterator]()), Object.prototype.toString.call(new Map().entries()));
});
t('string-iteration', function () {
  p([...'a😀b'], Array.from('😀').length, '😀'.length);
});
t('toPrimitive', function () {
  var o = { [Symbol.toPrimitive](hint) { return hint === 'number' ? 42 : hint === 'string' ? 'str' : 'default'; } };
  p(+o, `${o}`, o + '', o * 2, o == 'default', String(o));
});
t('toStringTag-hasInstance', function () {
  class A { get [Symbol.toStringTag]() { return 'Tag'; } static [Symbol.hasInstance](x) { return x === 1; } }
  p(String(new A()), 1 instanceof A, 2 instanceof A);
});
t('symbol-basics', function () {
  var s = Symbol('desc'), s2 = Symbol('desc');
  p(s === s2, s.toString(), s.description, typeof s, Symbol.for('k') === Symbol.for('k'), Symbol.keyFor(Symbol.for('k')), Symbol.keyFor(s), Symbol().description);
  var o = { [s]: 1, regular: 2 };
  p(Object.keys(o), Object.getOwnPropertySymbols(o).length, JSON.stringify(o), s in o);
});
t('well-known', function () {
  p(typeof Symbol.iterator, Symbol.iterator.toString(), typeof Symbol.asyncIterator, Symbol.toPrimitive.description, typeof Symbol.species, typeof Symbol.unscopables);
});
t('async-iterator', function () {
  var out = [];
  var ai = { [Symbol.asyncIterator]() { var i = 0; return { next() { return Promise.resolve(i < 3 ? { value: i++, done: false } : { done: true }); } }; } };
  (async function () { for await (var v of ai) out.push(v); for await (var w of [Promise.resolve('a'), 'b']) out.push(w); console.log(show(out)); })();
});
t('isConcatSpreadable-species', function () {
  class MA extends Array { static get [Symbol.species]() { return Array; } }
  var m = new MA(1, 2, 3).map(function (x) { return x; });
  p(m instanceof MA, m instanceof Array);
});
t('iterator-protocol-errors', function () {
  try { for (var x of 5) {} } catch (e) { p(e.name); }
  try { var it = { [Symbol.iterator]() { return 1; } }; for (var y of it) {} } catch (e) { p(e.name); }
  try { var it2 = { [Symbol.iterator]() { return { next() { return 1; } }; } }; for (var z of it2) {} } catch (e) { p(e.name); }
});
t('array-like-from', function () {
  p(Array.from({ length: 3, 0: 'a', 2: 'c' }), Array.from({ length: 2 }, function (_, i) { return i * i; }), Array.from(new Map([[1, 2]]).keys()));
});
t('entries-iterators-live', function () {
  var a = [1, 2];
  var out = [];
  for (var v of a) { out.push(v); if (a.length < 4) a.push(v * 10); }
  p(out);
});
t('symbol-to-string-errors', function () {
  try { Symbol('x') + 1; } catch (e) { p(e.name); }
  try { new Symbol(); } catch (e) { p(e.name); }
  p(Symbol('x').toString(), String(Symbol('y')), Object(Symbol.iterator) instanceof Symbol);
});
