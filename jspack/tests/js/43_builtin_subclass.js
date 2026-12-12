// наследование от встроенных (Array, Error, Map, Promise, ...) и правила конструктора производного класса
function t(n, f){ try { var r = f(); console.log(n, r) } catch(e){ console.log(n, 'THROW', e.constructor.name) } }
class A{}
t('ret-num', ()=>{ class B extends A{ constructor(){ super(); return 1 } } return new B() instanceof B });
t('ret-null', ()=>{ class B extends A{ constructor(){ super(); return null } } return new B() instanceof B });
t('ret-undef', ()=>{ class B extends A{ constructor(){ super(); return undefined } } return new B() instanceof B });
t('ret-obj', ()=>{ class B extends A{ constructor(){ super(); return {x:1} } } return new B().x });
t('nosuper', ()=>{ class B extends A{ constructor(){ } } return new B() });
t('nosuper-ret', ()=>{ class B extends A{ constructor(){ return {} } } return typeof new B() });
t('this-before', ()=>{ class B extends A{ constructor(){ this.x=1; super() } } return new B() });
t('super-twice', ()=>{ class B extends A{ constructor(){ super(); super() } } return new B() });
t('arr', ()=>{ class B extends Array{} var b=new B(3); return b.length+','+(b instanceof Array)+','+Array.isArray(b)+','+b.constructor.name });
t('arr2', ()=>{ class B extends Array{} var b=new B(1,2); b.push(5); return b.length+','+b.join('-')+','+(b.map(x=>x) instanceof B) });
t('arr3', ()=>{ class B extends Array{ sum(){ return this.reduce((a,b)=>a+b,0) } } var b=B.from([1,2,3]); return b.sum()+','+(b instanceof B)+','+(B.of(1) instanceof B) });
t('err', ()=>{ class E extends Error{ constructor(m){ super(m); this.name='E' } } var e=new E('hi'); return e.message+','+(e instanceof Error)+','+String(e)+','+(typeof e.stack) });
t('map', ()=>{ class M extends Map{} var m=new M([[1,2]]); m.set(3,4); return m.size+','+m.get(3)+','+(m instanceof Map) });
t('set', ()=>{ class M extends Set{} var m=new M([1,2]); return m.size+','+m.has(2) });
t('prom', ()=>{ class P extends Promise{} var p=P.resolve(1); return (p instanceof P)+','+(p.then(()=>{}) instanceof P) });
t('fn', ()=>{ class F extends Function{} var f=new F('return 7'); return f()+','+(f instanceof F) });
t('bool', ()=>{ class B extends Boolean{} return (new B(true) instanceof B)+','+new B(true).valueOf() });
t('num', ()=>{ class B extends Number{} return (new B(5) instanceof B)+','+(new B(5)+1) });
t('str', ()=>{ class B extends String{} var b=new B('ab'); return b.length+','+b+','+(b instanceof B) });
t('date', ()=>{ class B extends Date{} var b=new B(0); return b.getTime()+','+(b instanceof B) });
t('regexp', ()=>{ class B extends RegExp{} var b=new B('a+','g'); return b.test('caat')+','+(b instanceof B)+','+b.flags });
t('ta', ()=>{ class B extends Uint8Array{} var b=new B(3); b[0]=7; return b.length+','+b[0]+','+(b instanceof B) });
t('ab', ()=>{ class B extends ArrayBuffer{} var b=new B(8); return b.byteLength+','+(b instanceof B) });
t('obj', ()=>{ class B extends Object{ constructor(){ super(); this.q=1 } } return new B().q });
t('null', ()=>{ class B extends null{} return new B() });
t('wm', ()=>{ class B extends WeakMap{} var b=new B(); var k={}; b.set(k,1); return b.get(k) });
t('symbol', ()=>{ class B extends Symbol{} return new B() });
t('arrfn', ()=>{ class B extends (()=>{}){} });
t('genfn', ()=>{ class B extends (function*(){}){} });
t('async', ()=>{ async function f(){}; class B extends f{} });
class P extends Promise{ foo(){return 1} }
var p = new P(r=>r(5));
console.log(p instanceof P, p.foo(), p instanceof Promise);
var q = P.resolve(1); console.log(q instanceof P);
var t = p.then(x=>x); console.log(t instanceof P, t.constructor.name);
console.log(P.all([1]) instanceof P, P.reject(1).catch(()=>{}) instanceof P);
p.then(v=>console.log('v',v));
class Q extends Promise{ constructor(ex){ super(ex); this.tag='q' } }
var z = Q.resolve(2); console.log(z.tag, z instanceof Q);
