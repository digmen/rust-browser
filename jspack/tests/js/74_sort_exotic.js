// sort на массиве с аксессорами, на примитивах, порядок проверки comparefn; hasOwnProperty не зовёт геттеры; JSON видит геттеры
var array = [undefined, 'c', , 'b', undefined, , 'a', 'd'], n = 0;
Object.defineProperty(array, '2', { get() { n++; array.length = array.length - 2; return this.foo; }, set(v) { this.foo = v; } });
array.sort();
console.log(n, array.length, array[0], array[1], array[3], 5 in array, array.hasOwnProperty('5'), array.hasOwnProperty('2'), n);
var g = [1, 2, 3]; var c = 0;
Object.defineProperty(g, 1, { get() { c++; return 9 } });
console.log(g.hasOwnProperty('1'), Object.prototype.propertyIsEnumerable.call(g, 1), c, JSON.stringify(g), c);
for (var v of [false, 0, 1n]) console.log(typeof [].sort.call(v), [].sort.call(v) instanceof Object);
var poisoned = { get length() { throw new RangeError("length") } };
try { [].sort.call(poisoned, null); } catch (e) { console.log(e.name); }
Array.prototype[1] = "P"; var h = [3, , 1]; h.sort(); console.log(h.join(), h.hasOwnProperty(1)); delete Array.prototype[1];
