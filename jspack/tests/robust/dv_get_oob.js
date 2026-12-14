// DataView: чтение за границей представления — RangeError, а не паника (в т.ч. представление короче 8 байт)
function t(f) { try { return String(f()); } catch (e) { return e.name; } }
var buf = new ArrayBuffer(12);
var d = new DataView(buf, 9);               // 3 байта
var names = ['Int8', 'Uint8', 'Int16', 'Uint16', 'Int32', 'Uint32', 'Float32', 'Float64'];
for (var i = 0; i < names.length; i++) {
  var m = 'get' + names[i];
  console.log(m + ' 0:' + t(function () { return d[m](0); }) + ' 1:' + t(function () { return d[m](1); }) +
    ' 3:' + t(function () { return d[m](3); }) + ' Inf:' + t(function () { return d[m](Infinity); }) + ' -1:' + t(function () { return d[m](-1); }));
}
console.log('getBigInt64 0:' + t(function () { return d.getBigInt64(0); }));
console.log('getBigUint64 0:' + t(function () { return d.getBigUint64(0); }));
console.log('getBigInt64 Inf:' + t(function () { return d.getBigInt64(Infinity); }));
console.log('getBigUint64 1e21:' + t(function () { return d.getBigUint64(1e21); }));
var d2 = new DataView(buf, 8);              // 4 байта
console.log('getBigInt64 1:' + t(function () { return d2.getBigInt64(1); }));
console.log('getInt32 0:' + t(function () { return d2.getInt32(0); }));
var d3 = new DataView(buf);                 // 12 байт
console.log('getBigInt64 4:' + t(function () { return d3.getBigInt64(4); }));
console.log('getBigInt64 5:' + t(function () { return d3.getBigInt64(5); }));
var d4 = new DataView(new ArrayBuffer(0));
console.log('empty getInt8 0:' + t(function () { return d4.getInt8(0); }));
