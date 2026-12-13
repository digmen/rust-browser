console.log(eval('"migr"'), eval('"a"; 5'), eval('"u"; "v"'), eval("'use strict'; 7"), eval('"x"') === "x");
var o = { source: "ab", flags: "g" }; o[Symbol.match] = true;
var r = new RegExp(o); console.log(r.source, r.flags, r === o);
var r2 = RegExp(/x/g); console.log(r2.flags, RegExp(r2) === r2, new RegExp(r2) === r2, RegExp(r2, "i") === r2);
console.log(new RegExp({ toString: function () { return "q+"; } }, { toString: function () { return "i"; } }).test("QQ"));
try { new RegExp({ toString: function () { throw "boom"; } }); } catch (e) { console.log(e); }
for (const p of ["x{1}{1,}", "a{2,3}", "{1}", "x{", "a{,5}", "]", "}"]) { try { new RegExp(p); console.log(p, "ok"); } catch (e) { console.log(p, e.name); } }
for (const p of ["]", "}", "{", "a{", "\\-"]) { try { new RegExp(p, "u"); console.log(p, "u ok"); } catch (e) { console.log(p, "u", e.name); } }
var d = Object.getOwnPropertyDescriptor(/a/, "lastIndex"); console.log(d.value, d.writable, d.enumerable, d.configurable);
for (const f of ["migr", "gg", "gimsuyd", "uv"]) { try { new RegExp("a", f); console.log(f, "ok"); } catch (e) { console.log(f, e.name); } }
