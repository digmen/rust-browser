//! Атрибуты html, которые действуют как стили (border, cellpadding, bgcolor, width…): ниже любых правил css.

use crate::html::Node;

pub(super) fn presentation_hints(nd: &Node, dom: &[Node], e: usize) -> Vec<crate::css::Decl> {
    let mut v = vec![];
    let mut add = |n: &str, x: String| v.push(crate::css::Decl { name: n.into(), value: x, imp: false });
    let px = |a: &str| -> String {
        if a.ends_with('%') || a.ends_with("px") {
            a.to_string()
        } else {
            format!("{}px", a.trim())
        }
    };
    let tag = nd.tag.as_str();
    if let Some(c) = nd.attr("bgcolor") {
        add("background-color", c.to_string());
    }
    if tag == "font" {
        if let Some(c) = nd.attr("color") {
            add("color", c.to_string());
        }
    }
    if matches!(tag, "table" | "td" | "th" | "tr") {
        if let Some(w) = nd.attr("width").filter(|w| !w.is_empty()) {
            add("width", px(w));
        }
        if let Some(a) = nd.attr("align") {
            if tag != "table" {
                add("text-align", a.to_string());
            } else if a == "center" {
                add("margin-left", "auto".into());
                add("margin-right", "auto".into());
            }
        }
    }
    if tag == "img" {
        // width/height картинки — подсказки: высота из атрибута не пересчитывается по пропорции, когда ширину сжимает max-width
        for a in ["width", "height"] {
            if let Some(v) = nd.attr(a).map(str::trim).filter(|v| !v.is_empty()) {
                let num = v.trim_end_matches("px").trim_end_matches('%');
                if num.parse::<f32>().map_or(false, |n| n >= 0.0) {
                    add(a, px(v));
                }
            }
        }
    }
    if tag == "table" {
        if let Some(b) = nd.attr("border").and_then(|b| b.trim().parse::<f32>().ok()).filter(|b| *b > 0.0) {
            add("border", format!("{b}px solid #808080"));
        }
        if let Some(cs) = nd.attr("cellspacing").filter(|c| !c.trim().is_empty()) {
            add("border-spacing", px(cs));
        }
    }
    if matches!(tag, "td" | "th" | "tr") {
        if let Some(a) = nd.attr("valign") {
            add("vertical-align", a.to_string());
        }
    }
    if matches!(tag, "td" | "th") {
        // родительская таблица: border и cellpadding
        let mut t = nd.parent;
        let mut up = 0;
        while up < 4 && t != 0 && dom[t].tag != "table" {
            if dom[t].parent == t {
                break;
            }
            t = dom[t].parent;
            up += 1;
        }
        // по умолчанию ячейка с отступом 1px; cellpadding таблицы меняет его (правило CSS перекрывает атрибут)
        let mut pad = "1px".to_string();
        if dom[t].tag == "table" {
            if dom[t].attr("border").and_then(|b| b.trim().parse::<f32>().ok()).map_or(false, |b| b > 0.0) {
                add("border", "1px solid #808080".into());
            }
            if let Some(cp) = dom[t].attr("cellpadding").filter(|c| !c.trim().is_empty()) {
                pad = px(cp);
            }
        }
        add("padding", pad);
    }
    let _ = e;
    v
}
