// Цикл в массиве: повторный вход при превращении в строку даёт пустую строку (как в Chrome), без падения по стеку.
var a = []; a[0] = a;
console.log(JSON.stringify(String(a)));
console.log(JSON.stringify(a.join()));
console.log(JSON.stringify(a + ""));
console.log(JSON.stringify(a.toString()));
var b = [1, [2]]; b[1].push(b);
console.log(String(b));
console.log(b.join("-"));
var c = [1]; c.push(c, 3);
console.log(c.join("|"));
// один и тот же вложенный массив дважды подряд — не цикл
var d = [7]; var e = [d, d, [d]];
console.log(String(e));
// после цикла состояние защиты чистое: повторный вызов даёт тот же результат
console.log(JSON.stringify(String(a)), String(e));
