//! `outline`: контур вокруг рамки. В раскладку не входит, рисуется снаружи коробки.

use super::values::{parse_color, parse_len, Ctx};

/// Контур: `w` — ширина в css-пикселях, `style` — 0 сплошной, 1 пунктир, 2 точки, 3 двойной,
/// `offset` — отступ от края рамки (отрицательный — внутрь).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outline {
    pub w: f32,
    pub style: u8,
    pub color: [u8; 4],
    pub offset: f32,
}

/// Разбирает значение `outline` (ширина, стиль и цвет в любом порядке). Без стиля или со `none` контура нет.
pub fn parse(v: &str, c: &Ctx, cur: [u8; 4]) -> Option<Outline> {
    let (mut w, mut style, mut color) = (3.0, None, cur);
    for t in v.split_ascii_whitespace() {
        let t = t.to_ascii_lowercase();
        match t.as_str() {
            "none" | "hidden" => return None,
            "solid" | "groove" | "ridge" | "inset" | "outset" => style = Some(0),
            "dashed" => style = Some(1),
            "dotted" => style = Some(2),
            "double" => style = Some(3),
            "thin" => w = 1.0,
            "medium" => w = 3.0,
            "thick" => w = 5.0,
            _ => {
                if let Some(col) = parse_color(&t, cur) {
                    color = col;
                } else if let Some(l) = parse_len(&t, c).and_then(|l| l.resolve(None)) {
                    w = l;
                }
            }
        }
    }
    Some(Outline { w: w.max(0.0), style: style?, color, offset: 0.0 })
}

/// Отступ `outline-offset`.
pub fn offset(v: &str, c: &Ctx) -> Option<f32> {
    parse_len(v, c).and_then(|l| l.resolve(None))
}
