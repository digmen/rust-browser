//! Ответ окна на запрос раскладки движка (мост геометрии, этап 8A1): html документа → прямоугольники
//! элементов по их номеру `data-jid`. Строки «<номер> x y w h» или «<номер> none» (коробки нет), в конце «END».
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
    // у строчного элемента может быть несколько коробок: берём первую
    let mut boxes: HashMap<usize, [f32; 4]> = HashMap::new();
    for h in &scene.hits {
        boxes.entry(h.1).or_insert([h.2.x, h.2.y, h.2.w, h.2.h]);
    }
    let mut out = String::new();
    for (i, n) in page.dom.iter().enumerate() {
        let Some(id) = n.attr("data-jid").and_then(|v| v.parse::<u32>().ok()) else { continue };
        match boxes.get(&i) {
            Some(r) => out.push_str(&format!("{id} {} {} {} {}\n", r[0], r[1], r[2], r[3])),
            None => out.push_str(&format!("{id} none\n")),
        }
    }
    out.push_str("END\n");
    out
}
