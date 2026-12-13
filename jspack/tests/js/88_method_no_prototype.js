class A { m() {} static s() {} get g() { return 1; } set g(v) {} *gen() {} async am() {} constructor() {} }
var o = { m() {}, get g() { return 1; }, *gen() {}, async am() {}, f: function () {}, a: () => 1 };
console.log('prototype' in A.prototype.m, A.prototype.m.hasOwnProperty('prototype'), typeof A.prototype.m.prototype);
console.log('prototype' in A.s, 'prototype' in o.m, 'prototype' in o.am, 'prototype' in o.a);
console.log('prototype' in A.prototype.gen, 'prototype' in o.gen, 'prototype' in o.f, 'prototype' in A);
console.log(Object.getOwnPropertyNames(A.prototype.m).join(), Object.getOwnPropertyNames(o.m).join());
var d = Object.getOwnPropertyDescriptor(A.prototype, 'g');
console.log('prototype' in d.get, 'prototype' in d.set);
try { new A.prototype.m(); } catch (e) { console.log(e.constructor.name); }
try { new o.m(); } catch (e) { console.log(e.constructor.name); }
console.log(typeof o.gen.prototype, typeof o.f.prototype);
