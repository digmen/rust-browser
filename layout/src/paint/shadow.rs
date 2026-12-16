//! Тени `box-shadow`: внешние (под коробкой) и внутренние (`inset`, поверх фона).

use super::cover::{erf, put, Shape};
use super::raster::{inner_edge, Canvas};
use super::scene::rgb;
use crate::layout::Rect;
use crate::style::Shadow;

/// Отрезок строки `py`, целиком лежащий внутри коробки: тень там не видна, считать нечего.
fn solid_span(s: &Shape, py: f32) -> (f32, f32) {
    let r = s.rad.iter().fold(0f32, |a, &v| a.max(v)) + 1.0;
    if py > s.y0 + r && py < s.y1 - r {
        (s.x0 + 1.0, s.x1 - 1.0)
    } else if py > s.y0 + 1.0 && py < s.y1 - 1.0 {
        (s.x0 + r, s.x1 - r)
    } else {
        (0.0, 0.0)
    }
}

/// Маска формы, размытая ядром `ker` (длина 2n + 1), для блока пикселей bw×bh с левым верхним (ox, oy).
fn blurred_block(shape: &Shape, ker: &[f32], ox: i32, oy: i32, bw: usize, bh: usize) -> Vec<f32> {
    let n = ker.len() / 2;
    let (mw, mh) = (bw + 2 * n, bh + 2 * n);
    let mut m = vec![0f32; mw * mh];
    for j in 0..mh {
        let py = (oy + j as i32 - n as i32) as f32 + 0.5;
        for i in 0..mw {
            m[j * mw + i] = shape.cov((ox + i as i32 - n as i32) as f32 + 0.5, py);
        }
    }
    let mut t = vec![0f32; bw * mh];
    for j in 0..mh {
        for i in 0..bw {
            t[j * bw + i] = ker.iter().zip(&m[j * mw + i..]).map(|(k, v)| k * v).sum();
        }
    }
    let mut out = vec![0f32; bw * bh];
    for j in 0..bh {
        for i in 0..bw {
            out[j * bw + i] = ker.iter().enumerate().map(|(k, kv)| kv * t[(j + k) * bw + i]).sum();
        }
    }
    out
}

/// Покрытие точки «ступенькой» с гауссовым размытием по одной оси: от `a` до `b`, `k = 1 / (сигма · √2)`.
fn step(p: f32, a: f32, b: f32, k: f32) -> f32 {
    0.5 * (erf((p - a) * k) - erf((p - b) * k))
}

impl Canvas<'_> {
    /// Внешняя тень блока `r` (скругления `rad`). Под самим блоком тень не рисуется.
    /// Без размытия — обычная заливка; с размытием — гаусс с сигмой `blur / 2`, посчитанный точно для прямоугольника.
    pub fn shadow(&mut self, r: Rect, rad: [f32; 4], sh: &Shadow, alpha: f32, clip: Rect) {
        let sc = self.sc;
        let body = Rect { x: r.x + sh.x - sh.spread, y: r.y + sh.y - sh.spread, w: r.w + 2.0 * sh.spread, h: r.h + 2.0 * sh.spread };
        if body.w <= 0.0 || body.h <= 0.0 {
            return;
        }
        let c = rgb(sh.color);
        let alpha = alpha * sh.color[3] as f32 / 255.0;
        let srad = rad.map(|v| (v + sh.spread).max(0.0));
        if sh.blur <= 0.0 {
            self.ring(body, srad, Some((r, rad)), c, alpha, clip);
            return;
        }
        let sigma = sh.blur / 2.0 * sc;
        if srad.iter().any(|&v| v > 0.0) {
            self.rounded_blur(body, srad, (r, rad), c, alpha, sigma, clip);
            return;
        }
        let k = 1.0 / (sigma * std::f32::consts::SQRT_2);
        let (x0, y0, x1, y1) = (body.x * sc, body.y * sc, (body.x + body.w) * sc, (body.y + body.h) * sc);
        let reach = 3.0 * sigma;
        let (ix0, ix1, iy0, iy1) = self.span(x0 - reach, y0 - reach, x1 + reach, y1 + reach, clip);
        // по горизонтали и вертикали покрытие считается отдельно: тень прямоугольника — произведение двух гауссовых «ступенек»
        let fx: Vec<f32> = (ix0..ix1).map(|x| step(x as f32 + 0.5, x0, x1, k)).collect();
        let hole = Shape::new(r, rad, sc);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            let fy = step(py, y0, y1, k);
            if fy <= 0.0 {
                continue;
            }
            let (sa, sb) = solid_span(&hole, py);
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                if px > sa && px < sb {
                    continue;
                }
                let a = fx[(x - ix0) as usize] * fy;
                if a <= 0.001 {
                    continue;
                }
                let a = a * (1.0 - hole.cov(x as f32 + 0.5, py)) * alpha;
                if a > 0.001 {
                    put(&mut self.buf[(y * self.w + x) as usize], c, a.min(1.0));
                }
            }
        }
    }

    /// Размытая тень скруглённой коробки. Вдали от углов форма по одной из осей прямая, и гаусс там равен
    /// «ступеньке» по формуле; ядром по маске считаются только четыре угловых блока. Внутри самой коробки тень
    /// не рисуется. `sigma` уже в пикселях холста.
    fn rounded_blur(&mut self, body: Rect, srad: [f32; 4], hole: (Rect, [f32; 4]), c: u32, alpha: f32, sigma: f32, clip: Rect) {
        let sc = self.sc;
        let reach = (3.0 * sigma).ceil();
        let shape = Shape::new(body, srad, sc);
        let (x0, y0, x1, y1) = (shape.x0, shape.y0, shape.x1, shape.y1);
        // гауссово ядро с обрезкой на 3 сигмы; нормируем, чтобы сумма покрытия не терялась
        let n = reach as i32;
        let mut ker: Vec<f32> = (-n..=n).map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp()).collect();
        let ks: f32 = ker.iter().sum();
        ker.iter_mut().for_each(|v| *v /= ks);
        let (ix0, ix1, iy0, iy1) = self.span(x0 - reach, y0 - reach, x1 + reach, y1 + reach, clip);
        // угловые отрезки по каждой оси: ближе `радиус + reach` к краю; у маленькой коробки они сливаются в один
        let far = shape.rad.iter().fold(0f32, |a, &v| a.max(v)) + reach;
        let ends = |from: i32, to: i32, lo: f32, hi: f32| {
            let (a, b) = ((lo + far).ceil() as i32, (hi - far).floor() as i32);
            if a < b {
                [(from, to.min(a)), (from.max(b), to)]
            } else {
                [(from, to), (0, 0)]
            }
        };
        let xs = ends(ix0, ix1, x0, x1);
        let ys = ends(iy0, iy1, y0, y1);
        let mut corners: [[Vec<f32>; 2]; 2] = Default::default();
        for (j, &(ya, yb)) in ys.iter().enumerate() {
            for (i, &(xa, xb)) in xs.iter().enumerate() {
                if xb > xa && yb > ya {
                    corners[j][i] = blurred_block(&shape, &ker, xa, ya, (xb - xa) as usize, (yb - ya) as usize);
                }
            }
        }
        let k = 1.0 / (sigma * std::f32::consts::SQRT_2);
        let fx: Vec<f32> = (ix0..ix1).map(|x| step(x as f32 + 0.5, x0, x1, k)).collect();
        let part = |s: &[(i32, i32); 2], v: i32| s.iter().position(|&(a, b)| v >= a && v < b);
        let hole_shape = Shape::new(hole.0, hole.1, sc);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            let fy = step(py, y0, y1, k);
            let row = part(&ys, y);
            let (sa, sb) = solid_span(&hole_shape, py);
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                if px > sa && px < sb {
                    continue;
                }
                let v = match (row, part(&xs, x)) {
                    (Some(j), Some(i)) => corners[j][i][((y - ys[j].0) * (xs[i].1 - xs[i].0) + x - xs[i].0) as usize],
                    _ => fx[(x - ix0) as usize] * fy,
                };
                if v <= 0.001 {
                    continue;
                }
                let a = v * (1.0 - hole_shape.cov(px, py)) * alpha;
                if a > 0.001 {
                    put(&mut self.buf[(y * self.w + x) as usize], c, a.min(1.0));
                }
            }
        }
    }

    /// Внутренняя тень: цвет заливает внутренность рамки, кроме «окна» — внутреннего края, сдвинутого на (x, y)
    /// и сжатого на `spread`. С размытием край окна размывается гауссом (скругления окна при этом не учитываются).
    pub fn inset_shadow(&mut self, r: Rect, rad: [f32; 4], b: [f32; 4], sh: &Shadow, alpha: f32, clip: Rect) {
        let sc = self.sc;
        let (pad, prad) = inner_edge(r, rad, b);
        if pad.w <= 0.0 || pad.h <= 0.0 {
            return;
        }
        let win = Rect {
            x: pad.x + sh.x + sh.spread,
            y: pad.y + sh.y + sh.spread,
            w: (pad.w - 2.0 * sh.spread).max(0.0),
            h: (pad.h - 2.0 * sh.spread).max(0.0),
        };
        let wrad = prad.map(|v| (v - sh.spread).max(0.0));
        let c = rgb(sh.color);
        let alpha = alpha * sh.color[3] as f32 / 255.0;
        let outer = Shape::new(pad, prad, sc);
        let hole = Shape::new(win, wrad, sc);
        let k = if sh.blur > 0.0 { 1.0 / (sh.blur / 2.0 * sc * std::f32::consts::SQRT_2) } else { 0.0 };
        let (ix0, ix1, iy0, iy1) = self.span(outer.x0, outer.y0, outer.x1, outer.y1, clip);
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            for x in ix0..ix1 {
                let px = x as f32 + 0.5;
                let inside = outer.cov(px, py);
                if inside <= 0.0 {
                    continue;
                }
                let lit = if win.w <= 0.0 || win.h <= 0.0 {
                    0.0
                } else if sh.blur > 0.0 {
                    step(px, hole.x0, hole.x1, k) * step(py, hole.y0, hole.y1, k)
                } else {
                    hole.cov(px, py)
                };
                let a = inside * (1.0 - lit) * alpha;
                if a > 0.001 {
                    put(&mut self.buf[(y * self.w + x) as usize], c, a.min(1.0));
                }
            }
        }
    }
}
