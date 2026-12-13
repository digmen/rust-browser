// Протокол RegExp: геттеры флагов, source, Symbol.* методы, подклассы и «поддельные» объекты
var out = [];
function p(x) { console.log(x); }
var re = /a\/b[/]\n/gi;
p(re.source); p(re.flags); p(re.global + "," + re.ignoreCase + "," + re.multiline + "," + re.sticky + "," + re.unicode + "," + re.dotAll + "," + re.hasIndices);
p(new RegExp("").source); p(String(new RegExp("/")));
p(RegExp.prototype.source); p(RegExp.prototype.global); p(RegExp.prototype.flags); p(String(RegExp.prototype));
try { Object.getOwnPropertyDescriptor(RegExp.prototype, "global").get.call({}); } catch (e) { p(e.constructor.name); }
p(Object.getOwnPropertyDescriptor(RegExp.prototype, "global").get.name);
p(RegExp.prototype[Symbol.replace].name + " " + RegExp.prototype[Symbol.split].length);
p("abcabc".replace(/b/g, "[$&|$`|$']"));
p("aaa".replace(/a/y, "x"));
p("a1b22c".split(/(\d)/).join("|"));
p("abc".match(/(?<x>b)/).groups.x);
p([..."a1b2".matchAll(/\d/g)].map(function (m) { return m[0] + m.index; }).join());
p("abc".search(/c/));
var fake = { exec: function (s) { return null; }, flags: "", global: false };
p(RegExp.prototype[Symbol.match].call(fake, "x"));
var o = {}; o[Symbol.replace] = function (s, r) { return "custom:" + s + r; };
p("abc".replace(o, "Z"));
class R extends RegExp { exec(s) { p("exec " + s); return super.exec(s); } }
p(new R("b").test("abc"));
p("abc".replace(new R("b", "g"), "-"));
p(R[Symbol.species] === R);
p(Object.prototype.toString.call(/x/));
p(RegExp.prototype[Symbol.matchAll].name);
try { "a".matchAll(/a/); } catch (e) { p(e.constructor.name); }
try { "a".replaceAll(/a/, "b"); } catch (e) { p(e.constructor.name); }
