// Общий пролог для всех тестов (run.sh подклеивает его перед каждым файлом).
// Только самые простые возможности языка, чтобы вывод не зависел от того, что проверяет сам тест.
// console.log в движке не умеет красиво печатать объекты, поэтому всё печатаем через show().
function show(v, d) {
  d = d || 0;
  if (v === undefined) return 'undefined';
  if (v === null) return 'null';
  var t = typeof v;
  if (t === 'string') return d ? JSON.stringify(v) : v;
  if (t === 'number') return (v === 0 && 1 / v < 0) ? '-0' : String(v);
  if (t === 'bigint') return String(v) + 'n';
  if (t === 'boolean') return String(v);
  if (t === 'symbol') return v.toString();
  if (t === 'function') return '[Function]';
  if (d > 5) return '...';
  var i, out = [];
  if (Array.isArray(v)) {
    for (i = 0; i < v.length; i++) out.push(i in v ? show(v[i], d + 1) : '<hole>');
    return '[' + out.join(', ') + ']';
  }
  if (v instanceof Map) {
    v.forEach(function (x, k) { out.push(show(k, d + 1) + ' => ' + show(x, d + 1)); });
    return 'Map{' + out.join(', ') + '}';
  }
  if (v instanceof Set) {
    v.forEach(function (x) { out.push(show(x, d + 1)); });
    return 'Set{' + out.join(', ') + '}';
  }
  if (v instanceof Date) return isNaN(v.getTime()) ? 'Date(invalid)' : 'Date(' + v.toISOString() + ')';
  if (v instanceof RegExp) return String(v);
  if (v instanceof Error) return v.name + ': ' + v.message;
  if (typeof ArrayBuffer !== 'undefined' && ArrayBuffer.isView(v) && !(v instanceof DataView)) {
    for (i = 0; i < v.length; i++) out.push(show(v[i], d + 1));
    return v.constructor.name + '[' + out.join(', ') + ']';
  }
  var ks = Object.keys(v);
  for (i = 0; i < ks.length; i++) out.push(ks[i] + ': ' + show(v[ks[i]], d + 1));
  return '{' + out.join(', ') + '}';
}
function p() {
  var parts = [];
  for (var i = 0; i < arguments.length; i++) parts.push(show(arguments[i], 0));
  console.log(parts.join(' '));
}
// t(): один пункт теста; исключение внутри не обрывает весь файл, печатается только имя ошибки.
function t(name, fn) {
  try { fn(); } catch (e) { console.log('[' + name + '] THROW ' + (e && e.name)); }
}
