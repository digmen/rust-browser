t('call-apply-bind', function () {
  function who(a, b) { return [this.n, a, b]; }
  var o = { n: 'o' };
  p(who.call(o, 1, 2), who.apply(o, [3, 4]), who.bind(o, 5)(6), who.bind(o).bind({ n: 'ignored' })(7), who.bind(o, 1, 2, 3).length, who.bind(o).name);
});
t('method-extraction', function () {
  'use strict';
  var o = { n: 1, m: function () { return this === undefined ? 'undef' : this.n; } };
  var m = o.m;
  p(o.m(), m(), (0, o.m)(), (o.m)());
});
t('arrow-this', function () {
  function Outer() { this.v = 'outer'; this.arrow = () => this.v; this.fn = function () { return this === undefined ? 'u' : typeof this; }; }
  var x = new Outer();
  var arrow = x.arrow;
  p(arrow(), arrow.call({ v: 'other' }), x.fn.call(5), typeof x.fn.call('s'));
});
t('strict-vs-sloppy-this', function () {
  function sloppy() { return typeof this; }
  function strict() { 'use strict'; return typeof this; }
  p(sloppy(), strict(), sloppy.call(1), strict.call(1), sloppy.call(null), strict.call(null), sloppy.call(undefined) === 'object');
});
t('globalThis', function () {
  var g = (function () { return this; })();
  p(typeof globalThis, g === globalThis, typeof globalThis.setTimeout, typeof globalThis.Array);
  globalThis.__zz = 5;
  p(typeof __zz, __zz);
});
t('constructor-return', function () {
  function A() { this.a = 1; return { replaced: true }; }
  function B() { this.b = 1; return 5; }
  p(new A(), new B());
});
t('callbacks-this', function () {
  var o = { k: 'K', run: function () { return [1].map(function () { return this && this.k; }, this); }, run2: function () { return [1].map(function () { return this === undefined || this === globalThis; }); } };
  p(o.run(), o.run2());
});
t('class-method-this-lost', function () {
  class C { constructor() { this.n = 1; } get() { return this; } }
  var g = new C().get;
  p(g());
  class D { constructor() { this.get = this.get.bind(this); this.n = 2; } get() { return this.n; } }
  var g2 = new D().get;
  p(g2());
});
t('new-bound-function', function () {
  function P(a, b) { this.s = a + b; }
  var B = P.bind(null, 1);
  var o = new B(2);
  p(o.s, o instanceof P, o instanceof B);
});
t('setTimeout-this-and-args', function () {
  var o = { n: 'ok', f: function () { console.log('timeout this', typeof this, this === o); } };
  setTimeout(o.f, 0);
  setTimeout(function (a, b) { console.log('timeout args', a, b); }, 0, 'A', 'B');
});
t('property-this-chain', function () {
  var a = { n: 'a', b: { n: 'b', f() { return this.n; } } };
  p(a.b.f(), (a.b.f)(), (a.b.f = a.b.f)(), a['b']['f']());
});
t('function-props', function () {
  function f(a, b) {}
  p(f.name, f.length, typeof f.prototype, f.toString().length > 5, (() => 1).prototype, (async function () {}).constructor.name, Object.getPrototypeOf(function* () {}).constructor.name);
});
t('Function-constructor', function () {
  var add = new Function('a', 'b', 'return a + b');
  p(add(1, 2), Function('return typeof this')(), (0, eval)('1 + 2'), eval('var ev = 5; ev * 2'), typeof ev);
});
t('arguments-object', function () {
  function f(a) { arguments[0] = 'changed'; return [a, arguments.length, typeof arguments, Array.isArray(arguments), Array.prototype.slice.call(arguments, 1)]; }
  function g(a) { 'use strict'; arguments[0] = 'changed'; return a; }
  p(f('orig', 2, 3), g('orig'), (function () { return arguments.length; })(1, 2, 3, 4));
});
