// имя вызываемого в TypeError «... is not a function / is not a constructor» (как в node)
var o = { a: {}, n: 5 };
function t(f) { try { f(); console.log('ok'); } catch (e) { console.log(e.name + ': ' + e.message); } }
t(function () { o.foo(); });
t(function () { o.a.bar(1, 2); });
t(function () { o.a.bar(...[1, 2]); });
t(function () { var u; u(); });
t(function () { o.a(); });
t(function () { o.n(); });
t(function () { new o.baz(); });
t(function () { new o.a(); });
t(function () { o['k'](); });
t(function () { o.a[0](); });
t(function () { this.zz.yy(); });
t(function () { missingFn(); });
t(function () { o.a.b.c(); });
