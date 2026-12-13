class C { #m(){ return 1 } get #g(){return 1} set #s(v){} static #sm(){} #f = 1;
  a(){ try{ this.#m = 1; return "no" }catch(e){ return e.name } }
  b(){ try{ this.#m += 1; return "no" }catch(e){ return e.name } }
  c(){ try{ this.#g = 1; return "no" }catch(e){ return e.name } }
  d(){ try{ return String(this.#s) }catch(e){ return e.name } }
  e(){ try{ this.#m++; return "no" }catch(e){ return e.name } }
  f(){ try{ this.#g ||= 1; return "no" }catch(e){ return e.name } }
  g(){ this.#f = 5; this.#f += 1; return this.#f + ":" + this.#m() }
  static h(){ try{ C.#sm = 1; return "no" }catch(e){ return e.name } }
}
var c = new C;
console.log(c.a(), c.b(), c.c(), c.d(), c.e(), c.f(), c.g(), C.h());
function t(n, f) { try { console.log(n + ":" + f()); } catch (e) { console.log(n + ":" + e.name); } }
t("null-base", function () { var base = null; var prop = { toString() { throw new RangeError("key"); } }; base[prop] *= (function () { throw new SyntaxError("rhs"); })(); });
t("keyobj", function () { var b = { p: 5 }; var k = { toString() { return "p"; } }; b[k] -= 3; b[k]++; return b.p; });
