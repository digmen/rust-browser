//! Встроенные SVG (значки): контуры path/rect/circle/ellipse/polygon/line, заливка цветом
//! (fill, currentColor), прозрачность, преобразования transform.
//! `geom` — матрицы и числа, `path` — контуры, `raster` — закраска (сглаживание 4×4, nonzero и evenodd).

mod geom;
mod path;
mod raster;

use crate::html::Node;
use crate::style::{parse_color, Style};
use geom::{nums, transform, Pt, M};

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

/// Теги, внутри которых ничего не рисуется (описания, шаблоны, текст).
const NOT_DRAWN: &[&str] = &[
    "defs", "clippath", "mask", "symbol", "lineargradient", "radialgradient", "pattern", "filter", "style", "title",
    "desc", "metadata", "text",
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

/// Собрать фигуры svg-элемента n.
pub fn collect(dom: &[Node], st: &[Style], n: usize) -> Option<Svg> {
    let root = &dom[n];
    let vb = root
        .attr("viewbox")
        .map(nums)
        .filter(|v| v.len() == 4 && v[2] > 0.0 && v[3] > 0.0)
        .map(|v| [v[0], v[1], v[2], v[3]])
        .unwrap_or([0.0, 0.0, px_attr(root, "width").unwrap_or(24.0), px_attr(root, "height").unwrap_or(24.0)]);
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
    let start = Inherited { m: M::ID, fill: inh_fill.unwrap_or("black"), opacity: 1.0, evenodd: false };
    walk(dom, st, n, start, &mut shapes);
    (!shapes.is_empty()).then_some(Svg { vb, shapes })
}

/// Что дочерние элементы получают от родителя.
#[derive(Clone, Copy)]
struct Inherited<'a> {
    m: M,
    fill: &'a str,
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
        opacity: inh.opacity
            * prop(nd, "opacity").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0)
            * prop(nd, "fill-opacity").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0),
        evenodd: prop(nd, "fill-rule").map_or(inh.evenodd, |v| v == "evenodd"),
    };
    let polys = element_polys(nd);
    if !polys.is_empty() && me.fill != "none" && me.fill != "transparent" {
        // currentColor и градиент (url(...)) — пока сплошной цвет текста
        let c = if me.fill.eq_ignore_ascii_case("currentcolor") || me.fill.starts_with("url(") {
            Some(st[n].color)
        } else {
            parse_color(me.fill, st[n].color)
        };
        if let Some(c) = c {
            out.push(Shape {
                polys: polys.into_iter().map(|p| p.into_iter().map(|q| me.m.ap(q)).collect()).collect(),
                color: (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32,
                alpha: me.opacity * c[3] as f32 / 255.0,
                evenodd: me.evenodd,
            });
        }
    }
    for &k in &nd.kids {
        if dom[k].is_el() {
            walk(dom, st, k, me, out);
        }
    }
}

/// Контуры самого элемента (без детей) в координатах его родителя.
fn element_polys(nd: &Node) -> Vec<Vec<Pt>> {
    let f = |a: &str| px_attr(nd, a).unwrap_or(0.0);
    match nd.tag.as_str() {
        "path" => nd.attr("d").map(path::path).unwrap_or_default(),
        "rect" => rect(f("x"), f("y"), f("width"), f("height"), f("rx"), f("ry")),
        "circle" => {
            let r = f("r");
            if r > 0.0 { vec![path::ellipse(f("cx"), f("cy"), r, r)] } else { vec![] }
        }
        "ellipse" => {
            let (rx, ry) = (f("rx"), f("ry"));
            if rx > 0.0 && ry > 0.0 { vec![path::ellipse(f("cx"), f("cy"), rx, ry)] } else { vec![] }
        }
        "polygon" | "polyline" => {
            let v = nums(nd.attr("points").unwrap_or(""));
            vec![v.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0], c[1])).collect()]
        }
        _ => vec![],
    }
}

/// Прямоугольник, при `rx`/`ry` — со скруглёнными углами.
fn rect(x: f32, y: f32, w: f32, h: f32, mut rx: f32, mut ry: f32) -> Vec<Vec<Pt>> {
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
        vec![v]
    } else if w > 0.0 && h > 0.0 {
        vec![vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)]]
    } else {
        vec![]
    }
}
