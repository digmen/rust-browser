t('map-filter-reduce', function () {
  var a = [1, 2, 3, 4, 5];
  p(a.map(function (x, i) { return x * i; }), a.filter(function (x) { return x % 2; }), a.reduce(function (s, x) { return s + x; }), a.reduceRight(function (s, x) { return s + '-' + x; }), a.reduce(function (s, x) { return s + x; }, 10));
});
t('find-family', function () {
  var a = [5, 12, 8, 130, 44];
  p(a.find(function (x) { return x > 10; }), a.findIndex(function (x) { return x > 10; }), a.findLast(function (x) { return x > 10; }), a.findLastIndex(function (x) { return x > 10; }), a.find(function (x) { return x > 500; }), a.indexOf(8), a.lastIndexOf(8), a.includes(130), [NaN].includes(NaN), [NaN].indexOf(NaN));
});
t('some-every-forEach', function () {
  p([1, 2].some(function (x) { return x > 1; }), [1, 2].every(function (x) { return x > 1; }), [].every(function () { return false; }), [].some(function () { return true; }));
  var s = 0; [1, 2, 3].forEach(function (x, i, arr) { s += x * arr.length + i; });
  p(s);
});
t('sort', function () {
  p([3, 1, 10, 2].sort(), [3, 1, 10, 2].sort(function (a, b) { return a - b; }), ['b', 'a', 'C'].sort(), [undefined, 3, null, 1].sort());
  var people = [{ n: 'a', a: 1 }, { n: 'b', a: 0 }, { n: 'c', a: 1 }, { n: 'd', a: 0 }];
  p(people.sort(function (x, y) { return x.a - y.a; }).map(function (x) { return x.n; }));
  var big = []; for (var i = 0; i < 1000; i++) big.push((i * 7919) % 1009);
  big.sort(function (a, b) { return a - b; });
  p(big.slice(0, 5), big.slice(-3));
});
t('splice-slice', function () {
  var a = [1, 2, 3, 4, 5];
  p(a.splice(1, 2), a, a.splice(-1), a, a.splice(1, 0, 'x', 'y'), a, a.splice(1), a);
  p([1, 2, 3, 4].slice(1, -1), [1, 2, 3].slice(-2), [1, 2, 3].slice(5), [1, 2, 3].slice());
});
t('push-pop-shift-unshift', function () {
  var a = [];
  p(a.push(1, 2, 3), a.pop(), a.shift(), a.unshift(7, 8), a, [].pop(), [].shift());
});
t('flat-flatMap', function () {
  p([1, [2, [3, [4]]]].flat(), [1, [2, [3, [4]]]].flat(Infinity), [1, 2].flatMap(function (x) { return [x, x * 2]; }), [[1], [2]].flatMap(function (x) { return x; }));
});
t('fill-copyWithin-reverse', function () {
  p(new Array(3).fill(0), [1, 2, 3, 4, 5].fill(9, 1, 3), [1, 2, 3, 4, 5].copyWithin(0, 3), [1, 2, 3].reverse(), Array(3).fill().map(function (_, i) { return i; }));
});
t('from-of-isArray', function () {
  p(Array.from('abc'), Array.from([1, 2], function (x) { return x * 2; }), Array.of(7), Array.of(1, 2), Array.isArray([]), Array.isArray({ length: 0 }), Array(3).length, Array(1, 2));
});
t('join-toString-concat', function () {
  p([1, [2, 3], null, undefined, 'x'].join(), [1, 2].join(' + '), String([1, [2, 3]]), [].concat(1, [2], [[3]]), [,].length, [1, , 3].join('-'));
});
t('at-with-toSorted-etc', function () {
  var a = [3, 1, 2];
  p(a.at(-1), a.at(0), a.at(5), a.toSorted(), a, a.toReversed(), a.with(1, 'w'), a.toSpliced(1, 1), a.toSorted(function (x, y) { return y - x; }));
});
t('keys-values-entries', function () {
  p([...['a', 'b'].keys()], [...['a', 'b'].values()], [...['a', 'b'].entries()], Object.keys(['a', 'b']));
});
t('holes', function () {
  var a = [1, , 3];
  var visited = [];
  a.forEach(function (x, i) { visited.push(i); });
  p(visited, a.length, 1 in a, a.map(function (x) { return x; }).length, Object.keys(a), a.indexOf(undefined), a.includes(undefined), a.findIndex(function (x) { return x === undefined; }));
});
t('length-and-index-semantics', function () {
  var a = [];
  a[3] = 'x';
  p(a.length, a, a['3'], a['03']);
  a.length = 0;
  a['foo'] = 1;
  p(a.length, Object.keys(a));
});
t('groupBy-and-misc', function () {
  p(Object.groupBy([1, 2, 3, 4], function (x) { return x % 2 ? 'odd' : 'even'; }), [1, 2, 3].entries().next(), Array.prototype.slice.call({ 0: 'a', 1: 'b', length: 2 }), [3, 2, 1].map(String), ['1', '2', '3'].map(Number), ['10', '10', '10'].map(parseInt));
});
t('large-array', function () {
  var a = [];
  for (var i = 0; i < 100000; i++) a.push(i);
  p(a.length, a.reduce(function (s, x) { return s + x; }, 0), a.filter(function (x) { return x % 1000 === 0; }).length);
});
