#!/bin/bash
# Замеры памяти движка. Печатает по каждой программе максимум RSS (МБ) и MEM-строки PROG_DBG=1.
# Ничего не проверяет и не падает от цифр: только печать.
# Программы: tests/mem/*.js (обычный запуск) и три страницы в режиме --load (с dom.js, как настоящая страница):
# pg_empty, pg_big5mb (скрипт ~5 МБ из ~33 тыс функций, только объявления), pg_big5mb_callall (то же, все функции вызваны).
#   JSVM=путь/к/jsvm bash tests/mem/run.sh [часть имени …]      VERBOSE=1 — печатать MEM-строки
cd "$(dirname "$0")/../.." || exit 2
JSVM="${JSVM:-target/release/jsvm}"
TMO="${TMO:-300}"
dir="tests/mem"; work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
mkpage() { # имя, файл скрипта (или пусто)
  mkdir -p "$work/$1"
  if [ -n "$2" ]; then
    cp "$2" "$work/$1/001.js"
    echo '[{"url":"http://x.test/","f":0},{"url":"http://x.test/big.js","f":1}]' > "$work/$1/meta.json"
    echo '<!doctype html><html><head></head><body><script src="http://x.test/big.js"></script></body></html>' > "$work/$1/page.html"
  else
    echo '[{"url":"http://x.test/","f":0}]' > "$work/$1/meta.json"
    echo '<!doctype html><html><head></head><body><script>1</script></body></html>' > "$work/$1/page.html"
  fi
}
bash "$dir/gen_big.sh" "$work/big5mb.js" decl
bash "$dir/gen_big.sh" "$work/big5mb_callall.js" call
mkpage pg_empty ""; mkpage pg_big5mb "$work/big5mb.js"; mkpage pg_big5mb_callall "$work/big5mb_callall.js"
cases=(); for f in "$dir"/*.js; do cases+=("js:$f"); done
cases+=("pg:$work/pg_empty" "pg:$work/pg_big5mb" "pg:$work/pg_big5mb_callall")
if [ "$(uname)" = Darwin ]; then TIMEV=(/usr/bin/time -l); else TIMEV=(/usr/bin/time -v); fi
lim() { if command -v timeout >/dev/null; then timeout "$TMO" "$@"; elif command -v gtimeout >/dev/null; then gtimeout "$TMO" "$@"; else perl -e 'alarm shift; exec @ARGV' "$TMO" "$@"; fi; }
echo "| программа | max RSS МБ | пик живой МБ | живой в конце МБ | занято в конце МБ |"
echo "|---|---|---|---|---|"
for c in "${cases[@]}"; do
  kind="${c%%:*}"; f="${c#*:}"; n="$(basename "$f" .js)"
  if [ $# -gt 0 ]; then ok=0; for a in "$@"; do [[ "$n" == *"$a"* ]] && ok=1; done; [ $ok -eq 1 ] || continue; fi
  if [ $kind = pg ]; then args=(--load "$f"); else args=("$f"); fi
  PROG_DBG=1 lim "${TIMEV[@]}" "$JSVM" "${args[@]}" > "$work/o.txt" 2> "$work/e.txt"
  code=$?
  if [ "$(uname)" = Darwin ]; then rss=$(awk '/maximum resident set size/ {printf "%.0f", $1/1e6}' "$work/e.txt")
  else rss=$(awk '/Maximum resident set size/ {printf "%.0f", $NF/1024}' "$work/e.txt"); fi
  last=$(grep '^MEM end' "$work/e.txt" | tail -1)
  pk=$(echo "$last" | sed -nE 's/.*peak ([0-9]+) .*/\1/p'); lv=$(echo "$last" | sed -nE 's/.* live ([0-9]+) .*/\1/p'); er=$(echo "$last" | sed -nE 's/.* foot ([0-9]+).*/\1/p')
  echo "| $n | ${rss:-?} | ${pk:-?} | ${lv:-?} | ${er:-?} |$([ $code -ne 0 ] && echo " код $code")"
  [ -n "$VERBOSE" ] && grep '^MEM' "$work/e.txt" | sed 's/^/    /'
done
