t('counter', function () {
  function mk() { var n = 0; return { inc: function () { return ++n; }, get: function () { return n; } }; }
  var a = mk(), b = mk();
  a.inc(); a.inc(); b.inc();
  p(a.get(), b.get());
});
t('var-loop', function () {
  var fs = [];
  for (var i = 0; i < 3; i++) fs.push(function () { return i; });
  p(fs.map(function (f) { return f(); }));
});
t('iife', function () {
  var fs = [];
  for (var i = 0; i < 3; i++) (function (j) { fs.push(function () { return j * 2; }); })(i);
  p(fs.map(function (f) { return f(); }));
});
t('shared', function () {
  var x = 1;
  function a() { x++; }
  function b() { return x; }
  a(); a();
  p(b());
});
t('curry', function () {
  var add = function (a) { return function (b) { return function (c) { return a + b + c; }; }; };
  p(add(1)(2)(3));
});
t('memo', function () {
  function memo(f) { var c = {}; return function (n) { return n in c ? c[n] : (c[n] = f(n)); }; }
  var fib = memo(function (n) { return n < 2 ? n : fib(n - 1) + fib(n - 2); });
  p(fib(50));
});
t('param-capture', function () {
  function f(a) { return function () { a = a + 1; return a; }; }
  var g = f(10);
  p(g(), g(), g());
});
t('arrow-capture', function () {
  var base = 5;
  var add = (x) => (y) => x + y + base;
  base = 100;
  p(add(1)(2));
});
t('nested-depth', function () {
  var a = 1;
  (function () {
    var b = 2;
    (function () {
      var c = 3;
      (function () { a += b + c; })();
    })();
  })();
  p(a);
});
t('recursion-closure', function () {
  var fact = function f(n) { return n <= 1 ? 1 : n * f(n - 1); };
  p(fact(10));
});
