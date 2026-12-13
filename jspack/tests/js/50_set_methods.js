// Set.prototype: union, intersection, difference, symmetricDifference, isSubsetOf, isSupersetOf, isDisjointFrom
const A = new Set([1, 2, 3, 4]), B = new Set([3, 4, 5, 6, 7]);
const sh = s => '[' + [...s].join(',') + ']';
console.log(sh(A.union(B)), sh(A.intersection(B)), sh(A.difference(B)), sh(A.symmetricDifference(B)));
console.log(A.isSubsetOf(B), new Set([3]).isSubsetOf(B), B.isSupersetOf(new Set([3, 4])), A.isDisjointFrom(new Set([9])), A.isDisjointFrom(B));
console.log(sh(B.intersection(A)), sh(B.difference(A)), sh(B.symmetricDifference(A)));
console.log(A.union(B) instanceof Set, A.union(B) !== A);
// длины и имена
for (const k of ['union','intersection','difference','symmetricDifference','isSubsetOf','isSupersetOf','isDisjointFrom'])
  console.log(k, Set.prototype[k].length, Set.prototype[k].name);
// set-подобный объект
const like = { size: 2, has: v => v === 1 || v === 9, keys: () => [1, 9][Symbol.iterator]() };
console.log(sh(A.union(like)), sh(A.intersection(like)), sh(A.difference(like)), sh(A.symmetricDifference(like)));
console.log(A.isSupersetOf({ size: 1, has() { return true; }, keys() { return [2][Symbol.iterator](); } }));
// Map тоже подходит как другой
console.log(sh(A.intersection(new Map([[2, 'x'], [8, 'y']]))));
// ошибки
const thr = f => { try { f(); console.log('нет ошибки'); } catch (e) { console.log(e.constructor.name); } };
thr(() => A.union([1, 2]));
thr(() => A.union(5));
thr(() => A.union({ size: NaN, has() {}, keys() {} }));
thr(() => A.union({ size: -1, has() {}, keys() {} }));
thr(() => A.union({ size: 1, has: 1, keys() {} }));
thr(() => A.union({ size: 1, has() {}, keys: 1 }));
thr(() => Set.prototype.union.call({}, A));
thr(() => Set.prototype.union.call(new WeakSet(), A));
thr(() => A.union({ size: 1, has() {}, keys() { return 1; } }));
// -0 приводится к +0
console.log(Object.is([...new Set().union({ size: 1, has() {}, keys() { return [-0][Symbol.iterator](); } })][0], 0));
// закрытие итератора при раннем выходе
let closed = 0;
const it = () => ({ size: 3, has: () => true, keys() { return { i: 0, next() { return { done: false, value: this.i++ }; }, return() { closed++; return {}; } }; } });
console.log(new Set([0]).isSupersetOf(it()), closed);
console.log(new Set([5, 6, 7, 8]).isDisjointFrom({ size: 3, has: () => true, keys() { return { i: 5, next() { return { done: false, value: this.i++ }; }, return() { closed++; return {}; } }; } }), closed);
// порядок вызовов: меньший this обходит себя через has
const log = [];
const spy = { size: 10, has(v) { log.push('has' + v); return v > 1; }, keys() { log.push('keys'); return [][Symbol.iterator](); } };
console.log(sh(new Set([1, 2, 3]).intersection(spy)), log.join(' '));
log.length = 0;
const spy2 = { size: 1, has(v) { log.push('has' + v); return true; }, keys() { log.push('keys'); return [3, 9][Symbol.iterator](); } };
console.log(sh(new Set([1, 2, 3]).intersection(spy2)), log.join(' '));
// изменение this во время обхода
const s = new Set([1, 2, 3]);
const mut = { size: 5, has(v) { if (v === 1) { s.delete(2); s.add(4); } return true; }, keys() { return [][Symbol.iterator](); } };
console.log(sh(s.intersection(mut)));
