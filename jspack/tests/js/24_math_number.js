t('math-basic', function () {
  p(Math.abs(-5), Math.floor(-1.5), Math.ceil(-1.5), Math.round(-1.5), Math.round(2.5), Math.round(-0.4), Math.trunc(-1.9), Math.sign(-3), Math.sign(0), Math.max(), Math.min(), Math.max(1, NaN), Math.max(1, '3'), Math.pow(2, 10), 2 ** -1, Math.sqrt(16), Math.cbrt(27), Math.hypot(3, 4));
});
t('math-trig-log', function () {
  p(Math.sin(0), Math.cos(0), Math.atan2(1, 1), Math.log(Math.E), Math.log2(8), Math.log10(1000), Math.exp(0), Math.expm1(0), Math.log1p(0), Math.sinh(0), Math.cosh(0), Math.tanh(Infinity), Math.asin(1), Math.acos(1), Math.atan(Infinity), Math.PI, Math.E, Math.LN2, Math.SQRT2);
});
t('math-bits', function () {
  p(Math.clz32(1), Math.clz32(0), Math.imul(65536, 65536), Math.imul(-5, 12), Math.fround(5.5), Math.fround(5.05), 5 >>> 1, -5 >>> 0, -5 >> 1, 1 << 31, 1 << 32, 2 ** 32 | 0, ~5, 6 & 3, 6 | 3, 6 ^ 3);
});
t('float-format', function () {
  p(0.1 + 0.2, 0.1 * 3, 1 / 3, 100 / 3, 1e21, 1e-7, 123456789.123456789, 5e-324, 1.7976931348623157e308, -1e-7, 2 ** 53, 2 ** 53 + 1, 0.000001, 0.0000001, 1234567890123456789012, -0, 0 * -1, 1 / -0);
});
t('toFixed-precision-exp', function () {
  p((1.005).toFixed(2), (2.5).toFixed(0), (1234.5678).toFixed(1), (0).toFixed(2), (-1.5).toFixed(0), (1e21).toFixed(2), (0.000001234).toFixed(8), (123.456).toPrecision(4), (0.00001234).toPrecision(2), (123456).toPrecision(2), (123.456).toExponential(2), (0).toExponential(), (255).toString(16), (0.1).toString(3).slice(0, 10), (1e21).toString(7).length > 0);
});
t('parse', function () {
  p(parseInt('42px'), parseInt('  -7'), parseInt('0x1f'), parseInt('101', 2), parseInt('z', 36), parseInt(''), parseInt('1e3'), parseInt(0.0000005), parseFloat('3.14abc'), parseFloat('.5'), parseFloat('-.5e2'), parseFloat('abc'), parseFloat('1e'), Number('  12  '), Number(''), Number('1_0'), Number('0b101'), Number('0o17'), Number('12px'), Number(null), Number(undefined), Number([]), Number([5]), Number([1, 2]), Number(true), Number('Infinity'), Number('-0'));
});
t('number-statics', function () {
  p(Number.isInteger(5.0), Number.isInteger(5.5), Number.isSafeInteger(2 ** 53), Number.isFinite('5'), isFinite('5'), Number.isNaN('x'), isNaN('x'), Number.EPSILON > 0, Number.MAX_SAFE_INTEGER, Number.MIN_SAFE_INTEGER, Number.MAX_VALUE, Number.MIN_VALUE, Number.POSITIVE_INFINITY, Number.parseFloat === parseFloat, Number.parseInt === parseInt);
});
t('coercion-arith', function () {
  p(1 + '2', '3' - 1, '3' * '4', true + 1, null + 1, undefined + 1, [] + [], [] + {}, 1 + [2], '5' % 3, -7 % 3, 7 % -3, 5.5 % 2, 2 ** 0.5, 10 / 0, -10 / 0, 0 / 0, 7 / 2 | 0, 1 / 3 * 3);
});
t('integer-overflow-ops', function () {
  p(2147483647 + 1, 2147483647 | 0, 2147483648 | 0, 4294967295 >>> 0, 4294967296 >>> 0, 1e10 | 0, -1e10 | 0, 2 ** 31 >> 0, 0xFFFFFFFF & 0xFF, 123456789 * 987654321, 9007199254740993, 0.1 * 3 === 0.3);
});
t('increment-edge', function () {
  var a = '5', b = null, c; a++; b++;
  var d = undefined; d++;
  var o = { n: 1 }; var r = o.n++ + ++o.n;
  p(a, b, d, o.n, r, typeof a);
});
t('number-ctor-misc', function () {
  p(new Number(5) + 1, typeof new Number(5), Number('5') === 5, (5).constructor === Number, 5..toString(), 5 .toFixed(1), 0.5.toFixed(0), (-0).toFixed(0), (25).toString(36), Number.prototype.toString.call(10, 2));
});
t('random-and-date-now', function () {
  var ok = true;
  for (var i = 0; i < 100; i++) { var r = Math.random(); if (!(r >= 0 && r < 1)) ok = false; }
  p(ok, typeof Date.now(), Date.now() > 1.6e12);
});
t('sort-numbers-default', function () {
  p([10, 9, 8, 1, 100].sort(), [0.5, -1, 3].sort(), [5, 25, 100].sort().reverse());
});
t('comparison-edge', function () {
  p(NaN == NaN, NaN != NaN, null == undefined, null == 0, null >= 0, undefined == 0, '' == 0, '0' == false, [] == false, [0] == false, [1] == 1, 'a' == 'a', ({}) == '[object Object]', 1 < 2 < 3, 3 > 2 > 1, '2' > '12', 2 > '12', null < 1, undefined < 1);
});
