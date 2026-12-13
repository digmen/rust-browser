function t(f){ try{ f(); console.log("no error"); }catch(e){ console.log(e.constructor.name); } }
function f1(a = b, b){ return a; }
t(()=>f1());
function f2(a = a){ }
t(()=>f2());
class C { m(a = b, b){ } }
t(()=>new C().m());
t(()=>((a = b, b) => a)());
function f3(a, b = a){ return b; }
console.log(f3(5));
function f4(a = b, b){ return a; }
console.log(f4(1));
function f5(a, b = () => a, c = b()) { return c; }
console.log(f5(7));
function f6(a = 1, [b] = [a + 1], { c } = { c: b + 1 }) { return a + b + c; }
console.log(f6());
