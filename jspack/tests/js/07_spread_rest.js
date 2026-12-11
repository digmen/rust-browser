t('array-spread', function () {
  var a = [1, 2], b = [3];
  p([...a, ...b, 4], [0, ...a, ...[], ...'hi'], [...new Set([1, 1, 2])], [...new Map([[1, 2]])]);
});
t('call-spread', function () {
  function f(a, b, c) { return [a, b, c]; }
  p(f(...[1, 2, 3]), f(0, ...[1, 2]), Math.max(...[1, 5, 3], 4));
});
t('new-spread', function () {
  function P(a, b) { this.s = a + b; }
  p(new P(...[1, 2]).s, new Date(...[2020, 0, 15]).getFullYear());
});
t('object-spread', function () {
  var a = { x: 1, y: 2 }, b = { y: 3, z: 4 };
  p({ ...a, ...b }, { ...a, y: 'o' }, { y: 'o', ...a }, { ...null, ...undefined, ...'ab', ...[9] });
});
t('spread-getters', function () {
  var calls = 0;
  var src = { get g() { calls++; return 'v'; } };
  var c = { ...src };
  p(c, calls, Object.getOwnPropertyDescriptor(c, 'g').value);
});
t('rest-params', function () {
  function f(a, ...r) { return [a, r, r.length]; }
  p(f(), f(1), f(1, 2, 3));
  var g = (...xs) => xs.length;
  p(g(), g(1, 2));
});
t('spread-holes', function () {
  p([...[1, , 3]], [...Array(2)]);
});
t('spread-arguments', function () {
  function f() { return [...arguments].reverse(); }
  p(f(1, 2, 3));
});
t('spread-not-iterable', function () {
  try { [...{}]; } catch (e) { p(e.name); }
  try { Math.max(...5); } catch (e) { p(e.name); }
});
t('spread-large', function () {
  var big = []; for (var i = 0; i < 5000; i++) big.push(i);
  p(Math.max(...big), [...big, ...big].length);
});
t('spread-copy-independence', function () {
  var a = [[1], [2]], b = [...a];
  b[0].push('x'); b.push([3]);
  p(a, b);
});
t('concat-vs-spread', function () {
  var a = [1], o = { length: 1, 0: 'z', [Symbol.isConcatSpreadable]: true };
  p(a.concat(o, [2], 3), [].concat([[1]], [2]));
});
