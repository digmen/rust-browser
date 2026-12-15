#!/bin/bash
# Один прогон браузера в --test и замер пиков: браузер (time -l, peak memory footprint) и его дочерний jsvm (phys_footprint_peak).
# usage: runone.sh <папка-прогона> <адрес> [доп. аргументы браузера]
# Переменные: MEMDIAG_BIN (бинарь browser), MEMDIAG_JSVM (бинарь jsvm). Снимки и отчёт пишутся в <папка-прогона>.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
D=$1; URL=$2; shift 2
BIN=${MEMDIAG_BIN:?задайте MEMDIAG_BIN}
JSVM=${MEMDIAG_JSVM:?задайте MEMDIAG_JSVM}
mkdir -p "$D"; rm -f "$D/jsvm.txt.raw"
export RB_JSVM="$JSVM"
/usr/bin/time -l "$BIN" --test "$URL" --report-json "$D/report.json" "$@" > "$D/out.txt" 2> "$D/err.txt" &
TP=$!
sleep 0.3
BP=$(pgrep -f "^$BIN --test" | head -1)
"$HERE/monitor.sh" "$BP" "$D/jsvm.txt" &
wait $TP
sleep 0.5
echo "browser_MiB: $(awk '/peak memory footprint/ {printf "%.1f", $1/1048576}' "$D/err.txt")"
echo "jsvm: $(tr '\n' ' ' < "$D/jsvm.txt" 2>/dev/null)"
