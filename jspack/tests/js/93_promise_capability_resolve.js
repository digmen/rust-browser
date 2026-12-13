// NewPromiseCapability: используются функции, пойманные исполнителем стороннего конструктора; резолв итогового массива идёт как обычный resolve
var thrown = { tag: 'boom' };
var P = function (executor) {
  return new Promise(function (_, reject) { executor(function () { throw thrown; }, reject); });
};
P.resolve = Promise.resolve;
Promise.all.call(P, []).then(function () { console.log('fulfilled'); }, function (r) { console.log('rejected', r === thrown); });
Promise.allSettled.call(P, []).then(function () { console.log('fulfilled'); }, function (r) { console.log('rejected2', r === thrown); });
var value = { v: 1 };
var pr;
try {
  Array.prototype.then = function (resolve) { resolve(value); };
  pr = Promise.all([]);
} finally { delete Array.prototype.then; }
pr.then(function (v) { console.log('thenable', v === value); });
class MyP extends Promise {}
MyP.all([1, Promise.resolve(2)]).then(function (a) { console.log('sub', a.join(), a instanceof Array); });
console.log(MyP.resolve(3) instanceof MyP);
