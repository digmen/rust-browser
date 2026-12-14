#!/usr/bin/env bash
# Один проход записи сети: страницы по очереди, ОДИН оператор, ОДИН Chrome за раз (отдельный headless, свой профиль).
# Этап 5, задача 5E. Результат: архив для NET_MODE=replay (формат: har_export.mjs, net/src/replay.rs).
#
#   tools/accept/record.sh --archive <папка> [--viewport 1280x800] [--dpr 1] [--max-wait 15000] [--ua "строка"]
#                          [--replay-build <корень сборки с net-replay>] <адрес|файл со списком>...
#
# Вход: адреса http(s)://..., либо файл со списком (по адресу на строку, # = комментарий; если такой файл существует, он читается как список).
# После записи архив проверяется: каждая строка index.jsonl разбирается, у каждой есть файл тела нужного размера, ключи считаются.
# --replay-build: после записи каждая страница один раз открывается нашим браузером с NET_MODE=replay и считаются REPLAY_MISS
#   (работает только на сборке, в которой уже есть net-replay; на сборке без него браузер пойдёт в живую сеть — не использовать).
# Код возврата: 0 всё записано и архив цел, 1 часть страниц не записалась или архив повреждён, 2 ошибка запуска, 3 замок занят.
# Архив с чужими страницами лежит ТОЛЬКО на диске (по умолчанию ~/.cache/rust-browser/...), в git его не класть.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
ARCH="" VP="1280x800" DPR=1 MAXW=15000 UA="" RBUILD=""
IN=()
while [ $# -gt 0 ]; do
  case "$1" in
    --archive) ARCH=$2; shift 2;;
    --viewport) VP=$2; shift 2;;
    --dpr) DPR=$2; shift 2;;
    --max-wait) MAXW=$2; shift 2;;
    --ua) UA=$2; shift 2;;
    --replay-build) RBUILD=$2; shift 2;;
    -h|--help) sed -n 2,14p "$0"; exit 0;;
    --*) echo "record: неизвестная опция $1" >&2; exit 2;;
    *) IN+=("$1"); shift;;
  esac
done
[ -n "$ARCH" ] && [ ${#IN[@]} -gt 0 ] || { echo "record: нужны --archive и хотя бы один адрес (см. --help)" >&2; exit 2; }
command -v node >/dev/null || { echo "record: нужен node 22" >&2; exit 2; }

# тот же замок, что у run_corpus.sh: запись и прогон не идут одновременно, Chrome один
LOCK="${TMPDIR:-/tmp}/rb-accept.lock"
if mkdir "$LOCK" 2>/dev/null; then :; else
  p=$(cat "$LOCK/pid" 2>/dev/null)
  if [ -n "${p:-}" ] && kill -0 "$p" 2>/dev/null; then echo "record: занято другим прогоном (pid $p), замок $LOCK" >&2; exit 3; fi
  rm -rf "$LOCK"; mkdir "$LOCK" || exit 3
fi
echo $$ > "$LOCK/pid"
trap 'rm -rf "$LOCK"' EXIT

URLS=()
for x in "${IN[@]}"; do
  if [ -f "$x" ]; then while IFS= read -r l; do l=${l%%#*}; l=$(echo "$l" | tr -d '[:space:]'); [ -n "$l" ] && URLS+=("$l"); done < "$x"
  else URLS+=("$x"); fi
done
[ ${#URLS[@]} -gt 0 ] || { echo "record: список пуст" >&2; exit 2; }

mkdir -p "$ARCH" || exit 2
APP=""; [ -f "$ARCH/index.jsonl" ] && APP="--append"
fail=0
for u in "${URLS[@]}"; do
  echo "== запись $u"
  EX=(--out "$ARCH" --viewport "$VP" --dpr "$DPR" --max-wait "$MAXW")
  [ -n "$APP" ] && EX+=("$APP")
  [ -n "$UA" ] && EX+=(--ua "$UA")
  if node "$HERE/har_export.mjs" "$u" "${EX[@]}"; then APP="--append"; else echo "   НЕ ЗАПИСАНО: $u" >&2; fail=1; [ -f "$ARCH/index.jsonl" ] && APP="--append"; fi
done

# проверка целостности архива теми же правилами, что у загрузчика в replay.rs: строка = JSON с method, url, status, body_sha256; тело на месте
node --input-type=module - "$ARCH" <<'EOF' || fail=1
import { readFileSync, existsSync, statSync } from 'node:fs';
import { join } from 'node:path';
const d = process.argv[2];
const f = join(d, 'index.jsonl');
if (!existsSync(f)) { console.error('архив пуст: нет index.jsonl'); process.exit(1); }
let n = 0, bad = 0, bytes = 0; const keys = new Map();
for (const l of readFileSync(f, 'utf8').split('\n')) {
  if (!l.trim()) continue;
  let j; try { j = JSON.parse(l); } catch { bad++; continue; }
  if (!j.method || !j.url || typeof j.status !== 'number' || !j.body_sha256 || j.v !== 1) { bad++; continue; }
  const b = join(d, 'blobs', j.body_sha256);
  if (!existsSync(b) || statSync(b).size !== j.body_len) { bad++; console.error('нет тела или размер не тот: ' + j.url); continue; }
  if (j.req_body_sha256 && !existsSync(join(d, 'blobs', j.req_body_sha256))) { bad++; continue; }
  n++; bytes += j.body_len; const k = j.method + ' ' + j.url.split('#')[0]; keys.set(k, (keys.get(k) || 0) + 1);
}
console.log(`архив ${d}: записей ${n}, битых ${bad}, разных адресов ${keys.size}, повторов одного адреса ${n - keys.size}, тел ${(bytes / 1024).toFixed(0)} КиБ`);
process.exit(bad ? 1 : 0);
EOF

if [ -n "$RBUILD" ]; then
  B="$RBUILD/layout/target/release/browser"; J="$RBUILD/jspack/target/release/jsvm"
  [ -x "$B" ] && [ -x "$J" ] || { echo "record: нет сборки в $RBUILD" >&2; exit 2; }
  for u in "${URLS[@]}"; do
    miss=$(NET_MODE=replay NET_ARCHIVE="$ARCH" RB_JSVM="$J" perl -e 'alarm shift; exec @ARGV' 90 "$B" --test "$u" --report-json /dev/null 2>&1 < /dev/null | grep -c '^REPLAY_MISS')
    echo "воспроизведение $u: промахов $miss"
    [ "$miss" -gt 0 ] && fail=1
  done
fi
exit $fail
