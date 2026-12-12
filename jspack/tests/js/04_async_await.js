var log = [];
function L(x) { log.push(x); }
L('sync-start');
setTimeout(function () { L('timeout-0'); }, 0);
Promise.resolve().then(function () { L('micro-1'); }).then(function () { L('micro-2'); });
queueMicrotask(function () { L('queueMicrotask'); });
(async function () {
  L('async-body-start');
  await null;
  L('after-await-1');
  var v = await new Promise(function (r) { setTimeout(function () { r('late'); }, 5); });
  L('got-' + v);
  try { await Promise.reject(new Error('nope')); } catch (e) { L('caught-' + e.message); }
  var all = await Promise.all([1, Promise.resolve(2), new Promise(function (r) { setTimeout(r, 1, 3); })]);
  L('all-' + all.join(','));
  var st = await Promise.allSettled([Promise.resolve(1), Promise.reject('x')]);
  L('settled-' + st.map(function (s) { return s.status + ':' + (s.value || s.reason); }).join(','));
  var race = await Promise.race([new Promise(function (r) { setTimeout(r, 20, 'slow'); }), new Promise(function (r) { setTimeout(r, 2, 'fast'); })]);
  L('race-' + race);
  var any = await Promise.any([Promise.reject(1), Promise.resolve('any-ok')]);
  L(any);
  try { await Promise.any([Promise.reject(1), Promise.reject(2)]); } catch (e) { L('any-fail-' + e.name + '-' + e.errors.length); }
  var thenable = await { then: function (res) { res('thenable'); } };
  L(thenable);
  async function inner(n) { if (n === 0) throw new RangeError('deep'); return await inner(n - 1); }
  try { await inner(3); } catch (e) { L('inner-' + e.name); }
  var r = await (async () => 42)();
  L('arrow-' + r);
  var f = await Promise.resolve(1).finally(function () { L('finally-ran'); });
  L('finally-val-' + f);
  console.log(log.join('\n'));
})();
L('sync-end');
