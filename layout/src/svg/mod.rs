//! Встроенные SVG (значки): контуры path/rect/circle/ellipse/polygon/line, заливка цветом
//! (fill, currentColor), прозрачность, преобразования transform.
//! `geom` — матрицы и числа, `path` — контуры, `raster` — закраска (сглаживание 4×4, nonzero и evenodd).

mod geom;
mod path;
mod raster;
mod stroke;
mod text;

use crate::html::Node;
use crate::style::{parse_color, Style};
use geom::{nums, transform, Pt, M};
use stroke::{Cap, Join};

pub use raster::raster;

/// Закрашиваемая фигура: контуры в координатах viewBox, цвет и прозрачность.
pub struct Shape {
    polys: Vec<Vec<Pt>>,
    color: u32,
    alpha: f32,
    evenodd: bool,
}

/// Фигуры значка вместе с его viewBox.
pub struct Svg {
    vb: [f32; 4],
    shapes: Vec<Shape>,
}

/// Теги, внутри которых ничего не рисуется (описания, шаблоны).
const NOT_DRAWN: &[&str] = &[
    "defs", "clippath", "mask", "symbol", "lineargradient", "radialgradient", "pattern", "filter", "style", "title",
    "desc", "metadata",
];

/// Свойство: запись в `style="…"` или одноимённый атрибут.
fn prop<'a>(nd: &'a Node, name: &str) -> Option<&'a str> {
    if let Some(st) = nd.attr("style") {
        for d in st.split(';') {
            if let Some((k, v)) = d.split_once(':') {
                if k.trim().eq_ignore_ascii_case(name) {
                    return Some(v.trim().trim_end_matches("!important").trim());
                }
            }
        }
    }
    nd.attr(name)
}

fn px_attr(nd: &Node, a: &str) -> Option<f32> {
    nd.attr(a).and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok())
}

/// Числовое свойство (с учётом стиля и атрибута), единицы px отбрасываются.
fn num_prop(nd: &Node, name: &str) -> Option<f32> {
    prop(nd, name).and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok())
}

/// Цвет закраски или обводки: currentColor и url(…) — цвет текста (градиентов пока нет).
fn paint_color(v: &str, cur: [u8; 4]) -> Option<[u8; 4]> {
    if v.eq_ignore_ascii_case("currentcolor") || v.starts_with("url(") {
        Some(cur)
    } else {
        parse_color(v, cur)
    }
}

/// Текст элемента text: содержимое всех потомков-текстов, пробелы схлопнуты, как в svg по умолчанию.
fn text_content(dom: &[Node], n: usize, out: &mut String) {
    for &k in &dom[n].kids {
        if dom[k].tag == "#text" {
            out.push_str(&dom[k].text);
            out.push(' ');
        } else if dom[k].is_el() {
            text_content(dom, k, out);
        }
    }
}

/// Собрать фигуры svg-элемента n.
pub fn collect(dom: &[Node], st: &[Style], n: usize) -> Option<Svg> {
    let root = &dom[n];
    let vb = view_box(root);
    // fill, заданный у обёртки svg (так делает YouTube): ищем среди ближайших предков
    let mut inh_fill: Option<&str> = None;
    let mut p = root.parent;
    for _ in 0..8 {
        if p == 0 {
            break;
        }
        if let Some(f) = prop(&dom[p], "fill") {
            inh_fill = Some(f);
            break;
        }
        if dom[p].parent == p {
            break;
        }
        p = dom[p].parent;
    }
    let mut shapes = vec![];
    let start = Inherited {
        m: M::ID,
        fill: inh_fill.unwrap_or("black"),
        fill_op: 1.0,
        stroke: "none",
        stroke_op: 1.0,
        sw: 1.0,
        cap: Cap::Butt,
        join: Join::Miter,
        miter: 4.0,
        dash: "",
        dash_off: 0.0,
        opacity: 1.0,
        evenodd: false,
    };
    walk(dom, st, n, start, &mut shapes);
    (!shapes.is_empty()).then_some(Svg { vb, shapes })
}

/// viewBox svg-элемента; без него — [0, 0, width, height] (24×24 по умолчанию).
fn view_box(root: &Node) -> [f32; 4] {
    root.attr("viewbox")
        .map(nums)
        .filter(|v| v.len() == 4 && v[2] > 0.0 && v[3] > 0.0)
        .map(|v| [v[0], v[1], v[2], v[3]])
        .unwrap_or([0.0, 0.0, px_attr(root, "width").unwrap_or(24.0), px_attr(root, "height").unwrap_or(24.0)])
}

/// Раскладка фигур внутри встроенных svg: каждому потомку-фигуре (и тексту) — коробка её контуров
/// в координатах страницы, как getBoundingClientRect у Chrome. `rects` — коробки после раскладки самих svg.
pub fn place_children(dom: &[Node], st: &[Style], rects: &mut [Option<crate::layout::Rect>]) {
    for n in 0..dom.len() {
        if dom[n].tag != "svg" {
            continue;
        }
        let Some(r) = rects[n] else { continue };
        let [vx, vy, vw, vh] = view_box(&dom[n]);
        let k = (r.w / vw).min(r.h / vh);
        // xMidYMid meet, как в закраске
        let base = M([k, 0.0, 0.0, k, r.x + (r.w - vw * k) / 2.0 - vx * k, r.y + (r.h - vh * k) / 2.0 - vy * k]);
        let mut boxes = vec![];
        for &c in &dom[n].kids {
            if dom[c].is_el() {
                child_boxes(dom, st, c, base, &mut boxes);
            }
        }
        for (c, b) in boxes {
            rects[c] = Some(crate::layout::Rect { x: b[0], y: b[1], w: b[2], h: b[3] });
        }
    }
}

/// Коробка фигур элемента n и его потомков; m — перевод из координат пользователя в страницу.
fn child_boxes(dom: &[Node], st: &[Style], n: usize, m: M, out: &mut Vec<(usize, [f32; 4])>) {
    let nd = &dom[n];
    if NOT_DRAWN.contains(&nd.tag.as_str()) || prop(nd, "display") == Some("none") {
        return;
    }
    let me = nd.attr("transform").map_or(m, |t| m.mul(transform(t)));
    let geo = if nd.tag == "text" { text_geometry(dom, st, n) } else { element_polys(nd) };
    if !geo.is_empty() {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (p, _) in &geo {
            for &q in p {
                let (x, y) = me.ap(q);
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x);
                y1 = y1.max(y);
            }
        }
        out.push((n, [x0, y0, x1 - x0, y1 - y0]));
    }
    if nd.tag == "text" {
        return;
    }
    for &k in &nd.kids {
        if dom[k].is_el() {
            child_boxes(dom, st, k, me, out);
        }
    }
}

/// Похожи ли байты на отдельный svg-файл (а не на растровую картинку).
pub fn is_svg_file(bytes: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(2048)]);
    head.contains("<svg")
}

/// Разобранный svg-файл: фигуры и собственный размер (width/height, иначе размер viewBox).
fn parse_file(bytes: &[u8]) -> Option<(Svg, u32, u32)> {
    let src = String::from_utf8_lossy(bytes);
    let dom = crate::html::parse(&src);
    let n = dom.iter().position(|x| x.tag == "svg")?;
    let st = vec![Style::initial(); dom.len()];
    let g = collect(&dom, &st, n)?;
    let [_, _, vw, vh] = g.vb;
    let root = &dom[n];
    let pos = |v: Option<f32>| v.filter(|x| *x > 0.0);
    let (w, h) = match (pos(px_attr(root, "width")), pos(px_attr(root, "height"))) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * vh / vw),
        (None, Some(h)) => (h * vw / vh, h),
        (None, None) => (vw, vh),
    };
    Some((g, w.ceil().clamp(1.0, 2048.0) as u32, h.ceil().clamp(1.0, 2048.0) as u32))
}

/// Собственный размер svg-файла.
pub fn file_size(bytes: &[u8]) -> Option<(u32, u32)> {
    parse_file(bytes).map(|(_, w, h)| (w, h))
}

/// Svg-файл, нарисованный в картинку своего собственного размера (для `<img src="….svg">`).
pub fn file_img(bytes: &[u8]) -> Option<crate::paint::Img> {
    let (g, w, h) = parse_file(bytes)?;
    Some(raster(&g, w, h))
}

/// Svg-файл, нарисованный в картинку заданного размера.
pub fn file_img_at(bytes: &[u8], w: u32, h: u32) -> Option<crate::paint::Img> {
    let (g, _, _) = parse_file(bytes)?;
    Some(raster(&g, w, h))
}

/// Что дочерние элементы получают от родителя.
#[derive(Clone, Copy)]
struct Inherited<'a> {
    m: M,
    fill: &'a str,
    fill_op: f32,
    stroke: &'a str,
    stroke_op: f32,
    sw: f32,
    cap: Cap,
    join: Join,
    miter: f32,
    dash: &'a str,
    dash_off: f32,
    /// непрозрачность группы (перемножается с родительской)
    opacity: f32,
    evenodd: bool,
}

fn walk(dom: &[Node], st: &[Style], n: usize, inh: Inherited, out: &mut Vec<Shape>) {
    let nd = &dom[n];
    if NOT_DRAWN.contains(&nd.tag.as_str())
        || prop(nd, "display") == Some("none")
        || prop(nd, "visibility") == Some("hidden")
    {
        return;
    }
    let me = Inherited {
        m: nd.attr("transform").map_or(inh.m, |t| inh.m.mul(transform(t))),
        fill: prop(nd, "fill").unwrap_or(inh.fill),
        fill_op: num_prop(nd, "fill-opacity").unwrap_or(inh.fill_op),
        stroke: prop(nd, "stroke").unwrap_or(inh.stroke),
        stroke_op: num_prop(nd, "stroke-opacity").unwrap_or(inh.stroke_op),
        sw: num_prop(nd, "stroke-width").unwrap_or(inh.sw),
        cap: prop(nd, "stroke-linecap").map_or(inh.cap, |v| match v {
            "round" => Cap::Round,
            "square" => Cap::Square,
            _ => Cap::Butt,
        }),
        join: prop(nd, "stroke-linejoin").map_or(inh.join, |v| match v {
            "round" => Join::Round,
            "bevel" => Join::Bevel,
            _ => Join::Miter,
        }),
        miter: num_prop(nd, "stroke-miterlimit").unwrap_or(inh.miter),
        dash: prop(nd, "stroke-dasharray").unwrap_or(inh.dash),
        dash_off: num_prop(nd, "stroke-dashoffset").unwrap_or(inh.dash_off),
        opacity: inh.opacity * num_prop(nd, "opacity").unwrap_or(1.0),
        evenodd: prop(nd, "fill-rule").map_or(inh.evenodd, |v| v == "evenodd"),
    };
    let is_text = nd.tag == "text";
    let geo = if is_text { text_geometry(dom, st, n) } else { element_polys(nd) };
    if !geo.is_empty() && me.fill != "none" && me.fill != "transparent" {
        if let Some(c) = paint_color(me.fill, st[n].color) {
            out.push(Shape {
                polys: geo.iter().map(|(p, _)| p.iter().map(|&q| me.m.ap(q)).collect()).collect(),
                color: (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32,
                alpha: me.opacity * me.fill_op * c[3] as f32 / 255.0,
                evenodd: me.evenodd,
            });
        }
    }
    if !geo.is_empty() && me.stroke != "none" && me.stroke != "transparent" && me.sw > 0.0 {
        if let Some(c) = paint_color(me.stroke, st[n].color) {
            let style = stroke::Style {
                hw: me.sw / 2.0,
                cap: me.cap,
                join: me.join,
                miter: me.miter.max(1.0),
                dash: stroke::dash_pattern(me.dash),
                dash_off: me.dash_off,
            };
            let polys = stroke::stroke(&geo, &style);
            if !polys.is_empty() {
                out.push(Shape {
                    polys: polys.into_iter().map(|p| p.into_iter().map(|q| me.m.ap(q)).collect()).collect(),
                    color: (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32,
                    alpha: me.opacity * me.stroke_op * c[3] as f32 / 255.0,
                    evenodd: false,
                });
            }
        }
    }
    // текст рисуется целиком элементом text, его дети-текст уже учтены
    if is_text {
        return;
    }
    for &k in &nd.kids {
        if dom[k].is_el() {
            walk(dom, st, k, me, out);
        }
    }
}

/// Контуры элемента text: глифы его содержимого по первым x и y.
fn text_geometry(dom: &[Node], st: &[Style], n: usize) -> Vec<(Vec<Pt>, bool)> {
    let nd = &dom[n];
    let mut s = String::new();
    text_content(dom, n, &mut s);
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        return vec![];
    }
    let first = |a: &str| nd.attr(a).and_then(|v| nums(v).first().copied()).unwrap_or(0.0);
    let size = num_prop(nd, "font-size").unwrap_or(st[n].font_size);
    let bold = matches!(prop(nd, "font-weight"), Some("bold" | "bolder" | "600" | "700" | "800" | "900")) || (prop(nd, "font-weight").is_none() && st[n].bold);
    let italic = matches!(prop(nd, "font-style"), Some("italic" | "oblique")) || (prop(nd, "font-style").is_none() && st[n].italic);
    let anchor = match prop(nd, "text-anchor") {
        Some("middle") => 1,
        Some("end") => 2,
        _ => 0,
    };
    text::glyphs(&s, first("x"), first("y"), size, bold, italic, anchor)
}

/// Контуры самого элемента (без детей) в координатах его родителя: точки и признак замкнутости.
fn element_polys(nd: &Node) -> Vec<(Vec<Pt>, bool)> {
    let f = |a: &str| px_attr(nd, a).unwrap_or(0.0);
    match nd.tag.as_str() {
        "path" => nd.attr("d").map(path::path).unwrap_or_default(),
        "rect" => rect(f("x"), f("y"), f("width"), f("height"), f("rx"), f("ry")),
        "circle" => {
            let r = f("r");
            if r > 0.0 { vec![(path::ellipse(f("cx"), f("cy"), r, r), true)] } else { vec![] }
        }
        "ellipse" => {
            let (rx, ry) = (f("rx"), f("ry"));
            if rx > 0.0 && ry > 0.0 { vec![(path::ellipse(f("cx"), f("cy"), rx, ry), true)] } else { vec![] }
        }
        "polygon" | "polyline" => {
            let v = nums(nd.attr("points").unwrap_or(""));
            let pts: Vec<Pt> = v.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0], c[1])).collect();
            if pts.is_empty() { vec![] } else { vec![(pts, nd.tag == "polygon")] }
        }
        "line" => vec![(vec![(f("x1"), f("y1")), (f("x2"), f("y2"))], false)],
        _ => vec![],
    }
}

/// Прямоугольник, при `rx`/`ry` — со скруглёнными углами.
fn rect(x: f32, y: f32, w: f32, h: f32, mut rx: f32, mut ry: f32) -> Vec<(Vec<Pt>, bool)> {
    if rx == 0.0 {
        rx = ry;
    }
    if ry == 0.0 {
        ry = rx;
    }
    rx = rx.min(w / 2.0);
    ry = ry.min(h / 2.0);
    if rx > 0.0 {
        let mut v = vec![(x + rx, y)];
        let corner = |v: &mut Vec<Pt>, from: Pt, to: Pt| path::arc(v, from, rx, ry, 0.0, false, true, to);
        corner(&mut v, (x + w - rx, y), (x + w, y + ry));
        v.push((x + w, y + h - ry));
        corner(&mut v, (x + w, y + h - ry), (x + w - rx, y + h));
        v.push((x + rx, y + h));
        corner(&mut v, (x + rx, y + h), (x, y + h - ry));
        v.push((x, y + ry));
        corner(&mut v, (x, y + ry), (x + rx, y));
        vec![(v, true)]
    } else if w > 0.0 && h > 0.0 {
        vec![(vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)], true)]
    } else {
        vec![]
    }
}
