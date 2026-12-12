// Рисование встроенных SVG (значки): контуры path/rect/circle/ellipse/polygon/line,
// заливка цветом (fill, currentColor), прозрачность, преобразования transform.
// Растеризация с 16 отсчётами на пиксель (сглаживание), правило nonzero или evenodd.
use crate::html::Node;
use crate::paint::Img;
use crate::style::{parse_color, Style};

type Pt = (f32, f32);
#[derive(Clone, Copy)]
struct M([f32; 6]); // a b c d e f: x' = a x + c y + e, y' = b x + d y + f
impl M {
    const ID: M = M([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    fn mul(self, o: M) -> M {
        let (a, b) = (self.0, o.0);
        M([
            a[0] * b[0] + a[2] * b[1],
            a[1] * b[0] + a[3] * b[1],
            a[0] * b[2] + a[2] * b[3],
            a[1] * b[2] + a[3] * b[3],
            a[0] * b[4] + a[2] * b[5] + a[4],
            a[1] * b[4] + a[3] * b[5] + a[5],
        ])
    }
    fn ap(&self, p: Pt) -> Pt {
        let a = self.0;
        (a[0] * p.0 + a[2] * p.1 + a[4], a[1] * p.0 + a[3] * p.1 + a[5])
    }
}

pub struct Shape {
    polys: Vec<Vec<Pt>>,
    color: u32,
    alpha: f32,
    evenodd: bool,
}
pub struct Svg {
    vb: [f32; 4],
    shapes: Vec<Shape>,
}

fn nums(s: &str) -> Vec<f32> {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() || c == b'-' || c == b'+' || c == b'.' {
            let st = i;
            i += 1;
            let mut dot = c == b'.';
            let mut exp = false;
            while i < b.len() {
                let d = b[i];
                if d.is_ascii_digit() {
                    i += 1;
                } else if d == b'.' && !dot && !exp {
                    dot = true;
                    i += 1;
                } else if (d == b'e' || d == b'E') && !exp {
                    exp = true;
                    i += 1;
                    if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
                        i += 1;
                    }
                } else {
                    break;
                }
            }
            if let Ok(x) = s[st..i].parse() {
                out.push(x);
            }
        } else {
            i += 1;
        }
    }
    out
}

fn transform(s: &str) -> M {
    let mut m = M::ID;
    for part in s.split(')') {
        let Some((name, args)) = part.split_once('(') else { continue };
        let a = nums(args);
        let g = |i: usize, d: f32| a.get(i).copied().unwrap_or(d);
        let t = match name.trim().trim_start_matches(',').trim() {
            "matrix" if a.len() >= 6 => M([a[0], a[1], a[2], a[3], a[4], a[5]]),
            "translate" => M([1.0, 0.0, 0.0, 1.0, g(0, 0.0), g(1, 0.0)]),
            "scale" => {
                let sx = g(0, 1.0);
                M([sx, 0.0, 0.0, g(1, sx), 0.0, 0.0])
            }
            "rotate" => {
                let (s, c) = g(0, 0.0).to_radians().sin_cos();
                let (cx, cy) = (g(1, 0.0), g(2, 0.0));
                M([1.0, 0.0, 0.0, 1.0, cx, cy]).mul(M([c, s, -s, c, 0.0, 0.0])).mul(M([1.0, 0.0, 0.0, 1.0, -cx, -cy]))
            }
            "skewX" => M([1.0, 0.0, g(0, 0.0).to_radians().tan(), 1.0, 0.0, 0.0]),
            "skewY" => M([1.0, g(0, 0.0).to_radians().tan(), 0.0, 1.0, 0.0, 0.0]),
            _ => M::ID,
        };
        m = m.mul(t);
    }
    m
}

// контур path d → ломаные (кривые и дуги разбиваются на отрезки)
fn path(d: &str) -> Vec<Vec<Pt>> {
    let b = d.as_bytes();
    let mut i = 0;
    let mut polys: Vec<Vec<Pt>> = vec![];
    let mut cur: Vec<Pt> = vec![];
    let (mut x, mut y) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0, 0.0);
    let mut last_c: Option<Pt> = None;
    let mut last_q: Option<Pt> = None;
    let mut cmd = b'M';
    let num = |i: &mut usize| -> Option<f32> {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',' || b[*i] == b'\n' || b[*i] == b'\t' || b[*i] == b'\r') {
            *i += 1;
        }
        let st = *i;
        if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
            *i += 1;
        }
        let mut dot = false;
        let mut dig = false;
        while *i < b.len() {
            let c = b[*i];
            if c.is_ascii_digit() {
                dig = true;
                *i += 1;
            } else if c == b'.' && !dot {
                dot = true;
                *i += 1;
            } else {
                break;
            }
        }
        if !dig {
            *i = st;
            return None;
        }
        if *i < b.len() && (b[*i] == b'e' || b[*i] == b'E') {
            let save = *i;
            *i += 1;
            if *i < b.len() && (b[*i] == b'-' || b[*i] == b'+') {
                *i += 1;
            }
            let s2 = *i;
            while *i < b.len() && b[*i].is_ascii_digit() {
                *i += 1;
            }
            if *i == s2 {
                *i = save;
            }
        }
        d[st..*i].parse().ok()
    };
    let flag = |i: &mut usize| -> Option<bool> {
        while *i < b.len() && (b[*i] == b' ' || b[*i] == b',') {
            *i += 1;
        }
        if *i < b.len() && (b[*i] == b'0' || b[*i] == b'1') {
            *i += 1;
            Some(b[*i - 1] == b'1')
        } else {
            None
        }
    };
    let cubic = |cur: &mut Vec<Pt>, p0: Pt, p1: Pt, p2: Pt, p3: Pt| {
        let n = 10;
        for k in 1..=n {
            let t = k as f32 / n as f32;
            let u = 1.0 - t;
            cur.push((
                u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0,
                u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1,
            ));
        }
    };
    loop {
        while i < b.len() && (b[i] == b' ' || b[i] == b',' || b[i] == b'\n' || b[i] == b'\t' || b[i] == b'\r') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        if b[i].is_ascii_alphabetic() {
            cmd = b[i];
            i += 1;
            if cmd == b'Z' || cmd == b'z' {
                if !cur.is_empty() {
                    polys.push(std::mem::take(&mut cur));
                }
                x = sx;
                y = sy;
                last_c = None;
                last_q = None;
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        let (ox, oy) = if rel { (x, y) } else { (0.0, 0.0) };
        let start = i;
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let (Some(a), Some(c)) = (num(&mut i), num(&mut i)) else { break };
                if !cur.is_empty() {
                    polys.push(std::mem::take(&mut cur));
                }
                x = ox + a;
                y = oy + c;
                sx = x;
                sy = y;
                cur.push((x, y));
                cmd = if rel { b'l' } else { b'L' };
                last_c = None;
                last_q = None;
            }
            b'L' => {
                let (Some(a), Some(c)) = (num(&mut i), num(&mut i)) else { break };
                x = ox + a;
                y = oy + c;
                cur.push((x, y));
                last_c = None;
                last_q = None;
            }
            b'H' => {
                let Some(a) = num(&mut i) else { break };
                x = ox + a;
                cur.push((x, y));
                last_c = None;
                last_q = None;
            }
            b'V' => {
                let Some(a) = num(&mut i) else { break };
                y = (if rel { y } else { 0.0 }) + a;
                cur.push((x, y));
                last_c = None;
                last_q = None;
            }
            b'C' => {
                let v: Vec<f32> = (0..6).filter_map(|_| num(&mut i)).collect();
                if v.len() < 6 {
                    break;
                }
                let p1 = (ox + v[0], oy + v[1]);
                let p2 = (ox + v[2], oy + v[3]);
                let p3 = (ox + v[4], oy + v[5]);
                if cur.is_empty() {
                    cur.push((x, y));
                }
                cubic(&mut cur, (x, y), p1, p2, p3);
                last_c = Some(p2);
                last_q = None;
                x = p3.0;
                y = p3.1;
            }
            b'S' => {
                let v: Vec<f32> = (0..4).filter_map(|_| num(&mut i)).collect();
                if v.len() < 4 {
                    break;
                }
                let p1 = last_c.map_or((x, y), |c| (2.0 * x - c.0, 2.0 * y - c.1));
                let p2 = (ox + v[0], oy + v[1]);
                let p3 = (ox + v[2], oy + v[3]);
                if cur.is_empty() {
                    cur.push((x, y));
                }
                cubic(&mut cur, (x, y), p1, p2, p3);
                last_c = Some(p2);
                last_q = None;
                x = p3.0;
                y = p3.1;
            }
            b'Q' | b'T' => {
                let q = if cmd.to_ascii_uppercase() == b'Q' {
                    let v: Vec<f32> = (0..2).filter_map(|_| num(&mut i)).collect();
                    if v.len() < 2 {
                        break;
                    }
                    (ox + v[0], oy + v[1])
                } else {
                    last_q.map_or((x, y), |c| (2.0 * x - c.0, 2.0 * y - c.1))
                };
                let (Some(a), Some(c)) = (num(&mut i), num(&mut i)) else { break };
                let p3 = (ox + a, oy + c);
                let p1 = (x + 2.0 / 3.0 * (q.0 - x), y + 2.0 / 3.0 * (q.1 - y));
                let p2 = (p3.0 + 2.0 / 3.0 * (q.0 - p3.0), p3.1 + 2.0 / 3.0 * (q.1 - p3.1));
                if cur.is_empty() {
                    cur.push((x, y));
                }
                cubic(&mut cur, (x, y), p1, p2, p3);
                last_q = Some(q);
                last_c = None;
                x = p3.0;
                y = p3.1;
            }
            b'A' => {
                let (Some(rx), Some(ry), Some(rot)) = (num(&mut i), num(&mut i), num(&mut i)) else { break };
                let (Some(large), Some(sweep)) = (flag(&mut i), flag(&mut i)) else { break };
                let (Some(a), Some(c)) = (num(&mut i), num(&mut i)) else { break };
                let (x2, y2) = (ox + a, oy + c);
                if cur.is_empty() {
                    cur.push((x, y));
                }
                arc(&mut cur, (x, y), rx.abs(), ry.abs(), rot, large, sweep, (x2, y2));
                x = x2;
                y = y2;
                last_c = None;
                last_q = None;
            }
            _ => {
                i += 1;
            }
        }
        if i == start {
            i += 1;
        }
    }
    if !cur.is_empty() {
        polys.push(cur);
    }
    polys
}

// дуга эллипса по концам (как в спецификации SVG, раздел F.6)
fn arc(out: &mut Vec<Pt>, p1: Pt, mut rx: f32, mut ry: f32, rot: f32, large: bool, sweep: bool, p2: Pt) {
    if rx == 0.0 || ry == 0.0 || (p1.0 == p2.0 && p1.1 == p2.1) {
        out.push(p2);
        return;
    }
    let (s, c) = rot.to_radians().sin_cos();
    let (dx, dy) = ((p1.0 - p2.0) / 2.0, (p1.1 - p2.1) / 2.0);
    let (x1, y1) = (c * dx + s * dy, -s * dx + c * dy);
    let l = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if l > 1.0 {
        let k = l.sqrt();
        rx *= k;
        ry *= k;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = (num / den).max(0.0).sqrt();
    if large == sweep {
        co = -co;
    }
    let (cx1, cy1) = (co * rx * y1 / ry, -co * ry * x1 / rx);
    let (cx, cy) = (c * cx1 - s * cy1 + (p1.0 + p2.0) / 2.0, s * cx1 + c * cy1 + (p1.1 + p2.1) / 2.0);
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| {
        let a = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
        a
    };
    let t1 = ang(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut dt = ang((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry);
    if !sweep && dt > 0.0 {
        dt -= std::f32::consts::TAU;
    } else if sweep && dt < 0.0 {
        dt += std::f32::consts::TAU;
    }
    let n = ((dt.abs() / (std::f32::consts::PI / 12.0)).ceil() as usize).max(2);
    for k in 1..=n {
        let t = t1 + dt * k as f32 / n as f32;
        let (st, ct) = t.sin_cos();
        out.push((cx + rx * ct * c - ry * st * s, cy + rx * ct * s + ry * st * c));
    }
}

fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Pt> {
    let n = 48;
    (0..n)
        .map(|k| {
            let t = k as f32 / n as f32 * std::f32::consts::TAU;
            (cx + rx * t.cos(), cy + ry * t.sin())
        })
        .collect()
}

// свойство: атрибут или запись в style="…"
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

/// Собрать фигуры svg-элемента n.
pub fn collect(dom: &[Node], st: &[Style], n: usize) -> Option<Svg> {
    let root = &dom[n];
    let vb = root
        .attr("viewbox")
        .map(nums)
        .filter(|v| v.len() == 4 && v[2] > 0.0 && v[3] > 0.0)
        .map(|v| [v[0], v[1], v[2], v[3]]);
    let num = |a: &str| root.attr(a).and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok());
    let vb = vb.unwrap_or([0.0, 0.0, num("width").unwrap_or(24.0), num("height").unwrap_or(24.0)]);
    // наследуемые от предков svg свойства (fill у обёртки, как делает YouTube)
    let mut inh_fill: Option<String> = None;
    let mut p = root.parent;
    let mut hops = 0;
    while p != 0 && hops < 8 {
        if let Some(f) = prop(&dom[p], "fill") {
            inh_fill = Some(f.to_string());
            break;
        }
        if dom[p].parent == p {
            break;
        }
        p = dom[p].parent;
        hops += 1;
    }
    let mut shapes = vec![];
    walk(dom, st, n, M::ID, inh_fill.as_deref().unwrap_or("black"), 1.0, false, &mut shapes);
    if shapes.is_empty() {
        return None;
    }
    Some(Svg { vb, shapes })
}

fn walk(dom: &[Node], st: &[Style], n: usize, m: M, fill: &str, op: f32, eo: bool, out: &mut Vec<Shape>) {
    let nd = &dom[n];
    let tag = nd.tag.as_str();
    if matches!(
        tag,
        "defs"
            | "clippath"
            | "mask"
            | "symbol"
            | "lineargradient"
            | "radialgradient"
            | "pattern"
            | "filter"
            | "style"
            | "title"
            | "desc"
            | "metadata"
            | "text"
    ) {
        return;
    }
    if prop(nd, "display") == Some("none") || prop(nd, "visibility") == Some("hidden") {
        return;
    }
    let m = match nd.attr("transform") {
        Some(t) => m.mul(transform(t)),
        None => m,
    };
    let fill = prop(nd, "fill").unwrap_or(fill);
    let op = op
        * prop(nd, "opacity").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0)
        * prop(nd, "fill-opacity").and_then(|v| v.parse::<f32>().ok()).unwrap_or(1.0);
    let eo = prop(nd, "fill-rule").map_or(eo, |v| v == "evenodd");
    let f = |a: &str| nd.attr(a).and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok()).unwrap_or(0.0);
    let polys: Vec<Vec<Pt>> = match tag {
        "path" => nd.attr("d").map(path).unwrap_or_default(),
        "rect" => {
            let (x, y, w, h) = (f("x"), f("y"), f("width"), f("height"));
            let (mut rx, mut ry) = (f("rx"), f("ry"));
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
                arc(&mut v, (x + w - rx, y), rx, ry, 0.0, false, true, (x + w, y + ry));
                v.push((x + w, y + h - ry));
                arc(&mut v, (x + w, y + h - ry), rx, ry, 0.0, false, true, (x + w - rx, y + h));
                v.push((x + rx, y + h));
                arc(&mut v, (x + rx, y + h), rx, ry, 0.0, false, true, (x, y + h - ry));
                v.push((x, y + ry));
                arc(&mut v, (x, y + ry), rx, ry, 0.0, false, true, (x + rx, y));
                vec![v]
            } else if w > 0.0 && h > 0.0 {
                vec![vec![(x, y), (x + w, y), (x + w, y + h), (x, y + h)]]
            } else {
                vec![]
            }
        }
        "circle" => {
            let r = f("r");
            if r > 0.0 {
                vec![ellipse(f("cx"), f("cy"), r, r)]
            } else {
                vec![]
            }
        }
        "ellipse" => {
            let (rx, ry) = (f("rx"), f("ry"));
            if rx > 0.0 && ry > 0.0 {
                vec![ellipse(f("cx"), f("cy"), rx, ry)]
            } else {
                vec![]
            }
        }
        "polygon" | "polyline" => {
            let v = nums(nd.attr("points").unwrap_or(""));
            vec![v.chunks(2).filter(|c| c.len() == 2).map(|c| (c[0], c[1])).collect()]
        }
        _ => vec![],
    };
    if !polys.is_empty() && fill != "none" && fill != "transparent" {
        let col = if fill.eq_ignore_ascii_case("currentcolor") {
            Some(st[n].color)
        } else if fill.starts_with("url(") {
            Some(st[n].color)
        }
        // градиент: пока сплошной цвет текста
        else {
            parse_color(fill, st[n].color)
        };
        if let Some(c) = col {
            let polys = polys.into_iter().map(|p| p.into_iter().map(|q| m.ap(q)).collect()).collect();
            out.push(Shape {
                polys,
                color: (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32,
                alpha: op * c[3] as f32 / 255.0,
                evenodd: eo,
            });
        }
    }
    for &k in &nd.kids {
        if dom[k].is_el() {
            walk(dom, st, k, m, fill, op, eo, out);
        }
    }
}

/// Нарисовать svg в картинку w×h пикселей (viewBox вписан с сохранением пропорций, по центру).
pub fn raster(svg: &Svg, w: u32, h: u32) -> Img {
    let (w, h) = (w.max(1).min(4096), h.max(1).min(4096));
    let mut px = vec![0u32; (w * h) as usize];
    let mut al = vec![0u8; (w * h) as usize];
    let [vx, vy, vw, vh] = svg.vb;
    let k = (w as f32 / vw).min(h as f32 / vh);
    let (ox, oy) = ((w as f32 - vw * k) / 2.0 - vx * k, (h as f32 - vh * k) / 2.0 - vy * k);
    const S: usize = 4; // отсчётов по каждой оси
    let mut cov = vec![0f32; w as usize];
    for sh in &svg.shapes {
        let edges: Vec<(f32, f32, f32, f32)> = sh
            .polys
            .iter()
            .flat_map(|p| {
                let p: Vec<Pt> = p.iter().map(|&(x, y)| (x * k + ox, y * k + oy)).collect();
                (0..p.len())
                    .map(move |i| {
                        let a = p[i];
                        let b = p[(i + 1) % p.len()];
                        (a.0, a.1, b.0, b.1)
                    })
                    .collect::<Vec<_>>()
            })
            .filter(|e| e.1 != e.3)
            .collect();
        if edges.is_empty() {
            continue;
        }
        let ymin = edges.iter().map(|e| e.1.min(e.3)).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
        let ymax = edges.iter().map(|e| e.1.max(e.3)).fold(f32::MIN, f32::max).ceil().min(h as f32) as u32;
        let mut xs: Vec<(f32, i32)> = vec![];
        for y in ymin..ymax {
            cov.iter_mut().for_each(|c| *c = 0.0);
            for sy in 0..S {
                let fy = y as f32 + (sy as f32 + 0.5) / S as f32;
                xs.clear();
                for e in &edges {
                    let (y0, y1) = (e.1.min(e.3), e.1.max(e.3));
                    if fy < y0 || fy >= y1 {
                        continue;
                    }
                    let t = (fy - e.1) / (e.3 - e.1);
                    xs.push((e.0 + t * (e.2 - e.0), if e.3 > e.1 { 1 } else { -1 }));
                }
                if xs.len() < 2 {
                    continue;
                }
                xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
                let mut wind = 0;
                for j in 0..xs.len() - 1 {
                    wind += xs[j].1;
                    let inside = if sh.evenodd { (j + 1) % 2 == 1 } else { wind != 0 };
                    if !inside {
                        continue;
                    }
                    // отрезок [a, b) по горизонтали: точное покрытие пикселей
                    let (a, b) = (xs[j].0.max(0.0), xs[j + 1].0.min(w as f32));
                    if b <= a {
                        continue;
                    }
                    let (ia, ib) = (a.floor() as usize, (b.ceil() as usize).min(w as usize));
                    for x in ia..ib {
                        let l = (x as f32).max(a);
                        let r = ((x + 1) as f32).min(b);
                        if r > l {
                            cov[x] += (r - l) / S as f32;
                        }
                    }
                }
            }
            for x in 0..w as usize {
                let c = cov[x].min(1.0) * sh.alpha;
                if c <= 0.0 {
                    continue;
                }
                let i = y as usize * w as usize + x;
                let da = al[i] as f32 / 255.0;
                let oa = c + da * (1.0 - c);
                let mix = |sh2: u32| {
                    let s = ((sh.color >> sh2) & 255) as f32;
                    let d = ((px[i] >> sh2) & 255) as f32;
                    (((s * c + d * da * (1.0 - c)) / oa).round() as u32) << sh2
                };
                px[i] = mix(16) | mix(8) | mix(0);
                al[i] = (oa * 255.0).round() as u8;
            }
        }
    }
    Img { w, h, px, al }
}
