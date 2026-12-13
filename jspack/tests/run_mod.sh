#!/bin/bash
# Модули ES: каждый tests/js/mod/m*.mjs запускается как главный модуль (jsvm --module), вывод сравнивается с эталоном от node
# (tests/expected/mod/<имя>.txt). Файлы с «_» в начале — вспомогательные модули. Счёт отдельный от run.sh.
#   tests/run_mod.sh            прогнать всё
#   tests/run_mod.sh --update   пересоздать эталоны из node
cd "$(dirname "$0")" || exit 2
JSVM="${JSVM:-../target/release/jsvm}"
TMO="${TMO:-60}"
export TZ=UTC
run_limited() {
  if command -v timeout >/dev/null; then timeout "$TMO" "$@"
  elif command -v gtimeout >/dev/null; then gtimeout "$TMO" "$@"
  else perl -e 'alarm shift; exec @ARGV' "$TMO" "$@"; fi
}
pass=0; fail=0
for src in js/mod/m*.mjs; do
  name="$(basename "$src" .mjs)"
  exp="expected/mod/$name.txt"
  if [ "$1" = "--update" ]; then node "$src" > "$exp" 2>/dev/null; echo "эталон: $name"; continue; fi
  out="$(mktemp)"; err="$(mktemp)"
  run_limited "$JSVM" --module "$src" --dom > "$out" 2> "$err"
  code=$?
  if [ $code -eq 0 ] && diff -q "$exp" "$out" >/dev/null; then pass=$((pass + 1))
  else
    fail=$((fail + 1)); echo "FAIL $name (код $code)"
    diff "$exp" "$out" | cut -c1-300 | head -20
    grep -E 'panicked|исключение' "$err" | head -3
  fi
  rm -f "$out" "$err"
done
# страница с <script type=module> и importmap: jsvm --load js/modpage, вывод страницы — в expected/mod/page.txt (написан по правилам HTML)
if [ "$1" != "--update" ]; then
  out="$(mktemp)"; err="$(mktemp)"
  run_limited "$JSVM" --load js/modpage --dom > "$out" 2> "$err"
  if diff -q expected/mod/page.txt "$out" >/dev/null; then pass=$((pass + 1))
  else fail=$((fail + 1)); echo "FAIL страница с модулями"; diff expected/mod/page.txt "$out" | head -20; grep -E 'panicked|исключение' "$err" | head -3; fi
  rm -f "$out" "$err"
fi
[ "$1" = "--update" ] && exit 0
echo "модульных тестов пройдено: $pass из $((pass + fail))"
[ $fail -eq 0 ]
