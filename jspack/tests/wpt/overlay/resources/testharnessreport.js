// Наш отчётный файл для testharness.js (подменяет resources/testharnessreport.js из WPT только при прогоне,
// сам WPT не меняется). Печатает итог одной строкой «WPT_RESULT {json}», которую читает run.py.
(function () {
  if (typeof add_completion_callback !== 'function') return;
  setup({ output: false });
  add_completion_callback(function (tests, status) {
    var out = {
      h: status.status,
      m: String(status.message || '').slice(0, 160),
      t: tests.map(function (t) { return [t.name, t.status, String(t.message || '').slice(0, 160)]; })
    };
    console.log('WPT_RESULT ' + JSON.stringify(out));
  });
})();
