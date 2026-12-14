#!/usr/bin/env bash
# Сквозной прогон корпуса: эталон Chrome -> наш браузер -> сравнитель -> таблица. Этап 5, задача 5E.
# Без сборки Rust: берётся готовая сборка (--build). Node 22, Chrome нужен на машине (headless, свой профиль, окон нет).
#
#   tools/accept/run_corpus.sh [опции] <вход>...
#
# <вход> (любое число, можно смешивать):
#   страница.html            локальная страница
#   папка                    все *.html и *.json-описания в ней (без вложенных папок)
#   описание.json            запись корпуса (corpus/schema.json) или массив записей (corpus/fixtures/index.json);
#                            окно, dpr, селекторы, обязательные фразы и ярус берутся оттуда
#   https://адрес            живая страница (ярус по умолчанию tier1)
#   список.txt               по входу на строку, # = комментарий
#
# Опции:
#   --out ПАПКА        куда складывать (по умолчанию ~/.cache/rust-browser/corpus-run/<время>); внутри pages/<имя>/ и summary.md
#   --build ПАПКА      корень готовой сборки: ПАПКА/layout/target/release/browser и ПАПКА/jspack/target/release/jsvm
#                      (по умолчанию корень этого репозитория или переменная RB_BUILD)
#   --tier ЯРУС        ярус порогов thresholds.toml для входов без описания (по умолчанию fixture для файлов, tier1 для https)
#   --viewport ШxВ     окно, по умолчанию 1280x800 (у описания своё)      --dpr N   по умолчанию 1
#   --selectors 'a;;p' селекторы через ;; (одни и те же для нас и Chrome)
#   --net live|record|replay --archive ПАПКА    режим сети НАШЕГО браузера (NET_MODE/NET_ARCHIVE; в сборках до слияния net-replay не работает)
#   --fonts bundled    передать нашему браузеру --fonts bundled (в сборке merge5-art шрифты не находятся: не использовать)
#   --font-dir ПАПКА   шрифты Roboto-<вес>.ttf: их же Chrome получает как @font-face, чтобы у обоих был один Roboto (по умолчанию
#                      ~/Library/Caches/rust-browser/fonts, откуда шрифт читает наш браузер); --font-dir none = не подключать
#   --noise            дополнительно снять Chrome вторым набором флагов (B) и сравнить Chrome с Chrome (ярус noise)
#   --reuse            не снимать заново то, что уже лежит в --out
#   --timeout СЕК      на один запуск нашего браузера, по умолчанию 90
# Код возврата: 0 все страницы PASS, 1 есть FAIL, 2 ошибка запуска, 3 уже идёт другой прогон.
#
# Один оператор: на время прогона занят замок ${TMPDIR:-/tmp}/rb-accept.lock, второй прогон или record.sh не стартует.
# Пороги: thresholds.toml (не меняются под наш результат). Чужие страницы: отчёты и PNG лежат ТОЛЬКО в --out, в git их не класть.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd)

OUT="" BUILD="${RB_BUILD:-$ROOT}" TIER="" VIEWPORT="" DPR="" SELECTORS="" NETMODE="" ARCHIVE="" FONTS="" FONTDIR="$HOME/Library/Caches/rust-browser/fonts" NOISE=0 REUSE=0 TMO=90
INPUTS=()
while [ $# -gt 0 ]; do
  case "$1" in
    --out) OUT=$2; shift 2;;
    --build) BUILD=$2; shift 2;;
    --tier) TIER=$2; shift 2;;
    --viewport) VIEWPORT=$2; shift 2;;
    --dpr) DPR=$2; shift 2;;
    --selectors) SELECTORS=$2; shift 2;;
    --net) NETMODE=$2; shift 2;;
    --archive) ARCHIVE=$2; shift 2;;
    --fonts) FONTS=$2; shift 2;;
    --font-dir) FONTDIR=$2; shift 2;;
    --noise) NOISE=1; shift;;
    --reuse) REUSE=1; shift;;
    --timeout) TMO=$2; shift 2;;
    -h|--help) sed -n 2,33p "$0"; exit 0;;
    --*) echo "run_corpus: неизвестная опция $1" >&2; exit 2;;
    *) INPUTS+=("$1"); shift;;
  esac
done
[ ${#INPUTS[@]} -gt 0 ] || { echo "run_corpus: нужен хотя бы один вход (см. --help)" >&2; exit 2; }
BROWSER="$BUILD/layout/target/release/browser"
JSVM="$BUILD/jspack/target/release/jsvm"
[ -x "$BROWSER" ] || { echo "run_corpus: нет $BROWSER (укажите --build)" >&2; exit 2; }
[ -x "$JSVM" ] || { echo "run_corpus: нет $JSVM (укажите --build)" >&2; exit 2; }
command -v node >/dev/null || { echo "run_corpus: нужен node 22" >&2; exit 2; }
[ -n "$OUT" ] || OUT="$HOME/.cache/rust-browser/corpus-run/$(date +%Y%m%d-%H%M%S)"
mkdir -p "$OUT/pages" || exit 2

# ---- замок: один оператор, один Chrome за раз
LOCK="${TMPDIR:-/tmp}/rb-accept.lock"
if mkdir "$LOCK" 2>/dev/null; then :; else
  p=$(cat "$LOCK/pid" 2>/dev/null)
  if [ -n "${p:-}" ] && kill -0 "$p" 2>/dev/null; then echo "run_corpus: уже идёт другой прогон (pid $p), замок $LOCK" >&2; exit 3; fi
  rm -rf "$LOCK"; mkdir "$LOCK" || exit 3
fi
echo $$ > "$LOCK/pid"
trap 'rm -rf "$LOCK"' EXIT

# ---- вход -> список страниц (rows.tsv: имя, адрес, окно, dpr, селекторы, ярус, файл описания)
export RC_ROOT="$ROOT" RC_TIER="$TIER" RC_VIEWPORT="$VIEWPORT" RC_DPR="$DPR" RC_SELECTORS="$SELECTORS"
node --input-type=module - "$OUT/rows.tsv" "$OUT/specs" "${INPUTS[@]}" <<'EOF' || exit 2
import { readFileSync, writeFileSync, readdirSync, statSync, existsSync, mkdirSync } from 'node:fs';
import { resolve, basename, join } from 'node:path';
import { pathToFileURL } from 'node:url';
const [rowsFile, specDir, ...inputs] = process.argv.slice(2);
const E = process.env, ROOT = E.RC_ROOT;
const DEF_SEL = 'a;;img;;h1,h2,h3,h4,h5,h6;;p;;li;;button;;input;;div;;table;;form';
mkdirSync(specDir, { recursive: true });
const rows = [], used = new Set();
const uniq = n => { n = n.replace(/[^\w.-]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 80) || 'page'; let k = n, i = 2; while (used.has(k)) k = `${n}_${i++}`; used.add(k); return k; };
function addPlain(x) {
  const isUrl = /^https?:\/\//i.test(x);
  let url = x, name;
  if (isUrl) { const u = new URL(x); name = uniq(u.host + u.pathname); }
  else { const p = resolve(x); if (!existsSync(p)) throw new Error('нет файла: ' + x); url = pathToFileURL(p).href; name = uniq(basename(p).replace(/\.[^.]*$/, '')); }
  rows.push([name, url, E.RC_VIEWPORT || '1280x800', E.RC_DPR || '1', E.RC_SELECTORS || DEF_SEL, E.RC_TIER || (isUrl ? 'tier1' : 'fixture'), '-']);
}
function addSpec(s) {
  const url = /^https?:\/\//i.test(s.url) ? s.url : pathToFileURL(resolve(ROOT, s.url)).href;
  const name = uniq(s.name || basename(s.url));
  const sf = join(specDir, name + '.json');
  writeFileSync(sf, JSON.stringify({ must_phrases: s.check?.must_phrases || [] }));
  rows.push([name, url, E.RC_VIEWPORT || `${s.viewport.w}x${s.viewport.h}`, E.RC_DPR || String(s.dpr ?? 1),
    E.RC_SELECTORS || (s.check?.selectors || []).join(';;') || DEF_SEL, E.RC_TIER || s.gate || s.tier || 'fixture', sf]);
}
function addJson(p) {
  const j = JSON.parse(readFileSync(p, 'utf8'));
  for (const s of Array.isArray(j) ? j : [j]) addSpec(s);
}
function add(x) {
  if (/^https?:\/\//i.test(x)) return addPlain(x);
  if (!existsSync(x)) throw new Error('нет такого входа: ' + x);
  const st = statSync(x);
  if (st.isDirectory()) { for (const f of readdirSync(x).sort()) if (/\.(html?|json)$/i.test(f)) add(join(x, f)); }
  else if (/\.json$/i.test(x)) addJson(x);
  else if (/\.html?$/i.test(x)) addPlain(x);
  else for (const l of readFileSync(x, 'utf8').split('\n')) { const t = l.replace(/#.*/, '').trim(); if (t) add(t); }
}
for (const x of inputs) add(x);
if (!rows.length) throw new Error('во входах не нашлось ни одной страницы');
writeFileSync(rowsFile, rows.map(r => r.join('\t')).join('\n') + '\n');
console.log(`страниц: ${rows.length}`);
EOF

echo "прогон: $OUT"
# шрифты для Chrome: Roboto-400.ttf -> Roboto:400:путь
CFONT=()
if [ "$FONTDIR" != none ] && [ -d "$FONTDIR" ]; then
  for f in "$FONTDIR"/Roboto-[0-9]*.ttf; do [ -f "$f" ] || continue; w=${f##*/Roboto-}; w=${w%.ttf}; CFONT+=(--font "Roboto:$w:$f"); done
fi
echo "шрифты Chrome: $(( ${#CFONT[@]} / 2 )) вес(а) Roboto из ${FONTDIR}"
CHROME_VERSION=""
while IFS=$'\t' read -r NAME URL VP DPRV SELS TIERV SPEC; do
  D="$OUT/pages/$NAME"; mkdir -p "$D"
  echo "== $NAME ($VP, dpr $DPRV, ярус $TIERV)"
  # --- эталон Chrome (светлая тема и всё остальное выставляет chrome_ref.mjs)
  if [ "$REUSE" = 1 ] && [ -f "$D/chrome.json" ]; then crc=0; else
    rm -rf "$D/chrome_tmp"
    node "$HERE/chrome_ref.mjs" "$URL" --out "$D/chrome_tmp" --viewport "$VP" --dpr "$DPRV" --selectors "$SELS" ${CFONT[@]+"${CFONT[@]}"} > "$D/chrome.log" 2>&1; crc=$?
    f=$(ls "$D/chrome_tmp"/*.json 2>/dev/null | head -1)
    if [ -n "$f" ]; then mv "$f" "$D/chrome.json"; mv "${f%.json}.png" "$D/chrome.png" 2>/dev/null; fi
    rm -rf "$D/chrome_tmp"
  fi
  echo "$crc" > "$D/chrome.rc"
  if [ "$NOISE" = 1 ] && [ -f "$D/chrome.json" ]; then
    if [ "$REUSE" = 1 ] && [ -f "$D/chromeB.json" ]; then :; else
      rm -rf "$D/chromeB_tmp"
      node "$HERE/chrome_ref.mjs" "$URL" --out "$D/chromeB_tmp" --viewport "$VP" --dpr "$DPRV" --selectors "$SELS" --flagset B ${CFONT[@]+"${CFONT[@]}"} > "$D/chromeB.log" 2>&1
      f=$(ls "$D/chromeB_tmp"/*.json 2>/dev/null | head -1)
      if [ -n "$f" ]; then mv "$f" "$D/chromeB.json"; mv "${f%.json}.png" "$D/chromeB.png" 2>/dev/null; fi
      rm -rf "$D/chromeB_tmp"
    fi
  fi
  # --- наш браузер
  if [ "$REUSE" = 1 ] && [ -f "$D/ours.json" ]; then orc=0; else
    rm -f "$D/ours.json" "$D/ours.png"
    ARGS=(--test "$URL" --report-json "$D/ours.json" --viewport "$VP" --dpr "$DPRV")
    [ -n "$FONTS" ] && ARGS+=(--fonts "$FONTS")
    IFS=';' read -ra _S <<< "${SELS//;;/;}"
    for s in "${_S[@]}"; do [ -n "$s" ] && ARGS+=(--selector "$s"); done
    START=$SECONDS
    (
      export PIX_OUT="$D/ours.png" RB_JSVM="$JSVM"
      [ -n "$NETMODE" ] && export NET_MODE="$NETMODE"
      [ -n "$ARCHIVE" ] && export NET_ARCHIVE="$ARCHIVE"
      exec perl -e 'alarm shift; exec @ARGV' "$TMO" "$BROWSER" "${ARGS[@]}"
    ) > "$D/ours.log" 2>&1 < /dev/null; orc=$?
    echo $((SECONDS - START)) > "$D/ours.secs"
  fi
  echo "$orc" > "$D/ours.rc"
  # --- сравнитель
  rm -f "$D/pix.json"
  if [ -f "$D/chrome.json" ] && [ -f "$D/ours.json" ]; then
    CARGS=(--ours "$D/ours.json" --chrome "$D/chrome.json" --tier "$TIERV" --viewport "$VP" --dpr "$DPRV" --out "$D/pix.json" --md "$D/pix.md" --diff "$D/diff.png")
    [ -f "$D/ours.png" ] && CARGS+=(--ours-png "$D/ours.png")
    [ -f "$D/chrome.png" ] && CARGS+=(--chrome-png "$D/chrome.png")
    [ "$SPEC" != "-" ] && CARGS+=(--spec "$SPEC")
    node "$HERE/compare.mjs" "${CARGS[@]}" > "$D/compare.log" 2>&1; echo $? > "$D/compare.rc"
  else
    echo 9 > "$D/compare.rc"
  fi
  if [ "$NOISE" = 1 ] && [ -f "$D/chromeB.json" ] && [ -f "$D/chrome.json" ]; then
    NARGS=(--ours "$D/chromeB.json" --chrome "$D/chrome.json" --tier noise --out "$D/noise.json" --md "$D/noise.md")
    [ -f "$D/chromeB.png" ] && [ -f "$D/chrome.png" ] && NARGS+=(--ours-png "$D/chromeB.png" --chrome-png "$D/chrome.png")
    node "$HERE/compare.mjs" "${NARGS[@]}" > "$D/noise.log" 2>&1
  fi
  echo "   chrome rc=$(cat "$D/chrome.rc") ours rc=$(cat "$D/ours.rc") compare rc=$(cat "$D/compare.rc")"
done < "$OUT/rows.tsv"

# ---- итоговая таблица
node --input-type=module - "$OUT" "$NOISE" <<'EOF'
import { readFileSync, writeFileSync, existsSync } from 'node:fs';
import { join } from 'node:path';
const [out, noise] = process.argv.slice(2);
const rd = p => (existsSync(p) ? JSON.parse(readFileSync(p, 'utf8')) : null);
const rdn = p => (existsSync(p) ? Number(readFileSync(p, 'utf8').trim()) : null);
const rows = readFileSync(join(out, 'rows.tsv'), 'utf8').trim().split('\n').map(l => l.split('\t'));
const f = (v, d = 2) => (v === null || v === undefined ? 'н/д' : Number.isInteger(v) ? String(v) : v.toFixed(d));
const chk = (pix, id) => pix.checks.find(c => c.id === id);
// «пункт цели» = все ворота этих проверок зелёные; проверки без порога (инфо) не считаются; нет проверок = н/д
function point(pix, ids) {
  const cs = ids.map(i => chk(pix, i)).filter(c => c && c.status !== 'info');
  if (!cs.length) return null;
  return cs.every(c => c.status === 'pass');
}
const mark = v => (v === null ? 'н/д' : v ? 'ок' : 'нет');
const R = []; let chromeVer = '';
for (const [name, url, vp, dpr, , tier] of rows) {
  const d = join(out, 'pages', name);
  const pix = rd(join(d, 'pix.json')), ch = rd(join(d, 'chrome.json')), ou = rd(join(d, 'ours.json'));
  if (ch && !chromeVer) chromeVer = ch.meta.chrome_version;
  const r = { name, vp, dpr, tier, ok: !!pix };
  if (!pix) {
    r.why = !ch ? 'Chrome не снял страницу' : !ou ? `наш браузер не записал отчёт (код ${rdn(join(d, 'ours.rc'))})` : 'сравнитель не отработал';
    R.push(r); continue;
  }
  r.pix = pix; r.verdict = pix.verdict;
  r.failed = pix.checks.filter(c => c.status === 'fail').map(c => c.id);
  r.layout = point(pix, ['doc_h', 'iou_ok', 'count_exact', 'count_ratio']);
  r.text = point(pix, ['jaccard', 'phrases', 'm2_lines', 'm2_count']);
  const ci = ch.img || { total: 0 }, oi = ou.img || { total: 0, decoded: 0 };
  r.images = ci.total === 0 ? null : (oi.total === ci.total && oi.decoded >= (ci.decoded ?? ci.total));
  r.img = `${oi.decoded ?? 0}/${oi.total ?? 0} у нас, ${ci.decoded ?? '?'}/${ci.total ?? 0} у Chrome`;
  r.js = point(pix, ['js_errors']);
  r.px = point(pix, ['nonempty', 'ink', 'ink_hi', 'tiles_nonbg', 'tiles_nonbg_hi', 'm1', 'm3', 'de95']);
  r.js_n = [ou.js_errors?.length ?? 0, ch.js_errors?.length ?? 0];
  r.doc = [ou.doc_h, ch.doc_h];
  r.jac = pix.jaccard;
  R.push(r);
}
const L = [];
L.push(`# Прогон корпуса`, '', `Chrome: ${chromeVer || 'н/д'}; шрифты Roboto у Chrome и у нас одни и те же файлы (см. --font-dir); светлая тема и условия съёмки выставляет chrome_ref.mjs. Пороги: tools/accept/thresholds.toml (ярус указан у каждой страницы).`, '');
L.push('| страница | окно | ярус | M1 % | M2 % | rect % | ИТОГ | что не прошло |', '|---|---|---|---|---|---|---|---|');
for (const r of R) L.push(r.ok
  ? `| ${r.name} | ${r.vp}@${r.dpr} | ${r.tier} | ${f(r.pix.m1_pct)} | ${f(r.pix.m2_lines_ok_pct)} | ${f(r.pix.iou_geometry_pct)} | ${r.verdict} | ${r.failed.join(', ') || '—'} |`
  : `| ${r.name} | ${r.vp}@${r.dpr} | ${r.tier} | н/д | н/д | н/д | ОШИБКА | ${r.why} |`);
const done = R.filter(r => r.ok);
const pass = done.filter(r => r.verdict === 'PASS').length;
L.push('', `ИТОГ PASS: ${pass} из ${R.length}.`, '', '## Сколько пунктов цели выполнено', '',
  'Пункт выполнен, если все его ворота из thresholds.toml зелёные. Раскладка: высота документа, прямоугольники, число элементов. Текст: слова первого окна (Jaccard), обязательные фразы, M2 по словам. Картинки: число тегов img и раскодированных не меньше, чем у Chrome (н/п = у Chrome на странице нет тегов img; фоновые картинки CSS в счёт не идут). JS-ошибки: у нас не больше, чем у Chrome. Пиксели (сверх четырёх пунктов): не пусто, M1, M3, ΔE95.', '',
  '| страница | раскладка | текст | картинки | JS-ошибки | пунктов из 4 | пиксели |', '|---|---|---|---|---|---|---|');
const tot = { layout: 0, text: 0, images: 0, imagesN: 0, js: 0, px: 0 };
for (const r of done) {
  const four = [r.layout, r.text, r.images, r.js].filter(v => v !== null);
  const okn = four.filter(Boolean).length;
  L.push(`| ${r.name} | ${mark(r.layout)} | ${mark(r.text)} | ${r.images === null ? 'н/п' : mark(r.images)} | ${mark(r.js)} (${r.js_n[0]}/${r.js_n[1]}) | ${okn} из ${four.length} | ${mark(r.px)} |`);
  if (r.layout) tot.layout++; if (r.text) tot.text++; if (r.images === null) tot.imagesN++; else if (r.images) tot.images++; if (r.js) tot.js++; if (r.px) tot.px++;
}
const n = done.length;
L.push('', `Всего по ${n} страницам: раскладка ${tot.layout}/${n}, текст ${tot.text}/${n}, картинки ${tot.images}/${n - tot.imagesN} (на ${tot.imagesN} страницах img нет), JS-ошибки ${tot.js}/${n}, пиксели ${tot.px}/${n}.`);
L.push('', '## Числа', '', '| страница | высота док. наш/Chrome | Jaccard | M3 % | ΔE95 | SSIM | картинки |', '|---|---|---|---|---|---|---|');
for (const r of done) L.push(`| ${r.name} | ${r.doc[0]}/${r.doc[1]} | ${f(r.jac, 3)} | ${f(r.pix.m3_tiles_ok_pct)} | ${f(r.pix.de95)} | ${f(r.pix.ssim, 3)} | ${r.img} |`);
if (noise === '1') {
  L.push('', '## Шум стенда: Chrome против Chrome (набор флагов A против B, ярус noise)', '', '| страница | M1 % | M2 % | rect % | ИТОГ | что не прошло |', '|---|---|---|---|---|---|');
  let np = 0, nn = 0;
  for (const [name] of rows) {
    const p = rd(join(out, 'pages', name, 'noise.json'));
    if (!p) { L.push(`| ${name} | н/д | н/д | н/д | нет данных | |`); continue; }
    nn++; if (p.verdict === 'PASS') np++;
    L.push(`| ${name} | ${f(p.m1_pct, 3)} | ${f(p.m2_lines_ok_pct)} | ${f(p.iou_geometry_pct)} | ${p.verdict} | ${p.checks.filter(c => c.status === 'fail').map(c => c.id).join(', ') || '—'} |`);
  }
  L.push('', `Шум стенда: ${np} из ${nn} страниц в допуске (ворота этапа 4: M1 < 0.05 %, M2 = 100 %, прямоугольники <= 1 px).`);
}
writeFileSync(join(out, 'summary.md'), L.join('\n') + '\n');
writeFileSync(join(out, 'summary.json'), JSON.stringify({ chrome: chromeVer, pages: R.map(r => ({ name: r.name, tier: r.tier, ok: r.ok, verdict: r.verdict || null, layout: r.layout ?? null, text: r.text ?? null, images: r.images ?? null, js: r.js ?? null, px: r.px ?? null, failed: r.failed || null, why: r.why || null })) }, null, 1));
console.log('\n' + L.join('\n'));
process.exit(0);
EOF
# код возврата: 0 если у всех страниц PASS
node -e '
const s=JSON.parse(require("fs").readFileSync(process.argv[1],"utf8"));
process.exit(s.pages.every(p=>p.verdict==="PASS")?0:1)' "$OUT/summary.json"
