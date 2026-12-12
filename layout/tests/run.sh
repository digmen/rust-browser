#!/bin/bash
# Прогон страницы без окна: сохраняет BOX_DBG и PIX_DBG в файл.
# Использование: tests/run.sh <имя> <адрес> <папка-вывода> [действия browser --test]
# Тестовые страницы: в tests/pages запустить `python3 -m http.server 8766`, адрес http://localhost:8766/<файл>.
BIN="$(cd "$(dirname "$0")/.." && pwd)/target/release/browser"
name="$1"; url="$2"; out="$3"; shift 3
mkdir -p "$out"
BOX_DBG=1 PIX_DBG=1 "$BIN" --test "$url" "$@" > "$out/$name.txt" 2>&1
grep -E "нарисовано|не белых|коробок" "$out/$name.txt" | tail -4
