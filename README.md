<div align="center">

# rust-browser

**Исследование: браузерный движок на Rust, который держит код сайта сжатым и выполняет его прямо из сжатого вида**

*A research browser engine in Rust that keeps a site's code compressed and executes it directly from the compressed form*

[![version](https://img.shields.io/badge/версия-0.1.0--alpha.2-red)](CHANGELOG.md)
![stage](https://img.shields.io/badge/этап-alpha_·_зарождение-red)
![status](https://img.shields.io/badge/статус-исследование-blue)
![lang](https://img.shields.io/badge/Rust-без_V8,_без_Blink-orange)
[![license](https://img.shields.io/badge/лицензия-PolyForm_Noncommercial-lightgrey)](LICENSE.md)

[Зачем](#зачем) · [Что уже работает](#что-уже-работает) · [Замеры](#замеры) · [Как устроено](#как-устроено) · [Запуск](#запуск) · [Версии](#версии) · [Лицензия](#лицензия) · [English](#english)

</div>

---

## Зачем

Вкладка современного сайта весит в памяти в 20–100 раз больше, чем было скачано. Большая часть веса — распакованное содержимое: JS, превращённый в байткод и машинный код, дерево страницы со стилями, пиксели картинок.

Здесь проверяется другой подход:

1. Браузер получает **настоящий** JS, HTML и CSS сайта, тот же, что получает Chrome.
2. **На лету**, без подготовки на сервере, переводит JS в собственные компактные команды.
3. Сжимает эти команды словарём и **исполняет их прямо из сжатого потока**, ничего не распаковывая заранее.
4. Что уже выполнилось и больше не нужно, ужимается обратно.

Эталон для испытаний — YouTube: его реальные 86 скриптов, около 17 МБ текста.

> Это исследовательский проект, а не готовый браузер. Каждый шаг записан как «опыт»: что сделано, как проверено, сколько получилось, в том числе то, что не получилось.

## Что уже работает

| Часть | Состояние |
|---|---|
| Перевод JS в свои команды | весь код YouTube, 100% конструкций |
| Исполнение прямо из сжатого | работает, сжатие замедляет на 0–4% |
| Язык JS | функции, замыкания, прототипы, геттеры и сеттеры, классы (`#приватное`, `static`, `super`), разворот `...`, Promise, таймеры, двоичные массивы, JSON, Map и Set, ошибки |
| Регулярные выражения | свой движок: все 769 выражений YouTube, на 48.5 тыс. сопоставлений совпадает с Node |
| Скрипты YouTube | страница видео: все скрипты исполняются без ошибок, страница строит 4115 элементов |
| Раскладка HTML и CSS | на своей тестовой странице совпадает с Chrome до 1 px на ширинах 320–1920 |
| Объекты браузера (`document`, DOM, события, `fetch`, IntersectionObserver) | работают на живом YouTube из сети |
| Окно браузера | открывает живой YouTube: поиск, результаты с превью, переход на видео, прокрутка, нажатия, ввод текста, шрифт Roboto с кириллицей |
| Отрисовка страницы YouTube | своя раскладка и рисование за ~0.17 с; шапка совпадает с Chrome до пикселя, 11 из 23 сверяемых блоков совпадают точно (16 из 23 при тех же настройках эксперимента, что пришли в Chrome) |
| `eval`, `Intl`, `Proxy` | ещё нет |

Каждая проверка правильности — построчная сверка вывода с Node.js на тех же программах.

## Замеры

Все цифры сняты на одном Mac (Apple Silicon) в декабре 2026. Время — лучшее из нескольких прогонов.

**Размер кода YouTube в памяти**

| Форма | МБ |
|---|---|
| исходный текст, который V8 держит целиком (байткод V8 идёт сверху) | 16.9 |
| свои команды без сжатия | 10.3 |
| **свои команды, сжатые и исполняемые напрямую** (они заменяют и текст, и байткод) | **9.2** |

**Скорость исполнителя, мс** (меньше — лучше)

| Тест | V8 с JIT | V8, только интерпретатор | этот движок, из сжатого |
|---|---|---|---|
| рекурсия (fib) | 3.0 | 9.4 | 12 |
| цикл с арифметикой | 138 | 219 | **91** |
| решето | 13.5 | 90 | 118 |
| объекты | 25.7 | 50.2 | 62 |
| регулярные выражения | ≈29 | ≈43 | 46 |

Собственного JIT нет, поэтому сравнивать честно с интерпретатором V8. Против него цикл в 2.4 раза быстрее, остальное медленнее в 1.0–1.3 раза.

**Перевод на лету:** вся страница YouTube переводится в сжатые команды примерно за 6 секунд в прототипе. Почти всё это время уходит на промежуточный JSON, прямой путь ещё не написан.

## Как устроено

```
JS сайта ──► разбор (oxc) ──► свои команды стековой машины ──► сжатие словарём (Re-Pair)
                                                                       │
                                     исполнитель на Rust ◄─────────────┘
                                     читает сжатый поток напрямую
```

- **Команды.** Имена заранее заменены номерами ячеек, ветвления и циклы стали переходами. Частые цепочки склеены в одну команду.
- **Сжатие.** Частые пары команд заменяются одним правилом, рекурсивно. Склейка не пересекает начало функции и метки переходов, поэтому переход — это просто поставить курсор, ничего не разворачивая.
- **Исполнитель.** Стековая машина, вершина стека держится в регистре, ячейки простых функций лежат на общем стеке без выделения памяти.

| Папка | Что там |
|---|---|
| [`jspack/`](jspack) | переводчик JS в сжатые команды, исполнитель `jsvm`, свой движок регулярных выражений, встроенные объекты JS |
| [`codepack/`](codepack) | опыты с хранением кода сжатым по участкам (zstd со словарём) |
| [`src/`](src), [`build.rs`](build.rs), [`site/`](site) | раскладка и отрисовка HTML и CSS на Rust, тестовая страница |
| [`layout/`](layout) | раскладка и отрисовка страницы YouTube из живого DOM движка: CSS, каскад, блоки, строки, flex, окно |
| [`tools/`](tools) | сверка раскладки с Chrome, сбор покрытия кода YouTube |

## Запуск

Нужен Rust (stable).

**Бета-окно:** двойной щелчок по `Открыть сайт.command` (macOS). Он собирает движок и окно и открывает YouTube. Другой адрес можно передать первым аргументом:

```bash
./"Открыть сайт.command" https://example.com/
```

```bash
# тестовая страница, нарисованная своим движком
cargo run --release

# сверка раскладки с Chrome при ширине 900 (нужны Node и Chrome)
cargo build --release && node tools/compare.mjs 900

# исполнитель JS
cd jspack && cargo build --release
./target/release/jsvm program.js

# страница YouTube: прогон скриптов, затем раскладка и окно
./target/release/jsvm --load <папка страницы> --viewport 1633x865 --report rep.json
cd ../layout && cargo build --release
./target/release/yt-layout --report rep.json --css <папка css> --viewport 1633x865 --compare chrome_rects.json
./target/release/yt-view --report rep.json --css <папка css>
```

Кода YouTube в репозитории нет. Скрипт [`tools/yt_coverage.mjs`](tools/yt_coverage.mjs) скачивает его себе локально для опытов.

## Чего нет (честно)

- Воспроизведения видео: страница видео открывается, но плеер пуст.
- Быстрого первого кадра: YouTube появляется за 15–20 с.
- Эмодзи и значков-шрифтов: такие символы не рисуются.
- JIT-компилятора.
- `eval`, `Intl`, `Proxy`.

## Версии

Сейчас этап **alpha (зарождение)**, версия `0.1.0-alpha.2`.

`alpha` (идёт исследование, меняется всё) → `beta` (устойчивые варианты, основное не ломается) → `1.0.0` (рабочий браузер).

Условия перехода между этапами описаны в [VERSIONING.md](VERSIONING.md), что изменилось в каждой версии — в [CHANGELOG.md](CHANGELOG.md).

## Лицензия

[PolyForm Noncommercial 1.0.0](LICENSE.md): изучать, запускать, менять и делиться можно свободно для **некоммерческих** целей (личные опыты, учёба, исследования, некоммерческие организации). Коммерческое использование запрещено без отдельного разрешения автора.

Проект не связан с YouTube, Google, Chromium или V8. Названия использованы только для описания опытов.

---

## English

**rust-browser** is a research project: a browser engine written from scratch in Rust, without V8 or Blink.

**The idea.** A browser receives a site's real JS, HTML and CSS, translates the JS on the fly into its own compact stack-machine bytecode, compresses that bytecode with a grammar-based dictionary (Re-Pair), and **executes it directly from the compressed stream**, never decompressing it ahead of time. YouTube's real 86 page scripts (about 17 MB of source) are the benchmark.

**Version:** `0.1.0-alpha.2`, stage **alpha** (early research). Stages: alpha → beta (stable variants) → 1.0.0 (working browser); see [VERSIONING.md](VERSIONING.md) and [CHANGELOG.md](CHANGELOG.md).

**Status, December 2026:**
- All of YouTube's JS translates. The compressed form is 9.2 MB, against 16.9 MB of source text that V8 keeps alongside its own bytecode.
- Executing from the compressed form costs 0–4% speed.
- The interpreter is within 1.0–1.3× of V8's interpreter (`--jitless`) and faster on tight arithmetic loops. There is no JIT.
- Much of the language works: classes with private fields, spread, Promise, timers, typed arrays, and a custom regex engine that matches Node on all 769 of YouTube's regexes.
- 62 of the 86 YouTube scripts run to completion. The rest stop at browser objects (`document`, DOM), which are the next stage.
- An HTML/CSS layout prototype matches Chrome to 1 px on its test page.

Every correctness check is a line-by-line comparison with Node.js output.

**License:** [PolyForm Noncommercial 1.0.0](LICENSE.md). Free for personal, research, educational and other non-commercial use. Commercial use requires separate permission. Not affiliated with YouTube, Google, Chromium or V8.
