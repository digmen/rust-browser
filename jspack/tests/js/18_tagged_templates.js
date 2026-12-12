t('basic', function () {
  function tag(s, ...v) { return s.join('|') + '#' + v.join(','); }
  p(tag`a${1}b${2}c`, tag`no subs`, tag`${'x'}`);
});
t('raw', function () {
  function r(s) { return s.raw.join('|') + ' vs ' + s.join('|'); }
  p(r`a\nb${1}\t`, String.raw`C:\dir\n${1 + 1}`);
});
t('strings-frozen-cached', function () {
  function id(s) { return s; }
  function get() { return id`x${1}y`; }
  var a = get(), b = get();
  p(a === b, Object.isFrozen(a), Array.isArray(a), a.length, Object.isFrozen(a.raw), id`x${1}y` === a);
});
t('member-and-call-tags', function () {
  var o = { tag: function (s, v) { return this.n + s[0] + v + s[1]; }, n: 'o:' };
  p(o.tag`<${5}>`);
  function curry(s) { return function (s2) { return s[0] + '+' + s2[0]; }; }
  p(curry`one``two`);
});
t('untagged-template', function () {
  var n = 3, o = { a: [1, 2] };
  p(`n=${n} sum=${n + 1} obj=${o.a} nested=${`in${n}`} expr=${n > 2 ? 'big' : 'small'}`);
  p(`line1
line2`, `\${not}`, `a${''}b`, `${null}${undefined}`);
});
t('template-toString-order', function () {
  var log = [];
  var a = { toString: function () { log.push('a'); return 'A'; } }, b = { toString: function () { log.push('b'); return 'B'; } };
  p(`${a}-${b}`, log);
});
t('invalid-escape-in-tag', function () {
  function f(s) { return [s[0], s.raw[0]]; }
  p(f`\unicode and \xerxes`);
});
t('tag-returns-non-string', function () {
  function obj(s, ...v) { return { s: s.length, v: v }; }
  p(obj`a${1}b${2}c`);
});
t('html-escape-example', function () {
  function esc(s, ...v) { return s.reduce(function (acc, str, i) { return acc + str + (i < v.length ? String(v[i]).replace(/[<>&]/g, function (c) { return { '<': '&lt;', '>': '&gt;', '&': '&amp;' }[c]; }) : ''); }, ''); }
  p(esc`<b>${'<script>&'}</b>`);
});
t('symbol-in-template-throws', function () {
  try { `${Symbol('s')}`; } catch (e) { p(e.name); }
});
t('new-target-tag', function () {
  function T(s) { return s[0]; }
  p(T`ctor`);
});
