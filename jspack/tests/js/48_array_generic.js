// Методы Array.prototype на объектах-не-массивах (array-like) и на примитивах
function mk() { return { length: 3, 0: "a", 1: "b", 2: "c" }; }
function show(o) { var r = []; for (var k of Object.keys(o).sort()) r.push(k + "=" + o[k]); return r.join(","); }
var o = mk(); console.log(Array.prototype.push.call(o, "d", "e"), show(o));
o = mk(); console.log(Array.prototype.pop.call(o), show(o));
o = mk(); console.log(Array.prototype.shift.call(o), show(o));
o = mk(); console.log(Array.prototype.unshift.call(o, "x", "y"), show(o));
o = mk(); console.log(JSON.stringify(Array.prototype.splice.call(o, 1, 1, "X", "Y")), show(o));
o = mk(); console.log(Array.prototype.reverse.call(o) === o, show(o));
o = { length: 4, 0: "a", 2: "c" }; Array.prototype.reverse.call(o); console.log(show(o));
o = mk(); Array.prototype.fill.call(o, 0, 1); console.log(show(o));
o = { length: 5, 0: 1, 1: 2, 2: 3, 3: 4, 4: 5 }; Array.prototype.copyWithin.call(o, 0, 3); console.log(show(o));
o = { length: 3, 0: 3, 1: 1, 3: 9, 2: 2 }; Array.prototype.sort.call(o); console.log(show(o));
console.log(Array.prototype.findLast.call(mk(), x => x < "c"), Array.prototype.findLastIndex.call(mk(), x => x < "c"));
console.log(JSON.stringify(Array.prototype.toReversed.call(mk())), JSON.stringify(Array.prototype.toSorted.call({ length: 2, 0: 2, 1: 1 })), JSON.stringify(Array.prototype.with.call(mk(), 1, "Z")), JSON.stringify(Array.prototype.toSpliced.call(mk(), 0, 1)));
console.log(JSON.stringify(Array.prototype.flat.call({ length: 2, 0: [1], 1: 2 })), Array.prototype.toString.call({ join() { return "J"; } }), Array.prototype.toString.call({}));
console.log(Array.prototype.push.call(true), Array.prototype.pop.call(5), JSON.stringify(Array.prototype.splice.call(true)));
try { Array.prototype.push.call({ length: 2 ** 53 - 1 }, 1); } catch (e) { console.log(e instanceof TypeError); }
try { Array.prototype.pop.call(Object.freeze({ length: 1, 0: 1 })); } catch (e) { console.log(e instanceof TypeError); }
