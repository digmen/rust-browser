// оператор with: чтение, запись, составное присваивание, ++, typeof, delete, вызов с this, @@unscopables
var out = [];
var o = {a: 1, b: 2, f: function(){ return this === o; }};
var a = 100, c = 5;
with (o) {
  out.push(a, b, c);
  a = 10; b += 5; c = 7;
  out.push(a, b, c, f());
  a++; ++b; c--;
  out.push(typeof a, typeof zz, typeof f, delete a, 'a' in o);
  var q = 3;
}
out.push(o.a, o.b, a, c, q, o.q);
var env = {x: 0}; env[Symbol.unscopables] = {x: true};
var x = 'outer';
with (env) { out.push(x); x = 'w'; }
out.push(env.x, x);
function g() { var s = 0; with ({k: 4}) { var h = function(){ return k + 1; }; s = h(); } return s; }
out.push(g());
with ({n: 1}) { with ({m: 2}) { out.push(n + m); n = 9; } }
with ("str") { out.push(length, charAt(1)); }
try { with (null) {} } catch (e) { out.push(e instanceof TypeError); }
with ({y: 1}) { y ||= 5; y &&= 8; out.push(y); }
// строгая функция внутри with: исчезнувшая привязка — ReferenceError
var sc2 = { get pp() { delete this.pp; return 2; } };
with (sc2) {
  (function(){ "use strict"; try { pp ^= 3; out.push('no'); } catch (e) { out.push(e.name); } })();
}
console.log(out.join('|'));
