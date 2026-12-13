(function () {
'use strict';
function t(name, f) { try { f(); console.log(name, 'no throw'); } catch (e) { console.log(name, e.constructor.name); } }
function foo() {}
Object.defineProperty(foo.prototype, 'bar', { value: 'u' });
var o = new foo();
t('ro-proto', () => { o.bar = 1; }); console.log(o.hasOwnProperty('bar'), o.bar);
var fr = Object.freeze({ a: 1 }); var c = Object.create(fr);
t('frozen-proto', () => { c.a = 2; }); console.log(c.hasOwnProperty('a'));
t('frozen-proto-new', () => { c.b = 2; }); console.log(c.b);
class K { get g() { return 1; } } var k = new K();
t('getter-only', () => { k.g = 5; });
var w = Object.create(Object.defineProperty({}, 'z', { value: 1, writable: true })); w.z = 3; console.log(w.hasOwnProperty('z'), w.z);
t('prim', () => { 'abc'.length = 1; });
var r = Reflect.set(Object.create(fr), 'a', 5); console.log(r);
globalThis.t2 = 1;
t('undefined', () => { globalThis.undefined = 42; });
t('Infinity', () => { globalThis.Infinity = 42; });
t('NaN', () => { NaN = 1; });
})();
function fu(undefined) { return undefined; } console.log(fu(3), typeof fu(4));
