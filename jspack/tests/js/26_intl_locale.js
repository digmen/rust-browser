// Заглушки Intl и toLocale*: сравниваем с node для en-US (самый частый случай на страницах).
t('number-toLocaleString', function () {
  p((1234567.891).toLocaleString('en-US'), (1234.5).toLocaleString(), (0).toLocaleString('en-US'), (-9876.5).toLocaleString('en-US'), (1e21).toLocaleString('en-US'), (0.000123).toLocaleString('en-US'), NaN.toLocaleString('en-US'));
});
t('NumberFormat-basic', function () {
  var nf = new Intl.NumberFormat('en-US');
  p(nf.format(1234567.891), nf.format(0.5), nf.format(-1000), typeof nf.resolvedOptions);
});
t('NumberFormat-options', function () {
  p(new Intl.NumberFormat('en-US', { style: 'currency', currency: 'USD' }).format(1234.5),
    new Intl.NumberFormat('en-US', { style: 'percent' }).format(0.256),
    new Intl.NumberFormat('en-US', { minimumFractionDigits: 2 }).format(5),
    new Intl.NumberFormat('en-US', { maximumFractionDigits: 0 }).format(2.5),
    new Intl.NumberFormat('en-US', { notation: 'compact' }).format(1234567),
    new Intl.NumberFormat('en-US', { useGrouping: false }).format(12345));
});
t('toLocaleString-options', function () {
  p((1234.5).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 }), (0.5).toLocaleString('en-US', { style: 'percent' }), (12).toLocaleString('en-US', { minimumIntegerDigits: 3 }));
});
t('DateTimeFormat', function () {
  var d = new Date(Date.UTC(2021, 6, 4, 18, 5, 9));
  p(new Intl.DateTimeFormat('en-US', { timeZone: 'UTC' }).format(d),
    new Intl.DateTimeFormat('en-US', { timeZone: 'UTC', year: 'numeric', month: 'long', day: 'numeric' }).format(d),
    new Intl.DateTimeFormat('en-US', { timeZone: 'UTC', hour: '2-digit', minute: '2-digit', hour12: false }).format(d),
    new Intl.DateTimeFormat('en-US', { timeZone: 'UTC', weekday: 'short' }).format(d));
});
t('DateTimeFormat-resolved', function () {
  var r = new Intl.DateTimeFormat().resolvedOptions();
  p(typeof r.timeZone, typeof r.locale, typeof Intl.DateTimeFormat().format);
});
t('PluralRules-List-Relative', function () {
  p(new Intl.PluralRules('en-US').select(1), new Intl.PluralRules('en-US').select(2), new Intl.PluralRules('en-US', { type: 'ordinal' }).select(2));
  p(new Intl.ListFormat('en', { style: 'long', type: 'conjunction' }).format(['a', 'b', 'c']));
  p(new Intl.RelativeTimeFormat('en', { numeric: 'auto' }).format(-1, 'day'), new Intl.RelativeTimeFormat('en').format(3, 'hour'));
});
t('Collator-Segmenter', function () {
  p(['b', 'a', 'C'].sort(new Intl.Collator('en').compare), new Intl.Collator('en', { sensitivity: 'base' }).compare('a', 'A'), new Intl.Collator(undefined, { numeric: true }).compare('2', '10'));
  p([...new Intl.Segmenter('en', { granularity: 'grapheme' }).segment('a😀')].length);
});
t('Intl-misc', function () {
  p(typeof Intl, Object.prototype.toString.call(Intl), Intl.getCanonicalLocales('EN-us'), Intl.NumberFormat.supportedLocalesOf(['en-US']), typeof Intl.DisplayNames);
});
t('localeCompare-options', function () {
  p('a'.localeCompare('B', 'en', { sensitivity: 'base' }), '2'.localeCompare('10', undefined, { numeric: true }), 'ä'.localeCompare('z', 'de'));
});
t('date-toLocaleString-defaults-utc', function () {
  var d = new Date(Date.UTC(2020, 0, 5, 7, 8, 9));
  p(d.toLocaleDateString('en-US', { timeZone: 'UTC', month: 'short', day: 'numeric', year: 'numeric' }), d.toLocaleTimeString('en-US', { timeZone: 'UTC', hour12: false }), d.toLocaleDateString('en-GB', { timeZone: 'UTC' }), d.toLocaleDateString('de-DE', { timeZone: 'UTC' }));
});
