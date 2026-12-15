#!/bin/sh
# Проверка резки jspack/src/jsvm/dom.js на модули jspack/src/jsvm/dom/NN_*.js.
# Склейка модулей в порядке имён (LC_ALL=C) должна быть равна старому dom.js из опорной ветки
# байт в байт; заодно проверяется, что ни один модуль не длиннее 600 строк.
# Использование: tools/split_check.sh [опорная_ревизия]   (по умолчанию origin/main)
set -eu
ROOT=$(cd "$(dirname "$0")/.." && pwd)
REF=${1:-origin/main}
LC_ALL=C
export LC_ALL
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
git -C "$ROOT" show "$REF:jspack/src/jsvm/dom.js" > "$TMP/old.js"
set -- "$ROOT"/jspack/src/jsvm/dom/[0-9][0-9]_*.js
[ -e "$1" ] || { echo "НЕТ модулей jspack/src/jsvm/dom/NN_*.js"; exit 1; }
for f in "$@"; do
  n=$(wc -l < "$f")
  [ "$n" -le 600 ] || { echo "ДЛИННЕЕ 600 строк: $f ($n)"; exit 1; }
  cat "$f"
done > "$TMP/new.js"
cmp "$TMP/old.js" "$TMP/new.js" || { echo "РАЗНИЦА: склейка модулей не равна $REF:jspack/src/jsvm/dom.js"; exit 1; }
echo "OK: $# модулей, склейка байт в байт равна $REF:jspack/src/jsvm/dom.js"
