// спред: ошибка итератора не затирается, символы копируются, значение eval у if/циклов/try
var s = Symbol('s');
var src = { a: 1, [s]: 2 };
var c = { ...src };
p(c.a, c[s]);
var d = Object.assign({}, src);
p(d.a, d[s]);
var e = {}; Object.defineProperty(src, 'h', { value: 3, enumerable: false });
p(Object.keys({ ...src }).join());
var bad = { [Symbol.iterator]() { throw new RangeError('boom'); } };
try { [...bad]; } catch (x) { p(x.constructor.name); }
try { Math.max(...bad); } catch (x) { p(x.constructor.name); }
try { new Array(...bad); } catch (x) { p(x.constructor.name); }
try { Math.max(...5); } catch (x) { p(x.constructor.name); }
p(eval('1; if (true) {}'));
p(eval('2; do { 3; break; } while (false)'));
p(eval('4; while (false) 5;'));
p(eval('6; for (var i = 0; i < 2; i++) { i; }'));
p(eval('7; switch (1) { case 1: }'));
p(eval('8; try { } finally { 9; }'));
p(eval('10; try { 11; } finally { 12; }'));
p(eval('13; if (false) 14;'));
p(eval('15; l: while (true) { 16; break l; }'));
p(eval('17; with ({}) {}'));
