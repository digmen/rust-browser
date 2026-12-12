t('member', function () {
  var o = { a: { b: { c: 1 } }, n: null, arr: [1, [2]] };
  p(o?.a?.b?.c, o.n?.x, o.zz?.x.y.z, o?.['a']?.['b'], o.arr?.[1]?.[0], o.arr?.[5]?.[0], undefined?.x);
});
t('call', function () {
  var o = { f: function () { return this === o; }, g: null };
  p(o.f?.(), o.g?.(), o.h?.(1), o?.f(), (o.f)?.());
});
t('short-circuit-args', function () {
  var n = 0, o = null;
  o?.m(n++);
  o?.[n++];
  p(n);
});
t('short-circuit-chain', function () {
  var o = { a: null };
  p(o.a?.b.c.d, o.a?.b().c);
});
t('delete-optional', function () {
  var o = { a: { b: 1 } };
  p(delete o?.a?.b, o, delete o.z?.q);
});
t('nullish', function () {
  p(null ?? 'd', undefined ?? 'd', 0 ?? 'd', '' ?? 'd', false ?? 'd', NaN ?? 'd');
  p((null || undefined) ?? 'x', null ?? (0 || 'y'));
});
t('logical-assign', function () {
  var a = null, b = 0, c = 1, o = { n: undefined, z: 0 };
  a ??= 'A'; b ||= 'B'; c &&= 'C'; o.n ??= 'N'; o.z ||= 'Z';
  p(a, b, c, o);
});
t('logical-assign-short-circuit', function () {
  var log = [], o = { get v() { log.push('get'); return 1; }, set v(x) { log.push('set'); } };
  o.v ||= 5; o.v ??= 5; o.v &&= 5;
  p(log);
});
t('optional-with-tagged-and-new', function () {
  var o = { C: function () { this.k = 1; }, s: null };
  p(new o.C().k, o.s?.length, o?.C?.name);
});
t('optional-in-conditions', function () {
  var cfg = { opts: { depth: 0 } };
  p(cfg.opts?.depth ?? 10, cfg.missing?.depth ?? 10, cfg?.opts?.depth || 10);
});
t('string-and-array-methods', function () {
  var s = null, arr = [1, 2];
  p(s?.length, s?.toUpperCase(), arr?.map(function (x) { return x * 2; }), arr?.at?.(-1));
});
t('optional-call-this', function () {
  var o = { a: { f() { return this === o.a; } } };
  p(o.a?.f(), o?.a.f?.(), (o.a?.f)(), o.a.f?.call(o));
});
