// Синтетическая страница «по форме» главной YouTube для замера моста геометрии (tools/geom_perf/run.mjs form).
// Ничего чужого: все тексты, классы и CSS генерируются здесь (seeded-генератор, один и тот же байт в каждом запуске).
// Состав (по замеру 17.12 на главной YouTube): ~2700 узлов; CSS ~3 МБ в 4 файлах; ~900 КБ текстов скриптов
// (тип text/x-filler — браузер их не выполняет, но они попадают в сериализованный документ, как тексты <script>);
// в конце один исполняемый скрипт делает 47 изменений DOM, и после каждого (кроме режима noreads) читает размер.
//
// Факторы (включаются по отдельности, чтобы было видно цену каждого):
//   full      всё (CSS, тексты скриптов, 47 чтений)
//   nocss     без CSS (ссылки на файлы убраны)
//   noscripts без текстов скриптов
//   noreads   изменения DOM есть, чтения размеров нет (мост не вызывается)
export const NODE_GROUPS = 67;       // групп
export const ITEMS = 20;             // элементов в группе (каждый: div + span) => 67 * (1 + 40) = 2747 узлов
export const CSS_FILES = 4;
export const CSS_BYTES_EACH = 750000; // всего ~3,0 МБ
export const FILLER_BYTES = 900000;  // тексты скриптов всего
export const READS = 47;

function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

// CSS одного файла: правила по классам, которые реально есть на странице (чтобы стили применялись, а не просто парсились)
export function cssFile(k) {
  const r = rng(1000 + k);
  const props = ['display:block', 'margin:4px 8px', 'padding:2px 6px', 'color:#222', 'font-size:12px', 'line-height:1.4', 'border:1px solid #ddd', 'background:#fff', 'width:auto', 'position:relative', 'overflow:hidden', 'flex:0 1 auto', 'text-align:left', 'font-weight:400', 'border-radius:4px'];
  const out = [];
  let size = 0, i = 0;
  while (size < CSS_BYTES_EACH) {
    const g = Math.floor(r() * NODE_GROUPS), it = Math.floor(r() * ITEMS);
    const pick = [];
    for (let p = 0; p < 6; p++) pick.push(props[Math.floor(r() * props.length)]);
    const sel = i % 3 === 0 ? `.g${g} .i${it}` : i % 3 === 1 ? `.g${g} > .i${it} > .t` : `.i${it}.k${i % 9}`;
    const rule = `${sel}, .x${k}_${i} { ${pick.join('; ')}; z-index: ${i % 50}; transition: color ${i % 5}ms ease; }\n`;
    out.push(rule);
    size += rule.length;
    i++;
  }
  return out.join('');
}

function filler(k) {
  const r = rng(77 + k);
  const chars = 'abcdefghijklmnopqrstuvwxyz0123456789 ';
  const per = FILLER_BYTES / 3;
  let s = '';
  while (s.length < per) {
    let line = '';
    for (let j = 0; j < 80; j++) line += chars[Math.floor(r() * chars.length)];
    s += line + '\n';
  }
  return s.slice(0, per);
}

export function formPage({ css = true, scripts = true, reads = true } = {}) {
  const head = css ? Array.from({ length: CSS_FILES }, (_, k) => `<link rel="stylesheet" href="css/s${k}.css">`).join('\n') : '';
  let body = '';
  for (let g = 0; g < NODE_GROUPS; g++) {
    body += `<div class="g${g}" id="g${g}">`;
    for (let i = 0; i < ITEMS; i++) body += `<div class="it i${i} k${i % 9}"><span class="t">item ${g}-${i}</span></div>`;
    body += '</div>\n';
  }
  const fill = scripts ? [0, 1, 2].map((k) => `<script type="text/x-filler">\n${filler(k)}\n</script>`).join('\n') : '';
  const bench = `<script>
(function () {
  var READS = ${reads ? READS : 0}, DO_READS = ${reads ? 'true' : 'false'};
  var items = document.querySelectorAll('.it'), t0 = Date.now();
  var s0 = window.__geoStat ? { rb: __geoStat.rb, ser: __geoStat.ser, html: __geoStat.html } : { rb: 0, ser: 0, html: 0 };
  var sink = 0;
  for (var i = 0; i < READS; i++) {
    var el = items[(i * 37) % items.length];
    el.style.width = (50 + i) + 'px';
    if (DO_READS) sink += el.offsetHeight;
  }
  var ms = Date.now() - t0, s1 = window.__geoStat || { rb: 0, ser: 0, html: 0 };
  document.title = 'GEOPERF ' + JSON.stringify({ script_ms: Math.round(ms), reads: DO_READS ? READS : 0, rb: s1.rb - s0.rb, ser: s1.ser - s0.ser, html: s1.html - s0.html, sink: sink > 0 });
})();
</script>`;
  return `<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>geomform</title>
<style>body { margin: 0; font: 12px sans-serif; } .it { width: 200px; }</style>
${head}
</head>
<body>
<div id="root">
${body}</div>
${fill}
${bench}
</body>
</html>
`;
}
