#!/bin/bash
# Гоняет все микро-страницы tests/pages/*.html по их файлам ожиданий и пишет «прошло/не прошло» по каждой.
#   tests/run_all.sh            краткий отчёт (подробности только по упавшим строкам)
#   tests/run_all.sh --verbose  все строки
# Код возврата: число упавших страниц.
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
BIN="$ROOT/target/release/yt-layout"
failed=0
total=0
for f in "$ROOT"/tests/pages/*.html; do
  [ -f "${f%.html}.expect" ] || continue
  total=$((total + 1))
  "$BIN" --check "$f" "$@" 2>/dev/null || failed=$((failed + 1))
done
echo "страниц: $total, не прошло: $failed"
exit $failed
