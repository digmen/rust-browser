//! Эффекты коробки: `filter` (blur, grayscale) и `clip-path` (inset, circle, ellipse, polygon).

use super::values::{parse_len, Ctx};
use super::Val;

/// Длина в фигуре: пиксели или доля размера коробки (проценты хранятся как 0..100).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LenP {
    Px(f32),
    Pct(f32),
}

impl LenP {
    /// Значение в пикселях; `base` — размер коробки по этой оси.
    pub fn at(self, base: f32) -> f32 {
        match self {
            LenP::Px(v) => v,
            LenP::Pct(p) => base * p / 100.0,
        }
    }
}

/// Фигура `clip-path`; проценты считаются от коробки элемента (граница по рамке).
#[derive(Clone, Debug, PartialEq)]
pub enum ClipShape {
    /// inset(отступы round радиус): отступы сверху, справа, снизу, слева
    Inset { t: LenP, r: LenP, b: LenP, l: LenP, rad: LenP },
    /// circle(радиус at x y); `None` — ближайшая сторона
    Circle { r: Option<LenP>, cx: LenP, cy: LenP },
    /// ellipse(rx ry at x y); `None` — ближайшая сторона
    Ellipse { rx: Option<LenP>, ry: Option<LenP>, cx: LenP, cy: LenP },
    /// polygon(точки): каждая точка — (x, y)
    Polygon(Vec<(LenP, LenP)>),
}

/// `filter`: размытие (сигма в px) и обесцвечивание (0..1). Остальные функции пока не разбираем.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Filter {
    pub blur: f32,
    pub gray: f32,
}

fn lenp(t: &str, c: &Ctx) -> Option<LenP> {
    match parse_len(t, c)? {
        Val::Px(v) => Some(LenP::Px(v)),
        Val::Pct(p) => Some(LenP::Pct(p)),
        _ => None,
    }
}

/// Пары `имя(аргументы)` подряд, например `grayscale(1) blur(2px)`.
fn funcs(v: &str) -> Vec<(&str, &str)> {
    let mut out = vec![];
    let mut rest = v.trim();
    while let Some(open) = rest.find('(') {
        let name = rest[..open].trim();
        let Some(close) = rest[open..].find(')') else { break };
        out.push((name, &rest[open + 1..open + close]));
        rest = rest[open + close + 1..].trim_start();
    }
    out
}

/// Разбирает `filter`. Неизвестные функции пропускаются.
pub fn parse_filter(v: &str, c: &Ctx) -> Filter {
    let mut f = Filter::default();
    for (name, args) in funcs(v) {
        let a = args.trim();
        match name {
            "blur" => {
                if let Some(LenP::Px(x)) = lenp(a, c) {
                    f.blur = x.max(0.0);
                }
            }
            "grayscale" => {
                let n = match a.strip_suffix('%') {
                    Some(p) => p.trim().parse::<f32>().ok().map(|x| x / 100.0),
                    None => a.parse::<f32>().ok(),
                };
                if let Some(n) = n {
                    f.gray = n.clamp(0.0, 1.0);
                }
            }
            _ => {}
        }
    }
    f
}

/// Ключевое слово или длина положения (`center`, `left`, `50%`, `10px`).
fn pos_val(t: &str, c: &Ctx) -> Option<LenP> {
    match t {
        "left" | "top" => Some(LenP::Pct(0.0)),
        "center" => Some(LenP::Pct(50.0)),
        "right" | "bottom" => Some(LenP::Pct(100.0)),
        _ => lenp(t, c),
    }
}

/// Положение `at x y` (после слова `at`): по умолчанию центр.
fn position(s: &str, c: &Ctx) -> (LenP, LenP) {
    let t: Vec<&str> = s.split_ascii_whitespace().collect();
    let x = t.first().and_then(|a| pos_val(a, c)).unwrap_or(LenP::Pct(50.0));
    let y = t.get(1).and_then(|a| pos_val(a, c)).unwrap_or(LenP::Pct(50.0));
    (x, y)
}

/// Делит `фигура at положение` на две части; `at` может стоять в начале.
fn split_at_pos(s: &str) -> (&str, &str) {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix("at ") {
        return ("", rest);
    }
    match s.split_once(" at ") {
        Some((a, b)) => (a.trim(), b.trim()),
        None => (s, ""),
    }
}

/// Разбирает `clip-path`. `none` и неизвестные фигуры дают `None` (обрезки нет).
pub fn parse_clip(v: &str, c: &Ctx) -> Option<ClipShape> {
    let f = funcs(v);
    let (name, args) = *f.first()?;
    let args = args.trim();
    match name {
        "inset" => {
            let (box_part, round) = match args.split_once(" round ") {
                Some((a, b)) => (a, Some(b)),
                None => (args, None),
            };
            let vs: Vec<LenP> = box_part.split_ascii_whitespace().filter_map(|t| lenp(t, c)).collect();
            if vs.is_empty() {
                return None;
            }
            let (t, r, b, l) = match vs.len() {
                1 => (vs[0], vs[0], vs[0], vs[0]),
                2 => (vs[0], vs[1], vs[0], vs[1]),
                3 => (vs[0], vs[1], vs[2], vs[1]),
                _ => (vs[0], vs[1], vs[2], vs[3]),
            };
            let rad = round
                .and_then(|s| s.split_ascii_whitespace().next())
                .and_then(|s| lenp(s, c))
                .unwrap_or(LenP::Px(0.0));
            Some(ClipShape::Inset { t, r, b, l, rad })
        }
        "circle" => {
            let (shape, pos) = split_at_pos(args);
            let r = shape.split_ascii_whitespace().next().and_then(|s| lenp(s, c));
            let (cx, cy) = position(pos, c);
            Some(ClipShape::Circle { r, cx, cy })
        }
        "ellipse" => {
            let (shape, pos) = split_at_pos(args);
            let mut it = shape.split_ascii_whitespace();
            let rx = it.next().and_then(|s| lenp(s, c));
            let ry = it.next().and_then(|s| lenp(s, c));
            let (cx, cy) = position(pos, c);
            Some(ClipShape::Ellipse { rx, ry, cx, cy })
        }
        "polygon" => {
            let mut parts: Vec<&str> = args.split(',').map(str::trim).collect();
            if let Some(first) = parts.first_mut() {
                let mut head: &str = *first;
                for kw in ["evenodd", "nonzero"] {
                    if let Some(rest) = head.strip_prefix(kw) {
                        head = rest.trim();
                    }
                }
                *first = head;
            }
            let mut pts = vec![];
            for p in parts {
                let mut it = p.split_ascii_whitespace();
                let x = lenp(it.next()?, c)?;
                let y = lenp(it.next()?, c)?;
                pts.push((x, y));
            }
            Some(ClipShape::Polygon(pts))
        }
        _ => None,
    }
}
