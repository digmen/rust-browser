//! Тени `box-shadow`: внешние (под коробкой) и внутренние (`inset`, поверх фона).

use super::cover::{erf, put, Shape};
use super::raster::{inner_edge, Canvas};
use super::scene::rgb;
use crate::layout::Rect;
use crate::style::Shadow;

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
            for x in ix0..ix1 {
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

    /// Размытая тень скруглённой коробки: форма (со скруглениями) растрируется в маску, маска размывается гауссом
    /// по обеим осям, внутри самой коробки тень не рисуется. `sigma` уже в пикселях холста.
    fn rounded_blur(&mut self, body: Rect, srad: [f32; 4], hole: (Rect, [f32; 4]), c: u32, alpha: f32, sigma: f32, clip: Rect) {
        let sc = self.sc;
        let reach = (3.0 * sigma).ceil();
        let (x0, y0, x1, y1) = (body.x * sc, body.y * sc, (body.x + body.w) * sc, (body.y + body.h) * sc);
        let (mx0, my0) = ((x0 - reach).floor() as i32, (y0 - reach).floor() as i32);
        let mw = ((x1 + reach).ceil() as i32 - mx0).max(0) as usize;
        let mh = ((y1 + reach).ceil() as i32 - my0).max(0) as usize;
        if mw == 0 || mh == 0 {
            return;
        }
        let shape = Shape::new(body, srad, sc);
        let mut m = vec![0f32; mw * mh];
        for j in 0..mh {
            let py = my0 as f32 + j as f32 + 0.5;
            for i in 0..mw {
                m[j * mw + i] = shape.cov(mx0 as f32 + i as f32 + 0.5, py);
            }
        }
        // гауссово ядро с обрезкой на 3 сигмы; нормируем, чтобы сумма покрытия не терялась
        let n = reach as i32;
        let mut ker: Vec<f32> = (-n..=n).map(|i| (-((i * i) as f32) / (2.0 * sigma * sigma)).exp()).collect();
        let ks: f32 = ker.iter().sum();
        ker.iter_mut().for_each(|v| *v /= ks);
        let mut t = vec![0f32; mw * mh];
        for j in 0..mh {
            for i in 0..mw {
                let mut s = 0.0;
                for (k, kv) in ker.iter().enumerate() {
                    let ii = i as i32 + k as i32 - n;
                    if ii >= 0 && (ii as usize) < mw {
                        s += kv * m[j * mw + ii as usize];
                    }
                }
                t[j * mw + i] = s;
            }
        }
        let mut b = vec![0f32; mw * mh];
        for j in 0..mh {
            for i in 0..mw {
                let mut s = 0.0;
                for (k, kv) in ker.iter().enumerate() {
                    let jj = j as i32 + k as i32 - n;
                    if jj >= 0 && (jj as usize) < mh {
                        s += kv * t[jj as usize * mw + i];
                    }
                }
                b[j * mw + i] = s;
            }
        }
        let (ix0, ix1, iy0, iy1) = self.span(x0 - reach, y0 - reach, x1 + reach, y1 + reach, clip);
        let hole_shape = Shape::new(hole.0, hole.1, sc);
        for y in iy0..iy1 {
            for x in ix0..ix1 {
                let (i, j) = (x - mx0, y - my0);
                if i < 0 || j < 0 || i as usize >= mw || j as usize >= mh {
                    continue;
                }
                let a = b[j as usize * mw + i as usize] * (1.0 - hole_shape.cov(x as f32 + 0.5, y as f32 + 0.5)) * alpha;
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
