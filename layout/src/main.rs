use layout::{css, style};
use std::time::Instant;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let rep = get("--report").expect("--report rep.json");
    let cssdir = get("--css");
    let (vw, vh) = get("--viewport").and_then(|v| { let (x, y) = v.split_once('x')?; Some((x.parse().ok()?, y.parse().ok()?)) }).unwrap_or((1633.0f32, 865.0f32));
    let dpr: f32 = get("--dpr").and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let cmp = get("--compare");
    let out = get("--out").unwrap_or_else(|| "boxes.json".into());
    let t0 = Instant::now();
    let page = layout::load(&rep, cssdir.as_deref());
    let dom = &page.dom;
    let t1 = t0.elapsed();
    let env = css::Env { vw, vh, dpr };
    let (sheet, ncss) = layout::sheet(&page, &env);
    let t2 = t0.elapsed();
    let styles = style::compute_all(dom, &sheet, &env);
    let t3 = t0.elapsed();
    let fonts = layout::layout::Fonts::load();
    let mut l = layout::layout::L::new(dom, &styles, &fonts, vw, vh);
    l.run();
    let t4 = t0.elapsed();
    eprintln!("узлов {}  правил {}  css {} КБ  (селекторов с ::псевдо пропущено {}, непонятых {})", dom.len(), sheet.rules.len(), ncss / 1024, sheet.skipped_pe, sheet.bad_sel);
    eprintln!("время: html {:?}  css {:?}  стиль {:?}  раскладка {:?} ({} проходов)  текстов {}", t1, t2 - t1, t3 - t2, t4 - t3, l.layouts, l.texts.len());
    let d = css::Dom { n: dom };
    if let Some(c) = cmp {
        let cj: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&c).unwrap()).unwrap();
        let mut good = 0; let mut tot = 0;
        for (sel, v) in cj.as_object().unwrap() {
            let Some(arr) = v.as_array() else { continue };
            let ch: Vec<f32> = arr.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect();
            tot += 1;
            let mine = d.query(sel).and_then(|e| l.rects[e].map(|r| (e, r)));
            match mine {
                Some((e, r)) => {
                    let ok = (r.x - ch[0]).abs() < 2.0 && (r.w - ch[2]).abs() < 2.0 && (r.y - ch[1]).abs() < 2.0;
                    let okx = (r.x - ch[0]).abs() < 2.0 && (r.w - ch[2]).abs() < 2.0;
                    if ok { good += 1; }
                    let s = &styles[e];
                    println!("{} {:42} мой [{:.0},{:.0},{:.0},{:.0}]  chrome [{:.0},{:.0},{:.0},{:.0}]  {:?}/{:?}", if ok { "✓" } else if okx { "~" } else { "✗" }, sel, r.x, r.y, r.w, r.h, ch[0], ch[1], ch[2], ch[3], s.display, s.position);
                }
                None => println!("? {:42} {}", sel, if d.query(sel).is_some() { "есть в DOM, но без коробки" } else { "нет в DOM" }),
            }
        }
        println!("совпало {good}/{tot}");
    }
    let mut boxes = vec![];
    for (i, r) in l.rects.iter().enumerate() {
        if let Some(r) = r { let s = &styles[i]; boxes.push(serde_json::json!({"n": i, "tag": dom[i].tag, "id": dom[i].attr("id"), "r": [r.x, r.y, r.w, r.h], "bg": s.bg, "bc": s.border_color, "b": s.border, "rad": s.radius, "op": s.opacity, "vis": s.visible, "clip": s.overflow_hidden})); }
    }
    let texts: Vec<_> = l.texts.iter().map(|t| { let s = &styles[t.node]; serde_json::json!({"t": t.text, "r": [t.x, t.y, t.w, t.h], "fs": s.font_size, "b": s.bold, "c": s.color, "vis": s.visible}) }).collect();
    std::fs::write(&out, serde_json::to_string(&serde_json::json!({"vw": vw, "vh": vh, "boxes": boxes, "texts": texts})).unwrap()).unwrap();
}
