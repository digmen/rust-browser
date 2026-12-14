// DataView: обычное чтение/запись в границах не сломалось (в т.ч. BigInt и порядок байт)
var b = new ArrayBuffer(16);
var d = new DataView(b, 4, 8);
d.setBigInt64(0, -2n);
console.log(String(d.getBigInt64(0)) + 'n ' + String(d.getBigUint64(0)) + 'n');
d.setBigUint64(0, 0x0102030405060708n, true);
console.log(Array.prototype.join.call(new Uint8Array(b), ','));
console.log(String(d.getBigUint64(0, true)) + 'n ' + String(d.getBigUint64(0)) + 'n');
d.setUint32(4, 0xdeadbeef);
console.log(d.getUint32(4).toString(16) + ' ' + d.getUint32(4, true).toString(16) + ' ' + d.getInt8(7) + ' ' + d.getUint8(4));
d.setFloat64(0, 1.5);
console.log(d.getFloat64(0) + ' ' + d.getInt16(0));
d.setInt16(6, -2, true);
console.log(d.getInt16(6, true) + ' ' + d.getUint16(6));
console.log(d.byteOffset + ' ' + d.byteLength);
