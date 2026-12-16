# WPT: линейка по веб-стандартам (testharness)

Прогон тестов [web-platform-tests](https://github.com/web-platform-tests/wpt) (лицензия 3-Clause BSD, см. THIRD_PARTY.md) в jsvm с DOM. Файлы WPT в репозиторий не кладём: их скачивает `fetch.sh`.

## Как запустить

    jspack/tests/wpt/fetch.sh                  # скачать срез на закреплённом коммите (wpt_dirs.txt), ~30 МБ
    JSVM=путь/к/jsvm python3 -I jspack/tests/wpt/run.py          # прогон, сводка и топ причин
    JSVM=путь/к/jsvm python3 -I jspack/tests/wpt/run.py --gate   # то же + сравнение с baseline.json, код 1 при падении

- `run.py --list файл` — только тесты из списка (по одному пути на строку).
- `run.py --only dom/nodes` — только каталог по префиксу.
- Переменные: `JOBS` (параллельно, 4), `TMO` (секунд на тест, 60).
- Результат: `results/last.json` (`--out` меняет путь). Сводку печатает `agg.py`.

## Что считается

- Берутся `*.html` (с `testharness.js`) и `*.any.js` (окно; `.any.js` идёт отдельной страницей `.any.html`, варианты `META: variant` — отдельными страницами). Каталоги `resources/`, `support/`, `common/` — помощники, не тесты.
- Не прогоняются: `.sub.` (нужна серверная подстановка), `.https.`, `.h2.`, ручные, html без testharness (рефтесты, crashtests), `global` без `window`. Счётчики исключений печатает `run.py`.
- `testharness.js` и `testharnessreport.js` из WPT не правятся. Отчётный файл подменяется нашим `overlay/resources/testharnessreport.js` только при прогоне.
- «Целиком» — файл дал результат, харнесс без ошибки и все подтесты PASS. Файлы без результата идут в знаменатель и в счёт «нет результата».
- Подтесты-проценты суммируются по всем файлам раздела, поэтому большой `encoding` (тысячи подтестов на файл) перевешивает итог: смотрите по разделам и по файлам.

## База и ворота

- `baseline.json` — прогон на сборке главной ветки. Ворота: падение раздела больше 0.5 п.п. по подтестам или «целиком» — красный; другой коммит WPT или изменённые помощники — код 2 (базу пересчитать отдельным коммитом: `agg.py results/last.json --write-baseline baseline.json`).
- Смена коммита WPT — только правкой `wpt_dirs.txt` и пересчётом базы в том же коммите.

## Для CI (шаг в `.github/workflows/build.yml`, ставит интегратор)

    jspack/tests/wpt/fetch.sh && JSVM=jspack/target/release/jsvm python3 -I jspack/tests/wpt/run.py --gate

Нужен `gh` с токеном (`env: GH_TOKEN: ${{ github.token }}`). Для прогона требуется собранный jsvm из шага сборки движка.

## Ограничения

- Не измеряем: `.py`-эндпоинты (xhr/fetch через wptserve), серверные подстановки `.sub.`, https и h2.
- Часть файлов без результата («нет WPT_RESULT») использует iframe и `onload`, в jsvm такие тесты не доходят до конца. Остальные пока не разобраны.
