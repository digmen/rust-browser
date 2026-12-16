#!/bin/bash
# usage: monitor.sh <browser_pid> <outfile>: пока жив браузер, раз в 0.3 с читает footprint его дочерних процессов (jsvm);
# в outfile пишет максимум phys_footprint_peak и максимум phys_footprint по каждому pid
BP=$1; OUT=$2; : > "$OUT"
while kill -0 "$BP" 2>/dev/null; do
  for cp in $(pgrep -P "$BP"); do
    footprint -p "$cp" 2>/dev/null | awk -v pid="$cp" '
      /phys_footprint_peak:/ {u=$2; v=$3; if(v=="MB")pk=u*1024; else if(v=="GB")pk=u*1048576; else if(v=="KB")pk=u; else pk=u/1024; }
      /phys_footprint:/ && !/peak/ {u=$2; v=$3; if(v=="MB")fp=u*1024; else if(v=="GB")fp=u*1048576; else if(v=="KB")fp=u; else fp=u/1024; }
      END {printf "%s %d %d\n", pid, fp, pk}' >> "$OUT.raw"
  done
  sleep 0.3
done
awk '{if($2>f[$1])f[$1]=$2; if($3>p[$1])p[$1]=$3} END{for(k in f) printf "pid=%s footprint_max_KB=%d peak_KB=%d\n", k, f[k], p[k]}' "$OUT.raw" > "$OUT"
