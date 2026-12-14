// DataView: конструктор с неправильными смещением и длиной — RangeError, не паника
function t(f) { try { var d = f(); return d.byteOffset + '/' + d.byteLength; } catch (e) { return e.name; } }
var buf = new ArrayBuffer(8);
console.log('off 0:' + t(function () { return new DataView(buf, 0); }));
console.log('off 8:' + t(function () { return new DataView(buf, 8); }));
console.log('off 9:' + t(function () { return new DataView(buf, 9); }));
console.log('off Inf:' + t(function () { return new DataView(buf, Infinity); }));
console.log('off -1:' + t(function () { return new DataView(buf, -1); }));
console.log('len 8:' + t(function () { return new DataView(buf, 0, 8); }));
console.log('len 9:' + t(function () { return new DataView(buf, 0, 9); }));
console.log('len Inf:' + t(function () { return new DataView(buf, 0, Infinity); }));
console.log('len -1:' + t(function () { return new DataView(buf, 0, -1); }));
console.log('off 4 len 4:' + t(function () { return new DataView(buf, 4, 4); }));
console.log('off 4 len 5:' + t(function () { return new DataView(buf, 4, 5); }));
console.log('off 1e21:' + t(function () { return new DataView(buf, 1e21, 1); }));
