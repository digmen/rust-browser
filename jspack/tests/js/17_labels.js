t('break-outer', function () {
  var out = [];
  outer: for (var i = 0; i < 3; i++) {
    for (var j = 0; j < 3; j++) {
      if (j === 2) continue outer;
      if (i === 2) break outer;
      out.push(i + '' + j);
    }
  }
  p(out);
});
t('labeled-block', function () {
  var log = [];
  blk: {
    log.push(1);
    if (log.length) break blk;
    log.push(2);
  }
  p(log);
});
t('labeled-while', function () {
  var n = 0;
  loop1: while (true) { n++; loop2: while (true) { n += 10; if (n > 30) break loop1; continue loop1; } }
  p(n);
});
t('labeled-do-while', function () {
  var i = 0, out = [];
  lab: do { i++; for (;;) { if (i < 3) continue lab; break lab; } } while (i < 10);
  p(i);
});
t('labeled-for-in-of', function () {
  var out = [];
  a: for (var k in { x: 1, y: 2, z: 3 }) { for (var v of [1, 2]) { if (k === 'y') continue a; out.push(k + v); } }
  b: for (var w of [1, 2, 3]) { if (w === 2) break b; out.push('w' + w); }
  p(out);
});
t('same-label-sequential', function () {
  var c = 0;
  x: for (var i = 0; i < 2; i++) { c++; continue x; }
  x: for (var j = 0; j < 2; j++) { c += 10; break x; }
  p(c);
});
t('label-switch', function () {
  var out = [];
  sw: switch (2) { case 2: for (var i = 0; i < 3; i++) { if (i === 1) break sw; out.push(i); } out.push('unreached'); }
  p(out);
});
t('label-nested-function', function () {
  var out = [];
  l: for (var i = 0; i < 2; i++) { (function () { l: for (var j = 0; j < 5; j++) { if (j === 1) break l; out.push('in' + j); } })(); out.push('o' + i); }
  p(out);
});
t('label-if', function () {
  var out = [];
  q: if (true) { out.push('a'); break q; }
  p(out);
});
t('label-with-let-closure', function () {
  var fs = [];
  o: for (let i = 0; i < 3; i++) { for (let j = 0; j < 3; j++) { if (j > i) continue o; fs.push(() => i + ':' + j); } }
  p(fs.map(f => f()));
});
t('label-try', function () {
  var log = [];
  t1: try { log.push('t'); break t1; } finally { log.push('f'); }
  p(log);
});
