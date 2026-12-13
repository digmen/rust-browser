class C{constructor(){this.f()}}
class D extends C{f(){this.#m()} #m(){return 42} get #g(){return 1} h(){return this.#g}
 static t(o){return o.#m()} static has(o){return #m in o} }
try { new D(); console.log('no throw'); } catch(e){ console.log(e instanceof TypeError); }
class E { #m(){return 7} get #g(){return 3} f(){return this.#m()+this.#g} static t(o){ return o.#m() } static i(o){return #m in o} }
console.log(new E().f(), E.i(new E()), E.i({}));
try { E.t({}); } catch(e){ console.log(e instanceof TypeError); }
console.log(Object.keys(new E()).length, Reflect.ownKeys(new E()).length);
class F { x=1; #p(){return this.x} q(){return this.#p()} }
console.log(new F().q());
