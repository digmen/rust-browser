// связка: имя класса внутри, ключи объектов, остаток объекта с символами, __proto__
var s = Symbol("s");
var o = { a: 1, b: 2, [s]: 3 };
var { a, ...rest } = o;
p(Object.keys(rest).join() + "|" + rest[s]);
// порядок: ключ вычисляется до значения
var log = [];
var k = { toString() { log.push("key"); return "z"; } };
var obj = { [k]: (log.push("val"), 1) };
p(log.join() + "|" + obj.z);
// Symbol из toPrimitive
var sk = Symbol("q");
var kk = { [Symbol.toPrimitive]() { return sk; } };
var ob2 = { [kk]: 5 };
p(ob2[sk]);
// BigInt как ключ
var ob3 = { 1n: "one", 0x10n: "sixteen" };
p(Object.keys(ob3).join());
class B { static 2n() { return 7; } }
p(B[2]());
// __proto__
var pr = { x: 1 };
var w1 = { __proto__: pr };
p(Object.getPrototypeOf(w1) === pr);
var __proto__ = 5;
var w2 = { __proto__ };
p(Object.getPrototypeOf(w2) === Object.prototype);
p(w2.__proto__);
var w3 = { __proto__() { return 1; } };
p(typeof w3.__proto__ + "|" + (Object.getPrototypeOf(w3) === Object.prototype));
var w4 = { __proto__: function () {} };
p(Object.getPrototypeOf(w4) === Function.prototype);
// имя класса внутри — неизменяемое
class C { static m() { try { C = 1; } catch (e) { return e.constructor.name; } return "ok"; } }
p(C.m());
var C2 = class In { static m() { try { In = 1; } catch (e) { return e.constructor.name; } return "ok"; } };
p(C2.m());
try { class X extends X {} } catch (e) { p(e.constructor.name); }
// внешнее имя класса меняется
class D {} var D0 = D; D = 3; p(typeof D + "|" + typeof D0);
// extends
try { class Y extends (() => {}) {} } catch (e) { p(e.constructor.name); }
function F() {} F.prototype = 3;
try { class Y extends F {} } catch (e) { p(e.constructor.name); }
var BF = F.bind(null);
function G() {} var BG = G.bind(null);
try { class Z extends BG {} } catch (e) { p(e.constructor.name); }
try { class Y extends Math.sin {} } catch (e) { p(e.constructor.name); }
// производный конструктор, return в try
class P0 {} class Q extends P0 { constructor() { try { return 0; } catch (e) {} } }
try { new Q(); } catch (e) { p(e.constructor.name); }
class Q2 extends P0 { constructor() { try { return undefined; } finally { super(); } } }
p(typeof new Q2());
// prototype у класса не записывается и не настраивается
class R1 {} class R2 extends P0 {}
[R1, R2].forEach(function (K) { var d = Object.getOwnPropertyDescriptor(K, "prototype"); p(d.writable + "," + d.enumerable + "," + d.configurable); });
function Fn1() {} var d1 = Object.getOwnPropertyDescriptor(Fn1, "prototype"); p(d1.writable + "," + d1.enumerable + "," + d1.configurable);
// Object.create / defineProperties: null, строка, функция и RegExp как набор описаний
try { Object.create({}, null); } catch (e) { p(e.constructor.name); }
try { Object.create({}, "hello"); } catch (e) { p(e.constructor.name); }
var pf = function () {}; pf.prop = { value: 12, enumerable: true };
p(Object.create({}, pf).prop);
var order = [];
var dp = {}; Object.defineProperty(dp, "a", { get() { order.push("a"); return { value: 1 }; }, enumerable: true });
Object.defineProperty(dp, "b", { get() { order.push("b"); throw new RangeError("x"); }, enumerable: true });
var tgt = {};
try { Object.defineProperties(tgt, dp); } catch (e) { p(e.constructor.name + "|" + order.join() + "|" + tgt.hasOwnProperty("a")); }
var sy = Symbol("t"); var sp = { [sy]: { value: 3 } };
p(Object.defineProperties({}, sp)[sy]);
p((1.45).toFixed(1) + " " + (2.5).toFixed(0) + " " + (0.5).toFixed(0) + " " + (1.005).toFixed(2));
// именованный класс-выражение в значении по умолчанию и функция как ключ
function dd([cls = class {}, xCls = class X {}] = []) { return cls.name + "|" + xCls.name; }
p(dd());
var CF = class { [function () {}] = 1; static [function () {}] = 2; };
p(new CF()[function () {}] + " " + CF[String(function () {})]);
