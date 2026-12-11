//! Проверка без окна: `browser --test <адрес> [действия…]`.
//!
//! Действия выполняются по порядку, после каждого печатается состояние страницы:
//!   click:x,y   text:Подстрока   hover:x,y   scroll:y   wait:мс   type:текст   key:Имя   eval:js
//! Отладочные переменные окружения: PROG_DBG, BAR_DBG, BOX_DBG, PIX_DBG, IMG_DBG, TEXT_DBG, SVG_ASCII.
use crate::fonts::Typefaces;
use crate::input;
use crate::loadbar::{draw_bar, Load, LOADING_COLOR};
use crate::protocol::Progress;
use crate::source::{self, Command, Event, PageSource};
use crate::VIEWPORT;
use layout::paint::{build, load_img, Canvas, Images, Item, Scene};
use layout::Page;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

fn dbg(name: &str) -> bool {
    std::env::var(name).is_ok()
}

pub fn run(url: &str, actions: Vec<String>) {
    let (tx, rx) = channel();
    let t0 = Instant::now();
    let mut src = match source::open(url, VIEWPORT, move |ev| {
        let _ = tx.send(ev);
    }) {
        Ok(s) => s,
        Err(e) => {
            println!("{e}");
            return;
        }
    };
    let mut faces = Typefaces::load();
    println!("шрифт: {}", faces.regular_path);
    let mut page = match first_frame(&rx, &mut faces, t0, url) {
        Some(p) => p,
        None => return,
    };
    src.set_idle();
    // пробная команда hover: заодно выясняем, понимает ли её движок
    src.pump(0.0);
    wait_done(&rx, &mut *src, &mut page, t0);
    let mut scroll = 0.0f32;
    let mut scene = show(&page, &mut faces, scroll);
    for action in actions {
        let action = match action.strip_prefix("text:") {
            Some(t) => match click_on_text(&scene, t, scroll) {
                Some(a) => a,
                None => {
                    println!("текст «{t}» не найден");
                    continue;
                }
            },
            None => action,
        };
        if !perform(&action, &mut *src, &page, &scene, &mut scroll) {
            continue;
        }
        if !wait_done(&rx, &mut *src, &mut page, t0) {
            break;
        }
        scene = show(&page, &mut faces, scroll);
    }
}

/// Ждёт первый кадр (он приходит без DONE), попутно показывая ход загрузки.
fn first_frame(
    rx: &Receiver<Event>,
    faces: &mut Typefaces,
    t0: Instant,
    url: &str,
) -> Option<Page> {
    let mut load = Load::default();
    let mut last_bar = 0u64;
    loop {
        match rx.recv_timeout(Duration::from_secs(180)) {
            Ok(Event::Frame(f)) => {
                println!(
                    "страница за {:.1} с: «{}» {} узлов {}",
                    t0.elapsed().as_secs_f64(),
                    f.title,
                    f.page.dom.len(),
                    f.url
                );
                return Some(f.page);
            }
            Ok(Event::Gone) => {
                println!("{}", crate::engine::failure_text(url, None));
                return None;
            }
            Ok(Event::Prog(p)) => {
                if dbg("PROG_DBG") {
                    println!("  ход {} мс: {} {} {}", p.ms, p.stage, p.a, p.b);
                }
                load.apply(&p);
                if dbg("BAR_DBG") && p.ms / 1000 > last_bar {
                    last_bar = p.ms / 1000;
                    check_bar(&mut load, &p, faces);
                }
            }
            Ok(_) => {}
            Err(_) => {
                println!("нет ответа");
                return None;
            }
        }
    }
}

/// Проверка рисования полосы без окна: закрашенная доля и «чернила» подписи.
fn check_bar(load: &mut Load, p: &Progress, faces: &mut Typefaces) {
    let (w, h) = (1280usize, 200usize);
    let mut px = vec![0xffffffu32; w * h];
    let mut cv = Canvas {
        buf: &mut px,
        w: w as i32,
        h: h as i32,
        sc: 1.0,
    };
    draw_bar(
        &mut cv,
        load,
        Duration::from_millis(p.ms),
        1.0,
        1280.0,
        &faces.regular,
        &mut faces.glyphs,
    );
    let filled = px[2 * w..3 * w]
        .iter()
        .filter(|&&c| c == LOADING_COLOR)
        .count();
    let ink = px[40 * w..120 * w]
        .iter()
        .filter(|&&c| c != 0xffffff)
        .count();
    println!(
        "  полоса на {} мс: закрашено {:.0}% · пикселей подписи {ink} · подпись: {} | {}",
        p.ms,
        filled as f64 * 100.0 / w as f64,
        load.stage,
        load.scripts
    );
}

/// Ждёт DONE, печатая кадры. `false` — движок пропал или не ответил.
/// Если источник перестал быть занятым без `DONE` (команду он не знает), тоже возвращается.
fn wait_done(rx: &Receiver<Event>, src: &mut dyn PageSource, page: &mut Page, t0: Instant) -> bool {
    let started = Instant::now();
    loop {
        if !src.is_busy() {
            return true;
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Event::Frame(f)) => {
                println!(
                    "кадр {:.1} с: «{}» {} узлов {} переходы {:?}",
                    t0.elapsed().as_secs_f64(),
                    f.title,
                    f.url,
                    f.page.dom.len(),
                    f.nav
                );
                *page = f.page;
            }
            Ok(Event::Done) => {
                src.set_idle();
                return true;
            }
            Ok(Event::Gone) => {
                println!("движок остановился");
                return false;
            }
            Ok(Event::Prog(p)) => {
                if dbg("PROG_DBG") {
                    println!("  ход {} мс: {} {} {}", p.ms, p.stage, p.a, p.b);
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                src.pump(0.0);
                if started.elapsed() > Duration::from_secs(120) {
                    println!("нет ответа");
                    return false;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

/// `text:Строка` → щелчок по середине первой подходящей надписи.
fn click_on_text(scene: &Scene, text: &str, scroll: f32) -> Option<String> {
    let t = &scene.texts.iter().find(|x| x.2.t.contains(text))?.2;
    let y = t.r.y - if t.fixed { 0.0 } else { scroll } + t.r.h / 2.0;
    Some(format!("click:{},{}", t.r.x + t.r.w.min(40.0) / 2.0, y))
}

fn parse_xy(s: &str) -> Option<(f32, f32)> {
    let (a, b) = s.split_once(',')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// Выполняет действие теста. `false` — отправлять нечего (ничего не нашли или не поняли).
fn perform(
    action: &str,
    src: &mut dyn PageSource,
    page: &Page,
    scene: &Scene,
    scroll: &mut f32,
) -> bool {
    let describe = |n: usize| {
        let d = &page.dom[n];
        format!(
            "<{} id={:?} class={:?}>",
            d.tag,
            d.attr("id"),
            d.attr("class")
                .map(|c| c.chars().take(60).collect::<String>())
        )
    };
    if let Some(xy) = action.strip_prefix("click:") {
        let Some((x, y)) = parse_xy(xy) else {
            return false;
        };
        let Some(n) = scene.hit(x, y, *scroll) else {
            println!("щелчок {x},{y}: пусто");
            return false;
        };
        let Some(jid) = input::jid_of(&page.dom, n) else {
            println!("щелчок {x},{y}: у элемента нет номера");
            return false;
        };
        println!("щелчок {x},{y}: {}", describe(n));
        src.submit(Command::Click { jid, x, y });
    } else if let Some(xy) = action.strip_prefix("hover:") {
        let Some((x, y)) = parse_xy(xy) else {
            return false;
        };
        let Some(n) = scene.hit(x, y, *scroll) else {
            println!("наведение {x},{y}: пусто");
            return false;
        };
        let Some(jid) = input::jid_of(&page.dom, n) else {
            return false;
        };
        println!(
            "наведение {x},{y}: {} курсор {:?}",
            describe(n),
            input::cursor_of(&page.dom, n)
        );
        src.submit(Command::Hover { jid, x, y });
    } else if let Some(y) = action.strip_prefix("scroll:") {
        *scroll = y.parse().unwrap_or(0.0);
        src.submit(Command::Scroll(*scroll));
    } else if let Some(ms) = action.strip_prefix("wait:") {
        src.submit(Command::Tick(ms.parse().unwrap_or(16)));
    } else if let Some(t) = action.strip_prefix("type:") {
        src.submit(Command::Type(t.into()));
    } else if let Some(k) = action.strip_prefix("key:") {
        src.submit(Command::Key(k.into()));
    } else if let Some(js) = action
        .strip_prefix("eval:")
        .or_else(|| action.strip_prefix("js:"))
    {
        src.submit(Command::Eval(js.into()));
    } else {
        println!("неизвестное действие {action}");
        return false;
    }
    true
}

/// Раскладка кадра и отчёты по отладочным переменным.
fn show(page: &Page, faces: &mut Typefaces, scroll: f32) -> Scene {
    let (vw, vh) = (VIEWPORT.0 as f32, VIEWPORT.1 as f32);
    let t = Instant::now();
    let s = build(page, &faces.metrics, vw, vh, 1.0);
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
    // на видимом экране: скачать картинки, нарисовать с ними и без, посчитать изменившиеся точки
    let visible = |it: &Item| it.r.y - scroll < vh && it.r.y + it.r.h - scroll > 0.0;
    let vis: Vec<&String> = s
        .items
        .iter()
        .filter(|x| visible(&x.2))
        .filter_map(|x| x.2.src.as_ref())
        .collect();
    let mut loaded: Images = HashMap::new();
    for u in &vis {
        if let Some(i) = load_img(u) {
            loaded.insert(u.to_string(), i);
        }
    }
    let n = (VIEWPORT.0 * VIEWPORT.1) as usize;
    let (mut bare, mut with) = (vec![0u32; n], vec![0u32; n]);
    let (w, h) = (VIEWPORT.0 as i32, VIEWPORT.1 as i32);
    let paint_start = Instant::now();
    let (boxes, glyphs) = Canvas {
        buf: &mut bare,
        w,
        h,
        sc: 1.0,
    }
    .paint_with(
        &s,
        scroll,
        &faces.regular,
        &faces.bold,
        &mut faces.glyphs,
        &HashMap::new(),
    );
    Canvas {
        buf: &mut with,
        w,
        h,
        sc: 1.0,
    }
    .paint_with(
        &s,
        scroll,
        &faces.regular,
        &faces.bold,
        &mut faces.glyphs,
        &loaded,
    );
    let paint_ms = paint_start.elapsed().as_secs_f64() * 1000.0;
    // повторные рисования: стоимость кадра, когда кэш букв уже прогрет
    let mut again = f64::MAX;
    for _ in 0..5 {
        let t = Instant::now();
        Canvas {
            buf: &mut bare,
            w,
            h,
            sc: 1.0,
        }
        .paint_with(
            &s,
            scroll,
            &faces.regular,
            &faces.bold,
            &mut faces.glyphs,
            &HashMap::new(),
        );
        again = again.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!("  рисование кадра повторное (лучшее из 5) {again:.1} мс");
    println!("  рисование кадра без картинок {paint_ms:.1} мс");
    if dbg("PIX_DBG") {
        dump_pixels(&s, &bare, boxes, glyphs);
    }
    let diff = bare.iter().zip(&with).filter(|(a, b)| a != b).count();
    let svgs: Vec<&Item> = s
        .items
        .iter()
        .map(|x| &x.2)
        .filter(|x| x.svg.is_some() && visible(x))
        .collect();
    let ink: usize = svgs
        .iter()
        .map(|x| {
            x.svg
                .as_ref()
                .unwrap()
                .al
                .iter()
                .filter(|&&a| a > 127)
                .count()
        })
        .sum();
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
        diff as f64 * 100.0 / bare.len() as f64
    );
    s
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
        let e = by_class
            .entry(d.attr("class").unwrap_or("-").to_string())
            .or_default();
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
        println!(
            "    img class={k:?} всего {} с адресом {} с местом {} {}",
            v.0, v.1, v.2, v.3
        );
    }
    // цепочка предков первого превью YouTube
    let preview = page.dom.iter().position(|d| {
        d.tag == "img" && d.attr("src").is_some_and(|x| x.contains("i.ytimg.com/vi"))
    });
    if let Some(mut k) = preview {
        for _ in 0..4 {
            println!(
                "    превью-предок <{} {:?}> {:?}",
                page.dom[k].tag,
                page.dom[k]
                    .attr("class")
                    .map(|c| c.chars().take(50).collect::<String>()),
                s.hits
                    .iter()
                    .find(|h| h.1 == k)
                    .map(|h| (h.2.x, h.2.y, h.2.w, h.2.h))
            );
            k = page.dom[k].parent;
        }
    }
}

/// Сколько нарисовано и сколько не белых точек в каждой полосе по 50 px — проверка, что кадр не пустой.
fn dump_pixels(s: &Scene, px: &[u32], boxes: usize, glyphs: usize) {
    println!(
        "  нарисовано коробок {boxes}, букв {glyphs}, фон холста {:06x}",
        s.canvas
    );
    let mut colours: HashMap<u32, usize> = HashMap::new();
    for &c in px {
        *colours.entry(c).or_default() += 1;
    }
    let mut colours: Vec<_> = colours.into_iter().collect();
    colours.sort_by_key(|x| std::cmp::Reverse(x.1));
    println!(
        "  цвета: {:?}, размер {}",
        &colours[..colours.len().min(6)],
        px.len()
    );
    let w = VIEWPORT.0 as usize;
    let rows = (VIEWPORT.1 as usize / 50).min(px.len() / (50 * w)).max(0);
    let bands: Vec<String> = (0..rows)
        .map(|r| {
            px[r * 50 * w..(r + 1) * 50 * w]
                .iter()
                .filter(|&&c| c & 0xffffff != 0xffffff)
                .count()
                .to_string()
        })
        .collect();
    println!("  не белых точек по полосам по 50 px: {}", bands.join(" "));
}

fn dump_text(page: &Page, s: &Scene, query: &str) {
    let env = layout::css::Env {
        vw: VIEWPORT.0 as f32,
        vh: VIEWPORT.1 as f32,
        dpr: 1.0,
    };
    let (sheet, _) = layout::sheet(page, &env);
    let styles = layout::style::compute_all(&page.dom, &sheet, &env);
    for t in s.texts.iter().map(|x| &x.2).filter(|t| t.t.contains(query)) {
        println!(
            "    текст {:?} {:.0},{:.0} {:.0}×{:.0} шрифт {} обрезка {:.0},{:.0} {:.0}×{:.0}",
            t.t, t.r.x, t.r.y, t.r.w, t.r.h, t.fs, t.clip.x, t.clip.y, t.clip.w, t.clip.h
        );
        let covers = |h: &&(i32, usize, layout::layout::Rect, bool, layout::layout::Rect)| {
            h.2.x <= t.r.x + 1.0
                && h.2.x + h.2.w >= t.r.x + 1.0
                && h.2.y <= t.r.y + 1.0
                && h.2.y + h.2.h >= t.r.y + 1.0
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
