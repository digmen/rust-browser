#!/bin/bash
# Измеритель: официальный набор test262 против движка jsvm. Печатает прошло/всего по каталогам и общий процент,
# пишет tests/t262/last.txt (итог + самые массовые причины) и fails.txt (все упавшие тесты).
#   tests/t262/run.sh                      выбранные каталоги (список в run.py)
#   tests/t262/run.sh built-ins/Array      только указанные каталоги внутри test262/test
# Переменные: T262 (каталог test262; по умолчанию tests/t262/test262, клонируется сам, в git не попадает),
# JSVM, TMO (секунд на тест, 20), JOBS (параллельно, 4).
cd "$(dirname "$0")" || exit 2
export JSVM="${JSVM:-$(pwd)/../../target/release/jsvm}"
if [ -z "$T262" ] && [ ! -d test262 ]; then git clone -q --depth 1 https://github.com/tc39/test262 test262 || exit 2; fi
exec python3 run.py "$@"
