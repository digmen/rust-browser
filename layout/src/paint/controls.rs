//! Нарисованные значки элементов форм: галочка, точка радиокнопки, стрелка списка.

use super::cover::put;
use super::raster::Canvas;
use super::scene::{rgb, Mark};
use crate::layout::Rect;

const GRAY: [u8; 4] = [118, 118, 118, 255];
const BLUE: [u8; 4] = [0, 117, 255, 255];
const WHITE: [u8; 4] = [255, 255, 255, 255];

impl Canvas<'_> {
    /// Значок элемента формы внутри его коробки `r`.
    pub fn mark(&mut self, r: Rect, k: Mark, alpha: f32, clip: Rect) {
        let inset = |d: f32| Rect { x: r.x + d, y: r.y + d, w: (r.w - 2.0 * d).max(0.0), h: (r.h - 2.0 * d).max(0.0) };
        match k {
            Mark::Checkbox(checked) => {
                let (edge, fill) = if checked { (BLUE, BLUE) } else { (GRAY, WHITE) };
                self.rrect(r, [2.0; 4], rgb(edge), alpha, clip);
                self.rrect(inset(1.0), [1.0; 4], rgb(fill), alpha, clip);
                if checked {
                    let (u, ox, oy) = (r.w / 13.0, r.x, r.y);
                    let pts = [(3.2, 6.6), (5.6, 9.0), (9.9, 4.2)].map(|(x, y)| (ox + x * u, oy + y * u));
                    self.stroke(&pts, 1.7 * u, WHITE, alpha, clip);
                }
            }
            Mark::Radio(checked) => {
                let round = [r.w.min(r.h) / 2.0; 4];
                let edge = if checked { BLUE } else { GRAY };
                self.rrect(r, round, rgb(edge), alpha, clip);
                self.rrect(inset(1.0), round, rgb(WHITE), alpha, clip);
                if checked {
                    self.rrect(inset(3.5), round, rgb(BLUE), alpha, clip);
                }
            }
            Mark::Arrow => {
                let (cx, cy) = (r.x + r.w - 10.0, r.y + r.h / 2.0);
                let pts = [(cx - 3.5, cy - 1.8), (cx, cy + 1.8), (cx + 3.5, cy - 1.8)];
                self.stroke(&pts, 1.6, [16, 16, 16, 255], alpha, clip);
            }
        }
    }

    /// Ломаная толщиной `width` (css-пиксели) со скруглёнными концами.
    pub fn stroke(&mut self, pts: &[(f32, f32)], width: f32, color: [u8; 4], alpha: f32, clip: Rect) {
        let sc = self.sc;
        let dev: Vec<(f32, f32)> = pts.iter().map(|p| (p.0 * sc, p.1 * sc)).collect();
        let hw = width * sc / 2.0;
        let c = rgb(color);
        let alpha = alpha * color[3] as f32 / 255.0;
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &dev {
            x0 = x0.min(p.0);
            y0 = y0.min(p.1);
            x1 = x1.max(p.0);
            y1 = y1.max(p.1);
        }
        let (ix0, ix1, iy0, iy1) = self.span(x0 - hw - 1.0, y0 - hw - 1.0, x1 + hw + 1.0, y1 + hw + 1.0, clip);
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let d = dev.windows(2).map(|s| seg_dist(fx, fy, s[0], s[1])).fold(f32::MAX, f32::min);
                let a = (hw - d + 0.5).clamp(0.0, 1.0) * alpha;
                if a > 0.0 {
                    put(&mut self.buf[(y * self.w + x) as usize], c, a);
                }
            }
        }
    }
}

/// Расстояние от точки до отрезка.
fn seg_dist(px: f32, py: f32, a: (f32, f32), b: (f32, f32)) -> f32 {
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let l2 = vx * vx + vy * vy;
    let t = if l2 > 0.0 { (((px - a.0) * vx + (py - a.1) * vy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ((px - a.0 - t * vx).powi(2) + (py - a.1 - t * vy).powi(2)).sqrt()
}
