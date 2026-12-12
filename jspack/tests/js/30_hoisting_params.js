t('var-hoisting', function () {
  function f() { var r = [typeof a, typeof g, typeof h]; var a = 1; function g() {} var h = function () {}; return r; }
  p(f());
});
t('function-decl-priority', function () {
  function f() { var x = 'var'; function x() {} return typeof x; }
  function g() { function y() {} var y; return typeof y; }
  p(f(), g());
});
t('function-in-block', function () {
  function f() { var r = typeof inner; if (true) { function inner() { return 1; } } return [r, typeof inner]; }
  p(f());
});
t('default-params', function () {
  var calls = 0;
  function f(a, b = a + 1, c = (calls++, b * 2), d = () => a + b + c) { return [a, b, c, d(), calls]; }
  p(f(1), f(1, 5), f(1, undefined, 0), f(1, null), calls);
});
t('default-param-scope', function () {
  var x = 'outer';
  function f(a = x) { var x = 'inner'; return a; }
  function g(a, f2 = () => a) { var a = 'body'; return [a, f2()]; }
  p(f(), g('param'));
});
t('param-tdz', function () {
  function f(a = b, b = 1) { return [a, b]; }
  try { f(); } catch (e) { p(e.name); }
  p(f(5));
});
t('rest-and-length', function () {
  p((function (a, b) {}).length, (function (a, b = 1) {}).length, (function (...r) {}).length, ((a, ...r) => 0).length);
});
t('named-fn-expression-binding', function () {
  var f = function inner() { inner = 1; return typeof inner; };
  p(f(), typeof inner);
  var g = function fact(n) { return n < 2 ? 1 : n * fact(n - 1); };
  p(g(5));
});
t('iife-variants', function () {
  p((function () { return 1; })(), (() => 2)(), (function () { return 3; }()), +function () { return 4; }(), !function () { return 5; }(), void function () { return 6; }(), new function () { this.k = 7; }().k);
});
t('shadowed-builtins', function () {
  var undefined_ = void 0;
  function f(Array) { return Array; }
  function g() { var Object = 'mine'; return Object; }
  p(f(1), g(), typeof Object);
});
t('closures-in-switch-and-catch', function () {
  var fs = [];
  try { throw 'e1'; } catch (e) { fs.push(function () { return e; }); }
  try { throw 'e2'; } catch (e) { fs.push(function () { return e; }); }
  p(fs.map(function (f) { return f(); }));
});
t('getter-on-global-var', function () {
  var o = {};
  p(typeof globalThis.undefined, typeof NaN, typeof Infinity, undefined === void 0);
});
t('eval-var-leak', function () {
  function f() { eval('var leaked = 1'); return typeof leaked; }
  function g() { 'use strict'; eval('var leaked2 = 1'); return typeof leaked2; }
  p(f(), g());
});
t('this-in-default-and-arguments-arrow', function () {
  function f() { return (() => arguments.length)(); }
  function g() { return (() => this.v)(); }
  p(f(1, 2, 3), g.call({ v: 'V' }));
});
t('label-vs-object-literal', function () {
  p((function () { a: 1; return { a: 1 }; })(), (function () { return ({ a: 1, b: { c: [] } }); })());
});
t('unicode-identifiers', function () {
  var ñ = 1, π = 3.14, $ = 'dollar', _ = 'under', abc = 'esc';
  var 变量 = 'zh';
  p(ñ, π, $, _, abc, 变量);
});
