// array-like с length до 2**53-1: slice/splice/includes не перебирают всё подряд, результат как в Chrome.
var P = Array.prototype;
function rangeErr(f) { try { f(); return "нет ошибки"; } catch (e) { return e.constructor.name; } }
console.log(rangeErr(function () { var o = { 0: "x", 4294967295: "y", length: 4294967296 }; P.slice.call(o, 0, 4294967296); }));
console.log(rangeErr(function () { var o = { 0: "x", 4294967296: "y", length: 4294967297 }; P.slice.call(o, 0); }));
var calls = 0;
var big = Object.defineProperty({}, "length", { get: function () { return 4294967296; }, set: function () { calls++; } });
console.log(rangeErr(function () { P.splice.call(big, 0); }), calls);
var proxy = new Proxy([], { get: function (t, k) { return k === "length" ? 4294967296 : t[k]; } });
console.log(rangeErr(function () { P.slice.call(proxy); }));
var arrayLike = { "9007199254740988": "a", "9007199254740989": "b", "9007199254740990": "c", "9007199254740991": "d", length: 2 ** 53 + 2 };
console.log(JSON.stringify(P.slice.call(arrayLike, 9007199254740989)));
console.log(JSON.stringify(P.slice.call(arrayLike, 9007199254740989, 9007199254740990)));
console.log(JSON.stringify(P.slice.call(arrayLike, -2)));
console.log(JSON.stringify(P.slice.call(arrayLike, -2, -1)));
var o = { 0: "a", 1: "b", "9007199254740990": "c", "9007199254740991": "d", length: 9007199254740991 };
console.log(P.includes.call(o, "c", 9007199254740990), P.includes.call(o, "d", 9007199254740990), P.includes.call(o, "a"));
o.length = Infinity;
console.log(P.includes.call(o, "c", 9007199254740990), P.includes.call(o, "d", 9007199254740990));
console.log(P.lastIndexOf.call(o, "c"), P.lastIndexOf.call(o, "c", 9007199254740990), P.indexOf.call(o, "b"));
