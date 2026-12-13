// числовые аргументы методов: valueOf/toString, TypeError; методы массива на обёртках; литерал 1E+309
var log = [];
var o = { toString: function () { log.push("ts"); return {}; }, valueOf: function () { log.push("vo"); return {}; } };
var ok = { valueOf: function () { log.push("ok"); return 1; } };
function t(f) { try { return String(f()); } catch (e) { return e.name; } }
console.log(t(function () { return [1, 2, 3].indexOf(2, o); }), log.join()); log = [];
console.log(t(function () { return [1, 2, 3].lastIndexOf(2, o); }));
console.log(t(function () { return [1, 2, 3].includes(2, o); }));
console.log(t(function () { return [1, 2, 3].slice(o); }));
console.log(t(function () { return [1, 2, 3].at(o); }));
console.log(t(function () { return [1, 2, 3].fill(0, o); }));
console.log(t(function () { return "abc".indexOf("b", o); }));
console.log(t(function () { return "abc".slice(o); }));
console.log(t(function () { return [1, 2, 3].slice(ok); }), log.join()); log = [];
console.log(t(function () { return "abc".at(ok); }), log.join());
console.log(t(function () { return Array.prototype.indexOf.call(Object(true), true); }));
console.log(t(function () { return Array.prototype.includes.call(Object(5), 5); }));
console.log(1E+309, -1E+309, 1_0.5e1, 1e308 * 10);
console.log(t(function () { return "abc".indexOf("c", { valueOf: function () { return 1; } }); }));
