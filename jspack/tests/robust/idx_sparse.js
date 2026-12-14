// defineProperty / defineProperties по индексу 2**32-2 у массива: без падения процесса, length = 2**32-1
var a = [];
Object.defineProperty(a, 4294967294, { value: 100 });
console.log(a.length, a.hasOwnProperty("4294967294"), a[4294967294]);
var b = [];
Object.defineProperties(b, { "4294967294": { value: 7, enumerable: true } });
console.log(b.length, b[4294967294], Object.keys(b).join());
// неперечислимый такой элемент не попадает в Object.keys
var c = [];
Object.defineProperty(c, 4294967294, { value: 1 });
console.log(c.length, Object.keys(c).length, Object.getOwnPropertyDescriptor(c, 4294967294).enumerable);
// обычные элементы не меняются, length считается по дальнему индексу
var d = [1, 2];
Object.defineProperty(d, 4294967294, { value: 3, enumerable: true });
console.log(d.length, d[1], d[4294967294]);
