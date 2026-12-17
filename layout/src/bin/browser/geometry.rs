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
