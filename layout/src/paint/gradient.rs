//! Линейный градиент в скруглённой коробке.

use super::cover::{put, Shape};
use super::raster::Canvas;
use crate::layout::Rect;
use crate::style::Gradient;

/// Цвет градиента на расстоянии `t` от начала линии. Смешивание идёт с учётом прозрачности (premultiplied),
/// как в браузерах: переход в `transparent` не даёт серой каймы. Возвращает цвет 0xRRGGBB и непрозрачность 0..1.
fn color_at(stops: &[(f32, [u8; 4])], t: f32) -> (u32, f32) {
    let (a, b) = match stops.iter().position(|s| s.0 > t) {
        None => (stops[stops.len() - 1], stops[stops.len() - 1]),
        Some(0) => (stops[0], stops[0]),
        Some(i) => (stops[i - 1], stops[i]),
    };
    let k = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 1.0 };
    let (aa, ab) = (a.1[3] as f32 / 255.0, b.1[3] as f32 / 255.0);
    let alpha = aa + (ab - aa) * k;
    if alpha <= 0.0 {
        return (0, 0.0);
    }
    let ch = |i: usize| {
        let p = a.1[i] as f32 * aa + (b.1[i] as f32 * ab - a.1[i] as f32 * aa) * k;
        ((p / alpha).round().clamp(0.0, 255.0)) as u32
    };
    (ch(0) << 16 | ch(1) << 8 | ch(2), alpha)
}

impl Canvas<'_> {
    /// Градиент `g` внутри скруглённой коробки `r`.
    pub fn gradient(&mut self, r: Rect, rad: [f32; 4], g: &Gradient, alpha: f32, clip: Rect) {
        let sc = self.sc;
        let shape = Shape::new(r, rad, sc);
        let (dx, dy) = g.direction(r.w, r.h);
        // длина линии градиента — проекция коробки на направление
        let len = (r.w * dx).abs() + (r.h * dy).abs();
        if len <= 0.0 {
            return;
        }
        let stops: Vec<(f32, [u8; 4])> = g.resolve(len).into_iter().map(|(p, c)| (p * sc, c)).collect();
        let (cx, cy) = ((shape.x0 + shape.x1) / 2.0, (shape.y0 + shape.y1) / 2.0);
        let half = len * sc / 2.0;
        let (ix0, ix1, iy0, iy1) = self.span(shape.x0, shape.y0, shape.x1, shape.y1, clip);
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let cov = shape.cov(fx, fy);
                if cov <= 0.0 {
                    continue;
                }
                let t = (fx - cx) * dx + (fy - cy) * dy + half;
                let (c, ca) = color_at(&stops, t);
                let a = cov * ca * alpha;
                if a > 0.0 {
                    put(&mut self.buf[(y * self.w + x) as usize], c, a);
                }
            }
        }
    }
}
