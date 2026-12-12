t('stringify-basic', function () {
  p(JSON.stringify({ a: 1, b: [1, 2, { c: null }], d: 'x"y\n', e: true }), JSON.stringify([1, 'a', null]), JSON.stringify('s'), JSON.stringify(null), JSON.stringify(5));
});
t('stringify-skips', function () {
  p(JSON.stringify({ u: undefined, f: function () {}, s: Symbol('x'), n: null, nan: NaN, inf: Infinity }), JSON.stringify([undefined, function () {}, NaN]), JSON.stringify(undefined), JSON.stringify(function () {}));
});
t('indent', function () {
  console.log(JSON.stringify({ a: [1, 2], b: { c: 3 }, e: [], o: {} }, null, 2));
  console.log(JSON.stringify([1, [2]], null, '--'));
  console.log(JSON.stringify({ a: 1 }, null, 20).length);
});
t('replacer-fn', function () {
  p(JSON.stringify({ a: 1, b: 'x', c: { d: 2 } }, function (k, v) { return typeof v === 'number' ? v * 10 : v; }));
  p(JSON.stringify({ a: 1, b: 2, c: 3 }, ['a', 'c']));
  var keys = [];
  JSON.stringify({ a: [1], b: 2 }, function (k, v) { keys.push(k === '' ? '<root>' : k); return v; });
  p(keys);
});
t('toJSON', function () {
  p(JSON.stringify({ d: new Date(Date.UTC(2020, 0, 2, 3, 4, 5)), o: { toJSON: function (k) { return 'custom-' + k; } } }));
});
t('parse-basic', function () {
  p(JSON.parse('{"a":[1,2,{"b":null}],"c":"\\u00e9\\n","d":-1.5e2,"e":true}'), JSON.parse('  [1 , 2]  '), JSON.parse('"s"'), JSON.parse('null'), JSON.parse('0'));
});
t('parse-reviver', function () {
  p(JSON.parse('{"a":1,"b":{"c":2,"d":[3,4]}}', function (k, v) { return typeof v === 'number' ? v + 1 : v; }));
  var order = [];
  JSON.parse('{"x":{"y":1},"z":2}', function (k, v) { order.push(k); return v; });
  p(order);
  p(JSON.parse('{"a":1,"b":2}', function (k, v) { return k === 'a' ? undefined : v; }));
  p(JSON.parse('[1,2,3]', function (k, v) { return k === '1' ? undefined : v; }));
  p(JSON.parse('{"d":"2020-01-02T00:00:00.000Z"}', function (k, v) { return k === 'd' ? new Date(v) : v; }));
});
t('parse-reviver-this', function () {
  var seen = [];
  JSON.parse('{"a":{"b":1}}', function (k, v) { seen.push(k + ':' + Object.keys(this).join('|')); return v; });
  p(seen);
});
t('parse-errors', function () {
  var bad = ['{', '{a:1}', "{'a':1}", '[1,]', '', 'undefined', '01', '1 2', '"unterminated', '{"a":1,}', 'NaN', '[1 2]'];
  p(bad.map(function (s) { try { JSON.parse(s); return 'ok'; } catch (e) { return e.name; } }));
});
t('roundtrip-special', function () {
  var o = { s: '  "\\/\b\f\t\u0001', u: 'é😀' };
  var j = JSON.stringify(o);
  p(j, JSON.parse(j).s === o.s);
});
t('proto-key-and-dups', function () {
  var o = JSON.parse('{"__proto__": 1, "a": 1, "a": 2}');
  p(Object.keys(o), o.a, Object.getPrototypeOf(o) === Object.prototype);
});
t('circular', function () {
  var a = {}; a.self = a;
  try { JSON.stringify(a); } catch (e) { p(e.name); }
});
t('bigint', function () {
  try { JSON.stringify({ n: 1n }); } catch (e) { p(e.name); }
  BigInt.prototype.toJSON = function () { return this.toString() + 'n'; };
  p(JSON.stringify({ n: 5n }));
  delete BigInt.prototype.toJSON;
});
t('number-formats', function () {
  p(JSON.stringify([1e21, 1e-7, -0, 0.1 + 0.2, 123456789012345680000]), JSON.parse('1E3'), JSON.parse('-0'));
});
t('boxed-and-map', function () {
  p(JSON.stringify([new Number(1), new String('s'), new Boolean(false), new Map([[1, 2]]), new Set([1])]));
});
t('deep-nesting', function () {
  var s = '', e = '';
  for (var i = 0; i < 500; i++) { s += '['; e += ']'; }
  var v = JSON.parse(s + e), d = 0;
  while (v.length) { v = v[0]; d++; }
  p(d);
});
