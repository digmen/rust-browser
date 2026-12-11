// Запускается с TZ=UTC и у node, и у движка.
t('utc-ctor', function () {
  var d = new Date(Date.UTC(2024, 1, 29, 13, 45, 30, 123));
  p(d.getTime(), d.toISOString(), d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), d.getUTCDay(), d.getUTCHours(), d.getUTCMinutes(), d.getUTCSeconds(), d.getUTCMilliseconds());
});
t('parse-iso', function () {
  p(Date.parse('2020-01-02T03:04:05Z'), Date.parse('2020-01-02'), Date.parse('2020-01-02T03:04:05.678+02:00'), new Date('2021-12-31T23:59:59.999Z').getTime(), isNaN(Date.parse('garbage')));
});
t('overflow-normalize', function () {
  p(new Date(Date.UTC(2020, 12, 1)).toISOString(), new Date(Date.UTC(2020, 0, 32)).toISOString(), new Date(Date.UTC(2020, 0, 0)).toISOString(), new Date(Date.UTC(2020, 0, 1, 25, 61, 61)).toISOString());
});
t('setters', function () {
  var d = new Date(0);
  d.setUTCFullYear(2000); d.setUTCMonth(11); d.setUTCDate(31); d.setUTCHours(23, 59, 59, 999);
  p(d.toISOString());
  d.setUTCDate(d.getUTCDate() + 1);
  p(d.toISOString(), d.setUTCMilliseconds(5));
});
t('local-equals-utc', function () {
  var d = new Date(2022, 5, 15, 12, 30);
  p(d.toISOString(), d.getHours(), d.getTimezoneOffset(), d.getDay(), d.getFullYear(), d.getMonth(), d.getDate());
});
t('strings', function () {
  var d = new Date(Date.UTC(2020, 2, 4, 5, 6, 7));
  p(d.toISOString(), d.toJSON(), d.toUTCString(), String(d.valueOf()), typeof Date.now());
  p(d.toDateString(), d.toTimeString().slice(0, 8));
});
t('arith', function () {
  var a = new Date(Date.UTC(2020, 0, 1)), b = new Date(Date.UTC(2020, 0, 3));
  p(b - a, (b - a) / 86400000, a < b, a == new Date(a), +a, a + 1 === String(a) + '1');
});
t('invalid', function () {
  var d = new Date('nope');
  p(isNaN(d), d.getTime(), String(d));
  try { d.toISOString(); } catch (e) { p(e.name); }
});
t('ctor-variants', function () {
  p(new Date(2020, 0).getMonth(), new Date(0).toISOString(), new Date(8.64e15).toISOString(), isNaN(new Date(8.64e15 + 1)), new Date(new Date(5)).getTime(), typeof Date());
});
t('leap-days', function () {
  var out = [];
  [1900, 2000, 2023, 2024].forEach(function (y) { out.push(new Date(Date.UTC(y, 1, 29)).getUTCMonth() === 1); });
  p(out);
});
t('toLocale', function () {
  var d = new Date(Date.UTC(2020, 11, 25, 15, 30, 0));
  p(d.toLocaleDateString('en-US', { timeZone: 'UTC' }), d.toLocaleTimeString('en-US', { timeZone: 'UTC' }), d.toLocaleString('en-US', { timeZone: 'UTC' }));
});
t('sort-dates', function () {
  var ds = [new Date(3e12), new Date(1e12), new Date(2e12)];
  ds.sort(function (a, b) { return a - b; });
  p(ds.map(function (d) { return d.getUTCFullYear(); }));
});
t('year-range', function () {
  p(new Date(Date.UTC(99, 0)).getUTCFullYear(), new Date(Date.UTC(-1, 0)).getUTCFullYear(), new Date('0001-01-01T00:00:00Z').getTime(), new Date(-1).toISOString());
});
