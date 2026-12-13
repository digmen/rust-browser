function t(f) { try { return String(f()); } catch (e) { return e.name; } }
var tg = {}; Object.defineProperty(tg, 'ro', { value: 1, writable: false, configurable: false });
Object.defineProperty(tg, 'acc', { set: function(){}, configurable: false });
Object.defineProperty(tg, 'cfg', { value: 5, configurable: true });
var p = new Proxy(tg, {
  get: function(t, k) { return 2; },
  has: function() { return false; },
  deleteProperty: function() { return true; },
  set: function() { return true; },
  defineProperty: function() { return true; },
  getOwnPropertyDescriptor: function(t, k) { return k === 'x' ? { value: 1, configurable: false } : undefined; }
});
console.log(t(function(){ return p.ro }), t(function(){ return p.acc }), t(function(){ return p.cfg }));
console.log(t(function(){ return 'ro' in p }), t(function(){ return 'cfg' in p }), t(function(){ return 'zzz' in p }));
console.log(t(function(){ return delete p.ro }), t(function(){ return delete p.cfg }));
console.log(t(function(){ p.ro = 3; return 'ok' }), t(function(){ p.acc = 3; return 'ok' }), t(function(){ p.cfg = 3; return 'ok' }));
console.log(t(function(){ return Object.defineProperty(p, 'nn', { value: 1, configurable: false }) === p }), t(function(){ return Object.defineProperty(p, 'cfg', { value: 1, configurable: false }) === p }));
console.log(t(function(){ return Object.getOwnPropertyDescriptor(p, 'ro') }), t(function(){ return Object.getOwnPropertyDescriptor(p, 'cfg') }), t(function(){ return Object.getOwnPropertyDescriptor(p, 'x').value }));
var keys = new Proxy({ a: 1 }, { ownKeys: function() { return ['b', 'b'] } });
console.log(t(function(){ return Object.keys(keys) }), t(function(){ return Reflect.ownKeys(new Proxy({}, { ownKeys: function() { return 1 } })) }));
var fz = Object.freeze({ q: 1 });
console.log(t(function(){ return Reflect.ownKeys(new Proxy(fz, { ownKeys: function() { return [] } })) }), t(function(){ return Reflect.ownKeys(new Proxy(fz, { ownKeys: function() { return ['q', 'extra'] } })) }), t(function(){ return Reflect.ownKeys(new Proxy(fz, { ownKeys: function() { return ['q'] } })).join() }));
var s = Symbol('a'); var o = { x: 1 }; o[s] = 2;
console.log(Object.getOwnPropertySymbols(new Proxy(o, {})).length, Object.getOwnPropertyNames(new Proxy(o, {})).join(), Object.getOwnPropertySymbols(class { static [Symbol.iterator]() {} }).length);
var d = { v: 1 }; Object.defineProperty(d, 'nc', { value: 1, configurable: false });
console.log(Reflect.deleteProperty(d, 'nc'), Reflect.deleteProperty(d, 'v'), Reflect.deleteProperty(new Proxy(d, {}), 'nc'));
console.log(t(function(){ 'use strict'; return delete new Proxy({}, { deleteProperty: function() { return false } }).x }));
var calls = []; function F() { calls.push(new.target === NT); } function NT() {}
var pp = new Proxy(F, {}); Reflect.construct(pp, [], NT); Reflect.construct(new Proxy(pp, {}), [], NT);
console.log(calls.join());
