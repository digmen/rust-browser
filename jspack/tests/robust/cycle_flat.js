// flat(Infinity) на цикле: RangeError, а не аварийное завершение; flat с конечной глубиной работает.
var a = []; a[0] = a;
try { a.flat(Infinity); console.log("нет ошибки"); } catch (e) { console.log(e.constructor.name); }
console.log(a.flat(1).length, a.flat(1)[0] === a);
var b = [1, [2, [3, [4]]]];
console.log(b.flat(Infinity).join());
// вложенность без цикла, но очень глубокая: тоже RangeError (Chrome упирается в предел стека)
var deep = []; for (var i = 0; i < 200000; i++) deep = [deep];
try { deep.flat(Infinity); console.log("нет ошибки"); } catch (e) { console.log(e.constructor.name); }
try { String(deep); console.log("нет ошибки"); } catch (e) { console.log(e.constructor.name); }
