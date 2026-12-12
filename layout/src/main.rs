use layout::{css, style};
use std::time::Instant;

/// Проверка по снимку страницы (см. `snapshot`): раскладка, рисование в буфер, числа для сравнения «до/после».
/// Печатает число коробок и глифов, не белые точки по полосам по 50 px и контрольную сумму всех пикселей.
fn snap_report(file: &str, vw: f32, vh: f32) {
    use ab_glyph::FontVec;
    let html = std::fs::read_to_string(file).expect("снимок не читается");
    let page = layout::Page { dom: layout::html::parse(&html), list: vec![], url: String::new() };
    let fonts = layout::layout::Fonts::load();
    let scene = layout::paint::build(&page, &fonts, vw, vh, 1.0);
    let font = |p: &str| FontVec::try_from_vec(std::fs::read(p).unwrap()).unwrap();
    let (fr, fb) = (
        font("/System/Library/Fonts/Supplemental/Arial.ttf"),
        font("/System/Library/Fonts/Supplemental/Arial Bold.ttf"),
    );
    let (w, h) = (vw as usize, vh as usize);
    let mut buf = vec![0u32; w * h];
    let mut cache = std::collections::HashMap::new();
    let (boxes, glyphs) = layout::paint::Canvas { buf: &mut buf, w: w as i32, h: h as i32, sc: 1.0 }
        .paint(&scene, 0.0, &fr, &fb, &mut cache);
    let bands: Vec<String> = (0..h / 50)
        .map(|r| buf[r * 50 * w..(r + 1) * 50 * w].iter().filter(|&&c| c & 0xffffff != 0xffffff).count().to_string())
        .collect();
    let sum = buf.iter().fold(0xcbf29ce484222325u64, |a, &c| (a ^ c as u64).wrapping_mul(0x100000001b3));
    println!("коробок в сцене {}, текстов {}, высота {:.0}", scene.items.len(), scene.texts.len(), scene.h);
    println!("нарисовано коробок {boxes}, букв {glyphs}, фон холста {:06x}", scene.canvas);
    println!("не белых точек по полосам по 50 px: {}", bands.join(" "));
    println!("контрольная сумма пикселей {sum:016x}");
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    if let Some(f) = get("--check") {
        // --check <страница.html> [--viewport 800x600] [--verbose]; код возврата 1, если что-то не совпало
        let (vw, vh) = get("--viewport")
            .and_then(|v| {
                let (x, y) = v.split_once('x')?;
                Some((x.parse().ok()?, y.parse().ok()?))
            })
            .unwrap_or((800.0f32, 600.0f32));
        let bad = layout::check::check_file(&f, vw, vh, a.iter().any(|x| x == "--verbose"));
        std::process::exit(if bad == 0 { 0 } else { 1 });
    }
    if let Some(f) = get("--dump") {
        layout::check::dump_file(&f, 800.0, 600.0);
        return;
    }
    if let Some(f) = get("--snap") {
        let (vw, vh) = get("--viewport")
            .and_then(|v| {
                let (x, y) = v.split_once('x')?;
                Some((x.parse().ok()?, y.parse().ok()?))
            })
            .unwrap_or((1280.0f32, 800.0f32));
        snap_report(&f, vw, vh);
        return;
    }
    let rep = get("--report").expect("--report rep.json");
    let cssdir = get("--css");
    let (vw, vh) = get("--viewport")
        .and_then(|v| {
            let (x, y) = v.split_once('x')?;
            Some((x.parse().ok()?, y.parse().ok()?))
        })
        .unwrap_or((1633.0f32, 865.0f32));
    let dpr: f32 = get("--dpr").and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let cmp = get("--compare");
    let out = get("--out").unwrap_or_else(|| "boxes.json".into());
    let t0 = Instant::now();
    let page = layout::load(&rep, cssdir.as_deref());
    let t1 = t0.elapsed();
    let env = css::Env { vw, vh, dpr };
    let (sheet, ncss) = layout::sheet(&page, &env);
    let t2 = t0.elapsed();
    let dom_full = style::with_pseudo(&page.dom, &sheet);
    let dom: &[layout::html::Node] = &dom_full;
    let styles = style::compute_all(dom, &sheet, &env);
    let t3 = t0.elapsed();
    let fonts = layout::layout::Fonts::load();
    let mut l = layout::layout::L::new(dom, &styles, &fonts, vw, vh);
    l.base = page.url.clone();
    l.run();
    let t4 = t0.elapsed();
    eprintln!(
        "узлов {}  правил {}  css {} КБ  (селекторов с ::псевдо пропущено {}, непонятых {})",
        dom.len(),
        sheet.rules.len(),
        ncss / 1024,
        sheet.skipped_pe,
        sheet.bad_sel
    );
    eprintln!(
        "время: html {:?}  css {:?}  стиль {:?}  раскладка {:?} ({} проходов)  текстов {}",
        t1,
        t2 - t1,
        t3 - t2,
        t4 - t3,
        l.layouts,
        l.texts.len()
    );
    let d = css::Dom { n: dom };
    if let Some(c) = cmp {
        let cj: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&c).unwrap()).unwrap();
        let mut good = 0;
        let mut tot = 0;
        for (sel, v) in cj.as_object().unwrap() {
            let Some(arr) = v.as_array() else { continue };
            let ch: Vec<f32> = arr.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect();
            tot += 1;
            let mine = d.query(sel).and_then(|e| l.rects[e].map(|r| (e, r)));
            match mine {
                Some((e, r)) => {
                    let ok = (r.x - ch[0]).abs() < 2.0 && (r.w - ch[2]).abs() < 2.0 && (r.y - ch[1]).abs() < 2.0;
                    let okx = (r.x - ch[0]).abs() < 2.0 && (r.w - ch[2]).abs() < 2.0;
                    if ok {
                        good += 1;
                    }
                    let s = &styles[e];
                    println!(
                        "{} {:42} мой [{:.0},{:.0},{:.0},{:.0}]  chrome [{:.0},{:.0},{:.0},{:.0}]  {:?}/{:?}",
                        if ok {
                            "✓"
                        } else if okx {
                            "~"
                        } else {
                            "✗"
                        },
                        sel,
                        r.x,
                        r.y,
                        r.w,
                        r.h,
                        ch[0],
                        ch[1],
                        ch[2],
                        ch[3],
                        s.display,
                        s.position
                    );
                }
                None => println!(
                    "? {:42} {}",
                    sel,
                    if d.query(sel).is_some() {
                        "есть в DOM, но без коробки"
                    } else {
                        "нет в DOM"
                    }
                ),
            }
        }
        println!("совпало {good}/{tot}");
    }
    let mut boxes = vec![];
    for (i, r) in l.rects.iter().enumerate() {
        if let Some(r) = r {
            let s = &styles[i];
            boxes.push(serde_json::json!({"n": i, "tag": dom[i].tag, "id": dom[i].attr("id"), "r": [r.x, r.y, r.w, r.h], "bg": s.bg, "bc": s.border_colors, "b": s.border, "rad": s.radius, "op": s.opacity, "vis": s.visible, "clip": s.overflow_hidden}));
        }
    }
    let texts: Vec<_> = l.texts.iter().map(|t| { let s = &styles[t.node]; serde_json::json!({"t": t.text, "r": [t.x, t.y, t.w, t.h], "fs": s.font_size, "b": s.bold, "c": s.color, "vis": s.visible}) }).collect();
    std::fs::write(
        &out,
        serde_json::to_string(&serde_json::json!({"vw": vw, "vh": vh, "boxes": boxes, "texts": texts})).unwrap(),
    )
    .unwrap();
}
