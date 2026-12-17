// функции внутри блоков видят переменные своего блока и после выхода из него
// (в CI этот файл прогоняется ещё раз с JSVM_LAZY=1: все функции переводятся при первом вызове).
// Внешние функции безымянные: тело именованной разбирается целиком, и вложенные уже не откладываются.
var out = [];
function t(n, f) { try { out.push(n + '=' + f()) } catch (e) { out.push(n + '=' + e.name) } }
var blockLet = function () { { let x = 1; var g = function () { return x } } return g() };
var blockClass = function () { { class K {} var m = function () { return typeof K } } return m() };
var later = function () { { var g = function () { return z }; let z = 5; return g() } };
var nested = function () { { let d = 1; { { var g = function () { return function () { return d } } } } } return g()() };
var gen = function () { { let k = 4; var g = function* () { yield k } } return g().next().value };
var arrowIf = function (v) { if (v) { const q = v * 2; var g = () => q } return g() };
var caughtFn = function () { var g; try { throw 7 } catch (err) { g = function () { return err } } return g() };
var switchFn = function () { switch (1) { case 1: let w = 3; var g = function () { return w } } return g() };
var outerSame = function () { var n = 'внешняя'; function f() { { let n = 'блочная'; var g = function () { return n } } return g() + ',' + n } return f() };
var twoBlocks = function () { var a, b; { let s = 1; a = function () { return s } } { let s = 2; b = function () { return s } } return a() + '' + b() };
var declInBlock = function () { { let y = 2; function h() { return y } return h() } };
var constAssign = function () { { const c = 1; var g = function () { c = 2; return c } } return g() };
var gone = function () { { let onlyHere = 1; var g = function () { return onlyHere } } return typeof onlyHere + g() };
var deep = function () { let base = 10; function mid() { if (base) { let extra = 5; return function () { return function () { return base + extra } } } } return mid()()() };
var keep;
{ let topBlock = 'верх'; keep = function () { return topBlock } }
t('let', blockLet); t('class', blockClass); t('later', later); t('nested', nested); t('gen', gen);
t('if', function () { return arrowIf(21) }); t('catch', caughtFn); t('switch', switchFn); t('outer', outerSame);
t('two', twoBlocks); t('decl', declInBlock); t('const', constAssign); t('gone', gone); t('deep', deep); t('top', keep);
console.log(out.join(' '));
