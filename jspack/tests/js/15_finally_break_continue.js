t('break-in-try-runs-finally', function () {
  var log = [];
  for (var i = 0; i < 5; i++) {
    try { if (i === 2) break; log.push('t' + i); } finally { log.push('f' + i); }
  }
  p(log);
});
t('continue-in-try-runs-finally', function () {
  var log = [];
  for (var i = 0; i < 3; i++) {
    try { if (i === 1) continue; log.push('t' + i); } finally { log.push('f' + i); }
    log.push('after' + i);
  }
  p(log);
});
t('break-in-finally-cancels-throw', function () {
  var r = [];
  for (var i = 0; i < 3; i++) {
    try { throw new Error('boom'); } finally { r.push('f' + i); break; }
  }
  p(r);
});
t('continue-in-finally-cancels-return', function () {
  function f() {
    var n = 0;
    while (n < 3) {
      n++;
      try { return 'ret' + n; } finally { if (n < 3) continue; }
    }
    return 'end' + n;
  }
  p(f());
});
t('return-in-finally-cancels-break', function () {
  function f() {
    for (var i = 0; i < 3; i++) {
      try { break; } finally { return 'from-finally'; }
    }
    return 'after-loop';
  }
  p(f());
});
t('labeled-break-through-finally', function () {
  var log = [];
  outer: for (var i = 0; i < 3; i++) {
    for (var j = 0; j < 3; j++) {
      try { if (j === 1) continue outer; if (i === 2) break outer; log.push(i + '' + j); } finally { log.push('f' + i + j); }
    }
  }
  p(log);
});
t('nested-finally-order', function () {
  var log = [];
  function f() {
    try {
      try { return 'a'; } finally { log.push('inner'); }
    } finally { log.push('outer'); }
  }
  p(f(), log);
});
t('finally-with-throw-overrides', function () {
  try { try { throw new Error('first'); } finally { throw new Error('second'); } } catch (e) { p(e.message); }
});
t('break-in-switch-in-try', function () {
  var log = [];
  for (var i = 0; i < 2; i++) {
    try { switch (i) { case 0: break; case 1: log.push('one'); continue; } log.push('post' + i); } finally { log.push('f' + i); }
  }
  p(log);
});
t('catch-then-finally-continue', function () {
  var out = [];
  for (var i = 0; i < 4; i++) {
    try { if (i % 2) throw i; out.push('n' + i); } catch (e) { out.push('c' + e); continue; } finally { out.push('f' + i); }
    out.push('tail' + i);
  }
  p(out);
});
t('generator-finally-break', function () {
  function* g() { for (var i = 0; i < 3; i++) { try { yield i; } finally { console.log('gf' + i); } } }
  for (var v of g()) { if (v === 1) break; }
  p('done');
});
t('for-of-return-in-try', function () {
  var closed = 0;
  var it = { [Symbol.iterator]: function () { var i = 0; return { next: function () { return { value: i++, done: false }; }, return: function () { closed++; return {}; } }; } };
  function f() { for (var x of it) { try { if (x === 2) return x; } finally { closed += 10; } } }
  p(f(), closed);
});
t('do-while-continue-finally', function () {
  var i = 0, log = [];
  do { i++; try { if (i === 2) continue; log.push(i); } finally { log.push('f'); } } while (i < 3);
  p(log);
});
t('labeled-block-finally', function () {
  var log = [];
  lbl: { try { log.push('t'); break lbl; } finally { log.push('f'); } }
  p(log);
});
