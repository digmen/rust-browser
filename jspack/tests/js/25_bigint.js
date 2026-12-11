t('arith', function () {
  p(2n ** 64n, 10n / 3n, -10n / 3n, 10n % 3n, -10n % 3n, 5n - 8n, 3n * 4n, -(5n), 1n << 70n, 255n >> 4n, 6n & 3n, 6n | 3n, 6n ^ 3n, ~5n);
});
t('big-values', function () {
  var f = 1n; for (var i = 1n; i <= 30n; i++) f *= i;
  p(f, f.toString(16), String(f).length, 123456789012345678901234567890n * 98765432109876543210n);
});
t('compare-mixed', function () {
  p(1n < 2, 2n > 1, 1n == 1, 1n === 1, 0n == false, 2n > 1.5, 10n > 9n, typeof 1n, 1n == '1', [3n, 1n, 2n].sort(), 5n == 5.5);
});
t('conversion', function () {
  p(BigInt(10), BigInt('123456789012345678901234567890'), BigInt(true), Number(2n ** 60n), parseInt('12n'), BigInt.asUintN(8, 257n), BigInt.asIntN(8, 255n), BigInt(Number.MAX_SAFE_INTEGER) + 2n, String(10n), 10n.toString(2), (-255n).toString(16), BigInt('0x1f'), BigInt(''), `${5n}`, 5n + '');
});
t('errors', function () {
  var tests = [function () { 1n + 1; }, function () { BigInt(1.5); }, function () { BigInt('x'); }, function () { 1n / 0n; }, function () { +1n; }, function () { Math.max(1n); }, function () { 2n ** -1n; }, function () { new BigInt(1); }, function () { 1n >>> 0n; }, function () { JSON.stringify(1n); }];
  p(tests.map(function (f) { try { f(); return 'no-throw'; } catch (e) { return e.name; } }));
});
t('truthiness-etc', function () {
  p(!!0n, !!1n, 0n ? 'y' : 'n', 1n && 'and', 0n || 'or', 0n ?? 'nn', -0n, typeof Object(1n), Object(1n) + 1n);
});
t('increments', function () {
  var a = 5n; a++; ++a; a--; a += 10n; a *= 2n; a **= 2n;
  p(a);
});
t('map-keys-and-switch', function () {
  var m = new Map([[1n, 'big'], [1, 'num']]);
  p(m.get(1n), m.get(1), new Set([1n, 1n, 1]).size);
  switch (2n) { case 2: p('number'); break; case 2n: p('bigint'); break; }
});
t('toLocale-and-isInteger', function () {
  p(Number.isInteger(5n), (123456789n).toLocaleString('en-US'), BigInt.prototype.valueOf.call(Object(3n)), 2n ** 100n > Number.MAX_VALUE);
});
