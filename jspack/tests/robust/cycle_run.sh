#!/bin/bash
# Проверка «без падения»: каждый cycle_*.js выполняется движком, вывод сверяется с эталоном cycle_*.out
# (эталон получен в node: поведение Chrome). Падение по стеку (код 134 и т.п.) и таймаут считаются провалом.
#   JSVM=путь к бинарнику (по умолчанию target/release/jsvm), TMO=секунд на файл (по умолчанию 60)
cd "$(dirname "$0")/../.." || exit 2
JSVM="${JSVM:-target/release/jsvm}"; TMO="${TMO:-60}"
run_limited() { if command -v timeout >/dev/null; then timeout "$TMO" "$@"; else perl -e 'alarm shift; exec @ARGV' "$TMO" "$@"; fi; }
pass=0; fail=0
for src in tests/robust/cycle_*.js; do
  name="$(basename "$src" .js)"
  out="$(mktemp)"; err="$(mktemp)"
  run_limited "$JSVM" "$src" --dom > "$out" 2> "$err"; code=$?
  if [ $code -eq 0 ] && diff -q "tests/robust/$name.out" "$out" >/dev/null; then
    pass=$((pass + 1)); echo "ok   $name"
  else
    fail=$((fail + 1)); echo "FAIL $name (код выхода $code)"
    diff "tests/robust/$name.out" "$out" | cut -c1-200 | head -20
    grep -E 'overflow|panicked|исключение' "$err" | head -3
  fi
  rm -f "$out" "$err"
done
echo "cycle: прошло $pass, упало $fail"
[ $fail -eq 0 ]
