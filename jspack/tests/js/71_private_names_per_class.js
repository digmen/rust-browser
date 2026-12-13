class Outer {
  #x = 42;
  static getx(o){ return o.#x }
  innerclass() {
    var self = this;
    return class extends Outer {
      #x = 'not42';
      f() { return this.#x }
      g() { try { self.#x = 1; return "no" } catch (e) { return e.name } }
      h() { return Outer.getx(this) }
    }
  }
  m() { return eval("this.#x") }
  static #s = 5; static sm() { return () => Outer.#s }
  #pm() { return 9 } callpm() { return this.#pm() }
  static has(o) { return #x in o }
}
var Inner = new Outer().innerclass();
var i = new Inner;
console.log(i.f(), i.g(), i.h(), new Outer().m(), Outer.sm()(), new Outer().callpm(), Outer.has(i), Outer.has({}));
class P { #a = 1; geta() { return this.#a } } class Q extends P { #a = 2; getb() { return this.#a } }
var q = new Q; console.log(q.geta(), q.getb());
try { Outer.getx({}) } catch (e) { console.log(e.message) }
console.log(Object.getOwnPropertyNames(Outer.prototype).join());
class W { static #m() {} static n() { return W.#m.name } } console.log(W.n());
