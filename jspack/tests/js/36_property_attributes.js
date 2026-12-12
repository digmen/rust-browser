// Атрибуты свойств: defineProperty по умолчанию, freeze/seal/preventExtensions у объектов и массивов, delete и строгий режим.
t('defaults', function () {
  var o = {}; Object.defineProperty(o, 'a', { value: 1 });
  p(Object.getOwnPropertyDescriptor(o, 'a'), Object.keys(o), JSON.stringify(o));
  o.a = 5; delete o.a; p(o.a);
});
t('redefine-nonconfigurable', function () {
  var o = Object.defineProperty({}, 'a', { value: 1 });
  var r = [];
  [{ value: 2 }, { value: 1 }, { enumerable: true }, { configurable: true }, { get: function () {} }, { writable: true }].forEach(function (d) { try { Object.defineProperty(o, 'a', d); r.push('ok'); } catch (e) { r.push(e.name + ':' + e.message); } });
  p(r);
});
t('configurable-redefine', function () {
  var o = Object.defineProperty({}, 'a', { value: 1, configurable: true, writable: true });
  Object.defineProperty(o, 'a', { get: function () { return 7; } });
  p(o.a, Object.getOwnPropertyDescriptor(o, 'a').configurable, typeof Object.getOwnPropertyDescriptor(o, 'a').get);
});
t('strict-errors', function () {
  'use strict';
  var o = Object.defineProperty({}, 'k', { value: 1 });
  var f = Object.freeze({ a: 1 });
  var s = Object.seal({ b: 1 });
  var r = [];
  function tr(fn) { try { fn(); r.push('ok'); } catch (e) { r.push(e.name + ': ' + e.message); } }
  tr(function () { o.k = 2; });
  tr(function () { delete o.k; });
  tr(function () { f.a = 2; });
  tr(function () { f.z = 2; });
  tr(function () { delete f.a; });
  tr(function () { s.b = 2; });
  tr(function () { s.c = 2; });
  tr(function () { delete s.b; });
  tr(function () { var g = { get x() { return 1; } }; g.x = 2; });
  p(r);
});
t('sloppy-silent', function () {
  var f = Object.freeze({ a: 1 });
  f.a = 2; f.b = 3; p(delete f.a, f, Object.isFrozen(f), Object.isSealed(f), Object.isExtensible(f));
});
t('seal-vs-freeze', function () {
  var s = Object.seal({ a: 1 }); s.a = 2;
  p(s, Object.isFrozen(s), Object.isSealed(s));
  var e = Object.preventExtensions({ a: 1 }); delete e.a;
  p(e, Object.isFrozen(e), Object.isSealed(e), Object.isExtensible(e));
  p(Object.isFrozen(Object.freeze({})), Object.isFrozen({}), Object.isFrozen(1), Object.isExtensible(1));
});
t('frozen-arrays', function () {
  'use strict';
  var a = Object.freeze([1, 2, 3]);
  var r = [];
  function tr(fn) { try { fn(); r.push('ok'); } catch (e) { r.push(e.name); } }
  tr(function () { a.push(4); }); tr(function () { a[0] = 9; }); tr(function () { a.pop(); }); tr(function () { a.length = 0; }); tr(function () { a.sort(); });
  p(r, a, Object.isFrozen(a), Object.isSealed(a));
  var s = Object.seal([1, 2]); s[0] = 5;
  tr(function () { s.push(1); });
  p(s, Object.isSealed(s), Object.isFrozen(s));
});
t('function-descriptors', function () {
  function f(a, b) {}
  p(Object.getOwnPropertyDescriptor(f, 'length'), Object.getOwnPropertyDescriptor(f, 'name'), Object.getOwnPropertyDescriptor([], 'length'));
});
t('reflect', function () {
  var o = Object.freeze({ a: 1 });
  p(Reflect.defineProperty(o, 'b', { value: 1 }), Reflect.defineProperty(Object.defineProperty({}, 'x', { value: 1 }), 'x', { value: 2 }), Reflect.set(o, 'a', 2), Reflect.deleteProperty(o, 'a'));
});
t('assign-to-frozen', function () {
  var r = [];
  try { Object.assign(Object.freeze({ a: 1 }), { a: 2 }); r.push('ok'); } catch (e) { r.push(e.name); }
  try { Object.defineProperties(Object.freeze({}), { x: { value: 1 } }); r.push('ok'); } catch (e) { r.push(e.name); }
  p(r);
});
