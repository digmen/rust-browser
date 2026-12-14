// проба счётчика JSVM_MISS: два промаха методов, три обращения к несуществующим глобальным именам
var o = { a: {} };
function t(f) { try { f(); } catch (e) { console.log(e.name + ': ' + e.message); } }
t(function () { o.foo(); });
t(function () { o.a.bar(1); });
t(function () { o.a.bar(...[2]); });
t(function () { typeof missingG1; typeof missingG1; });
t(function () { missingFn(); });
console.log('end');
