// Что можно вызывать через new / Reflect.construct, и delete/defineProperty на встроенных функциях
function t(f) { try { new f(); return true; } catch (e) { return e instanceof TypeError ? false : "other:" + e; } }
function r(f) { try { Reflect.construct(function () {}, [], f); return true; } catch (e) { return e instanceof TypeError ? false : "other:" + e; } }
var o = { m() {}, get g() { return 1; } };
class K { sm() {} static st() {} }
console.log([t(o.m), t(K), t(K.prototype.sm), t(K.st), t(() => 1), t(function* () {}), t(async function () {}), t(Math.abs), t(function () {}), t(Array), t(Object.getOwnPropertyDescriptor(o, "g").get), t(Symbol), t(async () => {})].join());
console.log([r(o.m), r(K), r(K.prototype.sm), r(() => 1), r(function* () {}), r(Math.abs), r(function () {}), r(Array), r(Symbol), r(Proxy), r(undefined), r({})].join());
try { Reflect.construct(Math.abs, []); } catch (e) { console.log(e instanceof TypeError); }
try { class B extends o.m {} } catch (e) { console.log(e instanceof TypeError); }
console.log(Object.isExtensible(Math.max), delete Math.max.length, Math.max.length, Object.isFrozen(Object.freeze(Math.min)));
