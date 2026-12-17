// имя, объявленное в блоке ниже по тексту, не должно заслонять внешнюю переменную выше него
var s = a => a + 1;
function pat(e) { let d = e.map(x => s(x)); for (let [r, s] of e.entries()) {} return d }
function inner(e) { let d = e.map(x => s(x)); for (let t of e) { let s = t } return d }
function direct() { var a = s(1); { const s = 10; a += s } return a + s(2) }
function klass() { var a = s(1); { class s {} a = a + typeof s } return a + s(2) }
function caught() { var a = s(1); try { throw 7 } catch (s) { a += s } return a + s(2) }
function outer() { let v = () => "из объемлющей"; function q() { var a = v(); if (a) { let v = 1; a += v } return a + v() } return q() }
function loops() { var f = [], a = s(0); for (var i = 0; i < 3; i++) { let s = i; f.push(() => s) } return a + ":" + f.map(g => g()).join() + ":" + s(5) }
function sw(k) { var a = s(k); switch (k) { case 1: { let s = 100; a += s } break; default: let q = s(q_()); a += q } return a }
function q_() { return 40 }
function gone() { { let onlyHere = 1 } return typeof onlyHere }
console.log(String(pat([1, 2])), String(inner([1, 2])), direct(), klass(), caught());
console.log(outer(), loops(), sw(1), sw(2), gone());
var g = "внешняя";
{ let h = () => g; { let g = "блочная"; console.log(h(), g) } }
