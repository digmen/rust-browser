// Прямой eval видит локальные переменные, this и arguments; косвенный — только глобальные
function p(x) { console.log(x); }
function f() { var x = 1; return eval("x + 1"); } p(f());
function g() { eval("var y = 5"); return typeof y + ":" + y; } p(g());
function h(a) { return eval("a * 2"); } p(h(4));
function k() { let l = 2; return (() => eval("l + 1"))(); } p(k());
function n() { return eval("arguments.length"); } p(n(1, 2, 3));
function o() { return eval("this.v"); } p(o.call({ v: 9 }));
function q() { eval("function inner() { return 7 }"); return inner(); } p(q());
function r() { "use strict"; eval("var s = 1"); return typeof s; } p(r());
function w() { var z = 1; eval("z = z + 10"); return z; } p(w());
function c() { var a = 1; return eval("var a = 2; a") + ":" + a; } p(c());
function d() { return eval("1; if (true) { 2 } else { 3 }"); } p(d());
function e1() { var x = "local"; var ie = eval; return ie("typeof x"); } p(e1());
function e2() { try { eval("let t = 1; var u ="); } catch (e) { return e.name; } } p(e2());
function e3() { return eval(42) + ":" + eval() + ":" + typeof eval("(function(){})"); } p(e3());
function e4() { var v = 1; eval("var v2 = v + 1"); return v2; } p(e4());
function e5() { var fns = []; for (var i = 0; i < 3; i++) { fns.push(eval("(function(){ return i })")); } return fns.map(function (f) { return f(); }).join(); } p(e5());
function e6() { eval("let hid = 1"); return typeof hid; } p(e6());
class A { m() { return eval("this.constructor.name"); } } p(new A().m());
