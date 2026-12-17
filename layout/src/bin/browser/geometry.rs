//! Ответ окна на запрос раскладки движка (мост геометрии, этап 8A1): html документа → геометрия элементов
//! по их номеру `data-jid`. Строка «<номер> x y w h», четыре рамки (верх, право, низ, лево), отступы снизу и
//! справа и биты `GEO_*`; в конце «END».
//!
//! Таблица стилей кэшируется между запросами (см. `StyleCache`): css разбирается заново только когда
//! меняется текст <style>, адрес или файл css либо размер окна. Рисование не готовится: нужны только коробки.
//! При переменной `GEO_TRACE` в stderr печатается время по фазам.
use layout::layout::Fonts;
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Instant;

thread_local! {
    /// таблица стилей последней страницы: живёт между запросами одного окна
    static STYLES: RefCell<layout::StyleCache> = RefCell::new(layout::StyleCache::new());
}

pub fn reply(
    html: &str,
    url: &str,
    css: &mut HashMap<String, String>,
    fonts: &mut Option<Fonts>,
    viewport: (f64, f64),
) -> String {
    let trace = std::env::var_os("GEO_TRACE").is_some();
    let t0 = Instant::now();
    let dom = layout::html::parse(html);
    let t_parse = t0.elapsed();
    let list = crate::css_fetch::stylesheets(&dom, url, css);
    let page = layout::Page { dom, list, url: url.to_string() };
    let f = fonts.get_or_insert_with(Fonts::load);
    let (vw, vh) = (viewport.0 as f32, viewport.1 as f32);
    let env = layout::css::Env { vw, vh, dpr: 1.0 };
    let t1 = Instant::now();
    let scene = STYLES.with(|c| {
        let mut c = c.borrow_mut();
        let sheet = c.get(&page, &env);
        if trace {
            eprintln!(
                "GEO_TRACE разбор HTML {:.1} мс, стили (с кэшем) {:.1} мс",
                t_parse.as_secs_f64() * 1e3,
                t1.elapsed().as_secs_f64() * 1e3
            );
        }
        layout::paint::build_geo(&page, f, vw, vh, 1.0, sheet)
    });
    let mut out = String::new();
    for (i, n) in page.dom.iter().enumerate() {
        let Some(id) = n.attr("data-jid").and_then(|v| v.parse::<u32>().ok()) else { continue };
        let Some(g) = scene.geo.get(i) else { continue };
        let (x, y, w, h) = g.rect.map_or((0.0, 0.0, 0.0, 0.0), |r| (r.x, r.y, r.w, r.h));
        let [bt, br, bb, bl] = g.border;
        let [pb, pr] = g.pad_end;
        out.push_str(&format!("{id} {x} {y} {w} {h} {bt} {br} {bb} {bl} {pb} {pr} {}\n", g.flags));
    }
    out.push_str("END\n");
    out
}

#[cfg(test)]
mod tests {
    //! Геометрия без рисования (`build_geo`) и кэш стилей дают те же коробки, что полная сборка сцены.
    //! Тесты в самом окне: `cargo test --bin browser` запускается в CI.
    use layout::paint::{build, build_geo};

    const PAGE: &str = r#"<html><head><style>
.s { position: sticky; top: 10px }
.f { position: fixed; top: 5px; left: 7px }
.h { display: none }
.o { overflow-y: scroll; height: 50px }
.bg { background: #eee; padding: 3px; border: 2px solid red }
</style></head><body>
<div class="bg" id="a" style="width: 300px"><p class="s" id="b">x</p><span class="f" id="c">y</span>
<div class="h" id="d">z</div><div class="o" id="e"><p>1</p><p>2</p><p>3</p><p>4</p><p>5</p><p>6</p></div>
<p id="g">tail</p></div>
<div style="height: 1500px"></div><p class="s" id="k">sticky2</p>
</body></html>"#;

    fn page(html: &str) -> layout::Page {
        layout::Page { dom: layout::html::parse(html), list: Vec::new(), url: "http://test.local/".to_string() }
    }

    fn xywh(r: Option<layout::layout::Rect>) -> Option<(f32, f32, f32, f32)> {
        r.map(|q| (q.x, q.y, q.w, q.h))
    }

    #[test]
    fn geo_only_matches_full_scene() {
        let fonts = layout::layout::Fonts::load();
        for (w, h) in [(1100.0f32, 713.0f32), (400.0, 300.0)] {
            let p = page(PAGE);
            let full = build(&p, &fonts, w, h, 1.0);
            let mut cache = layout::StyleCache::new();
            let sheet = cache.get(&p, &layout::css::Env { vw: w, vh: h, dpr: 1.0 });
            let geo = build_geo(&p, &fonts, w, h, 1.0, sheet);
            assert_eq!(full.geo.len(), geo.geo.len());
            for (i, (a, b)) in full.geo.iter().zip(geo.geo.iter()).enumerate() {
                assert_eq!(xywh(a.rect), xywh(b.rect), "коробка, узел {i}");
                assert_eq!(a.border, b.border, "рамка, узел {i}");
                assert_eq!(a.pad_end, b.pad_end, "отступы, узел {i}");
                assert_eq!(a.flags, b.flags, "биты, узел {i}");
            }
        }
    }

    #[test]
    fn cache_follows_style_change() {
        let fonts = layout::layout::Fonts::load();
        let env = layout::css::Env { vw: 800.0, vh: 600.0, dpr: 1.0 };
        let mut cache = layout::StyleCache::new();
        let before = "<html><head><style>.x{width:100px;height:10px}</style></head><body><div id=\"q\" class=\"x\"></div></body></html>";
        let after = "<html><head><style>.x{width:200px;height:10px}</style></head><body><div id=\"q\" class=\"x\"></div></body></html>";
        for html in [before, after, before] {
            let p = page(html);
            let full = build(&p, &fonts, 800.0, 600.0, 1.0);
            let sheet = cache.get(&p, &env);
            let geo = build_geo(&p, &fonts, 800.0, 600.0, 1.0, sheet);
            let idx = p.dom.iter().position(|n| n.attr("id") == Some("q")).expect("узел q");
            let w_geo = geo.geo[idx].rect.map(|r| r.w);
            assert_eq!(full.geo[idx].rect.map(|r| r.w), w_geo);
            assert_eq!(w_geo, Some(if html == after { 200.0 } else { 100.0 }));
        }
    }
}
