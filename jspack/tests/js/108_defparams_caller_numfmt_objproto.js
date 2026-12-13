// arguments/this в значениях параметров, caller/arguments у Function.prototype, повторная инициализация #x,
// toExponential/toPrecision/toFixed, методы Object.prototype на null/undefined и символьные ключи
function f1(a = arguments.length) { return a; }
p(f1(), f1(5));
function f2(a = typeof new.target) { return a; }
p(f2(), new f2() instanceof f2);
var o3 = { m(a = this.v) { return a; }, v: 7 };
p(o3.m(), o3.m(1));
var d = Object.getOwnPropertyDescriptor(Function.prototype, 'caller');
p(typeof d.get, typeof d.set, d.configurable);
try { (function () { 'use strict'; }).caller; } catch (e) { p(e.constructor.name); }
try { Function.prototype.arguments = 1; } catch (e) { p(e.constructor.name); }
function sl() {}
p(sl.caller === null, sl.arguments === null);
class B { constructor(o) { return o; } }
class C extends B { #x = 1; static has(o) { return #x in o; } }
var t = {}; new C(t);
try { new C(t); } catch (e) { p(e.constructor.name); }
p(C.has(t));
p((0).toExponential(), (-0).toExponential(2), (-0).toPrecision(3), (0).toFixed(2));
p((2.5).toPrecision(1), (1.25).toExponential(1), (1.45).toFixed(1), (123.456).toPrecision(4));
p((25).toExponential(0), (35).toPrecision(1), (1e21).toPrecision(3));
try { (1).toFixed(Symbol()); } catch (e) { p(e.constructor.name); }
try { (1).toPrecision(1n); } catch (e) { p(e.constructor.name); }
try { Number.prototype.toFixed.call({}, 1); } catch (e) { p(e.constructor.name); }
try { Object.prototype.hasOwnProperty.call(null, 'a'); } catch (e) { p(e.constructor.name); }
try { Object.prototype.propertyIsEnumerable.call(undefined, 'a'); } catch (e) { p(e.constructor.name); }
try { Object.prototype.isPrototypeOf.call(null, {}); } catch (e) { p(e.constructor.name); }
p(Object.prototype.isPrototypeOf.call(null, 1));
var sy = Symbol('k');
var key = { [Symbol.toPrimitive]() { return sy; } };
var ob = { [sy]: 1 };
p(Object.prototype.hasOwnProperty.call(ob, key), Object.prototype.propertyIsEnumerable.call(ob, key));
var pd = Object.getOwnPropertyDescriptor(Object.prototype, '__proto__');
p(pd.get.name, pd.set.name, pd.set.length);
try { pd.set.call(undefined, {}); } catch (e) { p(e.constructor.name); }
try { pd.set.call(null); } catch (e) { p(e.constructor.name); }
var thr = () => { throw new RangeError('x'); };
try { pd.get.call(new Proxy({}, { getPrototypeOf: thr })); } catch (e) { p(e.constructor.name); }
try { Object.prototype.isPrototypeOf.call([], new Proxy({}, { getPrototypeOf: thr })); } catch (e) { p(e.constructor.name); }
var proxyProto = [];
p(proxyProto.isPrototypeOf(new Proxy({}, { getPrototypeOf() { return proxyProto; } })));
p(Object.prototype.toString.call(1n), Object.prototype.toString.call(Symbol()), Object.prototype.toString.call(new Map()));
p(Object.prototype.toString.call({ [Symbol.toStringTag]: 5 }), Object.prototype.toString.call({ [Symbol.toStringTag]: 'Q' }));
