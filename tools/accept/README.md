# tools/accept: измерители отрисовки

## chrome_ref.mjs: эталон Chrome

Снимает страницу headless Chrome и пишет JSON (тот же вид, что у `--report-json` нашего браузера) и PNG.
Без зависимостей, нужен Node 22 или новее. Основа: `tools/yt_coverage.mjs`.

```
node tools/accept/chrome_ref.mjs layout/tests/pages/flex.html https://example.org/ --out out/ref
node tools/accept/chrome_ref.mjs --compare out/ref_run1 out/ref_run2     # шум стенда: Chrome против Chrome
```

Опции: `--viewport 1280x800`, `--dpr 1`, `--selectors 'a;;img;;.card > p'` (список через `;;`), `--full-page`
(PNG всей страницы), `--flagset A|B`, `--chrome <путь>` (иначе `CHROME_BIN`, затем стандартные места),
`--max-wait 15000`, `--net-quiet 1000`, `--dom-quiet 500`, `--no-sandbox` (на Linux в CI и под root включается сам).

### Что не трогаем

- Chrome владельца и его вкладки: запускается отдельный процесс с временным профилем (`/tmp/chrome-ref-*`),
  порт отладки выбирает сам Chrome (`--remote-debugging-port=0`, порт читается из `DevToolsActivePort` профиля).
  Открывается только своя вкладка, при выходе убивается только свой процесс, профиль стирается.
- Окон на экране нет (`--headless=new`).

### Единые условия показа

Окно `--viewport`, `--dpr` (и `--force-device-scale-factor`), светлая тема и `prefers-reduced-motion: reduce`
через `Emulation.setEmulatedMedia`, скрытые полосы прокрутки (`--hide-scrollbars` и `Emulation.setScrollbarsHidden`),
`--font-render-hinting=none`, `--force-color-profile=srgb`, кэш выключен.

### Правило «страница готова»

Событие load было, сеть тиха не меньше 1 с (нет запросов в полёте; WebSocket/EventSource/Ping не считаются),
DOM не менялся не меньше 500 мс (MutationObserver ставится до скриптов страницы), максимум 15 с.
Если вышли по времени, в `meta.ready.reason` стоит `timeout` (иначе `ok`). Локальная страница поэтому
снимается примерно за 1 с.

### Поля JSON

| Поле | Что |
|---|---|
| `meta` | `chrome_version` (например `Chrome/158.0.8127.36`), `user_agent`, `flagset`, `viewport`, `dpr`, `color_scheme`, `full_page`, `platform`, `ready{reason, waited_ms, ...}` |
| `url_final`, `title` | `location.href` и `document.title` после загрузки |
| `nodes` | все узлы: `#document` + элементы + все текстовые узлы (комментарии не считаются, как в дереве нашего движка); отдельно `nodes_elements`, `nodes_text` |
| `doc_h`, `doc_w` | `documentElement.scrollHeight/scrollWidth` (целые; не меньше размера окна) |
| `selectors` | для каждого селектора `{count, rects}`: число совпадений и до 50 прямоугольников `{tag, x, y, w, h}` в css-px от начала документа (округление до 0,01) |
| `text_first_viewport` | текст видимых в первом окне текстовых узлов в порядке DOM, пробелы схлопнуты, через пробел |
| `text_rects` | по каждому непустому текстовому узлу (кроме script/style/head/…) `{text, rects[]}`: прямоугольники строк из `Range.getClientRects()` в css-px от начала документа; до 20000 узлов, иначе `text_rects_truncated: true` |
| `js_errors` | необработанные исключения и отклонённые promise: `{text, url, line}` |
| `net` | `{requests, failed, bytes}` (передано по сети) |
| `load_ms` | конец события load от начала навигации |
| `png` | `{file, width_px, height_px, sha256}`; размер в пикселях устройства (`css * dpr`) |

Селекторы по умолчанию: `a`, `img`, `h1..h6`, `p`, `li`, `button`, `input`, `div`.

Чего пока нет (поля нашего отчёта, которых Chrome-сторона не даёт без доработки): `first_frame_ms`, `ink_bands`, `img`,
`peak_rss_total`. Они добавятся после того, как 4A зафиксирует их формат.

### Шум стенда

Правило ворот этапа 4: Chrome против Chrome (два прогона, разные флаги). `--flagset A` и `B` (B добавляет
`--disable-gpu --disable-lcd-text --disable-renderer-backgrounding`) снимаются двумя запусками; `--compare A B`
проверяет `doc_h`, `doc_w`, `nodes`, число и позиции прямоугольников селекторов и текста (допуск 1 px),
текст первого окна, и печатает, совпал ли PNG побайтно (PNG между наборами флагов может отличаться, это нормально
и считается пиксельной метрикой, а не здесь). Код возврата 1, если хоть одна страница вне допуска.

### Не класть в git и в логи CI

Репозиторий публичный: JSON и PNG чужих сайтов хранить только локально. В git можно класть эталоны наших
страниц (`layout/tests/pages`).
