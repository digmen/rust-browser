class C { y = (()=>{ try { this.#x = 1 } catch(e){ return e.name } })(); #x; static #s = 1; static t(o){ try { o.#s = 2; return "ok" } catch(e){ return e.name } } 
  m(o){ try { [o.#x] = [1]; return "ok" } catch(e){ return e.name } } 
  n(o){ try { o.#x = 5; return "ok" } catch(e){ return e.name } } #pm(){} p(o){ try { o.#pm = 1 } catch(e){ return e.name } } }
var c = new C; console.log(c.y, C.t(C), C.t({}), c.m({}), c.m(c), c.n({}), c.n(c), c.p(c));
