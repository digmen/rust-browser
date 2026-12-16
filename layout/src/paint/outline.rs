//! Контур `outline`: кольцо снаружи рамки (или внутри, при отрицательном отступе). Скругления идут по рамке.
//! Пунктир и точки — штрихи вдоль края, отсчёт от левого-верхнего угла внешней кромки.

use super::cover::{put, Shape};
use super::raster::Canvas;
use super::scene::rgb;
use crate::layout::Rect;
use crate::style::Outline;

/// Коробка, расширенная на `e` css-пикселей во все стороны (не уже нуля).
fn grow(r: Rect, e: f32) -> Rect {
    Rect { x: r.x - e, y: r.y - e, w: (r.w + 2.0 * e).max(0.0), h: (r.h + 2.0 * e).max(0.0) }
}

/// Скругления коробки, расширенной на `e`: у скруглённых углов радиус растёт вместе с отступом.
fn grow_rad(rad: [f32; 4], e: f32) -> [f32; 4] {
    rad.map(|v| if v > 0.0 { (v + e).max(0.0) } else { 0.0 })
}

impl Canvas<'_> {
    /// Нарисовать контур `o` вокруг коробки `r` со скруглениями `rad`.
    pub fn outline(&mut self, r: Rect, rad: [f32; 4], o: &Outline, alpha: f32, clip: Rect) {
        if o.w <= 0.0 {
            return;
        }
        let sc = self.sc;
        let c = rgb(o.color);
        let alpha = alpha * o.color[3] as f32 / 255.0;
        let w = o.w;
        // полосы кольца: отступы внутренней и внешней кромки от края рамки; двойной контур — две полосы по w/3
        let bands: Vec<(f32, f32)> = if o.style == 3 {
            vec![(o.offset, o.offset + w / 3.0), (o.offset + 2.0 * w / 3.0, o.offset + w)]
        } else {
            vec![(o.offset, o.offset + w)]
        };
        let emax = o.offset + w;
        let shapes: Vec<(Shape, Shape)> = bands
            .iter()
            .map(|&(a, b)| (Shape::new(grow(r, a), grow_rad(rad, a), sc), Shape::new(grow(r, b), grow_rad(rad, b), sc)))
            .collect();
        // штрихи: (длина, промежуток) в css-пикселях; сплошной и двойной — без штрихов
        let (on, gap) = match o.style {
            1 => (2.0 * w, w),
            2 => (w, w),
            _ => (1.0, 0.0),
        };
        let period = (on + gap) * sc;
        let on = on * sc;
        // внешняя кромка контура в пикселях: отсчёт штрихов идёт от её левого-верхнего угла
        let outer = grow(r, emax);
        let (ox0, oy0) = (outer.x * sc, outer.y * sc);
        let (x0, y0, x1, y1) = (r.x * sc, r.y * sc, (r.x + r.w) * sc, (r.y + r.h) * sc);
        let e = emax.max(0.0) * sc + 1.0;
        let (ix0, ix1, iy0, iy1) = self.span(x0 - e, y0 - e, x1 + e, y1 + e, clip);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let mut cov = 0.0f32;
                for (inner, outer_s) in &shapes {
                    cov += outer_s.cov(px, py) * (1.0 - inner.cov(px, py));
                }
                if cov <= 0.0 {
                    continue;
                }
                if o.style == 1 || o.style == 2 {
                    // вдоль верхнего и нижнего края штрихи идут по x, вдоль боковых — по y
                    let t = if py < y0 || py > y1 { px - ox0 } else { py - oy0 };
                    if t.rem_euclid(period) >= on {
                        continue;
                    }
                }
                let a = cov.min(1.0) * alpha;
                if a > 0.001 {
                    put(&mut self.buf[(y * self.w + x) as usize], c, a.min(1.0));
                }
            }
        }
    }
}
