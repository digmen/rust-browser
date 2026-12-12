t('block-scope', function () {
  let a = 1;
  { let a = 2; p('inner', a); }
  p('outer', a);
});
t('for-let-closures', function () {
  var fs = [];
  for (let i = 0; i < 3; i++) fs.push(() => i);
  p(fs.map(f => f()));
});
t('for-let-mutated-in-body', function () {
  var fs = [];
  for (let i = 0; i < 6; i++) { fs.push(() => i); i++; }
  p(fs.map(f => f()));
});
t('for-in-let', function () {
  var fs = [];
  for (let k in { a: 1, b: 2, c: 3 }) fs.push(() => k);
  p(fs.map(f => f()));
});
t('for-of-const', function () {
  var fs = [];
  for (const v of [10, 20, 30]) fs.push(() => v);
  p(fs.map(f => f()));
});
t('while-let-body', function () {
  var fs = [], i = 0;
  while (i < 3) { let j = i * 10; fs.push(() => j); i++; }
  p(fs.map(f => f()));
});
t('tdz', function () {
  try { x; let x = 1; } catch (e) { p(e.name); }
});
t('tdz-closure', function () {
  var f = () => y;
  try { f(); } catch (e) { p(e.name); }
  let y = 5;
  p(f());
});
t('const-assign', function () {
  const c = 1;
  try { c = 2; } catch (e) { p(e.name); }
  p(c);
});
t('const-object-mutation', function () {
  const o = { a: 1 };
  o.a = 2;
  p(o);
});
t('switch-scope', function () {
  switch (1) {
    case 1: { let z = 'one'; p(z); break; }
    case 2: { let z = 'two'; p(z); }
  }
});
t('shadow-param', function () {
  function f(a) { { let a = 9; p(a); } return a; }
  p(f(1));
});
t('var-in-block', function () {
  { var v = 1; }
  p(v);
});
t('let-in-loop-init-closure', function () {
  var fs = [];
  for (let i = 0, n = 3; i < n; i++) fs.push(() => i + ':' + n);
  p(fs.map(f => f()));
});
t('nested-loops-let', function () {
  var out = [];
  for (let i = 0; i < 2; i++) for (let j = 0; j < 2; j++) out.push(() => i + '' + j);
  p(out.map(f => f()));
});
t('continue-closure', function () {
  var fs = [];
  for (let i = 0; i < 5; i++) { if (i % 2) continue; fs.push(() => i); }
  p(fs.map(f => f()));
});
t('label-block-let', function () {
  a: { let q = 1; if (q) break a; q = 2; }
  p('done');
});
