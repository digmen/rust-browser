var {cover = function(){}, arrow=()=>{}, cls=class{}} = {};
console.log(cover.name, arrow.name, cls.name);
var [a1 = function(){}] = [];
var o = {['k'+1]: function(){}, [Symbol('q')]: function(){}, g: function(){}};
console.log(a1.name, o.k1.name, o[Object.getOwnPropertySymbols(o)[0]].name, o.g.name);
var z; z ||= function(){}; console.log(z.name);
function f(p = function(){}) { return p.name } console.log(f());
var s = Symbol('d');
class C { static [s]() {} ['m'+1]() {} get g() { return 1 } static set h(v) {} get [s]() { return 1 } static x = function(){}; y = () => {}; }
var o = {get a() { return 1 }, set a(v) {}, get [s]() { return 1 }, m() {}, async *ag() {}, ['c']: class {}, ['d']: () => 1};
var d = Object.getOwnPropertyDescriptor;
console.log(C[s].name, C.prototype.m1.name, d(C.prototype,'g').get.name, d(C,'h').set.name, d(C.prototype, s).get.name, C.x.name, new C().y.name);
console.log(d(o,'a').get.name, d(o,'a').set.name, d(o,s).get.name, o.m.name, o.ag.name, o.c.name, o.d.name);
var f = function(){}; var {x: xx = function(){}} = {}; console.log(f.name, xx.name);
console.log((function(){}).name === '', (class{}).name === '', (()=>{}).name);
