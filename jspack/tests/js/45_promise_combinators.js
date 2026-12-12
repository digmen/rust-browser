// Promise.all/allSettled/any/race: ленивый обход, закрытие итератора, отказ вместо исключения, сторонние конструкторы
var log = [];
var L = s => log.push(s);
function spyIter(n) { var i = 0; var it = {}; it[Symbol.iterator] = () => ({ next: () => (i < n ? { value: i++, done: false } : { done: true }), return: () => { L('return'); return {}; } }); return it; }
var saved = Promise.resolve;
Promise.resolve = function () { throw new Error('boom'); };
Promise.all(spyIter(3)).catch(e => L('all rej ' + e.message));
Promise.resolve = saved;
Promise.all(5).catch(e => L('notiter ' + e.constructor.name));
Promise.all(undefined).catch(e => L('undef ' + e.constructor.name));
try { Promise.all.call(undefined, []); } catch (e) { L('this undef ' + e.constructor.name); }
// сторонний конструктор: resolve вызывается синхронно, второй вызов элемента игнорируется
var cnt = 0, vals;
function Ctor(ex) { ex(function (v) { cnt++; vals = v; }, function () {}); }
Ctor.resolve = v => v;
var p1 = { then(f) { f('a'); } };
Promise.all.call(Ctor, [p1]);
L('cnt ' + cnt + ' ' + JSON.stringify(vals));
// класс-наследник: статические методы возвращают наследника
class P extends Promise {}
L(P.all([1]) instanceof P); L(P.race([1]) instanceof P); L(P.allSettled([]) instanceof P); L(P.any([1]) instanceof P);
L(P.reject(1).catch(() => {}) instanceof P);
Promise.allSettled([1, Promise.reject(2)]).then(r => L(JSON.stringify(r)));
Promise.any([Promise.reject(1), Promise.reject(2)]).catch(e => L(e.constructor.name + ' ' + e.errors));
Promise.race([new Promise(() => {}), Promise.resolve('r')]).then(v => L('race ' + v));
Promise.all([]).then(v => L('empty ' + JSON.stringify(v)));
Promise.all([1, Promise.resolve(2), { then(f) { f(3); } }]).then(v => L('mix ' + v));
setTimeout(() => console.log(log.join('\n')), 20);
