// import * as: объект пространства имён
import * as ns from './_counter.mjs';
console.log(Object.keys(ns).join());
console.log(Object.prototype.toString.call(ns));
console.log(Object.getPrototypeOf(ns) === null, Object.isExtensible(ns));
console.log(ns.name, ns.count);
ns.inc();
console.log(ns.count);
console.log(typeof ns.default, ns.default());
console.log('count' in ns, 'nope' in ns, ns.nope);
try { 'use strict'; ns.count = 5; console.log('записалось'); } catch (e) { console.log(e.constructor.name); }
