#!/bin/bash
# Перепрогон тестов test262 из cycle_t262.txt (те, что раньше упирались в таймаут или падение на огромных длинах),
# по одному: имя, итог, причина. В конце число таймаутов. test262 клонируется в tests/t262/test262 (в git не попадает).
cd "$(dirname "$0")/../t262" || exit 2
export JSVM="${JSVM:-$(pwd)/../../target/release/jsvm}" TMO="${TMO:-20}" JOBS=1
if [ -z "$T262" ] && [ ! -d test262 ]; then git clone -q --depth 1 https://github.com/tc39/test262 test262 || exit 2; fi
tmo=0; pass=0; total=0
while IFS= read -r name; do
  [ -z "$name" ] && continue
  echo "$name" > /tmp/cycle_one.txt
  res="$(python3 run.py --list /tmp/cycle_one.txt 2>&1 | tr '\n' ' ')"
  echo "$name :: $res"
  total=$((total + 1))
  case "$res" in *"прошло 1 из 1"*) pass=$((pass + 1));; esac
  case "$res" in *"таймаут"*) tmo=$((tmo + 1));; esac
done < ../robust/cycle_t262.txt
echo "test262 из списка: прошло $pass из $total, таймаутов $tmo"
