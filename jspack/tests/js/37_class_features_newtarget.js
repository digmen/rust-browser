// new.target через super и Reflect.construct, поля и приватные имена классов, static-блоки, метки, методы массивов
t('new.target', function () {
  function F() { return new.target === undefined ? 'call' : typeof new.target; }
  p(F(), new F() instanceof F);
  class A { constructor() { this.n = new.target.name; } }
  class B extends A {}
  class C extends B { constructor() { super(); this.c = new.target.name; } }
  p(new A().n, new B().n, new C().n, new C().c);
  p(Reflect.construct(A, [], B).n);
  function G() { return (() => new.target)(); }
  p(typeof new G(), G() === undefined);
});
t('class-fields', function () {
  class A {
    x = 1; y = this.x + 1; static s = 'st'; #p = 5; static #q = 7;
    getP() { return this.#p; } static getQ() { return A.#q; }
    #m() { return 'pm'; } callM() { return this.#m(); }
    get #g() { return 'pg'; } readG() { return this.#g; }
    static { A.init = 'block'; }
    has(o) { return #p in o; }
  }
  var a = new A();
  p(a.x, a.y, A.s, a.getP(), A.getQ(), a.callM(), a.readG(), A.init, a.has(a), a.has({}));
  p(Object.keys(a), JSON.stringify(a));
  class B extends A { z = 3; constructor() { super(); this.w = this.z + this.x; } }
  p(new B().w);
  class C { static get v() { return 'sg'; } static set v(x) { C._v = x; } }
  C.v = 4; p(C.v, C._v);
  class D { ['comp' + 1] = 9; static ['s' + 2] = 8; 'quoted' = 1; 42 = 'n'; }
  p(new D().comp1, D.s2, new D().quoted, new D()[42]);
  class E { static x = 1; static y = E.x + 1; }
  p(E.y);
  class F { a = () => this; }
  var f = new F(); p(f.a() === f);
});
t('private-brand', function () {
  class G { #x = 1; static t(o) { return o.#x; } }
  p(G.t(new G()));
  try { G.t({}); } catch (e) { p(e.name); }
});
t('static-inheritance', function () {
  class A { static a() { return 'a'; } static get b() { return 'b'; } static *d() { yield 1; } }
  class B extends A { static a() { return super.a() + '2'; } }
  p(B.a(), B.b, Array.from(B.d()));
});
t('label-continue', function () {
  var o = [];
  outer: for (var i = 0; i < 3; i++) { for (var j = 0; j < 3; j++) { if (j === 1) continue outer; if (i === 2) break outer; o.push([i, j]); } }
  p(o);
  lbl: { o.push('in'); if (o.length) break lbl; o.push('never'); }
  p(o.length);
  var k = 0; a: while (true) { b: do { k++; if (k < 3) continue a; break a; } while (true); }
  p(k);
});
t('array-methods', function () {
  p([1, 2, 3].at(-1), [1, 2, 3].at(5), [1, 2, 3, 4].findLast(function (x) { return x % 2; }), [1, 2, 3, 4].findLastIndex(function (x) { return x > 5; }));
  p([1, [2, [3, [4]]]].flat(), [1, [2, [3, [4]]]].flat(Infinity), [1, 2].flatMap(function (x) { return [x, [x]]; }));
  p([3, 1, 2].toSorted(), [1, 2, 3].toReversed(), [1, 2, 3].with(1, 9), [1, 2, 3].toSpliced(1, 1));
  p(Object.groupBy([1, 2, 3, 4], function (x) { return x % 2 ? 'odd' : 'even'; }));
  p(Map.groupBy([1, 2, 3], function (x) { return x % 2; }));
  p('abc'.at(-1), 'abc'.at(1), Array.from({ length: 3 }, function (_, i) { return i * 2; }), Array.of(7, 8));
});
t('structuredClone', function () {
  var o = { a: 1, d: new Date(0), m: new Map([[1, { x: 1 }]]), s: new Set([1, 2]), arr: [1, [2]], r: /x/gi, n: null, u: undefined };
  o.self = o;
  var c = structuredClone(o);
  p(c.a, c.d instanceof Date, c.d.getTime(), c.m, c.s, c.arr, c.r.source, c.r.flags, c.self === c, c !== o, 'u' in c);
  try { structuredClone(function () {}); } catch (e) { p(e.name); }
});
