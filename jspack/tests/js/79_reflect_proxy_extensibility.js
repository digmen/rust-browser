function t(f) { try { return String(f()); } catch (e) { return e.name; } }
console.log(t(function(){ return Reflect.get(1, 'a') }), t(function(){ return Reflect.has(Symbol(), 'a') }), t(function(){ return Reflect.ownKeys('s') }));
console.log(t(function(){ return Reflect.getPrototypeOf(null) }), t(function(){ return Reflect.getOwnPropertyDescriptor(1, 'a') }));
console.log(t(function(){ return Reflect.apply(function(){}, null) }), t(function(){ return Reflect.construct(function(){}, 1) }));
console.log(Reflect.apply(function(){ return arguments.length }, null, { length: 3 }));
var o = {}; console.log(Reflect.preventExtensions(o), Reflect.isExtensible(o), Reflect.setPrototypeOf(o, {}), Reflect.setPrototypeOf(o, Object.prototype));
var o2 = Object.create(null); Object.preventExtensions(o2); console.log(Reflect.setPrototypeOf(o2, null), Reflect.setPrototypeOf(o2, {}));
var c = {}; console.log(Reflect.setPrototypeOf(c, c), t(function(){ return Reflect.setPrototypeOf(c, 1) }));
var recv = {}; Object.defineProperty(recv, 'p', { writable: false, value: 42 });
console.log(Reflect.set({}, 'p', 1, recv), recv.p, Reflect.set({}, 'q', 1, 5));
var acc = {}; Object.defineProperty(acc, 'p', { set: function(){}, configurable: true });
console.log(Reflect.set({}, 'p', 1, acc), Reflect.set({ p: 1 }, 'p', 2, acc));
var r2 = {}; console.log(Reflect.set({}, 'z', 9, r2), r2.z, Reflect.defineProperty(Object.freeze({}), 'a', { value: 1 }));
console.log(t(function(){ return Reflect.defineProperty({}, { toString: function(){ throw new RangeError() } }, {}) }));
var log = [];
var p = new Proxy({}, {
  isExtensible: function(t) { log.push('isExt'); return Object.isExtensible(t); },
  preventExtensions: function(t) { log.push('prevent'); Object.preventExtensions(t); return true; },
  setPrototypeOf: function(t, pr) { log.push('setProto'); return Reflect.setPrototypeOf(t, pr); },
  getPrototypeOf: function(t) { log.push('getProto'); return Reflect.getPrototypeOf(t); }
});
console.log(Object.isExtensible(p), Reflect.isExtensible(p), Object.preventExtensions(p) === p, Reflect.isExtensible(p), Reflect.setPrototypeOf(p, null), Object.getPrototypeOf(p) === Object.prototype);
console.log(log.join());
var bad = new Proxy({}, { isExtensible: function() { return false }, preventExtensions: function() { return true }, getPrototypeOf: function() { return 1 } });
console.log(t(function(){ return Object.isExtensible(bad) }), t(function(){ return Object.preventExtensions(bad) }), t(function(){ return Object.getPrototypeOf(bad) }));
var fp = new Proxy({}, { preventExtensions: function() { return false } });
console.log(Reflect.preventExtensions(fp), t(function(){ return Object.preventExtensions(fp) }));
var ne = Object.preventExtensions({}); var sp = new Proxy(ne, { getPrototypeOf: function() { return Array.prototype }, setPrototypeOf: function() { return true } });
console.log(t(function(){ return Object.getPrototypeOf(sp) }), t(function(){ return Reflect.setPrototypeOf(sp, {}) }));
var rv = Proxy.revocable({}, {}); rv.revoke();
console.log(t(function(){ return Object.isExtensible(rv.proxy) }), t(function(){ return Reflect.preventExtensions(rv.proxy) }));
