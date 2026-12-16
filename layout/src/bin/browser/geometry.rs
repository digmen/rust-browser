//! Ответ окна на запрос раскладки движка (мост геометрии, этап 8A1): html документа → геометрия элементов
//! по их номеру `data-jid`. Строка «<номер> x y w h», четыре рамки (верх, право, низ, лево), отступы снизу и
//! справа и биты `GEO_*`; в конце «END».
use layout::layout::Fonts;
use std::collections::HashMap;

pub fn reply(
    html: &str,
    url: &str,
    css: &mut HashMap<String, String>,
    fonts: &mut Option<Fonts>,
    viewport: (f64, f64),
) -> String {
    let dom = layout::html::parse(html);
    let list = crate::css_fetch::stylesheets(&dom, url, css);
    let page = layout::Page { dom, list, url: url.to_string() };
    let f = fonts.get_or_insert_with(Fonts::load);
    let scene = layout::paint::build(&page, f, viewport.0 as f32, viewport.1 as f32, 1.0);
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
