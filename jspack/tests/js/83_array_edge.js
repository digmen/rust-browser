// края Array.prototype: живые итераторы, дырки, замороженные массивы, indexOf/lastIndexOf, примитивы как this
function t(name, f) { try { console.log(name, f()); } catch (e) { console.log(name, 'ERR', e.constructor.name); } }

t('proto-length', () => Array.prototype.length);
t('iter-push', () => { var a = [1, 2, 3], r = []; for (var x of a) { r.push(x); if (a.length < 6) a.push(x * 10); } return r.join(); });
t('iter-values-live', () => { var b = [1, 2, 3], it = b.values(); it.next(); b.push(4); return [...it].join(); });
t('iter-keys-shrink', () => { var c = [1, 2], it = c.keys(); it.next(); c.length = 0; return it.next().done; });
t('iter-done-sticky', () => { var f = [1], g = f[Symbol.iterator](); g.next(); g.next(); f.push(2); return g.next().done; });
t('iter-entries', () => { var e = ['a', 'b'].entries(); var x = e.next().value; return x[0] + x[1]; });
t('iter-tag', () => Object.prototype.toString.call([].values()));

t('copy-holes-reversed', () => [1, , 3].toReversed().hasOwnProperty(1));
t('copy-holes-sorted', () => [1, , 3].toSorted().hasOwnProperty(2));
t('copy-holes-with', () => [1, , 3].with(0, 5).hasOwnProperty(1));
t('copy-holes-spliced', () => [1, , 3].toSpliced(0, 0).hasOwnProperty(1));
t('at-hole', () => { var a = [1, 2, 3, 4, , 5]; return a.at(4) === undefined && Object.is(a.at(4), undefined); });

t('proto-index-pop', () => { Array.prototype[1] = 'p'; try { var x = [0]; x.length = 2; return x.pop(); } finally { delete Array.prototype[1]; } });
t('proto-index-join', () => { Array.prototype[1] = 'p'; try { var x = [0]; x.length = 2; return x.join(); } finally { delete Array.prototype[1]; } });
t('proto-index-spread', () => { Array.prototype[1] = 'p'; try { var x = [0]; x.length = 2; return [...x].join(); } finally { delete Array.prototype[1]; } });
t('proto-index-slice', () => { Array.prototype[1] = 'p'; try { var x = [0]; x.length = 2; return x.slice().hasOwnProperty('1'); } finally { delete Array.prototype[1]; } });

t('frozen-push', () => Object.freeze([1]).push(2));
t('frozen-pop', () => Object.freeze([1]).pop());
t('frozen-reverse-one', () => Object.freeze([1]).reverse().length);
t('frozen-reverse-two', () => Object.freeze([1, 2]).reverse());
t('frozen-copyWithin', () => Object.freeze([1, 2, 3]).copyWithin(0, 1));
t('ro-length-push', () => { var a = [1, 2]; Object.defineProperty(a, 'length', { writable: false }); return a.push(3); });
t('ro-length-pop', () => { var a = [1, 2]; Object.defineProperty(a, 'length', { writable: false }); return a.pop(); });
t('ro-length-unshift', () => { var a = [1, 2]; Object.defineProperty(a, 'length', { writable: false }); return a.unshift(0); });
t('ro-length-index', () => { 'use strict'; var a = [1, 2]; Object.defineProperty(a, 'length', { writable: false }); a[5] = 1; return a.length; });
t('ro-elem-fill', () => { var a = [1]; Object.defineProperty(a, 0, { writable: false }); return a.fill(2); });

t('lastIndexOf-NaN', () => [0, true].lastIndexOf(true, NaN));
t('lastIndexOf-undefined', () => [1, 2].lastIndexOf(2, undefined));
t('lastIndexOf-neg', () => [0, 1, 2].lastIndexOf(0, -3));
t('lastIndexOf-str', () => [0, 1, 2].lastIndexOf(2, '01'));
t('indexOf-undefined', () => [1, 2, 1].indexOf(1, undefined));

t('symbol-at', () => [1].at(Symbol()));
t('symbol-slice', () => [1].slice(Symbol()));
t('symbol-copyWithin', () => [1].copyWithin(Symbol()));
t('bool-find', () => Array.prototype.find.call(true, () => true));
t('bool-join', () => Array.prototype.join.call(true));
t('num-slice', () => Array.prototype.slice.call(5).length);

t('unscopables', () => Object.keys(Array.prototype[Symbol.unscopables]).length);
t('unscopables-proto', () => Object.getPrototypeOf(Array.prototype[Symbol.unscopables]));
t('tag-json', () => Object.prototype.toString.call(JSON));
t('tag-console', () => Object.prototype.toString.call(console));
t('tag-genfn', () => Object.prototype.toString.call(function* () {}));
t('tag-asyncfn', () => Object.prototype.toString.call(async function () {}));
t('tag-array-own', () => { var a = []; a[Symbol.toStringTag] = 'X'; return Object.prototype.toString.call(a); });
t('tag-class-static', () => { class K { static get [Symbol.toStringTag]() { return 'KK'; } } return Object.prototype.toString.call(K); });
