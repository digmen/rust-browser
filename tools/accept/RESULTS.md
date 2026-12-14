# Первая настоящая таблица против Chrome (этап 5, рой №6)

Снято 14.12.2026 прогоном `tools/accept/run_corpus.sh` на готовой сборке ветки `swarm/merge5` (на macOS, `merge5-art`; в этой сборке нет режима `NET_MODE`, поэтому сеть здесь не воспроизводилась, см. «Не проверено»).
Эталон: Chrome/158.0.8127.36, headless, Node 22. Системная тема на этой машине тёмная, светлую задаёт сам стенд (см. ниже).
Пороги: `tools/accept/thresholds.toml`, ярус `fixture` (у example.com ярус `tier1`), мы их не подгоняли.
Страницы: 3 своих образца (`tools/accept/samples/`, окно 1280x800) и 59 страниц L1 из `tests/px/L1` (окно 800x600, dpr 1) плюс `b_dpr2_mixed` (800x600, dpr 2). Всего 63.
Страницы живых сайтов в репозиторий не кладём (он публичный): про example.com ниже только числа.

## 1. Итог в двух строках

- Весь прогон: ИТОГ PASS у 20 страниц из 63 (3 образца: 0 из 3; L1: 20 из 59; dpr 2: 0 из 1).
- Шум стенда (Chrome против Chrome): геометрия совпадает точно на всех 63 страницах, пиксели в допуске ворот этапа 4 на 56 из 63 страниц; на 7 страницах с кривыми и поворотами шум M1 выше 0.05 % (максимум 0.557 %). Подробно в разделе 3.

## 2. Таблица «страница | M1 % | M2 % | rect % | ИТОГ»

M1: доля пикселей, у которых канал отличается больше чем на 16. M2: доля строк текста, совпавших с Chrome по словам. rect: доля прямоугольников элементов в допуске по IoU.
«Что не прошло» перечисляет ворота из `thresholds.toml`, которые стали красными.

| страница | окно | M1 % | M2 % | rect % | ИТОГ | что не прошло |
|---|---|---|---|---|---|---|
| sample_article | 1280x800@1 | 3.93 | 92.12 | 76.19 | FAIL | iou_ok, jaccard, m2_lines, m2_count, m1, m3, de95 |
| sample_cards | 1280x800@1 | 1.46 | 94.87 | 100 | FAIL | m2_lines, m1, m3 |
| sample_form_table | 1280x800@1 | 4.42 | 7.89 | 25 | FAIL | iou_ok, jaccard, m2_lines, m2_count, m1, m3, de95 |
| a_box_margin_collapse | 800x600@1 | 0.03 | 100 | 90 | FAIL | iou_ok |
| a_box_sizing | 800x600@1 | 0.44 | 100 | 100 | PASS | — |
| a_flex_align | 800x600@1 | 0.08 | 100 | 100 | PASS | — |
| a_flex_column | 800x600@1 | 0.03 | 100 | 100 | PASS | — |
| a_flex_direction_reverse | 800x600@1 | 0.03 | 100 | 100 | PASS | — |
| a_flex_gap | 800x600@1 | 0.04 | 100 | 100 | PASS | — |
| a_flex_grow | 800x600@1 | 0.02 | 100 | 100 | PASS | — |
| a_flex_justify | 800x600@1 | 0.10 | 100 | 100 | PASS | — |
| a_flex_row | 800x600@1 | 0.02 | 100 | 100 | PASS | — |
| a_flex_shrink | 800x600@1 | 0.03 | 100 | 100 | PASS | — |
| a_flex_wrap | 800x600@1 | 9.94 | 50 | 64.29 | FAIL | iou_ok, m2_lines, m1, m3, de95 |
| a_float_clear | 800x600@1 | 16.21 | 0 | 44.44 | FAIL | iou_ok, m2_lines, m1, m3, de95 |
| a_float_wrap | 800x600@1 | 5.16 | 61.54 | 80 | FAIL | iou_ok, m2_lines, m1, m3, de95 |
| a_grid_areas | 800x600@1 | 0.02 | 100 | 100 | PASS | — |
| a_grid_auto_fill | 800x600@1 | 0.19 | 100 | 100 | PASS | — |
| a_grid_columns | 800x600@1 | 0.09 | 100 | 100 | PASS | — |
| a_grid_gap_span | 800x600@1 | 0.21 | 100 | 100 | PASS | — |
| a_grid_rows_fr | 800x600@1 | 0.03 | 100 | 100 | PASS | — |
| a_inline_block_baseline | 800x600@1 | 13.20 | 0 | 20 | FAIL | iou_ok, m2_lines, ink, m1, m3, de95 |
| a_min_max_width | 800x600@1 | 0.03 | 100 | 100 | PASS | — |
| a_overflow | 800x600@1 | 0.45 | 100 | 100 | FAIL | m3, de95 |
| a_percent_sizes | 800x600@1 | 0.02 | 100 | 100 | PASS | — |
| a_pos_absolute | 800x600@1 | 0.02 | 100 | 100 | PASS | — |
| a_pos_fixed | 800x600@1 | 0.02 | 100 | 100 | PASS | — |
| a_pos_relative | 800x600@1 | 0.37 | 100 | 100 | FAIL | jaccard, m2_count, de95 |
| a_pos_sticky | 800x600@1 | 5.06 | 0 | 77.78 | FAIL | doc_h, iou_ok, m2_lines, m1, m3, de95 |
| a_table_border_collapse | 800x600@1 | 2.28 | 0 | 27.27 | FAIL | iou_ok, m2_lines, m1, m3, de95 |
| a_table_colspan | 800x600@1 | 0.35 | 0 | 100 | FAIL | m2_lines |
| a_table_widths | 800x600@1 | 5.87 | 0 | 50 | FAIL | iou_ok, m2_lines, m1, m3, de95 |
| a_vertical_align | 800x600@1 | 1.35 | 8.33 | 57.14 | FAIL | iou_ok, m2_lines, m1, m3, de95 |
| b_bg_repeat | 800x600@1 | 20.48 | 100 | 100 | FAIL | ink, tiles_nonbg, m1, m3, de95 |
| b_bg_size_position | 800x600@1 | 4.76 | 100 | 100 | FAIL | m1, m3, de95 |
| b_border_radius | 800x600@1 | 0.40 | 100 | 100 | FAIL | m3, de95 |
| b_box_shadow | 800x600@1 | 0.81 | 100 | 100 | FAIL | m1, m3, de95 |
| b_clip_path | 800x600@1 | 14.84 | 100 | 100 | FAIL | ink_hi, tiles_nonbg_hi, m1, m3, de95 |
| b_cyrillic | 800x600@1 | 3.54 | 12.90 | 100 | FAIL | m2_lines, m1, m3, de95 |
| b_filter | 800x600@1 | 17.58 | 100 | 100 | FAIL | m1, m3, de95 |
| b_font_size | 800x600@1 | 2.35 | 81.82 | 100 | FAIL | m2_lines, m1, m3, de95 |
| b_font_weight | 800x600@1 | 6.10 | 6.06 | 100 | FAIL | m2_lines, m1, m3, de95 |
| b_img_data_png | 800x600@1 | 0.79 | 100 | 100 | FAIL | m1, de95 |
| b_letter_spacing | 800x600@1 | 1.76 | 22.22 | 100 | FAIL | m2_lines, m1, m3, de95 |
| b_line_height | 800x600@1 | 3.68 | 100 | 100 | FAIL | m1, m3, de95 |
| b_line_wrap | 800x600@1 | 4.26 | 100 | 100 | FAIL | m1, m3, de95 |
| b_linear_gradient | 800x600@1 | 0 | 100 | 100 | PASS | — |
| b_opacity | 800x600@1 | 1.75 | 100 | 100 | FAIL | m1, m3, de95 |
| b_outline | 800x600@1 | 2.32 | 100 | 100 | FAIL | m1, m3, de95 |
| b_overflow_radius | 800x600@1 | 1.02 | 100 | 100 | FAIL | m1, m3, de95 |
| b_radial_gradient | 800x600@1 | 28.96 | 100 | 100 | FAIL | m1, m3, de95 |
| b_svg_path | 800x600@1 | 2.60 | 100 | 100 | FAIL | m1, m3, de95 |
| b_svg_shapes | 800x600@1 | 2.38 | 100 | 100 | FAIL | m1, m3, de95 |
| b_svg_text | 800x600@1 | 1.89 | 0 | 100 | FAIL | jaccard, m2_lines, m2_count, m1, m3, de95 |
| b_text_align | 800x600@1 | 9.84 | 23.33 | 100 | FAIL | m2_lines, m1, m3, de95 |
| b_text_decoration | 800x600@1 | 4.48 | 22.73 | 100 | FAIL | m2_lines, m1, m3, de95 |
| b_text_overflow | 800x600@1 | 0.61 | 4 | 100 | FAIL | jaccard, m2_lines, m2_count, m1 |
| b_text_transform | 800x600@1 | 2.61 | 33.33 | 100 | FAIL | m2_lines, m1, m3, de95 |
| b_transform | 800x600@1 | 0.93 | 42.86 | 100 | FAIL | m2_lines, m1, m3, de95 |
| b_white_space | 800x600@1 | 5.28 | 22.41 | 66.67 | FAIL | iou_ok, m2_lines, m2_count, m1, m3, de95 |
| b_word_break | 800x600@1 | 4.74 | 8.33 | 40 | FAIL | iou_ok, jaccard, m2_lines, m2_count, m1, m3, de95 |
| b_z_index | 800x600@1 | 0.18 | 100 | 100 | PASS | — |
| b_dpr2_mixed | 800x600@2 | 0.49 | 100 | 100 | FAIL | m3, de95 |

Живой сайт (сеть, один раз, на этой же сборке):

| страница | окно | M1 % | M2 % | rect % | ИТОГ | что не прошло |
|---|---|---|---|---|---|---|
| example.com | 1280x800@1 | 99.20 | 11.28 | 42.86 | FAIL | iou_ok, jaccard |

example.com: высота документа 800 у нас и 801 у Chrome, слов первого окна совпало 0.72, M3 0 %, ΔE95 16.12. Из пикселей видно только одно: цвет фона в левом верхнем углу у Chrome 238 (серый), у нас 255 (белый). Почему так, не разбирал: не проверено. Шум Chrome против Chrome на этой странице M1 0.007 %.

## 3. Шум стенда: Chrome против Chrome

Это два снимка одной страницы разными наборами флагов Chrome: A (обычный) и B (без GPU, без LCD-сглаживания текста, без фоновой экономии).
Ворота этапа 4: M1 < 0.05 %, M2 = 100 %, прямоугольники в пределах 1 px.

Вывод: шум стенда: Chrome против Chrome. Геометрия (прямоугольники, строки текста, высота документа) совпадает точно на всех 63 страницах: разница 0 px. Пиксельный шум: 0 на 50 страницах из 59 L1 (в таблице «0»), до 0.016 % на образцах, 0.029 % на dpr 2. Выше ворот 0.05 % он только на 7 страницах L1, и все они про сглаживание кривых и поворотов: b_svg_path 0.557 %, b_clip_path 0.185 %, b_svg_shapes 0.175 %, b_overflow_radius 0.161 %, b_border_radius 0.134 %, b_outline 0.075 %, b_transform 0.063 %. Текстовые страницы шума не дают совсем.

Что это значит для ворот: сравнение наших M1 с порогом 0.5 % на страницах с кривыми (SVG, скругления, поворот) честно только условно: сам Chrome на b_svg_path против себя набирает 0.557 %, то есть выше нашего порога. Порог мы не меняли (правило: под результат не подгонять). Для таких страниц нужен либо один набор флагов с обеих сторон, либо другая метрика; решение за владельцем.

| страница | M1 % | M2 % | rect % | ИТОГ |
|---|---|---|---|---|
| sample_article | 0.001 | 100 | 100 | PASS |
| sample_cards | 0.004 | 100 | 100 | PASS |
| sample_form_table | 0.016 | 100 | 100 | PASS |
| a_box_margin_collapse | 0 | 100 | 100 | PASS |
| a_box_sizing | 0 | 100 | 100 | PASS |
| a_flex_align | 0 | 100 | 100 | PASS |
| a_flex_column | 0 | 100 | 100 | PASS |
| a_flex_direction_reverse | 0 | 100 | 100 | PASS |
| a_flex_gap | 0 | 100 | 100 | PASS |
| a_flex_grow | 0 | 100 | 100 | PASS |
| a_flex_justify | 0 | 100 | 100 | PASS |
| a_flex_row | 0 | 100 | 100 | PASS |
| a_flex_shrink | 0 | 100 | 100 | PASS |
| a_flex_wrap | 0 | 100 | 100 | PASS |
| a_float_clear | 0 | 100 | 100 | PASS |
| a_float_wrap | 0 | 100 | 100 | PASS |
| a_grid_areas | 0 | 100 | 100 | PASS |
| a_grid_auto_fill | 0 | 100 | 100 | PASS |
| a_grid_columns | 0 | 100 | 100 | PASS |
| a_grid_gap_span | 0 | 100 | 100 | PASS |
| a_grid_rows_fr | 0 | 100 | 100 | PASS |
| a_inline_block_baseline | 0 | 100 | 100 | PASS |
| a_min_max_width | 0 | 100 | 100 | PASS |
| a_overflow | 0 | 100 | 100 | PASS |
| a_percent_sizes | 0 | 100 | 100 | PASS |
| a_pos_absolute | 0 | 100 | 100 | PASS |
| a_pos_fixed | 0 | 100 | 100 | PASS |
| a_pos_relative | 0 | 100 | 100 | PASS |
| a_pos_sticky | 0 | 100 | 100 | PASS |
| a_table_border_collapse | 0 | 100 | 100 | PASS |
| a_table_colspan | 0 | 100 | 100 | PASS |
| a_table_widths | 0 | 100 | 100 | PASS |
| a_vertical_align | 0 | 100 | 100 | PASS |
| b_bg_repeat | 0 | 100 | 100 | PASS |
| b_bg_size_position | 0 | 100 | 100 | PASS |
| b_border_radius | 0.134 | 100 | 100 | FAIL |
| b_box_shadow | 0.010 | 100 | 100 | PASS |
| b_clip_path | 0.185 | 100 | 100 | FAIL |
| b_cyrillic | 0 | 100 | 100 | PASS |
| b_filter | 0 | 100 | 100 | PASS |
| b_font_size | 0 | 100 | 100 | PASS |
| b_font_weight | 0 | 100 | 100 | PASS |
| b_img_data_png | 0.012 | 100 | 100 | PASS |
| b_letter_spacing | 0 | 100 | 100 | PASS |
| b_line_height | 0 | 100 | 100 | PASS |
| b_line_wrap | 0 | 100 | 100 | PASS |
| b_linear_gradient | 0 | 100 | 100 | PASS |
| b_opacity | 0 | 100 | 100 | PASS |
| b_outline | 0.075 | 100 | 100 | FAIL |
| b_overflow_radius | 0.161 | 100 | 100 | FAIL |
| b_radial_gradient | 0 | 100 | 100 | PASS |
| b_svg_path | 0.557 | 100 | 100 | FAIL |
| b_svg_shapes | 0.175 | 100 | 100 | FAIL |
| b_svg_text | 0 | 100 | 100 | PASS |
| b_text_align | 0 | 100 | 100 | PASS |
| b_text_decoration | 0 | 100 | 100 | PASS |
| b_text_overflow | 0 | 100 | 100 | PASS |
| b_text_transform | 0 | 100 | 100 | PASS |
| b_transform | 0.063 | 100 | 100 | FAIL |
| b_white_space | 0 | 100 | 100 | PASS |
| b_word_break | 0 | 100 | 100 | PASS |
| b_z_index | 0 | 100 | 100 | PASS |
| b_dpr2_mixed | 0.029 | 100 | 100 | PASS |

(Образцы и dpr 2 в этой таблице идут в начале и в конце, L1 посередине, как в таблице выше.)

## 4. Пункты цели по страницам

Пункт выполнен, если все его ворота зелёные.
- Раскладка: высота документа, прямоугольники, число элементов.
- Текст: слова первого окна, обязательные фразы, M2.
- Картинки: у нас число тегов img такое же, как у Chrome, и раскодированных не меньше. «н/п»: у Chrome на странице нет тегов img (фоновые картинки CSS в счёт не идут).
- JS-ошибки: у нас не больше, чем у Chrome.
- Пиксели (сверх четырёх пунктов): не пусто, M1, M3, ΔE95.

| страница | раскладка | текст | картинки | JS-ошибки | пиксели |
|---|---|---|---|---|---|
| sample_article | нет | нет | н/п | ок (0/0) | нет |
| sample_cards | ок | нет | н/п | ок (0/0) | нет |
| sample_form_table | нет | нет | ок | ок (0/0) | нет |
| a_box_margin_collapse | нет | ок | н/п | ок (0/0) | ок |
| a_box_sizing | ок | ок | н/п | ок (0/0) | ок |
| a_flex_align | ок | ок | н/п | ок (0/0) | ок |
| a_flex_column | ок | ок | н/п | ок (0/0) | ок |
| a_flex_direction_reverse | ок | ок | н/п | ок (0/0) | ок |
| a_flex_gap | ок | ок | н/п | ок (0/0) | ок |
| a_flex_grow | ок | ок | н/п | ок (0/0) | ок |
| a_flex_justify | ок | ок | н/п | ок (0/0) | ок |
| a_flex_row | ок | ок | н/п | ок (0/0) | ок |
| a_flex_shrink | ок | ок | н/п | ок (0/0) | ок |
| a_flex_wrap | нет | нет | н/п | ок (0/0) | нет |
| a_float_clear | нет | нет | н/п | ок (0/0) | нет |
| a_float_wrap | нет | нет | н/п | ок (0/0) | нет |
| a_grid_areas | ок | ок | н/п | ок (0/0) | ок |
| a_grid_auto_fill | ок | ок | н/п | ок (0/0) | ок |
| a_grid_columns | ок | ок | н/п | ок (0/0) | ок |
| a_grid_gap_span | ок | ок | н/п | ок (0/0) | ок |
| a_grid_rows_fr | ок | ок | н/п | ок (0/0) | ок |
| a_inline_block_baseline | нет | нет | н/п | ок (0/0) | нет |
| a_min_max_width | ок | ок | н/п | ок (0/0) | ок |
| a_overflow | ок | ок | н/п | ок (0/0) | нет |
| a_percent_sizes | ок | ок | н/п | ок (0/0) | ок |
| a_pos_absolute | ок | ок | н/п | ок (0/0) | ок |
| a_pos_fixed | ок | ок | н/п | ок (0/0) | ок |
| a_pos_relative | ок | нет | н/п | ок (0/0) | нет |
| a_pos_sticky | нет | нет | н/п | ок (0/0) | нет |
| a_table_border_collapse | нет | нет | н/п | ок (0/0) | нет |
| a_table_colspan | ок | нет | н/п | ок (0/0) | ок |
| a_table_widths | нет | нет | н/п | ок (0/0) | нет |
| a_vertical_align | нет | нет | н/п | ок (0/0) | нет |
| b_bg_repeat | ок | ок | н/п | ок (0/0) | нет |
| b_bg_size_position | ок | ок | н/п | ок (0/0) | нет |
| b_border_radius | ок | ок | н/п | ок (0/0) | нет |
| b_box_shadow | ок | ок | н/п | ок (0/0) | нет |
| b_clip_path | ок | ок | н/п | ок (0/0) | нет |
| b_cyrillic | ок | нет | н/п | ок (0/0) | нет |
| b_filter | ок | ок | н/п | ок (0/0) | нет |
| b_font_size | ок | нет | н/п | ок (0/0) | нет |
| b_font_weight | ок | нет | н/п | ок (0/0) | нет |
| b_img_data_png | ок | ок | нет | ок (0/0) | нет |
| b_letter_spacing | ок | нет | н/п | ок (0/0) | нет |
| b_line_height | ок | ок | н/п | ок (0/0) | нет |
| b_line_wrap | ок | ок | н/п | ок (0/0) | нет |
| b_linear_gradient | ок | ок | н/п | ок (0/0) | ок |
| b_opacity | ок | ок | н/п | ок (0/0) | нет |
| b_outline | ок | ок | н/п | ок (0/0) | нет |
| b_overflow_radius | ок | ок | н/п | ок (0/0) | нет |
| b_radial_gradient | ок | ок | н/п | ок (0/0) | нет |
| b_svg_path | ок | ок | н/п | ок (0/0) | нет |
| b_svg_shapes | ок | ок | н/п | ок (0/0) | нет |
| b_svg_text | ок | нет | н/п | ок (0/0) | нет |
| b_text_align | ок | нет | н/п | ок (0/0) | нет |
| b_text_decoration | ок | нет | н/п | ок (0/0) | нет |
| b_text_overflow | ок | нет | н/п | ок (0/0) | нет |
| b_text_transform | ок | нет | н/п | ок (0/0) | нет |
| b_transform | ок | нет | н/п | ок (0/0) | нет |
| b_white_space | нет | нет | н/п | ок (0/0) | нет |
| b_word_break | нет | нет | н/п | ок (0/0) | нет |
| b_z_index | ок | ок | н/п | ок (0/0) | ок |
| b_dpr2_mixed | ок | ок | н/п | ок (0/0) | нет |

Сводка по 63 страницам: раскладка 50 из 63, текст 38 из 63, картинки 1 из 2 (на 61 странице img нет), JS-ошибки 63 из 63 (у обеих сторон 0 ошибок на всех страницах), пиксели 22 из 63.

Числа к этой таблице (картинки: раскодировано/всего):

| страница | высота наш/Chrome | Jaccard | M3 % | ΔE95 | SSIM | картинки |
|---|---|---|---|---|---|---|
| sample_article | 1030/1030 | 0.943 | 88.72 | 7.43 | 0.940 | 0/0 у нас, 0/0 у Chrome |
| sample_cards | 878/878 | 1 | 97.38 | 2.30 | 0.985 | 0/0 у нас, 0/0 у Chrome |
| sample_form_table | 800/800 | 0.905 | 88.75 | 19.43 | 0.882 | 1/1 у нас, 1/1 у Chrome |
| a_box_margin_collapse | 600/600 | 1 | 100 | 0.06 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_box_sizing | 600/600 | 1 | 99.42 | 2.85 | 0.998 | 0/0 у нас, 0/0 у Chrome |
| a_flex_align | 600/600 | 1 | 100 | 0 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_flex_column | 600/600 | 1 | 100 | 0 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_flex_direction_reverse | 600/600 | 1 | 100 | 0 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_flex_gap | 600/600 | 1 | 100 | 0.34 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_flex_grow | 600/600 | 1 | 100 | 0.00 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_flex_justify | 600/600 | 1 | 100 | 0.06 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_flex_row | 600/600 | 1 | 100 | 0 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_flex_shrink | 600/600 | 1 | 100 | 0.42 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_flex_wrap | 600/600 | 1 | 86.84 | 88.67 | 0.952 | 0/0 у нас, 0/0 у Chrome |
| a_float_clear | 600/600 | 1 | 70.63 | 111.57 | 0.831 | 0/0 у нас, 0/0 у Chrome |
| a_float_wrap | 600/600 | 1 | 92.42 | 20.02 | 0.946 | 0/0 у нас, 0/0 у Chrome |
| a_grid_areas | 600/600 | 1 | 100 | 0 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_grid_auto_fill | 600/600 | 1 | 99.79 | 2.02 | 0.999 | 0/0 у нас, 0/0 у Chrome |
| a_grid_columns | 600/600 | 1 | 100 | 0.50 | 0.999 | 0/0 у нас, 0/0 у Chrome |
| a_grid_gap_span | 600/600 | 1 | 99.95 | 1.11 | 0.999 | 0/0 у нас, 0/0 у Chrome |
| a_grid_rows_fr | 600/600 | 1 | 100 | 0 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_inline_block_baseline | 600/600 | 1 | 84.89 | 60.91 | 0.944 | 0/0 у нас, 0/0 у Chrome |
| a_min_max_width | 600/600 | 1 | 100 | 0 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_overflow | 652/652 | 1 | 96.63 | 9.56 | 0.999 | 0/0 у нас, 0/0 у Chrome |
| a_percent_sizes | 600/600 | 1 | 100 | 0 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_pos_absolute | 600/600 | 1 | 100 | 0 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_pos_fixed | 600/600 | 1 | 100 | 0 | 1 | 0/0 у нас, 0/0 у Chrome |
| a_pos_relative | 600/600 | 0.800 | 98.84 | 19.53 | 0.999 | 0/0 у нас, 0/0 у Chrome |
| a_pos_sticky | 820/600 | 1 | 92.84 | 102.68 | 0.961 | 0/0 у нас, 0/0 у Chrome |
| a_table_border_collapse | 600/600 | 1 | 93.58 | 50.61 | 0.951 | 0/0 у нас, 0/0 у Chrome |
| a_table_colspan | 600/600 | 1 | 99.16 | 1.57 | 0.995 | 0/0 у нас, 0/0 у Chrome |
| a_table_widths | 600/600 | 1 | 91.37 | 130.73 | 0.985 | 0/0 у нас, 0/0 у Chrome |
| a_vertical_align | 600/600 | 1 | 95.63 | 34.12 | 0.982 | 0/0 у нас, 0/0 у Chrome |
| b_bg_repeat | 600/600 | 1 | 73.53 | 89.77 | 0.852 | 1/0 у нас, 0/0 у Chrome |
| b_bg_size_position | 600/600 | 1 | 88.11 | 71.64 | 0.964 | 1/0 у нас, 0/0 у Chrome |
| b_border_radius | 600/600 | 1 | 97.95 | 9.42 | 0.991 | 0/0 у нас, 0/0 у Chrome |
| b_box_shadow | 600/600 | 1 | 96.74 | 29.82 | 0.988 | 0/0 у нас, 0/0 у Chrome |
| b_clip_path | 600/600 | 1 | 75.26 | 90.16 | 0.895 | 0/0 у нас, 0/0 у Chrome |
| b_cyrillic | 600/600 | 1 | 89.53 | 25.89 | 0.936 | 0/0 у нас, 0/0 у Chrome |
| b_filter | 600/600 | 1 | 78.32 | 87.63 | 0.937 | 0/0 у нас, 0/0 у Chrome |
| b_font_size | 600/600 | 1 | 91.79 | 22.49 | 0.962 | 0/0 у нас, 0/0 у Chrome |
| b_font_weight | 600/600 | 1 | 82.89 | 32.54 | 0.891 | 0/0 у нас, 0/0 у Chrome |
| b_img_data_png | 600/600 | 1 | 98.11 | 8.22 | 0.994 | 1/6 у нас, 6/6 у Chrome |
| b_letter_spacing | 600/600 | 1 | 95.37 | 26.92 | 0.964 | 0/0 у нас, 0/0 у Chrome |
| b_line_height | 600/600 | 1 | 93.26 | 4.39 | 0.986 | 0/0 у нас, 0/0 у Chrome |
| b_line_wrap | 600/600 | 1 | 93.47 | 4.21 | 0.986 | 0/0 у нас, 0/0 у Chrome |
| b_linear_gradient | 600/600 | 1 | 100 | 0.12 | 1 | 0/0 у нас, 0/0 у Chrome |
| b_opacity | 600/600 | 1 | 97.84 | 3.33 | 0.998 | 0/0 у нас, 0/0 у Chrome |
| b_outline | 600/600 | 1 | 89.37 | 31.21 | 0.934 | 0/0 у нас, 0/0 у Chrome |
| b_overflow_radius | 600/600 | 1 | 97.58 | 15.88 | 0.989 | 0/0 у нас, 0/0 у Chrome |
| b_radial_gradient | 600/600 | 1 | 65.21 | 130.43 | 0.910 | 0/0 у нас, 0/0 у Chrome |
| b_svg_path | 600/600 | 1 | 92.42 | 34.34 | 0.947 | 0/0 у нас, 0/0 у Chrome |
| b_svg_shapes | 600/600 | 1 | 93.89 | 36.86 | 0.956 | 0/0 у нас, 0/0 у Chrome |
| b_svg_text | 600/600 | 0 | 93.74 | 22.04 | 0.953 | 0/0 у нас, 0/0 у Chrome |
| b_text_align | 600/600 | 1 | 71.11 | 13.41 | 0.820 | 0/0 у нас, 0/0 у Chrome |
| b_text_decoration | 600/600 | 1 | 84.68 | 44.17 | 0.921 | 0/0 у нас, 0/0 у Chrome |
| b_text_overflow | 600/600 | 0.667 | 99.74 | 2.94 | 0.998 | 0/0 у нас, 0/0 у Chrome |
| b_text_transform | 600/600 | 1 | 90.79 | 18.46 | 0.958 | 0/0 у нас, 0/0 у Chrome |
| b_transform | 600/600 | 1 | 96.26 | 17.69 | 0.983 | 0/0 у нас, 0/0 у Chrome |
| b_white_space | 600/600 | 1 | 93.16 | 19.39 | 0.947 | 0/0 у нас, 0/0 у Chrome |
| b_word_break | 600/600 | 0.636 | 88.74 | 25.07 | 0.911 | 0/0 у нас, 0/0 у Chrome |
| b_z_index | 600/600 | 1 | 99.47 | 0.10 | 0.999 | 0/0 у нас, 0/0 у Chrome |
| b_dpr2_mixed | 600/600 | 1 | 97.85 | 19.25 | 0.991 | 0/0 у нас, 0/0 у Chrome |

## 5. Что подтверждено, что нет

- JS-ошибок нет ни у нас, ни у Chrome на всех 63 страницах: на этих страницах скрипта почти нет, поэтому пункт тут мало что проверяет.
- Картинки: на b_img_data_png у Chrome раскодированы 6 из 6, у нас 1 из 6 (всего тегов 6, видимых 6). Это настоящий дефект, не шум.
- Без общего шрифта картина другая. Chrome на этом Mac не имеет Roboto, а наш браузер берёт Roboto 400/500 из кэша (`~/Library/Caches/rust-browser/fonts`). Поэтому в прогоне оба получают одни и те же файлы (опция `--font` у `chrome_ref.mjs`). Сравнение двух прогонов L1: без общего шрифта PASS 19, раскладка 49, текст 32, пиксели 21; с общим шрифтом PASS 20, раскладка 48, текст 37, пиксели 22. Разница объясняется шрифтом: у 5 страниц (b_box_sizing, b_filter, b_line_height, b_line_wrap, b_opacity) текст теперь совпадает; у b_word_break раскладка, наоборот, перестала совпадать (с настоящим Roboto слова переносятся по-другому). Образцы без шрифта и со шрифтом: 0 из 3 в обоих случаях.
- Вес 700 в кэше шрифтов нет (только 400 и 500): как ведёт себя жирный шрифт при общем шрифте, не проверено.

## 6. Названные дефекты нашего движка (по этой таблице)

Только то, что видно из чисел выше; причины в коде не искал.
1. Обтекание и очистка (`float`): a_float_clear (M1 16.21 %, M2 0 %, rect 44 %), a_float_wrap (rect 80 %, M2 61.5 %).
2. Перенос во flex: a_flex_wrap (rect 64 %, M2 50 %).
3. Выравнивание по базовой линии: a_inline_block_baseline (rect 20 %, M2 0 %, нет чернил), a_vertical_align (rect 57 %).
4. Таблицы: a_table_border_collapse (rect 27 %), a_table_widths (rect 50 %, ΔE95 130), a_table_colspan (M2 по строкам 0 %); у образца sample_form_table rect 25 %, M2 7.9 %.
5. `position: sticky`: a_pos_sticky, высота документа 820 у нас против 600 у Chrome.
6. `white-space` и `word-break`: b_white_space (rect 67 %), b_word_break (rect 40 %, Jaccard 0.64).
7. Строки текста при совпавшей геометрии: b_cyrillic M2 12.9 %, b_font_weight 6.1 %, b_letter_spacing 22.2 %, b_text_align 23.3 %, b_text_decoration 22.7 %, b_text_transform 33.3 %, b_transform 42.9 %, b_text_overflow 4 % (и Jaccard 0.67), b_svg_text (Jaccard 0: текст внутри SVG в слова не попадает).
8. Рисование: b_radial_gradient (M1 28.96 %), b_bg_repeat (20.48 %, у нас 1 картинка там, где у Chrome 0), b_filter (17.58 %), b_clip_path (14.84 %, не рисуется), b_bg_size_position (4.76 %).
9. Картинки data-URL: см. раздел 5 (1 из 6).
10. Образцы: sample_article (rect 76 %, Jaccard 0.943, M1 3.93 %), sample_cards (M1 1.46 %, M2 94.9 %, строки не проходят порог), sample_form_table (самый далёкий). Высота документа у всех трёх совпадает с Chrome.
11. Страницы, которые хорошо проходят: flex-row/column/gap/grow/justify/shrink/align, grid (5 страниц), pos absolute/fixed, percent, min/max, linear-gradient, z-index. M1 на них 0.02-0.44 %.
12. Близко, но не проходят из-за M3 или ΔE95 при малом M1 (до 0.45 %): a_overflow, b_border_radius, a_pos_relative (ещё Jaccard 0.8), b_dpr2_mixed. Их ворота M3 98 % и ΔE95 3.0 в 4-6 раз жёстче, чем шум на таких страницах; порог не менялся.

## 7. Что именно заставило светлую тему Chrome работать

Проверено 15.12.2026 на этой машине. Headless Chrome без вмешательства сам берёт тему системы: на странице, которая печатает результат `matchMedia('(prefers-color-scheme: dark)')`, он ответил `dark=true`, то есть тёмная. В `chrome_ref.mjs` её переключает именно вызов `Emulation.setEmulatedMedia` с признаком `prefers-color-scheme: light` (там же `prefers-reduced-motion: reduce`): тот же тест через `chrome_ref.mjs` вернул `dark=false light=true`, и в JSON в `meta.color_scheme` стоит `light`. Параметры командной строки (`--force-color-profile=srgb`, `--hide-scrollbars` и другие) тему не меняют, они выравнивают цвет и полосы прокрутки. Флаги, которых нет в этой записи, как причину не называю.

## 8. Как воспроизвести

```
# прогон корпуса: Chrome, наш браузер, сравнитель, таблица (три своих образца)
bash tools/accept/run_corpus.sh --build <папка готовой сборки> --out <папка прогона> --noise tools/accept/samples
# страницы L1 с теми же условиями, что в этом отчёте
bash tools/accept/run_corpus.sh --build <сборка> --out <папка прогона> --noise --viewport 800x600 --selectors '#c;;.t' <папка с html L1>
# одна запись сети: один Chrome, один оператор (замок rb-accept.lock), результат в архив
bash tools/accept/record.sh --archive <папка архива> <адрес или файл со списком адресов>
# либо выгрузка запросов одной страницы в тот же формат
node tools/accept/har_export.mjs <адрес> --out <папка архива>
```

`run_corpus.sh` принимает html, папку, спецификацию .json, https-адрес или список .txt. Вывод: `<out>/summary.md`, `summary.json`, на каждую страницу `pages/<имя>/` (chrome.json/png, ours.json/png/log, pix.md, diff.png, noise.md). Код возврата 0 только если все страницы PASS. Общий замок `${TMPDIR}/rb-accept.lock` не даёт двум операторам запустить два Chrome одновременно.
Архив для воспроизведения сети: `index.jsonl` (метод, адрес, итоговый адрес после перенаправлений, статус, заголовки, длина и sha256 тела) и `blobs/<sha256>`; формат читает `net/src/replay.rs` из ветки `swarm6/net-replay`. Проверено на локальном сервере: пять записей, перенаправление, тело POST, два Set-Cookie; `record.sh` на семи записях.

## 9. Правки в уже готовых инструментах (названо по правилу)

- `compare.mjs`: (1) `adaptReport` приводит сырые отчёты Chrome и нашего браузера к `corpus/schema.json`; (2) в метриках текста пустое против пустого теперь Jaccard 1, M2 100 %, разница числа строк 0 (раньше страницы без текста всегда проваливали эти ворота), а лишний текст с нашей стороны даёт 0, 0 % и 100; (3) опции `--viewport` и `--dpr`. Самопроверка: 36 из 36.
- `chrome_ref.mjs`: (1) добавлены поля `text_words_first_viewport` и `img` (число тегов, раскодированных и видимых); (2) опция `--font Семейство:вес:файл` вставляет шрифт одним и тем же файлом, что у нас (через `Page.addScriptToEvaluateOnNewDocument` и `document.fonts.ready`). Побочный эффект: в DOM Chrome появляется один лишний элемент style, поэтому счёт узлов у Chrome на 2 больше; ворота `nodes` на это не смотрят (только справочно).
- Пороги и эталоны не менялись.

## 10. Не проверено и ограничения

- Воспроизведение сети (`NET_MODE=replay`) на сборке, где оно есть: в `merge5-art` его нет, записанный архив проверен только форматом и локальным сервером.
- Хранит ли Rust тела ответов уже раскодированными (для записи): не проверено.
- Причина тёмного/белого фона на example.com у нашего браузера: не проверено.
- Жирный вес 700 при общем шрифте: не проверено.
- Образцы L1 и три образца маленькие и простые: JS на них почти нет, поэтому «JS-ошибки 63 из 63» ничего не говорит о реальных сайтах.
- Одна машина, одна версия Chrome (158.0.8127.36), один прогон шума (A против B). Повторяемость между днями и машинами не измерялась.
- README.md в этой папке принадлежит другому владельцу: в нём ещё написано, что поля `img` у Chrome нет; это устарело после правки выше.
