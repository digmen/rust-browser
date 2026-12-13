// Promise.allKeyed / allSettledKeyed (предложение «await dictionary»; в node 22 их нет, эталон по тексту предложения)
var s = Symbol('s');
var input = { a: 1, b: Promise.resolve(2), c: { then: function (f) { f(3); } } };
input[s] = Promise.resolve(4);
Object.defineProperty(input, 'hidden', { value: 5, enumerable: false });
Promise.allKeyed(input).then(function (r) {
  console.log(Object.getPrototypeOf(r) === null, Object.keys(r).join(), r.a, r.b, r.c, r[s], 'hidden' in r);
});
Promise.allKeyed({ x: Promise.reject(new Error('no')), y: 1 }).catch(function (e) { console.log('rej', e.message); });
Promise.allSettledKeyed({ x: Promise.reject(7), y: 1 }).then(function (r) {
  console.log(r.x.status, r.x.reason, r.y.status, r.y.value);
});
Promise.allKeyed({}).then(function (r) { console.log('empty', Object.keys(r).length); });
Promise.allKeyed(1).catch(function (e) { console.log(e instanceof TypeError); });
console.log(Promise.allKeyed.length, Promise.allKeyed.name, Promise.allSettledKeyed.length, Promise.allSettledKeyed.name);
try { new Promise.allKeyed({}); } catch (e) { console.log(e instanceof TypeError); }
