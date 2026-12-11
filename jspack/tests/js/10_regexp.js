t('test-exec', function () {
  var r = /(\d+)-(\w+)/;
  var m = r.exec('xx 42-abc yy');
  p(r.test('nope'), m[0], m[1], m[2], m.index, m.length, m.input);
});
t('global-lastIndex', function () {
  var r = /a/g, s = 'banana', out = [];
  var m;
  while ((m = r.exec(s)) !== null) out.push(m.index + ':' + r.lastIndex);
  p(out, r.lastIndex);
});
t('match-matchAll', function () {
  p('a1b22c333'.match(/\d+/g), 'abc'.match(/x/), 'abc'.match(/b/).index);
  p([...'a1b2'.matchAll(/([a-z])(\d)/g)].map(function (m) { return m[1] + m[2] + '@' + m.index; }));
});
t('replace-string-fn', function () {
  p('John Smith'.replace(/(\w+)\s(\w+)/, '$2, $1'), 'aaa'.replace(/a/g, 'b'), 'x'.replace('x', '$&$&'),
    'abc'.replace(/b/, function (m, off, s) { return '[' + m + off + s + ']'; }),
    'a-b-c'.replaceAll('-', '+'), 'a.b'.replaceAll(/\./g, '!'));
});
t('named-groups', function () {
  var m = /(?<y>\d{4})-(?<mo>\d\d)/.exec('on 2024-05-17');
  p(m.groups.y, m.groups.mo, '2024-05'.replace(/(?<y>\d+)-(?<m>\d+)/, '$<m>/$<y>'));
});
t('lookaround', function () {
  p('price: $42, €7'.match(/(?<=\$)\d+/)[0], 'foobar foobaz'.match(/foo(?=baz)/).index, 'abc'.match(/(?<!a)c/), 'a1'.replace(/(?!a)\w/, '_'));
});
t('flags', function () {
  var r = /a.b/gims;
  p(r.flags, r.global, r.ignoreCase, r.multiline, r.dotAll, r.source, String(r));
  p(/a.b/s.test('a\nb'), /a.b/.test('a\nb'), /^b/m.test('a\nb'), /A/i.test('a'));
});
t('sticky', function () {
  var r = /foo/y;
  r.lastIndex = 3;
  p(r.test('barfoo'), r.lastIndex, r.test('barfoo'));
});
t('split', function () {
  p('a1b2c3'.split(/\d/), 'a1b2c3'.split(/(\d)/), 'abc'.split(''), 'a,b,,c'.split(',', 3), ''.split(','), ''.split(''));
});
t('unicode', function () {
  p(/\u{1F600}/u.test('😀'), '😀'.match(/./gu).length, '😀'.match(/./g).length, /\p{L}+/u.exec('héllo wörld')[0]);
});
t('backrefs-quantifiers', function () {
  p(/(a+)\1/.exec('aaaa')[0], /a{2,3}/.exec('aaaa')[0], /a+?/.exec('aaa')[0], /(a|ab)(c|bcd)(d*)/.exec('abcd'));
});
t('special-chars', function () {
  p(/[\w.+-]+@[\w-]+\.[\w.]+/.exec('mail me: a.b+c@ex-ample.co.uk!')[0], /\bfoo\b/.test('a foo b'), /[^\d\s]+/.exec('12 ab3')[0]);
});
t('regexp-ctor', function () {
  var r = new RegExp('a+', 'g');
  var r2 = new RegExp(/x/gi);
  var r3 = new RegExp('\\d+\\.\\d*');
  p(r.test('caat'), r2.flags, r3.source, r3.test('3.14'));
});
t('search-and-escape', function () {
  p('hello'.search(/l/), 'hello'.search(/z/), 'a.b*c'.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
});
t('replace-special-patterns', function () {
  p('abc'.replace('b', "$`|$'"), 'aaa'.replace(/a/g, '$$'), 'xyz'.replace(/(y)/, '$1$1$0'));
});
t('catastrophic-safe', function () {
  p(/^(a+)+$/.test('aaaaaaaaaaaaaaaaaaaaaab'.slice(0, 20)));
});
t('case-insensitive-unicode', function () {
  p(/straße/i.test('STRASSE'), /é/i.test('É'), 'İ'.toLowerCase().length);
});
