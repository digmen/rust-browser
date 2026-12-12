t('uint8-wrap', function () {
  var u = new Uint8Array([1, 255, 256, -1, 3.9, NaN]);
  p(u, u.length, u.byteLength, u.BYTES_PER_ELEMENT);
});
t('clamped', function () {
  p(new Uint8ClampedArray([300, -5, 1.5, 2.5, 254.5]));
});
t('int-types', function () {
  p(new Int8Array([127, 128, -129]), new Int16Array([32768, -32769]), new Uint16Array([65536, -1]), new Int32Array([2147483648, 1e10]), new Uint32Array([-1, 4294967296]));
});
t('float-types', function () {
  p(new Float32Array([1.1, 16777217, 1e40]), new Float64Array([1.1, -0, NaN]));
});
t('buffer-views', function () {
  var buf = new ArrayBuffer(8);
  var u8 = new Uint8Array(buf), u32 = new Uint32Array(buf);
  u32[0] = 0x01020304; u32[1] = 0xdeadbeef;
  p(u8, buf.byteLength, u32.byteOffset, new Uint8Array(buf, 2, 3));
});
t('dataview', function () {
  var dv = new DataView(new ArrayBuffer(16));
  dv.setInt16(0, -2); dv.setUint16(2, 0xabcd, true); dv.setFloat32(4, 1.5); dv.setFloat64(8, Math.PI, true);
  p(dv.getInt16(0), dv.getUint16(2, true), dv.getUint16(2), dv.getFloat32(4), dv.getFloat64(8, true), dv.getUint8(0), dv.byteLength);
});
t('set-subarray-slice', function () {
  var a = new Uint8Array(6);
  a.set([1, 2, 3], 1);
  var sub = a.subarray(1, 4), sl = a.slice(1, 4);
  sub[0] = 99;
  p(a, sub, sl, sub.byteOffset, sl.byteOffset);
});
t('array-methods', function () {
  var a = new Int16Array([5, 1, 4, 2, 3]);
  p(a.map(function (x) { return x * 2; }), a.filter(function (x) { return x > 2; }), a.reduce(function (s, x) { return s + x; }, 0), a.indexOf(4), a.includes(9), a.join('-'));
  p(Array.from(a.sort()), a.reverse(), a.fill(7, 1, 3), a.find(function (x) { return x > 6; }), a.findIndex(function (x) { return x === 3; }));
});
t('from-of-iter', function () {
  p(Uint8Array.from([1, 2, 3], function (x) { return x * 2; }), Uint8Array.of(1, 2), Array.from(new Uint8Array([4, 5]).entries()), [...new Uint8Array([6, 7]).keys()]);
});
t('sort-default-numeric', function () {
  p(new Float64Array([10, 9, 1, -5, 100]).sort(), new Uint8Array([10, 9, 1, 100]).sort());
});
t('out-of-range-index', function () {
  var u = new Uint8Array(2);
  u[5] = 1; u[-1] = 1;
  p(u, u[5], u[-1], Object.keys(u), 5 in u);
});
t('constructor-forms', function () {
  p(new Uint8Array(3), new Uint8Array(new Uint16Array([257, 2])), new Float32Array(new Set([1, 2])).length, new Uint8Array({ length: 2, 0: 9, 1: 8 }));
  try { new Uint8Array(-1); } catch (e) { p(e.name); }
  try { new Uint16Array(new ArrayBuffer(3)); } catch (e) { p(e.name); }
});
t('buffer-slice-resize', function () {
  var b = new ArrayBuffer(8);
  new Uint8Array(b).set([1, 2, 3, 4, 5, 6, 7, 8]);
  p(new Uint8Array(b.slice(2, 5)), b.slice(-2).byteLength, ArrayBuffer.isView(new Uint8Array(1)), ArrayBuffer.isView(b));
});
t('bigint64', function () {
  var b = new BigInt64Array(2);
  b[0] = -1n; b[1] = 2n ** 63n;
  p(b[0], b[1], new BigUint64Array([-1n])[0]);
});
t('typed-to-string-tag', function () {
  p(Object.prototype.toString.call(new Uint8Array()), new Uint8Array([1, 2]).toString(), String(new Float32Array(2)), new Uint8Array(2) instanceof Uint8Array, Object.getPrototypeOf(Uint8Array).name);
});
t('large', function () {
  var a = new Float64Array(100000), s = 0;
  for (var i = 0; i < a.length; i++) a[i] = i * 0.5;
  for (var j = 0; j < a.length; j++) s += a[j];
  p(s);
});
