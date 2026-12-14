# Заимствования из чужого кода

Здесь записано всё, что взято из чужих проектов (код целиком, куски кода или устройство, повторённое почти построчно).
Код под MPL (Nova) не копируем. Если пишем «по мотивам», значит, порядок шагов и названия сверены с источником, а текст набран заново.

| Что | Откуда | Лицензия | Где у нас |
|---|---|---|---|
| Порядок разрешения экспортов (ResolveExport с множеством посещённых пар, признак «неоднозначно» при export *), список имён экспорта (GetExportedNames) | Boa, `core/engine/src/module/source.rs` и `module/mod.rs`, https://github.com/boa-dev/boa | Unlicense OR MIT | `jspack/src/jsvm/modules.rs` (`mod_resolve_export`, `mod_exported`) |
| Порядок связывания (Link: откат состояния модулей при ошибке) и выполнения (InnerModuleEvaluation: индекс обхода, наименьший достижимый предок, стек, общий статус «ошибка» для всего стека) | Boa, `core/engine/src/module/source.rs`; ECMA-262 §16.2.1.5.3–16.2.1.5.4 | Unlicense OR MIT | `jspack/src/jsvm/modules.rs` (`mod_link`, `mod_eval_inner`, `mod_evaluate`) |
| Состав записи о модуле (запросы, косвенные экспорты, локальные экспорты, star-экспорты) | Boa, `core/engine/src/module/source.rs` (поля ModuleInfo / LoadedModule) | Unlicense OR MIT | `jspack/src/jsvm/modules.rs` (`ModRec`, `ModInfo`) |
| Тонкая строка: счётчик ссылок и длина в самой аллокации, указатель 8 Б (идея, код написан заново) | Boa, JsString (boa_engine/core/string), по мотивам | MIT | jspack/src/jsvm/thinstr.rs |
| Малые Map/Set без хэш-таблицы, перебор записей до порога (идея) | Boa, OrderedMap; Nova, memory-compact collections (только идея) | MIT / MPL-2.0 (код не копировался) | jspack/src/jsvm/collections.rs |
| Распаковка zlib для WOFF 1.0 (зависимость `miniz_oxide` 0.8, сам код не переписан) | https://github.com/Frommi/miniz_oxide, крейт miniz_oxide | MIT OR Zlib OR Apache-2.0 | `layout/Cargo.toml`, `layout/src/bin/browser/webfonts.rs` (`woff1_to_sfnt`) |
| Декодер WOFF2 (зависимость `wuff` 0.2.10: распаковка Brotli и восстановление таблиц glyf/loca; код не переписан, подтянуты `brotli-decompressor` 6.2.0, `alloc-no-stdlib` 3.0.0, `bytes`) | https://github.com/nicoburns/wuff, крейт wuff, https://crates.io/crates/wuff | MIT (wuff); BSD-3-Clause/MIT (brotli-decompressor); BSD-3-Clause (alloc-no-stdlib); MIT (bytes) | `layout/Cargo.toml`, `layout/src/bin/browser/webfonts.rs` (`woff2_to_sfnt`) |
| Тестовый файл `layout/src/bin/browser/testdata/roboto-subset.woff2` (Roboto Regular, только глифы «Abc», сжато в WOFF2 инструментом fonttools 4.69.1) | Roboto (Google), файл Roboto-Regular.ttf из установленного клиента Roblox Studio (в name-таблице: «Licensed under the Apache License, Version 2.0»); fonttools, https://github.com/fonttools/fonttools | Apache-2.0 (Roboto); MIT (fonttools) | `layout/src/bin/browser/webfonts.rs` (тесты woff2) |

Не перенесено намеренно: дефект Boa в `async_module_execution_fulfilled` (отказ вызывается с исходным модулем вместо текущего).
| Разбор таблиц шрифта, в том числе sbix с растровыми эмодзи Apple (зависимость `ttf-parser` 0.25) | https://github.com/harfbuzz/ttf-parser, крейт ttf-parser | MIT OR Apache-2.0 | `layout/Cargo.toml`, `layout/src/paint/emoji.rs` |
| Чтение системного файла шрифта через mmap без загрузки 180 МБ в память (зависимость `memmap2` 0.9) | https://github.com/RazrFalcon/memmap2-rs, крейт memmap2 | MIT OR Apache-2.0 | `layout/Cargo.toml`, `layout/src/paint/emoji.rs` |
| Формы арабских букв (изолированная, конечная, начальная, срединная) и лигатура лям-алеф: свободная таблица кодов Unicode, код набран заново | Unicode, Arabic Presentation Forms-B (U+FE70–U+FEFF), https://www.unicode.org/charts/PDF/UFE70.pdf | данные Unicode | `layout/src/layout/inline.rs` (`ARABIC`, `shape_run`) |
| Деление текста на графемные кластеры (эмодзи из нескольких символов: флаги, клавиши, оттенки кожи, ZWJ-последовательности) (зависимость `unicode-segmentation` 1.x, без зависимостей) | https://github.com/unicode-rs/unicode-segmentation, крейт unicode-segmentation | MIT OR Apache-2.0 | `layout/Cargo.toml`, `layout/src/paint/text.rs`, `layout/src/layout/mod.rs` |
