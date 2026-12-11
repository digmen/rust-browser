t('literal', function () {
  var o = {
    _v: 1,
    get v() { return this._v * 10; },
    set v(x) { this._v = x; }
  };
  o.v = 5;
  p(o.v, Object.keys(o), JSON.stringify(o));
});
t('inheritance', function () {
  var base = { get who() { return 'base:' + this.n; }, set who(v) { this.n = v; } };
  var d = Object.create(base);
  d.who = 'D';
  p(d.who, Object.keys(d), base.n);
});
t('defineProperty-accessor', function () {
  var o = {};
  var store = 0;
  Object.defineProperty(o, 'x', { get: function () { return store; }, set: function (v) { store = v * 2; }, enumerable: false, configurable: true });
  o.x = 4;
  p(o.x, Object.keys(o), o.propertyIsEnumerable('x'), 'x' in o);
});
t('descriptor-shapes', function () {
  var o = { a: 1, get b() { return 2; } };
  p(Object.getOwnPropertyDescriptor(o, 'a'), Object.getOwnPropertyDescriptor(o, 'b').set, typeof Object.getOwnPropertyDescriptor(o, 'b').get);
  p(Object.getOwnPropertyDescriptor(Object.defineProperty({}, 'z', { value: 1 }), 'z'));
});
t('readonly-getter-assign', function () {
  var o = { get r() { return 1; } };
  o.r = 2;
  p(o.r);
  (function () { 'use strict'; try { o.r = 3; } catch (e) { p(e.name); } })();
});
t('non-writable', function () {
  var o = Object.defineProperty({}, 'k', { value: 1, writable: false });
  o.k = 2;
  p(o.k);
  (function () { 'use strict'; try { o.k = 2; } catch (e) { p(e.name); } })();
});
t('class-accessors', function () {
  class T { #c = 0; get c() { return this.#c; } set c(v) { this.#c = Math.max(0, v); } static get S() { return 's'; } }
  var x = new T(); x.c = -5; var y = new T(); y.c = 3;
  p(x.c, y.c, T.S, Object.keys(x), Object.getOwnPropertyNames(T.prototype));
});
t('getter-lazy-redefine', function () {
  var o = { get lazy() { Object.defineProperty(this, 'lazy', { value: 'computed', enumerable: true }); console.log('computing'); return 'computed'; } };
  p(o.lazy, o.lazy);
});
t('getter-this-and-call', function () {
  var o = { get me() { return this; } };
  p(o.me === o, Object.getOwnPropertyDescriptor(o, 'me').get.call({ tag: 1 }));
});
t('setters-chain', function () {
  var log = [];
  var o = { set a(v) { log.push('a' + v); this.b = v + 1; }, set b(v) { log.push('b' + v); } };
  o.a = 1;
  p(log);
});
t('freeze-seal', function () {
  var o = Object.freeze({ a: 1, n: { m: 1 } });
  o.a = 2; o.n.m = 2; delete o.a; o.z = 1;
  p(o, Object.isFrozen(o), Object.isSealed(o), Object.isExtensible(o));
  var s = Object.seal({ q: 1 });
  s.q = 2; s.r = 3; delete s.q;
  p(s, Object.isSealed(s), Object.isFrozen(s));
  var ne = Object.preventExtensions({ w: 1 }); ne.v = 1;
  p(ne);
});
t('defineProperties-and-order', function () {
  var o = Object.defineProperties({}, { b: { value: 1, enumerable: true }, a: { value: 2, enumerable: true }, 2: { value: 'n2', enumerable: true }, 1: { value: 'n1', enumerable: true } });
  p(Object.keys(o), Object.getOwnPropertyNames(o));
});
t('symbol-keys-accessors', function () {
  var s = Symbol('sec');
  var o = { get [s]() { return 'hidden'; }, ['comp' + 1]: 1 };
  p(o[s], Object.keys(o), Object.getOwnPropertySymbols(o).length);
});
t('array-length-setter', function () {
  var a = [1, 2, 3, 4];
  a.length = 2;
  p(a, a.length);
  a[5] = 'x';
  p(a, a.length);
});
