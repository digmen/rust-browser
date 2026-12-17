#!/bin/bash
# Серия прогонов --test на одном адресе в режиме воспроизведения сети (ответы из архива, без сети).
# Для каждого прогона: stdout браузера (строки «ход» с PROG_DBG), --report-json, engine.log и нагрузка машины.
# Чтобы engine.log был именно этого прогона, браузер запускается с HOME во временной папке серии
# (данные браузера лежат в $HOME/Library/Caches/rust-browser; общий engine.log других запусков сюда не попадает).
# Шрифты берутся симлинком из настоящего кэша. Снимки vm_stat до и после: число страниц из памяти на диск
# (Pageouts/Pageins) и свободные страницы показывают нехватку памяти во время прогона.
# usage: run_many.sh <папка-серии> <число прогонов> [адрес]
# Переменные: BIN (browser), JSVM (jsvm), NET_ARCHIVE (архив replay). Папка серии — вне git
# (логи содержат данные страницы).
set -u
OUT=$1; N=$2; URL=${3:-https://www.youtube.com/}
BIN=${BIN:-$HOME/work/sverka-chrome/build-3671e90/layout/target/release/browser}
JSVM=${JSVM:-$HOME/work/sverka-chrome/build-3671e90/jspack/target/release/jsvm}
REAL_HOME=$HOME
export RB_JSVM=$JSVM
export NET_MODE=replay NET_ARCHIVE=${NET_ARCHIVE:?задайте NET_ARCHIVE}
mkdir -p "$OUT/home/Library/Caches/rust-browser"
ln -sfn "$REAL_HOME/Library/Caches/rust-browser/fonts" "$OUT/home/Library/Caches/rust-browser/fonts"
ENGLOG="$OUT/home/Library/Caches/rust-browser/engine.log"

# число из vm_stat по метке (например «Pageins»)
vmv() { vm_stat | awk -v k="$1" 'index($0, k)==1 {gsub("\\.", ""); print $NF}'; }

for i in $(seq -w 1 "$N"); do
  D="$OUT/run$i"; mkdir -p "$D"
  LOAD0=$(sysctl -n vm.loadavg | tr -d '{}' | awk '{print $1}')
  OTHERS0=$(pgrep -f "jsvm --open" | wc -l | tr -d ' ')
  PI0=$(vmv "Pageins:"); PO0=$(vmv "Pageouts:"); FREE0=$(vmv "Pages free:"); INAC0=$(vmv "Pages inactive:")
  start=$(python3 -c 'import time;print(time.time())')
  HOME="$OUT/home" PROG_DBG=1 "$BIN" --test "$URL" --report-json "$D/report.json" > "$D/out.txt" 2> "$D/err.txt" &
  BP=$!
  # пока браузер жив, раз в 0.5 с берём накопленное процессорное время его дочернего движка jsvm
  # (последнее значение — ближе к концу прогона); так видно, сколько работы сделал движок, а не сколько ждал CPU
  : > "$D/cpu.txt"
  # зомби (Z) тоже «жив» для kill -0, поэтому смотрим состояние через ps
  while :; do
    s=$(ps -o stat= -p "$BP" 2>/dev/null | tr -d ' ')
    case "$s" in ""|Z*) break ;; esac
    J=$(pgrep -P "$BP" | head -1)
    [ -n "$J" ] && ps -o time= -p "$J" 2>/dev/null | tail -1 >> "$D/cpu.txt"
    sleep 0.5
  done
  wait "$BP"; rc=$?
  end=$(python3 -c 'import time;print(time.time())')
  cp "$ENGLOG" "$D/engine.log" 2>/dev/null
  rm -f "$ENGLOG"
  LOAD1=$(sysctl -n vm.loadavg | tr -d '{}' | awk '{print $1}')
  OTHERS1=$(pgrep -f "jsvm --open" | wc -l | tr -d ' ')
  PI1=$(vmv "Pageins:"); PO1=$(vmv "Pageouts:"); FREE1=$(vmv "Pages free:"); INAC1=$(vmv "Pages inactive:")
  printf '{"run":"%s","rc":%s,"wall_s":%.2f,"load_before":%s,"load_after":%s,"other_jsvm_before":%s,"other_jsvm_after":%s,"pageins":%s,"pageouts":%s,"free_before":%s,"free_after":%s,"inactive_before":%s,"inactive_after":%s}\n' \
    "$i" "$rc" "$(python3 -c "print($end-$start)")" "$LOAD0" "$LOAD1" "$OTHERS0" "$OTHERS1" \
    "$((PI1-PI0))" "$((PO1-PO0))" "$FREE0" "$FREE1" "$INAC0" "$INAC1" > "$D/meta.json"
  echo "прогон $i: rc=$rc"
done
