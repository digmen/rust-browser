#!/usr/bin/env bash
# Сверить сборку с Chrome на готовых эталонах. Chrome не запускается: эталоны уже сняты.
#
#   tools/accept/check.sh <имя-прогона> <папка-сборки> [страница ...]   без имён страниц — все из таблицы эталонов
#
# Папка сборки: артефакт сборки из CI (в ней layout/target/release/browser и jspack/target/release/jsvm).
# Эталоны:   RB_REFS (по умолчанию ~/work/sverka-chrome/corpus-base): rows.tsv, pages/<имя>/chrome.*, specs/.
#            Снять заново: tools/accept/run_corpus.sh --build <сборка> --out <папка эталонов> <страницы>.
# Страницы и сравнитель берутся из того репозитория, где лежит этот скрипт (у помощника — из его рабочей папки).
# Результат: RB_RUNS (по умолчанию ~/work/sverka-chrome/runs)/<имя>/result.txt и pages/<страница>/
#            (ours.png, chrome.png, diff.png, pix.md, ours.json, chrome.json, ours.log).
# RB_TMO: предохранитель от зависшего браузера, секунды на страницу (по умолчанию 1800, не ограничение скорости).
# Код возврата: 0 все PASS, 1 есть не PASS, 2 ошибка запуска.
set -u
# Копия tools/accept/check.sh для переходника Blitz: <имя> <путь к переходнику probe> [страница ...]
[ $# -ge 2 ] || { sed -n 2,14p "$0"; exit 2; }
NAME=$1; BUILD=$2; shift 2
HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(cd "$HERE/../.." && pwd); HERE="$ROOT/tools/accept"
REFS=${RB_REFS:-$HOME/work/sverka-chrome/corpus-base}
OUT=${RB_RUNS:-$HOME/work/sverka-chrome/runs}/$NAME
BROWSER="$BUILD"; JSVM=/dev/null
[ -x "$BROWSER" ] || { echo "blitz-check: нет переходника $BROWSER" >&2; exit 2; }
[ -f "$REFS/rows.tsv" ] || { echo "check: нет таблицы эталонов $REFS/rows.tsv" >&2; exit 2; }
command -v node >/dev/null || { echo "check: нужен node 22" >&2; exit 2; }
mkdir -p "$OUT/pages" || exit 2
: > "$OUT/result.txt"

PAGES=("$@"); [ ${#PAGES[@]} -gt 0 ] || while IFS=$'\t' read -r n _; do PAGES+=("$n"); done < "$REFS/rows.tsv"

# по одной странице, чтобы не держать много памяти
for p in "${PAGES[@]}"; do
  row=$(awk -F'\t' -v n="$p" '$1==n' "$REFS/rows.tsv")
  [ -n "$row" ] && [ -f "$REFS/pages/$p/chrome.json" ] || { echo "$p ОШИБКА: нет эталона" | tee -a "$OUT/result.txt"; continue; }
  IFS=$'\t' read -r _ url vp dpr sels tier spec <<< "$row"
  # адрес в таблице записан от той папки, где снимали эталон: переносим на свой репозиторий
  case "$url" in
    */tests/px/*)     url="file://$ROOT/tests/px/${url#*/tests/px/}" ;;
    */corpus/*)       url="file://$ROOT/corpus/${url#*/corpus/}" ;;
    */tools/accept/*) url="file://$ROOT/tools/accept/${url#*/tools/accept/}" ;;
  esac
  d="$OUT/pages/$p"; rm -rf "$d"; mkdir -p "$d"; cp "$REFS/pages/$p/"chrome.* "$d/"
  ARGS=("$url" --report-json "$d/ours.json")
  ARGS+=(--viewport "$vp" --dpr "$dpr"); IFS=';' read -ra S <<< "${sels//;;/;}"; for s in "${S[@]}"; do [ -n "$s" ] && ARGS+=(--selector "$s"); done
  PIX_OUT="$d/ours.png" RB_JSVM="$JSVM" perl -e 'alarm shift; exec @ARGV' "${RB_TMO:-1800}" "$BROWSER" "${ARGS[@]}" > "$d/ours.log" 2>&1 < /dev/null
  [ -f "$d/ours.json" ] || { echo "$p ОШИБКА: браузер не записал отчёт (см. $d/ours.log)" | tee -a "$OUT/result.txt"; continue; }
  C=(--ours "$d/ours.json" --chrome "$d/chrome.json" --tier "$tier" --viewport "$vp" --dpr "$dpr" --out "$d/pix.json" --md "$d/pix.md" --diff "$d/diff.png")
  [ -f "$d/ours.png" ] && C+=(--ours-png "$d/ours.png"); [ -f "$d/chrome.png" ] && C+=(--chrome-png "$d/chrome.png")
  [ "$spec" != "-" ] && C+=(--spec "$REFS/specs/$p.json")
  node "$HERE/compare.mjs" "${C[@]}" > "$d/compare.log" 2>&1
  [ -f "$d/pix.json" ] || { echo "$p ОШИБКА: сравнитель не отработал (см. $d/compare.log)" | tee -a "$OUT/result.txt"; continue; }
  node -e 'const p=require(process.argv[1]);const f=v=>v==null?"-":(+v).toFixed(2);console.log(process.argv[2].padEnd(28),p.verdict,"M1="+f(p.m1_pct),"строки="+f(p.m2_lines_ok_pct),"прямоуг="+f(p.iou_geometry_pct),"не прошло: "+p.checks.filter(c=>c.status==="fail").map(c=>c.id).join(","))' "$d/pix.json" "$p" | tee -a "$OUT/result.txt"
done

total=$(grep -c . "$OUT/result.txt"); pass=$(grep -c ' PASS ' "$OUT/result.txt")
echo "PASS: $pass из $total (подробно: $OUT)"
[ "$pass" = "$total" ]
