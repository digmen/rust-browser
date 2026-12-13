// Array.prototype.concat по спецификации: любой this, isConcatSpreadable, array-like, species, прокси, типизированные массивы
var o = {0:"a", 1:"b", length:2};
console.log(JSON.stringify([].concat(o)), JSON.stringify(Array.prototype.concat.call(1, 2)), Array.prototype.concat.call(true)[0] instanceof Boolean);
o[Symbol.isConcatSpreadable] = true;
console.log(JSON.stringify([0].concat(o, [3])));
var f = function(){}; f[Symbol.isConcatSpreadable] = true; f.length = 0; console.log([1].concat(f).length);
var re = /a/; re[Symbol.isConcatSpreadable] = true; re.length = 2; re[0] = "x"; console.log(JSON.stringify([].concat(re)));
var ta = new Uint8Array([1,2]); console.log(1 in ta, [].concat(ta).length);
ta[Symbol.isConcatSpreadable] = true; console.log(JSON.stringify([].concat(ta)));
var a = []; Object.defineProperty(a, "constructor", {get(){ throw new RangeError("ctor") }});
try { a.concat(); } catch (e) { console.log(e.name); }
try { a.slice(); } catch (e) { console.log(e.name); }
var calls = [], arr1 = [];
Object.defineProperty(arr1, "constructor", {get(){ calls.push("constructor"); return Array }});
Object.defineProperty(arr1, Symbol.isConcatSpreadable, {get(){ calls.push("spread"); return true }});
console.log(arr1.concat(1).length, calls.join());
var r = Proxy.revocable([], {}); r.revoke();
try { [].concat(r.proxy); } catch (e) { console.log(e.name); }
console.log([].concat(new Proxy([1,2], {})).length);
