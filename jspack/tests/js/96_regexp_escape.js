// эталон вручную: в node 22 нет RegExp.escape (ES2026); ожидание по тексту стандарта
console.log(RegExp.escape('a.b'), RegExp.escape('1+2'), RegExp.escape('_x'), RegExp.escape('/a/'));
console.log(RegExp.escape('^$\\.*+?()[]{}|'));
console.log(RegExp.escape('a b\tc\nd'), RegExp.escape(',-=<>#&!%:;@~\'`"'));
console.log(RegExp.escape('  ﻿'), RegExp.escape('é☃😀'));
console.log(RegExp.escape.length, RegExp.escape.name);
try { RegExp.escape(1); } catch (e) { console.log(e instanceof TypeError); }
console.log(new RegExp(RegExp.escape('a.b*(c)')).test('a.b*(c)'), new RegExp(RegExp.escape('a.b')).test('axb'));
