t('typeof', function () {
  p(typeof 1, typeof 'a', typeof true, typeof undefined, typeof null, typeof {}, typeof [], typeof function () {}, typeof class {}, typeof Symbol(), typeof 1n, typeof undeclared_xyz, typeof new Date(), typeof /x/, typeof Math, typeof JSON, typeof NaN);
});
t('plus', function () {
  p(1 + 2 + '3', '1' + 2 + 3, [] + 1, {} + 1, [1, 2] + [3], null + 'x', undefined + 'x', true + true, 'a' + -0, 1 + null, 1 + undefined, [] + null, new Date(0) - 0, +'', +' ', +'\n', +[], +{}, +[1], +'0x10', +true, +null, +undefined, -'5');
});
t('equality-loose', function () {
  p('1' == 1, 0 == '', 0 == '0', '' == '0', false == 'false', false == '0', null == false, undefined == null, NaN == 0, [1, 2] == '1,2', ({}) == ({}), 'b' == new String('b'), new String('b') == new String('b'), 1 == [1], 2 == [[2]], '' == [], 0 == [], 0 == {});
});
t('relational', function () {
  p('a' < 'b', 'B' < 'a', '10' < '9', 10 < '9', '10' < 9, null < 1, null <= 0, undefined < 1, undefined == undefined, NaN < 1, NaN >= 1, [2] > 1, 'abc' < 'abcd', 'a' > 'B');
});
t('bitwise-shift', function () {
  p(5 & 3, 5 | 3, 5 ^ 3, ~5, ~~5.7, 1 << 4, -16 >> 2, -16 >>> 28, 1 << 33, 5.9 | 0, -5.9 | 0, '12' | 0, null | 0, 'x' | 0, 2 ** 40 | 0, 0xFFFFFFFF | 0);
});
t('logical-nullish', function () {
  p(!'', !'a', !!NaN, !!{}, !![], !!-0, !!'0', !!' ', null || undefined, null && 1, 0 ?? 1);
});
t('in-instanceof-delete-void', function () {
  var o = { a: 1 }, arr = [1, 2];
  p('a' in o, 'b' in o, 0 in arr, 2 in arr, 'length' in arr, 'toString' in o, arr instanceof Array, arr instanceof Object, o instanceof Array, delete o.a, 'a' in o, void 'x');
});
t('assignment-ops', function () {
  var a = 10; a += 5; a -= 3; a *= 2; a /= 4; a %= 4; a **= 3; a <<= 2; a >>= 1; a >>>= 1; a &= 7; a |= 8; a ^= 1;
  var s = 'x'; s += 1; s += null;
  var o = { n: 1 }; o.n += o.n++ + ++o.n;
  p(a, s, o.n);
});
t('increment-order', function () {
  var i = 1;
  var r = i++ + i++ + ++i;
  var a = [0, 0, 0], j = 0;
  a[j++] = j++;
  p(r, i, a, j);
});
t('exponent-assoc-unary', function () {
  p(2 ** 3 ** 2, (-2) ** 2, 2 ** -2, (-8) ** (1 / 3), 0 ** 0, NaN ** 0, 1 ** Infinity);
});
t('string-number-conv', function () {
  p(String(0.1 + 0.2), (0.1 + 0.2).toFixed(2), 1e300 * 1e10, -1e300 * 1e10, 5 / 2, Math.floor(5 / 2), 2 ** 31, '3' * '4', '3' + 4 * 5, 10 % 3.5, 0.1 * 0.1);
});
t('date-and-object-coercion', function () {
  var o = { valueOf() { return 42; }, toString() { return 'str'; } };
  p(o + 1, `${o}`, o * 1, String(o), o + '', [o] + '', o == 42, o == 'str', JSON.stringify({ k: o }));
  var d = new Date(0);
  p(typeof (d + 1), typeof (d - 1), d == d.toString());
});
t('chained-comparison-and-misc', function () {
  p(3 > 2 > 1, 1 < 2 < 3, 1 == 1 == 1, 2 == 2 == 2, '5' - - '2', '5' + - '2', - -'5', typeof typeof 1, !!'false', +!!'x');
});
