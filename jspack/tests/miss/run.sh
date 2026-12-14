#!/bin/bash
# Проверка JSVM_MISS=1: строка «MISS {...}» с именами и счётчиками в stderr; без переменной stdout тот же и MISS нет.
# JSVM=путь к бинарнику (по умолчанию target/release/jsvm).
cd "$(dirname "$0")/../.." || exit 2
JSVM="${JSVM:-target/release/jsvm}"
P=tests/miss/probe.js
w="$(mktemp -d)"; trap 'rm -rf "$w"' EXIT
"$JSVM" $P > "$w/off.out" 2> "$w/off.err"
JSVM_MISS=1 "$JSVM" $P > "$w/on.out" 2> "$w/on.err"
cat "$w/on.out"; grep '^MISS' "$w/on.err"
rc=0
cmp -s "$w/off.out" "$w/on.out" || { echo "FAIL: stdout с JSVM_MISS отличается"; rc=1; }
grep -q '^MISS' "$w/off.err" && { echo "FAIL: MISS без переменной"; rc=1; }
grep -q 'TypeError: o.foo is not a function' "$w/on.out" || { echo "FAIL: нет имени o.foo"; rc=1; }
grep -q 'TypeError: o.a.bar is not a function' "$w/on.out" || { echo "FAIL: нет имени o.a.bar"; rc=1; }
for k in '".bar": 2' '".foo": 1' '"missingG1": 2' '"missingFn": 1'; do grep '^MISS' "$w/on.err" | grep -qF "$k" || { echo "FAIL: в MISS нет $k"; rc=1; }; done
[ $rc -eq 0 ] && echo "MISS: ок"
exit $rc
