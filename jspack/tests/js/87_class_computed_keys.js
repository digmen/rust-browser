var log = [];
function k(n) { log.push('k' + n); return n; }
class C {
  [k('a')] = 1;
  [k('b')]() { return 2; }
  static [k('c')] = 3;
  [k('d')] = (log.push('init-d'), 4);
  static m() {}
  [k('e')];
}
log.push('defined');
var c1 = new C(), c2 = new C();
log.push(c1.a, c1.d, C.c, c2.a, 'e' in c1, c1.b());
var obj = { [Symbol.toPrimitive]() { throw new RangeError('x'); } };
try { class D { [obj] } log.push('no'); } catch (e) { log.push(e.name); }
var kk = { toString() { log.push('ts'); return 'zz'; } };
class E { [kk] = 5; }
log.push('E');
var e1 = new E(); new E();
log.push(e1.zz);
class F { static [k('s')] = function(){}; }
log.push(F.s.name);
console.log(log.join(','));
// yield*: метод next читается один раз при получении итератора
var l2 = [];
var it = { [Symbol.iterator]() { return this; }, get next() { l2.push('get next'); var n = 0; return function() { l2.push('call next'); return { done: ++n > 2, value: n }; }; } };
function* gen() { yield* it; }
for (var x of gen()) l2.push('v' + x);
console.log(l2.join(','));
async function* ag() { yield* it; }
(async function() { var r = []; for await (var y of ag()) r.push(y); console.log(l2.join(',') + '|' + r.join()); })();
