//! Отчёты тест-режима: раскладка кадра, время рисования, значки, картинки и отладочные выгрузки.
use crate::fonts::Typefaces;
use crate::VIEWPORT;
use layout::paint::{build_view_page, load_img, Canvas, Images, Item, Scene, View};
use layout::Page;
use std::collections::HashMap;
use std::time::Instant;

fn dbg(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

/// Видна ли коробка в окне при данной прокрутке.
fn visible(it: &Item, scroll: f32, vh: f32) -> bool {
    it.r.y - scroll < vh && it.r.y + it.r.h - scroll > 0.0
}

/// Рисует сцену в буфер окна (1x). Возвращает (коробок, букв).
fn paint_into(buf: &mut [u32], s: &Scene, scroll: f32, faces: &mut Typefaces, images: &Images) -> (usize, usize) {
    Canvas { buf, w: VIEWPORT.0 as i32, h: VIEWPORT.1 as i32, sc: 1.0 }.paint_with(
        s,
        scroll,
        &faces.regular,
        &faces.bold,
        &faces.metrics.extra,
        &mut faces.glyphs,
        images,
    )
}

/// Раскладка кадра и отчёты по отладочным переменным. Возвращает сцену.
pub fn show(page: &Page, faces: &mut Typefaces, view: &View) -> Scene {
    let scroll = view.scroll;
    let (vw, vh) = (VIEWPORT.0 as f32, VIEWPORT.1 as f32);
    // как в окне: размеры картинок без width/height узнаём заранее, чтобы раскладка дала им место
    layout::paint::probe_sizes(&layout::paint::unsized_img_urls(page));
    let t = Instant::now();
    let mut s = build_view_page(page, &faces.metrics, vw, vh, 1.0, view);
    // веб-шрифты из @font-face: в режиме проверки качаем сразу и строим заново (в окне это делает фон)
    if crate::webfonts::fetch(layout::fontreg::take_pending()) {
        s = build_view_page(page, &faces.metrics, vw, vh, 1.0, view);
    }
    println!(
        "  раскладка {:.0} мс, высота {:.0}, коробок {}, на экране: {}",
        t.elapsed().as_secs_f64() * 1000.0,
        s.h,
        s.items.len(),
        screen_text(&s, scroll, vh)
    );
    if dbg("BOX_DBG") {
        dump_boxes(page, &s);
    }
    if dbg("IMG_DBG") {
        dump_images(page, &s);
    }
    let vis: Vec<&String> =
        s.items.iter().filter(|x| visible(&x.2, scroll, vh)).filter_map(|x| x.2.src.as_ref()).collect();
    let loaded: Images = vis.iter().filter_map(|u| load_img(u).map(|i| (u.to_string(), i))).collect();
    let (bare, changed_by_images) = paint_report(&s, scroll, faces, &loaded);
    if dbg("PIX_DBG") {
        dump_pixels(&s, &bare.0, bare.1, bare.2);
    }
    let svgs: Vec<&Item> = s.items.iter().map(|x| &x.2).filter(|x| x.svg.is_some() && visible(x, scroll, vh)).collect();
    print_svg_summary(&svgs);
    if let Ok(q) = std::env::var("TEXT_DBG") {
        dump_text(page, &s, &q);
    }
    if dbg("SVG_ASCII") {
        dump_svg(&svgs);
    }
    let img_count = page.dom.iter().filter(|d| d.tag == "img").count();
    let with_src = s.items.iter().filter(|x| x.2.src.is_some()).count();
    println!(
        "  картинок в дереве {img_count}, с местом и адресом {with_src}, на экране {}, раскодировано {}, нарисованных точек картинок {:.0}% экрана",
        vis.len(),
        loaded.len(),
        changed_by_images * 100.0 / bare.0.len() as f64
    );
    s
}

/// Рисует кадр без картинок и с ними, печатает время. Возвращает (буфер без картинок, коробок, букв) и число отличающихся точек.
fn paint_report(s: &Scene, scroll: f32, faces: &mut Typefaces, loaded: &Images) -> ((Vec<u32>, usize, usize), f64) {
    let n = (VIEWPORT.0 * VIEWPORT.1) as usize;
    let (mut bare, mut with) = (vec![0u32; n], vec![0u32; n]);
    let none: Images = HashMap::new();
    let start = Instant::now();
    let (boxes, glyphs) = paint_into(&mut bare, s, scroll, faces, &none);
    paint_into(&mut with, s, scroll, faces, loaded);
    if let Some(path) = std::env::var_os("PIX_OUT") {
        // PIX_OUT=файл.png: сохранить нарисованный кадр (с картинками), чтобы посмотреть глазами
        let mut raw = Vec::with_capacity(with.len() * 3);
        for &c in &with {
            raw.extend_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8]);
        }
        if let Err(e) = image::save_buffer(&path, &raw, VIEWPORT.0 as u32, VIEWPORT.1 as u32, image::ColorType::Rgb8) {
            println!("  PIX_OUT: не записать кадр: {e}");
        }
    }
    let first_ms = start.elapsed().as_secs_f64() * 1000.0;
    // повторные рисования: стоимость кадра, когда кэш букв уже прогрет
    let mut again = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        paint_into(&mut bare, s, scroll, faces, &none);
        again = again.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!("  рисование кадра повторное (лучшее из 5) {again:.1} мс");
    println!("  рисование кадра без картинок {first_ms:.1} мс");
    let diff = bare.iter().zip(&with).filter(|(a, b)| a != b).count();
    ((bare, boxes, glyphs), diff as f64)
}

/// Сколько значков svg на экране и сколько точек они закрасили.
fn print_svg_summary(svgs: &[&Item]) {
    let ink: usize =
        svgs.iter().filter_map(|x| x.svg.as_ref()).map(|v| v.al.iter().filter(|&&a| a > 127).count()).sum();
    println!(
        "  значков svg на экране {}, закрашено точек {}: {}",
        svgs.len(),
        ink,
        svgs.iter()
            .take(12)
            .map(|x| format!("{:.0},{:.0} {:.0}×{:.0}", x.r.x, x.r.y, x.r.w, x.r.h))
            .collect::<Vec<_>>()
            .join("; ")
    );
}

/// Текст, который сейчас виден на экране (первые 500 знаков).
fn screen_text(s: &Scene, scroll: f32, vh: f32) -> String {
    s.texts
        .iter()
        .filter(|t| {
            let y = if t.2.fixed { t.2.r.y } else { t.2.r.y - scroll };
            y >= 0.0 && y < vh
        })
        .map(|t| t.2.t.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(500)
        .collect()
}

fn dump_boxes(page: &Page, s: &Scene) {
    for x in &s.items {
        println!(
            "    слой {} прозр {:.2} коробка <{}> {:.0},{:.0} {:.0}×{:.0} фон {:?} рамка {:?} цвет {:?} скругл {:?}",
            x.0, x.2.a, page.dom[x.1].tag, x.2.r.x, x.2.r.y, x.2.r.w, x.2.r.h, x.2.bg, x.2.b, x.2.bc, x.2.rad
        );
    }
}

fn dump_images(page: &Page, s: &Scene) {
    // по классам: сколько img, сколько с адресом, сколько получили место
    let mut by_class: HashMap<String, (usize, usize, usize, String)> = HashMap::new();
    for (i, d) in page.dom.iter().enumerate().filter(|(_, d)| d.tag == "img") {
        let e = by_class.entry(d.attr("class").unwrap_or("-").to_string()).or_default();
        e.0 += 1;
        if d.attr("src").is_some_and(|x| !x.is_empty()) {
            e.1 += 1;
            if e.3.is_empty() {
                e.3 = d.attr("src").unwrap().chars().take(60).collect();
            }
        }
        if s.hits.iter().any(|h| h.1 == i) {
            e.2 += 1;
        }
    }
    for (k, v) in by_class {
        println!("    img class={k:?} всего {} с адресом {} с местом {} {}", v.0, v.1, v.2, v.3);
    }
    // цепочка предков первого превью YouTube
    let preview =
        page.dom.iter().position(|d| d.tag == "img" && d.attr("src").is_some_and(|x| x.contains("i.ytimg.com/vi")));
    if let Some(mut k) = preview {
        for _ in 0..4 {
            println!(
                "    превью-предок <{} {:?}> {:?}",
                page.dom[k].tag,
                page.dom[k].attr("class").map(|c| c.chars().take(50).collect::<String>()),
                s.hits.iter().find(|h| h.1 == k).map(|h| (h.2.x, h.2.y, h.2.w, h.2.h))
            );
            k = page.dom[k].parent;
        }
    }
}

/// Сколько нарисовано и сколько не белых точек в каждой полосе по 50 px — проверка, что кадр не пустой.
fn dump_pixels(s: &Scene, px: &[u32], boxes: usize, glyphs: usize) {
    println!("  нарисовано коробок {boxes}, букв {glyphs}, фон холста {:06x}", s.canvas);
    let mut colours: HashMap<u32, usize> = HashMap::new();
    for &c in px {
        *colours.entry(c).or_default() += 1;
    }
    let mut colours: Vec<_> = colours.into_iter().collect();
    colours.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!("  цвета: {:?}, размер {}", &colours[..colours.len().min(6)], px.len());
    let w = VIEWPORT.0 as usize;
    let rows = (VIEWPORT.1 as usize / 50).min(px.len() / (50 * w)).max(0);
    let bands: Vec<String> = (0..rows)
        .map(|r| px[r * 50 * w..(r + 1) * 50 * w].iter().filter(|&&c| c & 0xffffff != 0xffffff).count().to_string())
        .collect();
    println!("  не белых точек по полосам по 50 px: {}", bands.join(" "));
}

fn dump_text(page: &Page, s: &Scene, query: &str) {
    let env = layout::css::Env { vw: VIEWPORT.0 as f32, vh: VIEWPORT.1 as f32, dpr: 1.0 };
    let (sheet, _) = layout::sheet(page, &env);
    let styles = layout::style::compute_all(&page.dom, &sheet, &env);
    for t in s.texts.iter().map(|x| &x.2).filter(|t| t.t.contains(query)) {
        println!(
            "    текст {:?} {:.0},{:.0} {:.0}×{:.0} шрифт {} обрезка {:.0},{:.0} {:.0}×{:.0}",
            t.t, t.r.x, t.r.y, t.r.w, t.r.h, t.fs, t.clip.x, t.clip.y, t.clip.w, t.clip.h
        );
        let covers = |h: &&(i32, usize, layout::layout::Rect, bool, layout::layout::Rect)| {
            h.2.x <= t.r.x + 1.0 && h.2.x + h.2.w >= t.r.x + 1.0 && h.2.y <= t.r.y + 1.0 && h.2.y + h.2.h >= t.r.y + 1.0
        };
        for h in s.hits.iter().filter(covers) {
            let (d, x) = (&page.dom[h.1], &styles[h.1]);
            println!(
                "      узел (родитель {}) <{} id={:?} class={:?}> {:.0},{:.0} {:.0}×{:.0} {:?} col={} w={:?} maxw={:?} grow={} basis={:?} al={} as={}",
                page.dom[d.parent].tag,
                d.tag,
                d.attr("id"),
                d.attr("class").map(|c| c.chars().take(60).collect::<String>()),
                h.2.x, h.2.y, h.2.w, h.2.h,
                x.display, x.column, x.width, x.max_w, x.grow, x.basis, x.align_items, x.align_self
            );
        }
    }
}

fn dump_svg(svgs: &[&Item]) {
    for it in svgs.iter().take(3) {
        let im = it.svg.as_ref().unwrap();
        for y in 0..im.h {
            let row: String = (0..im.w)
                .map(|x| match im.al[(y * im.w + x) as usize] {
                    a if a > 170 => '#',
                    a if a > 60 => '+',
                    _ => '.',
                })
                .collect();
            println!("    {row}");
        }
        println!();
    }
}
