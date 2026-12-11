t('access', function () {
  var s = 'Hello, World';
  p(s.length, s[0], s.at(-1), s.charAt(4), s.charAt(99), s.charCodeAt(1), s.codePointAt(0), s[99], s.indexOf('o'), s.lastIndexOf('o'), s.indexOf('o', 5), s.includes('World'), s.startsWith('Hell'), s.endsWith('d'), s.startsWith('World', 7));
});
t('slicing', function () {
  var s = 'abcdef';
  p(s.slice(1, 3), s.slice(-2), s.slice(2, -1), s.substring(3, 1), s.substring(-1, 2), s.substr(1, 2), s.substr(-3), s.slice(4, 1));
});
t('case-trim-pad-repeat', function () {
  p('AbC'.toUpperCase(), 'AbC'.toLowerCase(), '  x \n'.trim() + '|', '  x '.trimStart() + '|', '  x '.trimEnd() + '|', '5'.padStart(3, '0'), '5'.padEnd(3, 'ab'), 'abc'.padStart(2), 'ab'.repeat(3), 'x'.repeat(0));
});
t('split-join-concat', function () {
  p('a,b,c'.split(','), 'abc'.split(''), 'a b  c'.split(' '), 'abc'.split('', 2), 'abc'.split(), 'a'.concat('b', 1, null), 'x'.split('x'));
});
t('replace', function () {
  p('aXbXc'.replace('X', '-'), 'aXbXc'.replaceAll('X', '-'), 'abc'.replace('b', function (m) { return m.toUpperCase(); }), 'abc'.replace('z', 'q'), 'a$b'.replace('$', '$$'), 'abc'.replace('b', '$&$&'));
});
t('compare', function () {
  p('a' < 'b', 'a' < 'B', 'abc' < 'abd', '10' < '9', '10' < 9, 'a'.localeCompare('b'), 'b'.localeCompare('a'), 'a'.localeCompare('a'), ['b', 'a', 'c'].sort().join(''));
});
t('unicode', function () {
  var e = '😀';
  p(e.length, e.charCodeAt(0), e.codePointAt(0), e.codePointAt(1), [...e].length, String.fromCodePoint(128512) === e, String.fromCharCode(0xD83D, 0xDE00) === e, 'é'.normalize('NFD').length, 'é'.normalize('NFC').length, 'ß'.toUpperCase(), 'İ'.length);
});
t('well-formed', function () {
  p('ab\uD800'.isWellFormed(), 'ab'.isWellFormed(), 'ab\uD800'.toWellFormed().charCodeAt(2));
});
t('fromCharCode-raw', function () {
  p(String.fromCharCode(72, 105), String.raw`a\nb`, String.fromCharCode(), 'abc'.charCodeAt(5));
});
t('number-conversion', function () {
  p(String(123), String(1.5), String(-0), String(1e21), String(1e-7), String(null), String(undefined), String(true), String([1, 2]), String({}), `${[]}`, String(123456789012345680000), (255).toString(16), (255).toString(2), (-255).toString(36), (0.5).toString(2), (3.14159).toFixed(2));
});
t('string-object', function () {
  var s = new String('boxed');
  p(typeof s, s.length, s + '!', s == 'boxed', s === 'boxed', typeof s.valueOf(), Object.keys(new String('ab')), 'x'.constructor === String);
});
t('escapes', function () {
  p('a\tb\\n', 'q"uote\'s', '\x41B\u{43}', 'line1\
line2', 'a\0b'.length, '\v\f'.length);
});
t('html-and-misc', function () {
  p('abc'.anchor === undefined ? 'noanchor' : 'anchor', 'x'.big === undefined ? 'nobig' : 'big', escape('a b+c'), unescape('%u0041%41'), encodeURIComponent('a b&c/é'), decodeURIComponent('%E2%82%AC'), encodeURI('http://x/a b?q=é'), btoa('hello'), atob('aGVsbG8='));
});
t('search-match-misc', function () {
  p('abcabc'.search('c'), 'abc'.match('b').index, 'a-b_c'.split(/[-_]/), 'camelCaseString'.replace(/([A-Z])/g, ' $1').toLowerCase(), 'snake_case'.replace(/_(\w)/g, function (m, c) { return c.toUpperCase(); }));
});
t('localeCompare-sort-intl', function () {
  p(['é', 'e', 'z', 'a'].sort(function (a, b) { return a.localeCompare(b); }), 'a'.localeCompare('B'), 'A'.localeCompare('a'));
});
t('toLocale-case', function () {
  p('I'.toLocaleLowerCase(), 'i'.toLocaleUpperCase(), 'Ǆ'.toLowerCase());
});
