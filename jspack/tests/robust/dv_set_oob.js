// DataView: запись за границей — RangeError; порядок: индекс (ToIndex) -> значение -> границы
function t(f) { try { f(); return 'ok'; } catch (e) { return e.name; } }
var buf = new ArrayBuffer(12);
var d = new DataView(buf, 9);               // 3 байта
var names = ['Int8', 'Uint8', 'Int16', 'Uint16', 'Int32', 'Uint32', 'Float32', 'Float64'];
for (var i = 0; i < names.length; i++) {
  var m = 'set' + names[i];
  console.log(m + ' 0:' + t(function () { d[m](0, 1); }) + ' 1:' + t(function () { d[m](1, 1); }) +
    ' 3:' + t(function () { d[m](3, 1); }) + ' Inf:' + t(function () { d[m](Infinity, 1); }) + ' -1:' + t(function () { d[m](-1, 1); }));
}
console.log('setBigInt64 0:' + t(function () { d.setBigInt64(0, 1n); }));
console.log('setBigUint64 0:' + t(function () { d.setBigUint64(0, 1n); }));
console.log('setBigInt64 Inf:' + t(function () { d.setBigInt64(Infinity, 1n); }));
// значение приводится до проверки границ: valueOf вызывается, потом RangeError
var called = 0;
var o = { valueOf: function () { called++; return 1; } };
console.log('range after conversion:' + t(function () { d.setInt32(100, o); }) + ' called=' + called);
// отрицательный индекс — RangeError до приведения значения
called = 0;
console.log('neg index:' + t(function () { d.setInt8(-1, o); }) + ' called=' + called);
// запись за границей не портит буфер
var b2 = new Uint8Array(buf);
console.log('buffer:' + Array.prototype.join.call(b2, ','));
