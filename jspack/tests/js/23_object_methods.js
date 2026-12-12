t('keys-values-entries', function () {
  var o = { b: 1, a: 2, 2: 'x', 1: 'y', [Symbol('s')]: 3 };
  p(Object.keys(o), Object.values(o), Object.entries(o), Object.getOwnPropertyNames(o));
});
t('assign-fromEntries', function () {
  var t0 = { a: 1 };
  p(Object.assign(t0, { b: 2 }, null, { a: 3 }, 'xy'), t0 === Object.assign(t0), Object.fromEntries([['a', 1], ['b', 2]]), Object.fromEntries(new Map([['k', 'v']])));
});
t('create-proto', function () {
  var proto = { greet() { return 'hi ' + this.n; } };
  var o = Object.create(proto, { n: { value: 'N', enumerable: true } });
  p(o.greet(), Object.getPrototypeOf(o) === proto, proto.isPrototypeOf(o), Object.keys(o));
  var bare = Object.create(null);
  bare.x = 1;
  p(bare, 'toString' in bare, Object.getPrototypeOf(bare));
  var o2 = {}; Object.setPrototypeOf(o2, proto); o2.n = 'two';
  p(o2.greet());
});
t('hasOwn', function () {
  var o = Object.create({ inh: 1 }); o.own = 2;
  p(Object.hasOwn(o, 'own'), Object.hasOwn(o, 'inh'), o.hasOwnProperty('own'), 'inh' in o, Object.prototype.hasOwnProperty.call(o, 'inh'));
});
t('integer-key-order', function () {
  var o = {}; o.z = 1; o[10] = 1; o.a = 1; o[2] = 1; o['-1'] = 1; o['01'] = 1; o[4294967295] = 1;
  p(Object.keys(o));
  var s = ''; for (var k in o) s += k + ','; p(s);
});
t('for-in-inherited-shadow', function () {
  var base = { a: 1, b: 2 }, o = Object.create(base);
  o.c = 3; o.a = 'own';
  Object.defineProperty(o, 'hidden', { value: 1, enumerable: false });
  var ks = []; for (var k in o) ks.push(k);
  p(ks);
  var arr = [1, 2]; arr.extra = 'e';
  var ak = []; for (var i in arr) ak.push(i);
  p(ak);
});
t('delete-and-in', function () {
  var o = { a: 1, b: 2 };
  p(delete o.a, o, delete o.nope, 'a' in o, delete [].length);
});
t('is-and-equality', function () {
  p(Object.is(NaN, NaN), Object.is(0, -0), Object.is('a', 'a'), NaN === NaN, 0 === -0, Object.is({}, {}));
});
t('toString-valueOf', function () {
  var o = { toString() { return 'ts'; }, valueOf() { return 7; } };
  p(String(o), o + '', o + 1, `${o}`, o * 2, [o] + '', o > 6, Object.prototype.toString.call(null), Object.prototype.toString.call([]), Object.prototype.toString.call(function () {}), Object.prototype.toString.call(1), Object.prototype.toString.call(new Date(0)), Object.prototype.toString.call(/x/), Object.prototype.toString.call(undefined));
});
t('shorthand-computed-methods', function () {
  var x = 1, k = 'dyn';
  var o = { x, [k + 'amic']: 2, m() { return this.x; }, async am() {}, *g() {}, get [k]() { return 'g'; }, 'quoted-key': 3, 5: 'five', __proto__: { inherited: 1 } };
  p(Object.keys(o), o.m(), o.inherited, o.dyn, o.dynamic);
});
t('entries-iteration-mutation', function () {
  var o = { a: 1, b: 2, c: 3 };
  for (var k in o) { if (k === 'a') delete o.b; }
  p(Object.keys(o));
  var o2 = { a: 1 };
  for (var k2 in o2) { o2.added = 1; }
  p(Object.keys(o2));
});
t('structuredClone', function () {
  var src = { a: [1, { b: 2 }], d: new Date(0), m: new Map([[1, 2]]), s: new Set([1]) };
  var c = structuredClone(src);
  c.a[1].b = 99;
  p(src.a[1].b, c.a[1].b, c.d instanceof Date, c.m.get(1), c.s.has(1));
  try { structuredClone(function () {}); } catch (e) { p(e.name); }
});
t('getOwnPropertyDescriptors', function () {
  var d = Object.getOwnPropertyDescriptors({ a: 1, get b() { return 2; } });
  p(Object.keys(d), d.a, typeof d.b.get, d.b.enumerable);
});
t('proto-accessors', function () {
  var o = {};
  p(o.__proto__ === Object.prototype, ({ __proto__: null }).__proto__, Object.getPrototypeOf(Object.getPrototypeOf(o)));
  o.__proto__ = Array.prototype;
  p(o instanceof Array, Array.isArray(o));
});
t('constructor-and-instanceof', function () {
  function F() {}
  var f = new F();
  p(f.constructor === F, F.prototype.constructor === F, f instanceof F, f instanceof Object, Object.getPrototypeOf(f) === F.prototype, typeof F.prototype, F.name, F.length, (function (a, b, c) {}).length, ((a, b = 1, c) => 0).length);
});
t('number-like-keys-and-coercion', function () {
  var o = {}; o[1] = 'a'; o['1'] = 'b'; o[1.5] = 'c'; o[true] = 'd'; o[null] = 'e'; o[[1, 2]] = 'f'; o[{}] = 'g';
  p(o, Object.keys(o));
});
