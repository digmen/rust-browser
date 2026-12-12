t('basic', function () {
  class A { constructor(x) { this.x = x; } get double() { return this.x * 2; } add(n) { return this.x + n; } static make() { return new A(7); } }
  var a = new A(3);
  p(a.x, a.double, a.add(4), A.make().x, a instanceof A, typeof A);
});
t('extends-super', function () {
  class A { constructor() { this.n = 'A'; } who() { return 'A.who'; } }
  class B extends A { constructor() { super(); this.m = 'B'; } who() { return super.who() + '>B.who'; } }
  var b = new B();
  p(b.n, b.m, b.who(), b instanceof A, Object.getPrototypeOf(B) === A);
});
t('fields', function () {
  class A { a = 1; b = this.a + 1; static s = 'st'; static t = A.s + '!'; }
  var o = new A();
  p(o.a, o.b, A.s, A.t, Object.keys(o));
});
t('private', function () {
  class C {
    #v = 10; static #count = 0;
    constructor() { C.#count++; }
    #priv() { return this.#v * 2; }
    get v() { return this.#v; }
    set v(x) { this.#v = x; }
    run() { return this.#priv(); }
    static get count() { return C.#count; }
    static has(o) { return #v in o; }
  }
  var c = new C(); new C();
  c.v = 21;
  p(c.v, c.run(), C.count, C.has(c), C.has({}));
});
t('static-block', function () {
  class A { static x; static { A.x = 5; } }
  p(A.x);
});
t('getter-setter-static', function () {
  class T { static #t = 1; static get t() { return T.#t; } static set t(v) { T.#t = v; } }
  T.t = 9;
  p(T.t);
});
t('new-target', function () {
  function F() { return new.target === undefined ? 'call' : 'new'; }
  p(F(), new F() instanceof F);
  class A { constructor() { this.nt = new.target.name; } }
  class B extends A {}
  p(new B().nt);
});
t('extends-builtin', function () {
  class MyArr extends Array { sum() { return this.reduce((a, b) => a + b, 0); } }
  var m = MyArr.from([1, 2, 3]);
  p(m.sum(), m.length, m instanceof Array, Array.isArray(m));
  class MyErr extends Error { constructor(m) { super(m); this.name = 'MyErr'; } }
  var e = new MyErr('boom');
  p(e.name, e.message, e instanceof Error, e instanceof MyErr);
});
t('class-expression', function () {
  var K = class Named { who() { return Named.name; } };
  p(new K().who(), K.name);
});
t('toString-tag', function () {
  class A { get [Symbol.toStringTag]() { return 'Zed'; } }
  p(Object.prototype.toString.call(new A()));
});
t('method-chaining', function () {
  class Q { constructor() { this.v = []; } add(x) { this.v.push(x); return this; } }
  p(new Q().add(1).add(2).add(3).v);
});
t('class-not-callable', function () {
  class A {}
  try { A(); } catch (e) { p(e.name); }
});
t('super-property', function () {
  var base = { hi() { return 'base-hi'; } };
  var obj = { __proto__: base, hi() { return super.hi() + '+obj'; } };
  p(obj.hi());
});
t('instance-method-this', function () {
  class A { constructor() { this.n = 1; } m() { return this && this.n; } }
  var m = new A().m;
  p(m());
});
t('symbol-species-iter', function () {
  class R { constructor(n) { this.n = n; } *[Symbol.iterator]() { for (var i = 0; i < this.n; i++) yield i; } }
  p([...new R(4)]);
});
