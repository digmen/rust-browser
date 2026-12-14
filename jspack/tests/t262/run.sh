#!/bin/bash
# Измеритель: официальный набор test262 против движка jsvm. Печатает прошло/всего по каталогам и общий процент,
# пишет tests/t262/last.txt (итог + самые массовые причины) и fails.txt (все упавшие тесты); подробнее — в шапке run.py.
#   tests/t262/run.sh                      каталоги по умолчанию (список в run.py)
#   tests/t262/run.sh built-ins/Array      только указанные каталоги внутри test262/test
#   tests/t262/run.sh --all                весь набор (language, built-ins, annexB, intl402)
#   tests/t262/run.sh --all --shard 1/8    одна восьмая часть (раздача по номеру файла в отсортированном списке)
#   tests/t262/run.sh --mod                модули ES
#   STRICT=1 tests/t262/run.sh --all       плюс второй проход в строгом режиме
# Результаты (путь<TAB>PASS|FAIL|TIMEOUT|PANIC|SKIP, JSON-итог с разбивкой по features) — в tests/t262/results/ (или --out DIR).
# test262 закреплён на коммите из run.py (--print-sha): клонируется сам при первом запуске, в git не попадает.
# Если каталог test262 стоит на другом коммите — он переключается на закреплённый; свой T262 на другом коммите — отказ
# (цифры были бы несравнимы), пока не задан T262_ALLOW_UNPINNED=1.
# Переменные: T262 (каталог test262), JSVM, TMO (секунд на тест, 20), JOBS (параллельно, 4), STRICT, LIMIT.
cd "$(dirname "$0")" || exit 2
export JSVM="${JSVM:-$(pwd)/../../target/release/jsvm}"
PIN="$(python3 run.py --print-sha)" || exit 2
if [ -z "$T262" ]; then
  # свой каталог: берём его на закреплённый коммит (скачивается ровно один коммит без истории)
  if [ ! -d test262/.git ]; then
    rm -rf test262 && mkdir test262 && git -C test262 init -q \
      && git -C test262 remote add origin https://github.com/tc39/test262 || exit 2
  fi
  if [ "$(git -C test262 rev-parse HEAD 2>/dev/null)" != "$PIN" ]; then
    git -C test262 fetch -q --depth 1 origin "$PIN" && git -C test262 checkout -q -f FETCH_HEAD || { echo "не удалось получить test262 $PIN" >&2; exit 2; }
  fi
else
  HAVE="$(git -C "$T262" rev-parse HEAD 2>/dev/null)"
  if [ "$HAVE" != "$PIN" ] && [ -z "$T262_ALLOW_UNPINNED" ]; then
    echo "T262=$T262 стоит на коммите '${HAVE:-неизвестно}', а закреплён $PIN; для несравнимого прогона задай T262_ALLOW_UNPINNED=1" >&2
    exit 2
  fi
fi
exec python3 run.py "$@"
