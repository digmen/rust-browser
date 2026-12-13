// super() из стрелки внутри конструктора; new.target через цепочку super и Reflect.construct
class A { constructor() { this.nt = new.target.name; this.a = 1; } }
class C extends A { constructor() { const f = () => super(); f(); this.c = 2; } }
var c = new C();
p(c.nt + "|" + c.a + "|" + c.c + "|" + (c instanceof C));
class D extends A { constructor() { (() => { (() => super())(); })(); } }
p(new D().nt);
class B extends A {}
p(Reflect.construct(A, [], B).nt);
p(Reflect.construct(B, [], A).nt);
function F() { this.k = new.target === G; }
class G extends F {}
p(new G().k);
try { A(); } catch (e) { p(e.constructor.name); }
try { A.call({}); } catch (e) { p(e.constructor.name); }
try { Reflect.apply(A, {}, []); } catch (e) { p(e.constructor.name); }
