//! Текст в svg (элемент text): контуры глифов шрифта, расстановка по x/y, text-anchor.
//! Шрифт — системный Arial (обычный, полужирный, курсив), как у основного шрифта без вшитых файлов.

use super::geom::Pt;
use ab_glyph::{Font, FontVec, GlyphId, OutlineCurve};
use std::sync::OnceLock;

/// Лицо Arial: индекс = полужирный + 2 · курсив.
fn face(bold: bool, italic: bool) -> Option<&'static FontVec> {
    static F: OnceLock<Vec<Option<FontVec>>> = OnceLock::new();
    const FILES: [&str; 4] = ["Arial.ttf", "Arial Bold.ttf", "Arial Italic.ttf", "Arial Bold Italic.ttf"];
    let v = F.get_or_init(|| {
        FILES
            .iter()
            .map(|f| {
                std::fs::read(format!("/System/Library/Fonts/Supplemental/{f}"))
                    .ok()
                    .and_then(|b| FontVec::try_from_vec(b).ok())
            })
            .collect()
    });
    v[bold as usize + 2 * italic as usize].as_ref()
}

/// Расстановка строки: `x`, `y` — базовая линия, `size` — размер в единицах пользователя,
/// `anchor` — 0 start, 1 middle, 2 end. Возвращает замкнутые контуры глифов в координатах пользователя.
pub fn glyphs(text: &str, x: f32, y: f32, size: f32, bold: bool, italic: bool, anchor: u8) -> Vec<(Vec<Pt>, bool)> {
    let Some(f) = face(bold, italic) else { return vec![] };
    let upem = f.units_per_em().filter(|u| *u > 0.0).unwrap_or(1000.0);
    let s = size / upem;
    let ids: Vec<GlyphId> = text.chars().map(|c| f.glyph_id(c)).collect();
    let total: f32 = ids.iter().map(|&g| f.h_advance_unscaled(g)).sum::<f32>() * s;
    let mut pen = match anchor {
        1 => x - total / 2.0,
        2 => x - total,
        _ => x,
    };
    let mut out = vec![];
    for &g in &ids {
        if let Some(o) = f.outline(g) {
            let map = |px: f32, py: f32| (pen + px * s, y - py * s);
            let mut cur: Vec<Pt> = vec![];
            let mut last: Option<(f32, f32)> = None;
            for c in &o.curves {
                let start = match c {
                    OutlineCurve::Line(a, _) | OutlineCurve::Quad(a, _, _) | OutlineCurve::Cubic(a, _, _, _) => (a.x, a.y),
                };
                if last != Some(start) {
                    if cur.len() >= 3 {
                        out.push((std::mem::take(&mut cur), true));
                    }
                    cur = vec![map(start.0, start.1)];
                }
                match c {
                    OutlineCurve::Line(_, b) => {
                        cur.push(map(b.x, b.y));
                        last = Some((b.x, b.y));
                    }
                    OutlineCurve::Quad(_, q, b) => {
                        let p0 = start;
                        for k in 1..=8 {
                            let t = k as f32 / 8.0;
                            let u = 1.0 - t;
                            let px = u * u * p0.0 + 2.0 * u * t * q.x + t * t * b.x;
                            let py = u * u * p0.1 + 2.0 * u * t * q.y + t * t * b.y;
                            cur.push(map(px, py));
                        }
                        last = Some((b.x, b.y));
                    }
                    OutlineCurve::Cubic(_, c1, c2, b) => {
                        let p0 = start;
                        for k in 1..=12 {
                            let t = k as f32 / 12.0;
                            let u = 1.0 - t;
                            let w0 = u * u * u;
                            let w1 = 3.0 * u * u * t;
                            let w2 = 3.0 * u * t * t;
                            let w3 = t * t * t;
                            let px = w0 * p0.0 + w1 * c1.x + w2 * c2.x + w3 * b.x;
                            let py = w0 * p0.1 + w1 * c1.y + w2 * c2.y + w3 * b.y;
                            cur.push(map(px, py));
                        }
                        last = Some((b.x, b.y));
                    }
                }
            }
            if cur.len() >= 3 {
                out.push((cur, true));
            }
        }
        pen += f.h_advance_unscaled(g) * s;
    }
    out
}
