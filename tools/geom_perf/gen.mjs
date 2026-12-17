// Генератор страниц замера скорости моста геометрии (tools/geom_perf).
// Страницы без чужого содержимого: N одинаковых блоков, скрипт пишет результат в document.title (JSON).
// Использование: node tools/geom_perf/gen.mjs <папка-вывода>   (по умолчанию не пишет в репозиторий)
import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const SIZES = [100, 1000, 5000];
export const REPS = [1, 100, 1000];
export const BOMB = 100;

// Скрипт страницы: для каждого вида чтения и числа вызовов — время по Date.now() (performance.now() в нашем движке во время скрипта стоит) и счётчики __geoStat.
// Раскладочная бомба: стиль элемента меняется, затем читается offsetWidth (BOMB раз).
function script(n) {
  return `<script>
(function () {
  var N = ${n}, REPS = [${REPS.join(',')}], BOMB = ${BOMB};
  var els = document.querySelectorAll('.n'), t = els[N >> 1];
  var st = function () { var s = window.__geoStat; return s ? { rb: s.rb, ser: s.ser === undefined ? s.rb : s.ser, html: s.html } : { rb: 0, ser: 0, html: 0 }; };
  var reads = {
    bcr: function () { t.getBoundingClientRect(); },
    offW: function () { t.offsetWidth; },
    cliH: function () { t.clientHeight; },
    scrH: function () { t.scrollHeight; }
  };
  var out = { n: N, rows: [], bomb: null };
  function run(f, k) {
    var s0 = st(), a = Date.now();
    for (var i = 0; i < k; i++) f(i);
    var ms = Date.now() - a, s1 = st();
    return { ms: Math.round(ms * 10) / 10, rb: s1.rb - s0.rb, ser: s1.ser - s0.ser, html: s1.html - s0.html };
  }
  for (var name in reads) for (var r = 0; r < REPS.length; r++) {
    var res = run(reads[name], REPS[r]);
    res.read = name; res.calls = REPS[r];
    out.rows.push(res);
  }
  out.bomb = run(function (i) { t.style.width = (50 + i) + 'px'; t.offsetWidth; }, BOMB);
  document.title = 'GEOPERF ' + JSON.stringify(out);
})();
</script>`;
}

export function page(n) {
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>geomperf ${n}</title>
<style>.n { width: 50px; height: 10px; margin: 1px; } body { margin: 0; font: 10px monospace; }</style>
</head>
<body>
<div id="root">${Array.from({ length: n }, (_, i) => `<div class="n">${i}</div>`).join('')}</div>
${script(n)}
</body>
</html>
`;
}

if (process.argv[1] && process.argv[1].endsWith('gen.mjs')) {
  const out = process.argv[2];
  if (!out) { console.error('использование: node tools/geom_perf/gen.mjs <папка-вывода>'); process.exit(2); }
  mkdirSync(out, { recursive: true });
  for (const n of SIZES) writeFileSync(join(out, `perf_${n}.html`), page(n));
  copyFileSync(new URL('../../layout/tests/geometry20.html', import.meta.url), join(out, 'geometry20.html'));
  console.log('страницы: ' + SIZES.map((n) => `perf_${n}.html`).join(', ') + ', geometry20.html -> ' + out);
}
