//! Картинка фона и картинка в `<img>`: размер плитки, место, повтор (repeat, space, round) и сглаженная выборка.

use super::cover::{put, Shape};
use super::image::Img;
use super::raster::Canvas;
use crate::layout::Rect;
use crate::style::{BgPlace, BgSize};

/// Картинка, вписанная в коробку с обрезкой (как `object-fit: cover`): так рисуется `<img>`.
pub(super) const COVER: BgPlace = BgPlace { w: BgSize::Cover, h: BgSize::Auto, x: (0.5, 0.0), y: (0.5, 0.0), rep: [0, 0] };

/// Размер плитки (css-пиксели) по области фона `pw`×`ph`.
fn tile_size(p: &BgPlace, pw: f32, ph: f32, iw: f32, ih: f32) -> (f32, f32) {
    let cover = matches!(p.w, BgSize::Cover) || matches!(p.h, BgSize::Cover);
    let contain = matches!(p.w, BgSize::Contain) || matches!(p.h, BgSize::Contain);
    if cover || contain {
        let (a, b) = (pw / iw, ph / ih);
        let k = if cover { a.max(b) } else { a.min(b) };
        return (iw * k, ih * k);
    }
    let full = |s: BgSize, f: f32| -> Option<f32> {
        match s {
            BgSize::Px(v) => Some(v),
            BgSize::Pct(q) => Some(q * f),
            _ => None,
        }
    };
    let ratio = iw / ih;
    let (tw, th) = match (full(p.w, pw), full(p.h, ph)) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w / ratio),
        (None, Some(h)) => (h * ratio, h),
        (None, None) => (iw, ih),
    };
    (tw.max(0.01), th.max(0.01))
}

/// Одна ось: где в области фона `f` попадает в плитку. Возвращает (координата внутри плитки, размер плитки).
fn axis_map(f: f32, m: u8, o: f32, t: f32, w: f32) -> Option<(f32, f32)> {
    match m {
        0 => {
            let l = f - o;
            (l >= 0.0 && l < t).then_some((l, t))
        }
        1 => {
            let k = ((f - o) / t).floor();
            Some((f - o - k * t, t))
        }
        2 => {
            let n = (w / t).floor();
            if n < 2.0 {
                return axis_map(f, 0, o, t, w);
            }
            let gap = (w - n * t) / (n - 1.0);
            let step = t + gap;
            let k = (f / step).floor();
            if k < 0.0 || k >= n {
                return None;
            }
            let l = f - k * step;
            (l < t).then_some((l, t))
        }
        _ => {
            let n = (w / t).round().max(1.0);
            let t2 = w / n;
            let k = (f / t2).floor().clamp(0.0, n - 1.0);
            Some((f - k * t2, t2))
        }
    }
}

/// Цвет и непрозрачность картинки в точке (u, v) картинки; билинейно, с учётом прозрачности пикселей.
fn sample(im: &Img, u: f32, v: f32) -> (u32, f32) {
    let (fx, fy) = (u - 0.5, v - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let mut acc = [0.0f32; 3];
    let mut wsum = 0.0f32;
    for (dy, wy) in [(0i64, 1.0 - ty), (1i64, ty)] {
        for (dx, wx) in [(0i64, 1.0 - tx), (1i64, tx)] {
            let xi = (x0 as i64 + dx).clamp(0, im.w as i64 - 1) as usize;
            let yi = (y0 as i64 + dy).clamp(0, im.h as i64 - 1) as usize;
            let i = yi * im.w as usize + xi;
            let w = wx * wy * im.al[i] as f32 / 255.0;
            wsum += w;
            let c = im.px[i];
            for k in 0..3 {
                acc[k] += w * ((c >> (16 - 8 * k)) & 255) as f32;
            }
        }
    }
    if wsum <= 0.0 {
        return (0, 0.0);
    }
    let ch = |k: usize| (acc[k] / wsum).round().clamp(0.0, 255.0) as u32;
    (ch(0) << 16 | ch(1) << 8 | ch(2), wsum)
}

impl Canvas<'_> {
    /// Картинка фона коробки `r` (границы `bw`: верх, право, низ, лево). Область фона — внутри рамки.
    /// Рисуется только внутри скруглённой коробки `r`; плитки повторяются по правилам `p`.
    pub fn bg_image(&mut self, r: Rect, rad: [f32; 4], bw: [f32; 4], p: &BgPlace, im: &Img, alpha: f32, clip: Rect) {
        if im.w == 0 || im.h == 0 {
            return;
        }
        let sc = self.sc;
        let shape = Shape::new(r, rad, sc);
        let (px, py) = (r.x + bw[3], r.y + bw[0]);
        let (pw, ph) = ((r.w - bw[1] - bw[3]).max(0.0), (r.h - bw[0] - bw[2]).max(0.0));
        if pw <= 0.0 || ph <= 0.0 {
            return;
        }
        let (iw, ih) = (im.w as f32, im.h as f32);
        let (tw, th) = tile_size(p, pw, ph, iw, ih);
        let ox = p.x.0 * (pw - tw) + p.x.1;
        let oy = p.y.0 * (ph - th) + p.y.1;
        let (ix0, ix1, iy0, iy1) = self.span(shape.x0, shape.y0, shape.x1, shape.y1, clip);
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            let Some((ly, ty)) = axis_map(fy / sc - py, p.rep[1], oy, th, ph) else { continue };
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let Some((lx, tx)) = axis_map(fx / sc - px, p.rep[0], ox, tw, pw) else { continue };
                let cov = shape.cov(fx, fy);
                if cov <= 0.0 {
                    continue;
                }
                let (c, ca) = sample(im, lx / tx * iw, ly / ty * ih);
                let a = alpha * cov * ca;
                if a > 0.0 {
                    put(&mut self.buf[(y * self.w + x) as usize], c, a);
                }
            }
        }
    }
}
