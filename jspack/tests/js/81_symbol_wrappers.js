'use strict';
function t(f) { try { var r = f(); console.log(typeof r === 'symbol' ? 'sym:' + r.toString() : r); } catch (e) { console.log(e.constructor.name); } }
// запись свойства в примитив в строгом режиме
t(() => { var s = 'abc'; s.a = 1; });
t(() => { var s = 5; s.a = 1; });
t(() => { var s = Symbol(); s.a = 1; });
t(() => { var s = Symbol(); s.toString = 1; });
t(() => { var s = 'abc'; s[1] = 'x'; });
t(() => { var s = true; s.x = 1; });
Object.defineProperty(Number.prototype, 'sx', { set: function (v) { globalThis.got = typeof this + v; }, configurable: true });
t(() => { (5).sx = 'z'; return globalThis.got; });
// символ как число и строка
t(() => +Symbol());
t(() => Symbol() + 1);
t(() => Symbol() <= '');
t(() => Math.abs(Symbol()));
t(() => `${Symbol()}`);
t(() => Number(Symbol()));
t(() => Symbol(Symbol()));
t(() => Symbol.for(Symbol()));
// обёртка Symbol
var w = Object(Symbol('66'));
t(() => w.toString());
t(() => w.valueOf());
t(() => w.description);
t(() => Symbol.prototype.valueOf.call({}));
t(() => Symbol.prototype.valueOf.call(1));
t(() => Symbol.prototype.toString.call(null));
t(() => Object.getOwnPropertyDescriptor(Symbol.prototype, 'description').get.call(Object(Symbol('test'))));
t(() => Symbol.prototype[Symbol.toPrimitive].name);
t(() => Symbol.prototype[Symbol.toPrimitive].length);
t(() => Symbol.prototype[Symbol.toPrimitive].call(w) === w.valueOf());
t(() => Symbol.prototype[Symbol.toStringTag]);
t(() => Object.prototype.toString.call(Symbol()));
var d = Object.getOwnPropertyDescriptor(Symbol.prototype, Symbol.toPrimitive);
console.log(d.writable, d.configurable, d.enumerable);
// известные символы нельзя менять
var d2 = Object.getOwnPropertyDescriptor(Symbol, 'iterator');
console.log(d2.writable, d2.configurable, d2.enumerable);
t(() => { Symbol.iterator = 1; });
// переопределённый toPrimitive у обёртки
Object.defineProperty(Symbol.prototype, Symbol.toPrimitive, { value: undefined });
t(() => +Object(Symbol()));
t(() => Object(Symbol()) <= '');
t(() => `${Object(Symbol('q'))}`);
