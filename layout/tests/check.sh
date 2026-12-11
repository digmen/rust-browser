#!/bin/bash
# Проверка без окна: раскладка и рисование каждого снимка/страницы, числа сравниваются с tests/expected/<имя>.txt.
#   tests/check.sh            сравнить со сохранёнными числами (код возврата 1, если что-то изменилось)
#   tests/check.sh --update   принять текущие числа как эталон
# Кроме tests/pages/*.html берутся файлы из каталога в переменной SNAPS (например, снимок YouTube,
# полученный так: SNAP_SAVE=/путь/youtube.html browser --test https://www.youtube.com/).
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$ROOT/target/release/yt-layout"
EXP="$ROOT/tests/expected"
mkdir -p "$EXP"
fail=0
for f in "$ROOT"/tests/pages/*.html ${SNAPS:+$SNAPS/*.html}; do
  [ -f "$f" ] || continue
  [ -f "${f%.html}.expect" ] && continue   # страницы с .expect проверяет run_all.sh
  name="$(basename "$f" .html)"
  out="$("$BIN" --snap "$f" 2>/dev/null)"
  if [ "$1" = "--update" ]; then
    echo "$out" > "$EXP/$name.txt"
    echo "обновлён: $name"
  elif [ -f "$EXP/$name.txt" ] && [ "$out" = "$(cat "$EXP/$name.txt")" ]; then
    echo "совпало:  $name"
  else
    echo "ИЗМЕНИЛОСЬ: $name"
    diff <(cat "$EXP/$name.txt" 2>/dev/null) <(echo "$out") | sed 's/^/    /'
    fail=1
  fi
done
exit $fail
