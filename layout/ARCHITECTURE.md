# layout: слой страницы

Крейт `layout` превращает дерево страницы (HTML) и стили в картинку: разбор → каскад CSS → раскладка → сцена → пиксели.
Окно (`src/bin/browser.rs`), `jspack/` и `net/` сюда не входят.

## Конвейер

```
html::parse ─▶ Vec<Node>             плоское дерево, индекс = номер узла
css::Sheet ──▶ правила с индексом по id/class/tag      (StyleCache держит её между кадрами)
style::with_pseudo ─▶ + узлы ::before/::after
style::compute_all ─▶ Vec<Style>    по одному на узел
layout::L::run ─▶ rects[узел], texts[]   (блок, строки, float, flex, grid, абсолют, ellipsis)
paint::build_with ─▶ Scene          коробки, куски текста, зоны попадания, слои
paint::Canvas ─▶ пиксели            скругления, тени, трансформации, текст, картинки, svg
```

## Модули

| Модуль | Что делает |
|---|---|
| `html` | токенайзер и построитель дерева, сущности, `Node` |
| `css/` | `selector` (разбор и сопоставление; `:hover` → `[data-hover]`, `:focus` → `[data-focus]`), `sheet` (правила, индекс), `media` (@media), `matching` |
| `style/` | `values` (длины, calc, цвета), `shorthands`, `cascade` (порядок, var(), inherit), `compute` (строки → `Style`: группы text_props, layout_props, paint_props), `grid`, `shadow` (внешние и inset), `gradient` (linear-gradient), `xform` (матрицы), `pseudo`, `hints`, `vars` |
| `layout/` | `mod` (`L`, запуск), `sizing`, `block` (поток, схлопывание полей, float), `inline`, `flex`, `grid`, `abs` (absolute/fixed/sticky), `ellipsis` |
| `paint/` | `scene` (раскладка → список коробок и текстов; `build`, `build_cached`, `build_with`), `raster` (Canvas: скругления, рамки по сторонам, трансформации), `cover` (покрытие скруглённой коробки и смешивание), `shadow`, `gradient`, `controls` (флажок, радио, стрелка select), `decor` (text-decoration, маркеры списков), `formtext` (текст в input/select), `text` (кэш глифов), `image` (`data:`, `file:`, относительные адреса, размеры) |
| `svg` | значки: разбор path, закраска покрытием |
| `check` | автопроверка: `.expect`-файлы по числам |

## Что умеет (проверено числами на микро-страницах)

grid (auto-fill/fit, fr, span, auto-размещение), `::before`/`::after`, `box-shadow` (внешняя, размытие по гауссу), `data:` и относительные картинки, схлопывание полей, `text-overflow: ellipsis`, `position: sticky/fixed/absolute`, `transform` (translate, scale, rotate, matrix, origin), селекторы (атрибуты, комбинаторы, `:not`, `:nth-*`, `:hover`, `:focus`), flex, формы и кнопки, скругления, рамки, цвет рамки по сторонам, `linear-gradient`, `inset`-тени, `text-decoration` (подчёркивание, надчёркивание, зачёркивание), маркеры списков (disc, circle, square, decimal, alpha, roman), синие подчёркнутые ссылки, `word-break`/`overflow-wrap`, флажки, радиокнопки и `select`.

Не сделано: радиальные и повторяющиеся градиенты, `border-style` dashed/dotted, курсив, `text-transform`, `letter-spacing`, `list-style-position: inside`, размытые тени со скруглением, поворот текста, поворот текста, именованные линии и области grid, `grid-auto-flow: column/dense`, таблицы с `border-spacing`.

## Слой страницы отдельно от JS и окна

Вход слоя: `Page { dom, list, url }` + размер окна + шрифты → `Scene`, дальше `Canvas` → пиксели. JS и окно не нужны:

```rust
let page = Page { dom: html::parse(html), list: vec![], url };
let scene = paint::build(&page, &fonts, vw, vh, 1.0);          // разовая сборка
let scene = paint::build_cached(&page, &fonts, vw, vh, 1.0, &mut cache); // в цикле кадров
```

**Стили готовятся отдельно от сцены.** `StyleCache::get` разбирает CSS только когда изменился хэш текстов `<style>`, адресов, размеров и дат css-файлов или размер окна (от него зависит `@media`). Остальное в кадре (каскад, раскладка, рисование) от CSS-разбора не зависит. Окно должно держать один `StyleCache` на страницу и звать `build_cached` вместо `build`.

**`:hover` переведён в слой страницы.** Селекторы `:hover` и `:focus` читаются как `[data-hover]` и `[data-focus]`; оболочке остаётся только ставить эти атрибуты на элемент и его предков (перевод CSS-текста в `css_fetch.rs::hover_shim` больше не нужен).

`Item` и `Txt` реализуют `Clone`.

### Что ещё привязывает слой к окружению (препятствия)

1. `lib::load` читает отчёт jsvm как JSON (`serde_json`) и файлы css с диска. Для чистого входа «HTML+CSS → сцена» нужна функция без файлов; сейчас её роль играет ручная сборка `Page` (так делают тесты).
2. `paint::image::load_img` вызывает `net::get` для http-картинок: слой зависит от крейта `net` (правка `Cargo.toml` не в моей зоне). `data:` и `file:` грузятся локально.
3. Шрифты: пути `/System/Library/Fonts/Supplemental/Arial*.ttf` прописаны в `layout::Fonts::load`, `main.rs`, `check.rs`; работает только на macOS.
4. В крейте лежат три бинарника (`yt-layout`, `yt-view`, `browser`) и зависимости `winit`, `softbuffer`. Чистое разделение — вынести слой в отдельный крейт без этих зависимостей; это правка `Cargo.toml`, не моя зона.

## Автопроверка

`tests/run_all.sh` — одна команда: прогоняет каждую страницу из `tests/pages/*.html`, у которой есть `.expect`, и пишет прошло/не прошло. Директивы `.expect`: `box`, `px`, `lum`, `fill`, `count`, `ink`, `lines`, `text`. Страница считается без окна: `yt-layout --check <страница> [--viewport WxH] [--verbose]`.

Состав на конец работы: 21 страница, 0 не прошло (bordercolor, controls, deco, gradient, inset, lines — новые, ожидания посчитаны по спецификации и метрикам Arial, с Chrome не сверены; border, button, flex, form, grid 36, hover 5, image 9, margins 17, position 16, pseudo 14, radius 17, selectors, shadow 13, text 16, transform 11). Ожидания написаны по определениям CSS, не подогнаны под вывод движка.

`tests/check.sh` сверяет числа сцены (коробки, буквы, не белые точки по полосам, сумма пикселей) со снимками `tests/expected/{a,b,youtube}.txt`; `--update` принимает новое. Каталог со снимком YouTube задаётся переменной `SNAPS`.

Юнит-тест `StyleCache`: `cargo test --lib style_cache`.

## Оставшиеся проблемы кода

- `paint::build_with` (около 190 строк) остаётся длинным: главный цикл по узлам стоит разбить на слои/обрезку и сбор коробок. `compute`, `flex` и текст форм уже разбиты на именованные шаги; `flex()` всё ещё около 300 строк (замер элементов, поперечные размеры, расстановка).
- Свойства живут как `HashMap<String,String>` между каскадом и `compute`: значения разбираются дважды; остаток каскада на YouTube (около 22 мс при свободной машине) уходит на эти строки.
- Раскладка кэширует замеры по ключу из пяти чисел с булевым «режимом замера» на всю структуру.

## Скорость (YouTube, `BOX_DBG=1 browser --test https://www.youtube.com/ wait:15000`)

Машина при замерах была занята другими процессами (load average 19–38), поэтому цифры шумные; берётся лучший из прогонов.

| Этап | До | После |
|---|---|---|
| каскад (`compute_all`) | 88–105 мс | 20–31 мс |
| сцена целиком | 93–127 мс | 34–41 мс |
| раскладка (строка `раскладка N мс`, всё от начала) | 199–243 мс | 122–158 мс |

Ускорение дал фильтр Блума по предкам в сопоставлении селекторов (`css/bloom.rs`): большинство правил отбрасывается по предкам без обхода. Снимки до и после совпадают.
