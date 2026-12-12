// Array.fromAsync, import() и import.meta
var out = [];
(async function () {
  out.push(JSON.stringify(await Array.fromAsync([1, Promise.resolve(2), 3])));
  async function* g() { yield 1; yield 2; }
  out.push(JSON.stringify(await Array.fromAsync(g())));
  out.push(JSON.stringify(await Array.fromAsync([1, 2], function (x) { return x * 2; })));
  out.push(JSON.stringify(await Array.fromAsync({ length: 2, 0: 'a', 1: Promise.resolve('b') })));
  out.push(typeof Array.fromAsync + ' ' + Array.fromAsync.length);
  var pr = import('./no-such-module-xyz.js');
  out.push('import returns promise: ' + (pr instanceof Promise));
  out.push('import rejects: ' + (await pr.then(function () { return false; }, function (e) { return e instanceof Error; })));
  out.push('meta: ' + typeof import.meta + ' ' + typeof import.meta.url + ' ' + (import.meta === import.meta));
})().then(function () { console.log(out.join('\n')); }, function (e) { console.log('THROW ' + e); });
