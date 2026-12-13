// Array.prototype.map/filter/slice/splice/concat/flat/flatMap и Symbol.species
class MyA extends Array {}
var m = new MyA(1, 2, 3);
for (var n of ["map", "filter", "slice", "splice", "concat", "flat", "flatMap"]) {
  var r = m.slice()[n](n == "map" || n == "filter" || n == "flatMap" ? x => x : undefined);
  console.log(n, r instanceof MyA, r.constructor === MyA, JSON.stringify(r));
}
class NoSp extends Array { static get [Symbol.species]() { return Array; } }
var r = new NoSp(1, 2).map(x => x * 2); console.log(r instanceof NoSp, r instanceof Array, JSON.stringify(r));
var a = [1, 2, 3]; a.constructor = { [Symbol.species]: function (n) { this.made = n; } };
var r = a.map(x => x + 1); console.log(r.made, r[0], r[2], r.length);
r = a.filter(x => x > 1); console.log(r.made, r[0], r[1], r.length);
r = a.slice(1); console.log(r.made, r[0], r.length);
r = a.concat([9]); console.log(r.made, r[3], r.length);
a.constructor = undefined; console.log(Array.isArray(a.map(x => x)));
a.constructor = { [Symbol.species]: null }; console.log(Array.isArray(a.map(x => x)));
a.constructor = 1; try { a.map(x => x); } catch (e) { console.log(e instanceof TypeError); }
a.constructor = { [Symbol.species]: 5 }; try { a.map(x => x); } catch (e) { console.log(e instanceof TypeError); }
a.constructor = { get [Symbol.species]() { throw new RangeError("sp"); } }; try { a.slice(); } catch (e) { console.log(e.name); }
console.log(Array[Symbol.species] === Array, Object.getOwnPropertyDescriptor(Array, Symbol.species).get.name);
