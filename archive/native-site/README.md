# native-site (архив)

Прототип первого этапа: `build.rs` разбирает `site/index.html` и `site/style.css` при сборке, программа в `src/` раскладывает и рисует готовое дерево. Шрифт Arial берётся из системы macOS.

- Запуск: `cargo run --release` в этой папке.
- Сверка с Chrome при ширине 900 (нужны Node и Chrome): `cargo build --release && node tools/compare.mjs 900`.

Текущий браузер этот код не использует.
