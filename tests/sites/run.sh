#!/bin/bash
# Обход сайтов готовой сборкой и свод MISS (что в движке JS отсутствует и мешает страницам).
#
#   tests/sites/run.sh [ПАПКА_СБОРКИ] [ключ_сайта ...]
#
# ПАПКА_СБОРКИ: где лежат jspack/target/release/jsvm и layout/target/release/browser
#   (по умолчанию merge5-art из песочницы рой №5; можно задать и переменной ART). Сборка должна уметь JSVM_MISS=1.
# Без ключей идут все сайты из списка SITES ниже; ключи — чтобы повторить один-два сайта.
# Переменные: SECS (лимит запуска browser --test, по умолчанию 40 с), JSECS (лимит запуска jsvm --open, по умолчанию 50 с; итого на сайт не больше 90 с),
#             RAW (папка сырых логов; по умолчанию временная, удаляется), OUT (куда класть итоги; по умолчанию эта папка).
#
# На каждый сайт, по одному за раз, окон нет:
#   1. browser --test <адрес> --report-json ...  с JSVM_MISS=1: коробки, тексты, js_errors, журнал движка (engine.log).
#      В этом режиме браузер убивает движок, не дожидаясь выхода, и строка «MISS {...}» не печатается.
#   2. jsvm --open <адрес> с JSVM_MISS=1: та же страница, но движок выходит сам и печатает «MISS {...}» в stderr.
#      Тут же его журнал исключений. HTML отчёта этого запуска выбрасывается. Если запуск не уложился в лимит (код 142),
#      движок убит и строки MISS нет: сайт в сводке без MISS, это видно по коду выхода в miss_<сайт>.txt.
# Дальше summarize.py пишет в OUT: miss_<сайт>.txt (только имена и числа), miss_ALL.txt (свод), summary.tsv.
# Содержимое страниц (HTML, тексты, картинки) никуда не сохраняется.
set -u
HERE="$(cd "$(dirname "$0")" && pwd)"
DEF_ART=/private/tmp/claude-501/s/867951551559/scratchpad/merge5-art
if [ $# -gt 0 ] && [ -d "$1" ]; then ART="$1"; shift; fi
ART="${ART:-$DEF_ART}"
JSVM="$ART/jspack/target/release/jsvm"
BROWSER="$ART/layout/target/release/browser"
SECS="${SECS:-40}"
JSECS="${JSECS:-50}"
OUT="${OUT:-$HERE}"
[ -x "$JSVM" ] && [ -x "$BROWSER" ] || { echo "нет сборки в $ART (нужны jsvm и browser)" >&2; exit 2; }

# ключ|адрес
SITES='hn|https://news.ycombinator.com/
github|https://github.com/
youtube|https://www.youtube.com/
wikipedia|https://en.wikipedia.org/wiki/Main_Page
libru|http://lib.ru/
bbc|https://www.bbc.com/
mdn|https://developer.mozilla.org/en-US/
oldreddit|https://old.reddit.com/
habr|https://habr.com/ru/
pydocs|https://docs.python.org/3/
rustlang|https://www.rust-lang.org/
reddit|https://www.reddit.com/
twitch|https://www.twitch.tv/'

if [ -n "${RAW:-}" ]; then mkdir -p "$RAW"; else RAW="$(mktemp -d)"; trap 'rm -rf "$RAW"' EXIT; fi
LOG="${HOME}/Library/Caches/rust-browser/engine.log"   # куда браузер складывает stderr движка (net::cache_dir/../engine.log)
WANT=" $* "
rm -f "$RAW/order.txt"

echo "$SITES" | while IFS='|' read -r key url; do
  [ -z "$key" ] && continue
  if [ "$WANT" != "  " ] && [ "${WANT#* $key }" = "$WANT" ]; then continue; fi
  d="$RAW/$key"; mkdir -p "$d"; echo "$url" > "$d/url.txt"; echo "$key" >> "$RAW/order.txt"
  echo "== $key $url" >&2
  rm -f "$LOG"
  JSVM_MISS=1 RB_JSVM="$JSVM" perl -e 'alarm shift; exec @ARGV' "$SECS" "$BROWSER" --test "$url" --report-json "$d/report.json" > "$d/test.out" 2> "$d/test.err"
  echo $? > "$d/test.rc"
  cp "$LOG" "$d/engine.log" 2>/dev/null || : > "$d/engine.log"
  JSVM_MISS=1 perl -e 'alarm shift; exec @ARGV' "$JSECS" "$JSVM" --open "$url" --viewport 1280x800 --report "$d/jsvm_report.json" > /dev/null 2> "$d/jsvm.err"
  echo $? > "$d/jsvm.rc"
  rm -f "$d/jsvm_report.json"
  rm -f "$d/test.out"   # текст страницы нам не нужен: нужные числа лежат в report.json
done

python3 -I "$HERE/summarize.py" "$RAW" "$OUT"
