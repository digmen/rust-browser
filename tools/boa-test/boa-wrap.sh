#!/bin/bash
# Оболочка: запускает Boa так, чтобы наш прогонщик test262 (jspack/tests/t262/run.py) понимал результат.
# Прогонщик зовёт «JSVM файл --dom» и ищет в stderr слова «исключение»/«ошибка»; Boa пишет по-английски и без --dom.
f="$1"
out=$(mktemp); err=$(mktemp)
"$BOA_BIN" "$f" >"$out" 2>"$err"
c=$?
cat "$out"
if [ "$c" -ne 0 ]; then
  { cat "$out" "$err" | sed 's/^/исключение: /'; } >&2
else
  cat "$err" >&2
fi
rm -f "$out" "$err"
exit $c
