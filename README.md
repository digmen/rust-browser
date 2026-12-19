# rust-browser

Свой браузер на Rust: свой JS-движок, свой разбор CSS и раскладка, своё окно. Без V8 и без Blink.

Версия `0.1.0-alpha.5`, этап **alpha** (исследование: внутри всё может меняться). Лицензия [Apache-2.0](LICENSE.md). [Версии](VERSIONING.md) · [журнал изменений](CHANGELOG.md) · [English](#english)

## Зачем

Вкладка современного сайта весит в памяти в 20–100 раз больше, чем скачано. Здесь проверяется другой подход: браузер берёт настоящий JS, HTML и CSS сайта, на лету переводит JS в свои компактные команды, сжимает их словарём и **исполняет прямо из сжатого вида**. Эталон для испытаний, как и для всего проекта, — YouTube (86 скриптов, около 17 МБ текста).

Это исследование, а не готовый браузер. Каждый шаг записан в журнале как опыт: что сделано, как проверено, сколько получилось, в том числе то, что не вышло.

## Запуск

Нужна macOS. Если установлена программа [gh](https://cli.github.com) с входом в GitHub, берётся готовая сборка главной ветки. Иначе нужен [Rust](https://rustup.rs), и браузер собирается на этом компьютере (для первой сборки нужен интернет: скачиваются пакеты и шрифт Roboto).

- **Двойной щелчок** по `Открыть сайт.command`: скачает готовую сборку (или соберёт сам) и откроет YouTube.
- **Из терминала:** `./run.sh` или `./run.sh https://example.com/`.

Если что-то не получилось, скрипт пишет причину по-русски (нет Rust, нет интернета, ошибка сборки). Собрать из своих исходников вместо скачивания: `RB_BUILD_LOCAL=1 ./run.sh`.

Сверить сборку с Chrome по готовым эталонам: `tools/accept/check.sh <имя> <папка сборки>`. Замер памяти против Chrome: `python3 tools/mem_diag/measure_tree.py`.

Проверка без окна, текстом: `layout/target/release/browser --test https://www.youtube.com/ wait:15000`. Вместо ленты анонимному посетителю YouTube показывает «Войти, Поиск, Главная, Shorts, Подписки» — это нормально.

## Что где лежит

| Папка | Что там |
|---|---|
| [`jspack/`](jspack) | свой JS-движок: перевод JS в сжатые команды, исполнитель `jsvm`, регулярные выражения, объекты браузера (`document`, DOM, события, `fetch`) — [схема](jspack/ARCHITECTURE.md) |
| [`layout/`](layout) | CSS, каскад, раскладка и рисование страницы; окно `browser` (`src/bin/browser/`) — [схема страницы](layout/ARCHITECTURE.md), [схема окна](layout/src/bin/ARCHITECTURE_WINDOW.md) |
| [`net/`](net) | сеть: HTTPS, куки, сжатие, повтор при обрыве, дисковый кэш неизменяемых файлов |
| [`tools/`](tools) | сбор покрытия кода YouTube в Chrome (для опытов) |
| [`archive/`](archive) | устаревшее: первый прототип без JS-движка и опыт со сжатием по участкам. Браузеру не нужно |

Как это связано: окно (`layout`) запускает процесс `jsvm --serve` из `jspack`, получает от него дерево страницы, строит раскладку и рисует; картинки, стили и шрифты качает через `net`.

## Тесты

```bash
cd layout && cargo build --release && bash tests/run_all.sh   # 29 микро-страниц отрисовки (числа из Chrome), ожидается «не прошло: 0»
cd jspack && cargo build --release && bash tests/run.sh      # сверка движка с Node.js (нужен node для --update)
cd net && cargo test                                         # сеть на локальном сервере
cd layout && cargo test --release --bin browser              # окно: протокол, адреса, перенос текста
```

## Что работает

| Часть | Состояние |
|---|---|
| Перевод JS в свои команды | весь код YouTube |
| Исполнение из сжатого вида | работает, сжатие замедляет на 0–4% |
| Язык JS | функции, классы, замыкания, генераторы и async, Promise, таймеры, JSON, Map/Set, двоичные массивы |
| Регулярные выражения | свой движок, совпадает с Node на 769 выражениях YouTube |
| Объекты браузера | `window`, `document`, DOM, события, `fetch`, IntersectionObserver, формы, `:hover` |
| Окно | живой YouTube из сети: поиск, результаты с превью, переход на видео, прокрутка, ввод текста, шрифт Roboto с кириллицей |
| Память вкладки YouTube | около 0,5 ГБ (было около 1,3 ГБ) |

Скорость исполнителя: цикл с арифметикой в 2,4 раза быстрее интерпретатора V8, остальное медленнее в 1,0–1,3 раза. JIT нет. Замеры подробно — в [CHANGELOG.md](CHANGELOG.md) и [jspack/ARCHITECTURE.md](jspack/ARCHITECTURE.md).

## Чего нет (честно)

- Воспроизведения видео: страница видео открывается, плеер пуст.
- Быстрого первого кадра: YouTube появляется за ≈3–10 с (разброс большой), повторная загрузка Википедии однажды заняла ≈40 с.
- Входа в аккаунт: анонимному посетителю лента не показывается.
- Эмодзи и значков-шрифтов: такие символы не рисуются.
- `eval`, `Intl`, `Proxy`, JIT-компилятора.
- Других систем: окно и шрифты проверены только на macOS (Apple Silicon).
- Сверка с Chrome на других сайтах только начата: 73 тестовые страницы (совпадают 32) и главная русской Википедии (колонки, обтекание и заголовки совпадают, колонки текста `column-count` пока нет). Плавность прокрутки и память на живых сайтах в окне не измерены.

## Лицензия

[Apache License 2.0](LICENSE.md): использовать, менять и распространять можно свободно, в том числе в коммерческих целях, с сохранением уведомлений об авторстве и с патентной лицензией от авторов. Версии до 0.1.0-alpha.4 включительно выпущены под PolyForm Noncommercial 1.0.0. Проект не связан с YouTube, Google, Chromium или V8.

---

## English

**rust-browser** is a research project: a browser engine written from scratch in Rust, without V8 or Blink.

**The idea.** A browser receives a site's real JS, HTML and CSS, translates the JS on the fly into its own compact stack-machine bytecode, compresses that bytecode with a grammar-based dictionary (Re-Pair), and **executes it directly from the compressed stream**, never decompressing it ahead of time. YouTube's real 86 page scripts (about 17 MB of source) are the benchmark.

**Version:** `0.1.0-alpha.5`, stage **alpha** (early research). Stages: alpha → beta (stable variants) → 1.0.0 (working browser); see [VERSIONING.md](VERSIONING.md) and [CHANGELOG.md](CHANGELOG.md).

**Status, December 2026:**
- All of YouTube's JS translates. The compressed form is 9.2 MB, against 16.9 MB of source text that V8 keeps alongside its own bytecode.
- Executing from the compressed form costs 0–4% speed.
- The interpreter is within 1.0–1.3× of V8's interpreter (`--jitless`) and faster on tight arithmetic loops. There is no JIT.
- Much of the language works: classes with private fields, spread, Promise, timers, typed arrays, and a custom regex engine that matches Node on all 769 of YouTube's regexes.
- 62 of the 86 YouTube scripts run to completion. The rest stop at browser objects (`document`, DOM), which are the next stage.
- An HTML/CSS layout prototype matches Chrome to 1 px on its test page.

Every correctness check is a line-by-line comparison with Node.js output.

**License:** [Apache License 2.0](LICENSE.md). Free to use, modify and distribute, including commercially, with attribution and a patent grant. Releases up to and including 0.1.0-alpha.4 were published under PolyForm Noncommercial 1.0.0. Not affiliated with YouTube, Google, Chromium or V8.
