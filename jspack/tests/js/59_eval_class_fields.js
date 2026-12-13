// eval внутри инициализаторов полей и методов класса: super.x, new.target, arguments, super()
var executed = false;
class A { sp() { return 7 } }
class C extends A { x = eval('super.sp()'); y = () => eval('super.sp()') }
var c = new C; console.log(c.x, c.y());
class D extends A { x = eval('executed = true; super();') }
try { new D } catch (e) { console.log(e.name, executed) }
class E { x = eval('arguments') }
try { new E; console.log("no") } catch (e) { console.log(e.name) }
class F { x = eval('new.target') }
console.log(new F().x);
class G { static s = eval('new.target') }
console.log(G.s);
class B extends A { m() { return eval('super.sp()') + 1 } static n() { return eval('super.name') } k() { return () => eval('new.target') } }
console.log(new B().m(), B.n(), new B().k()());
class H extends A { constructor() { eval('super()'); this.v = 5 } }
console.log(new H().v);
function f() { return eval('new.target') }
console.log(f(), typeof new f());
// косвенный eval и Function: super и new.target вне функции — ранняя ошибка, код не выполняется
var ex = false;
try { (0, eval)('ex = true; super.x;') } catch (e) { console.log(e.name, ex) }
try { (0, eval)('ex = true; super();') } catch (e) { console.log(e.name, ex) }
try { (0, eval)('ex = true; new.target;') } catch (e) { console.log(e.name, ex) }
try { new Function('super.x') } catch (e) { console.log(e.name) }
console.log(typeof new Function('return new.target')());
class K extends A { x = (0, eval)('ex = true; super()["x"];') }
try { new K } catch (e) { console.log(e.name, ex) }
