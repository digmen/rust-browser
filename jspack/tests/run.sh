#!/bin/bash
# Регрессионный набор для jsvm: каждый tests/js/*.js выполняется нашим движком, вывод сравнивается
# с эталоном от node (tests/expected/<имя>.txt). К каждому тесту подклеивается tests/js/_prelude.js.
#
#   tests/run.sh            прогнать всё, показать итог (расходящиеся тесты — списком)
#   tests/run.sh -v         то же + diff (ожидалось '<', получилось '>') для каждого расхождения
#   tests/run.sh 04 11      только тесты, имя которых содержит «04» или «11»
#   tests/run.sh --update   пересоздать эталоны из node (нужен установленный node); тесты с «эталон вручную» в первой строке пропускаются
#
# Сравнивается только stdout: строки со временем и размерами движок пишет в stderr, их здесь нет.
# Переменные: JSVM=путь к бинарнику (по умолчанию target/release/jsvm), TMO=таймаут на тест в секундах.
cd "$(dirname "$0")/.." || exit 2
JSVM="${JSVM:-target/release/jsvm}"
TMO="${TMO:-60}"
verbose=0; update=0; filters=()
for a in "$@"; do
  case "$a" in
    -v) verbose=1 ;;
    --update) update=1 ;;
    *) filters+=("$a") ;;
  esac
done
export TZ=UTC
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

selected() {
  [ ${#filters[@]} -eq 0 ] && return 0
  for f in "${filters[@]}"; do [[ "$1" == *"$f"* ]] && return 0; done
  return 1
}

# в portable-таймаут: у macOS нет timeout, берём gtimeout или perl
run_limited() {
  if command -v timeout >/dev/null; then timeout "$TMO" "$@"
  elif command -v gtimeout >/dev/null; then gtimeout "$TMO" "$@"
  else perl -e 'alarm shift; exec @ARGV' "$TMO" "$@"; fi
}

pass=0; fail=0; failed=(); total_lines=0; bad_lines=0; miss_lines=0
for src in tests/js/*.js; do
  name="$(basename "$src" .js)"
  [[ "$name" == _* ]] && continue
  selected "$name" || continue
  combined="$work/$name.js"
  cat tests/js/_prelude.js "$src" > "$combined"
  exp="tests/expected/$name.txt"
  if [ $update -eq 1 ]; then
    if head -1 "$src" | grep -q 'эталон вручную'; then echo "пропущен (эталон вручную): $name"; continue; fi
    node "$combined" > "$exp" 2>/dev/null
    echo "эталон: $name ($(wc -l < "$exp") строк)"
    continue
  fi
  out="$work/$name.out"; err="$work/$name.err"
  run_limited "$JSVM" "$combined" --dom > "$out" 2> "$err"
  code=$?
  n_exp=$(wc -l < "$exp")
  n_bad=$(diff "$exp" "$out" | grep -c '^[<>]')
  n_miss=$(diff "$exp" "$out" | grep -c '^<')
  total_lines=$((total_lines + n_exp)); miss_lines=$((miss_lines + n_miss))
  if [ $code -eq 0 ] && [ "$n_bad" -eq 0 ]; then
    pass=$((pass + 1))
  else
    fail=$((fail + 1)); failed+=("$name")
    extra=""
    [ $code -ne 0 ] && extra=", код выхода $code"
    [ $code -eq 124 ] || [ $code -eq 142 ] && extra=", таймаут"
    grep -q 'panicked' "$err" && extra="$extra, ПАНИКА"
    echo "FAIL $name: совпало строк $((n_exp - n_miss)) из $n_exp$extra"
    bad_lines=$((bad_lines + n_bad))
    if [ $verbose -eq 1 ]; then
      diff "$exp" "$out" | cut -c1-300 | head -60
      grep -E 'panicked|исключение' "$err" | head -3
    fi
  fi
done
[ $update -eq 1 ] && exit 0
echo "---"
echo "тестов пройдено полностью: $pass из $((pass + fail)); строк эталона совпало: $((total_lines - miss_lines)) из $total_lines"
[ $fail -eq 0 ]
