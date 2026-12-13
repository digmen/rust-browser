// обёртки примитивов: forEach на строке/булеве, valueOf, toString-тег, split с объектом-this и объектом-разделителем
var r = [];
function cb(v, i, o) { r.push(typeof o + ":" + (o instanceof Boolean) + ":" + (o instanceof String)); }
Array.prototype.forEach.call(false, cb); console.log(r.join());
r = []; Array.prototype.forEach.call("ab", cb); console.log(r.join());
console.log(Array.prototype.map.call("abc", function (c) { return c + c; }).join());
console.log(Object.prototype.toString.call(Object(1)), Object.prototype.toString.call(Object(false)), Object.prototype.toString.call(Object("s")));
var b = Object(false); console.log(typeof b.valueOf(), b.valueOf() === false, Object(7).valueOf() === 7);
try { Number.prototype.valueOf.call(true); } catch (e) { console.log(e.name); }
try { Boolean.prototype.valueOf.call(1); } catch (e) { console.log(e.name); }
var o = new String("abc"); console.log(0 in o, 3 in o, "length" in o);
var n = new Number(100111122133144155); Number.prototype.split = String.prototype.split;
console.log(JSON.stringify(n.split(1, 100)), JSON.stringify((12345).split(3)));
var s = { toString: function () { return "x-y"; } };
console.log(JSON.stringify("x-y-z".split(s, 2)), JSON.stringify(String.prototype.split.call(s, "-")));
console.log("a-b".replace({ toString: function () { return "-"; } }, "+"));
