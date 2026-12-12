var out = [];
async function* ag() { yield 1; await null; yield 2; try { yield 3; } finally { out.push('ag-finally'); } }
async function* delayed(n) { for (var i = 0; i < n; i++) { await new Promise(function (r) { setTimeout(r, 1); }); yield i; } }
(async function () {
  for await (var v of ag()) { out.push('v' + v); if (v === 3) break; }
  var it = ag();
  out.push(JSON.stringify(await it.next()));
  out.push(JSON.stringify(await it.return('early')));
  out.push(JSON.stringify(await it.next()));
  var all = [];
  for await (var d of delayed(3)) all.push(d);
  out.push('delayed ' + all);
  async function* thrower() { yield 'a'; throw new Error('agboom'); }
  try { for await (var x of thrower()) out.push(x); } catch (e) { out.push('caught ' + e.message); }
  async function* inner() { yield 'i1'; yield 'i2'; }
  async function* outer() { yield 'o1'; yield* inner(); yield* [Promise.resolve('p'), 'q']; }
  var o = []; for await (var z of outer()) o.push(z);
  out.push('delegate ' + o);
  out.push(Object.prototype.toString.call(ag()), typeof ag().next, typeof ag()[Symbol.asyncIterator]);
  var results = await Promise.all([ag().next(), ag().next()]);
  out.push(JSON.stringify(results));
  var g = ag(); var p1 = g.next(), p2 = g.next(), p3 = g.next();
  out.push(JSON.stringify(await Promise.all([p1, p2, p3])));
  // await внутри for-of по обычному массиву промисов
  var vals = []; for (var pr of [Promise.resolve(1), Promise.resolve(2)]) vals.push(await pr);
  out.push('seq ' + vals);
  // порядок микрозадач
  var order = [];
  var pa = Promise.resolve().then(function () { order.push('a1'); }).then(function () { order.push('a2'); });
  var pb = (async function () { order.push('b0'); await undefined; order.push('b1'); await undefined; order.push('b2'); })();
  await Promise.all([pa, pb]);
  out.push('order ' + order);
  // top-level thenable assimilation timing
  var tick = []; var th = { then: function (r) { tick.push('then-called'); r('T'); } };
  tick.push('before'); var tv = await th; tick.push('after ' + tv);
  out.push(tick.join(','));
  console.log(out.join('\n'));
})().catch(function (e) { console.log('FAILED ' + e.name + ' ' + e.message + '\n' + out.join('\n')); });
