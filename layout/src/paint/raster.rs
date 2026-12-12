//! Холст: заливка скруглённых прямоугольников, рамки, картинки и обход сцены по слоям.

use super::image::{Images, Img};
use super::scene::{rgb, Scene};
use crate::style::xform::{apply, invert, mul, Mat};
use crate::style::Shadow;
use crate::layout::Rect;
use ab_glyph::FontVec;
use std::collections::HashMap;

pub type Glyphs = HashMap<(char, bool, u32), (i32, i32, usize, usize, Vec<u8>)>;
pub struct Canvas<'a> {
    pub buf: &'a mut [u32],
    pub w: i32,
    pub h: i32,
    pub sc: f32,
}

pub(super) fn blend(dst: u32, src: u32, a: f32) -> u32 {
    let mix = |sh: u32| {
        let d = ((dst >> sh) & 255) as f32;
        let s = ((src >> sh) & 255) as f32;
        ((d + (s - d) * a).round() as u32) << sh
    };
    mix(16) | mix(8) | mix(0)
}

/// Покрытие точки скруглённым прямоугольником (0..1), радиусы углов: левый-верхний, правый-верхний, правый-нижний, левый-нижний.
fn rcov(fx: f32, fy: f32, x0: f32, y0: f32, x1: f32, y1: f32, rad: &[f32; 4]) -> f32 {
    let mut a = (fx - x0 + 0.5).min(x1 - fx + 0.5).clamp(0.0, 1.0) * (fy - y0 + 0.5).min(y1 - fy + 0.5).clamp(0.0, 1.0);
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let rd = if fy < my {
        if fx < mx {
            rad[0]
        } else {
            rad[1]
        }
    } else if fx < mx {
        rad[3]
    } else {
        rad[2]
    };
    if rd > 0.0 {
        let ccx = if fx < mx {
            if fx < x0 + rd {
                Some(x0 + rd)
            } else {
                None
            }
        } else if fx > x1 - rd {
            Some(x1 - rd)
        } else {
            None
        };
        let ccy = if fy < my {
            if fy < y0 + rd {
                Some(y0 + rd)
            } else {
                None
            }
        } else if fy > y1 - rd {
            Some(y1 - rd)
        } else {
            None
        };
        if let (Some(a1), Some(b1)) = (ccx, ccy) {
            let d = ((fx - a1).powi(2) + (fy - b1).powi(2)).sqrt();
            a = a.min((rd - d + 0.5).clamp(0.0, 1.0));
        }
    }
    a
}

/// Функция ошибок (приближение Абрамовица-Стегана, погрешность ~1e-7 хватает с запасом).
fn erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly = t * (0.254_829_6 + t * (-0.284_496_7 + t * (1.421_413_7 + t * (-1.453_152_1 + t * 1.061_405_4))));
    let y = 1.0 - poly * (-x * x).exp();
    if x >= 0.0 {
        y
    } else {
        -y
    }
}

impl Canvas<'_> {
    pub fn rrect(&mut self, r: Rect, rad: [f32; 4], c: u32, alpha: f32, clip: Rect) {
        self.ring(r, rad, None, c, alpha, clip)
    }
    /// Скруглённый прямоугольник; с `hole` — рамка (внешняя форма минус внутренняя), внутренность не трогается.
    pub fn ring(&mut self, r: Rect, rad: [f32; 4], hole: Option<(Rect, [f32; 4])>, c: u32, alpha: f32, clip: Rect) {
        let sc = self.sc;
        let dev = |r: Rect, rad: [f32; 4]| {
            let (x0, y0, x1, y1) = (r.x * sc, r.y * sc, (r.x + r.w) * sc, (r.y + r.h) * sc);
            let half = ((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
            (x0, y0, x1, y1, rad.map(|v| (v * sc).min(half).max(0.0)))
        };
        let (x0, y0, x1, y1, rad) = dev(r, rad);
        let hole = hole.map(|(h, hr)| dev(h, hr));
        let (cx0, cy0, cx1, cy1) = (clip.x * sc, clip.y * sc, (clip.x + clip.w) * sc, (clip.y + clip.h) * sc);
        let iy0 = y0.max(cy0).floor().max(0.0) as i32;
        let iy1 = y1.min(cy1).ceil().min(self.h as f32) as i32;
        let ix0 = x0.max(cx0).floor().max(0.0) as i32;
        let ix1 = x1.min(cx1).ceil().min(self.w as f32) as i32;
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let mut a = rcov(fx, fy, x0, y0, x1, y1, &rad);
                if let Some((hx0, hy0, hx1, hy1, hr)) = &hole {
                    a *= 1.0 - rcov(fx, fy, *hx0, *hy0, *hx1, *hy1, hr);
                }
                let a = a * alpha;
                if a > 0.0 {
                    let p = &mut self.buf[(y * self.w + x) as usize];
                    *p = if a >= 1.0 { c } else { blend(*p, c, a) };
                }
            }
        }
    }

    /// Как `ring`, но коробка повёрнута/растянута матрицей `m` (css-пиксели страницы → css-пиксели окна).
    /// Каждая точка холста переводится обратно в координаты коробки, покрытие считается там же.
    pub fn xring(&mut self, r: Rect, rad: [f32; 4], hole: Option<(Rect, [f32; 4])>, c: u32, alpha: f32, m: &Mat) {
        let sc = self.sc;
        let dev = mul(&[sc, 0.0, 0.0, sc, 0.0, 0.0], m);
        let Some(inv) = invert(&dev) else { return };
        // k — во сколько раз коробка растянута: сглаживание краёв берём в масштабе экрана
        let k = (dev[0] * dev[3] - dev[1] * dev[2]).abs().sqrt();
        let corners = [(r.x, r.y), (r.x + r.w, r.y), (r.x, r.y + r.h), (r.x + r.w, r.y + r.h)].map(|(x, y)| apply(&dev, x, y));
        let minx = corners.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        let maxx = corners.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        let miny = corners.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let maxy = corners.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let (ix0, ix1) = (minx.floor().max(0.0) as i32, maxx.ceil().min(self.w as f32) as i32);
        let (iy0, iy1) = (miny.floor().max(0.0) as i32, maxy.ceil().min(self.h as f32) as i32);
        let half = |r: &Rect| (r.w * k / 2.0).min(r.h * k / 2.0).max(0.0);
        let shape = |r: &Rect, rad: &[f32; 4]| ((r.x * k, r.y * k, (r.x + r.w) * k, (r.y + r.h) * k), rad.map(|v| (v * k).min(half(r)).max(0.0)));
        let outer = shape(&r, &rad);
        let hole = hole.map(|(h, hr)| shape(&h, &hr));
        for y in iy0..iy1 {
            for x in ix0..ix1 {
                let (lx, ly) = apply(&inv, x as f32 + 0.5, y as f32 + 0.5);
                let (fx, fy) = (lx * k, ly * k);
                let ((x0, y0, x1, y1), rd) = &outer;
                let mut a = rcov(fx, fy, *x0, *y0, *x1, *y1, rd);
                if let Some(((hx0, hy0, hx1, hy1), hr)) = &hole {
                    a *= 1.0 - rcov(fx, fy, *hx0, *hy0, *hx1, *hy1, hr);
                }
                let a = a * alpha;
                if a > 0.0 {
                    let p = &mut self.buf[(y * self.w + x) as usize];
                    *p = if a >= 1.0 { c } else { blend(*p, c, a) };
                }
            }
        }
    }

    /// Коробка под scale/rotate: фон и рамка рисуются через матрицу, картинка — в охватывающий прямоугольник.
    fn draw_transformed(&mut self, it: &super::scene::Item, m: &Mat) {
        if it.bg[3] > 0 {
            self.xring(it.r, it.rad, None, rgb(it.bg), it.a * it.bg[3] as f32 / 255.0, m);
        }
        if it.b.iter().any(|&b| b > 0.0) && it.bc[3] > 0 {
            let inner = Rect {
                x: it.r.x + it.b[3],
                y: it.r.y + it.b[0],
                w: (it.r.w - it.b[1] - it.b[3]).max(0.0),
                h: (it.r.h - it.b[0] - it.b[2]).max(0.0),
            };
            let hole = Some((inner, it.rad.map(|v| (v - it.b[0]).max(0.0))));
            self.xring(it.r, it.rad, hole, rgb(it.bc), it.a * it.bc[3] as f32 / 255.0, m);
        }
    }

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
        let k = 1.0 / (sigma * std::f32::consts::SQRT_2);
        let (x0, y0, x1, y1) = (body.x * sc, body.y * sc, (body.x + body.w) * sc, (body.y + body.h) * sc);
        let reach = 3.0 * sigma;
        let (cx0, cy0, cx1, cy1) = (clip.x * sc, clip.y * sc, (clip.x + clip.w) * sc, (clip.y + clip.h) * sc);
        let ix0 = (x0 - reach).max(cx0).floor().max(0.0) as i32;
        let ix1 = (x1 + reach).min(cx1).ceil().min(self.w as f32) as i32;
        let iy0 = (y0 - reach).max(cy0).floor().max(0.0) as i32;
        let iy1 = (y1 + reach).min(cy1).ceil().min(self.h as f32) as i32;
        // по горизонтали и вертикали покрытие считается отдельно: тень прямоугольника — произведение двух гауссовых «ступенек»
        let fx: Vec<f32> = (ix0..ix1)
            .map(|x| {
                let px = x as f32 + 0.5;
                0.5 * (erf((px - x0) * k) - erf((px - x1) * k))
            })
            .collect();
        let hole = {
            let half = ((r.w * sc) / 2.0).min((r.h * sc) / 2.0).max(0.0);
            ((r.x * sc, r.y * sc, (r.x + r.w) * sc, (r.y + r.h) * sc), rad.map(|v| (v * sc).min(half).max(0.0)))
        };
        for y in iy0..iy1 {
            let py = y as f32 + 0.5;
            let fy = 0.5 * (erf((py - y0) * k) - erf((py - y1) * k));
            if fy <= 0.0 {
                continue;
            }
            for x in ix0..ix1 {
                let mut a = fx[(x - ix0) as usize] * fy;
                if a <= 0.001 {
                    continue;
                }
                let ((hx0, hy0, hx1, hy1), hr) = &hole;
                a *= 1.0 - rcov(x as f32 + 0.5, py, *hx0, *hy0, *hx1, *hy1, hr);
                let a = a * alpha;
                if a > 0.001 {
                    let p = &mut self.buf[(y * self.w + x) as usize];
                    *p = blend(*p, c, a.min(1.0));
                }
            }
        }
    }

    /// Картинка вписывается с обрезкой (как object-fit: cover), углы скругляются.
    pub fn image(&mut self, r: Rect, rad: [f32; 4], im: &Img, alpha: f32, clip: Rect) {
        let sc = self.sc;
        let (x0, y0, x1, y1) = (r.x * sc, r.y * sc, (r.x + r.w) * sc, (r.y + r.h) * sc);
        if x1 <= x0 || y1 <= y0 || im.w == 0 || im.h == 0 {
            return;
        }
        let k = ((x1 - x0) / im.w as f32).max((y1 - y0) / im.h as f32);
        let (ox, oy) = ((im.w as f32 * k - (x1 - x0)) / 2.0, (im.h as f32 * k - (y1 - y0)) / 2.0);
        let half = ((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        let rad = rad.map(|v| (v * sc).min(half).max(0.0));
        let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (cx0, cy0, cx1, cy1) = (clip.x * sc, clip.y * sc, (clip.x + clip.w) * sc, (clip.y + clip.h) * sc);
        let iy0 = y0.max(cy0).floor().max(0.0) as i32;
        let iy1 = y1.min(cy1).ceil().min(self.h as f32) as i32;
        let ix0 = x0.max(cx0).floor().max(0.0) as i32;
        let ix1 = x1.min(cx1).ceil().min(self.w as f32) as i32;
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            let sy = (((fy - y0 + oy) / k) as u32).min(im.h - 1);
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let mut a = alpha;
                let rd = if fy < my {
                    if fx < mx {
                        rad[0]
                    } else {
                        rad[1]
                    }
                } else if fx < mx {
                    rad[3]
                } else {
                    rad[2]
                };
                if rd > 0.0 {
                    let ccx = if fx < mx {
                        if fx < x0 + rd {
                            Some(x0 + rd)
                        } else {
                            None
                        }
                    } else if fx > x1 - rd {
                        Some(x1 - rd)
                    } else {
                        None
                    };
                    let ccy = if fy < my {
                        if fy < y0 + rd {
                            Some(y0 + rd)
                        } else {
                            None
                        }
                    } else if fy > y1 - rd {
                        Some(y1 - rd)
                    } else {
                        None
                    };
                    if let (Some(a1), Some(b1)) = (ccx, ccy) {
                        let d = ((fx - a1).powi(2) + (fy - b1).powi(2)).sqrt();
                        a *= (rd - d + 0.5).clamp(0.0, 1.0);
                    }
                }
                let sx = (((fx - x0 + ox) / k) as u32).min(im.w - 1);
                let i = (sy * im.w + sx) as usize;
                let a = a * im.al[i] as f32 / 255.0;
                if a > 0.0 {
                    let p = &mut self.buf[(y * self.w + x) as usize];
                    *p = if a >= 1.0 { im.px[i] } else { blend(*p, im.px[i], a) };
                }
            }
        }
    }
    pub fn paint(&mut self, sc: &Scene, scroll: f32, fr: &FontVec, fb: &FontVec, cache: &mut Glyphs) -> (usize, usize) {
        self.paint_with(sc, scroll, fr, fb, cache, &HashMap::new())
    }
    pub fn paint_with(
        &mut self,
        sc: &Scene,
        scroll: f32,
        fr: &FontVec,
        fb: &FontVec,
        cache: &mut Glyphs,
        imgs: &Images,
    ) -> (usize, usize) {
        self.buf.fill(sc.canvas);
        let mut nb = 0;
        let mut ng = 0;
        let vis_h = self.h as f32 / self.sc;
        let (mut ii, mut ti) = (0, 0);
        // коробки и текст одного слоя: коробки слоя, затем его текст
        while ii < sc.items.len() || ti < sc.texts.len() {
            let li = sc.items.get(ii).map_or(i32::MAX, |x| x.0);
            let lt = sc.texts.get(ti).map_or(i32::MAX, |x| x.0);
            let layer = li.min(lt);
            while ii < sc.items.len() && sc.items[ii].0 == layer {
                let it = &sc.items[ii].2;
                ii += 1;
                let dy = if it.fixed { 0.0 } else { scroll };
                if let Some(m) = &it.m {
                    nb += 1;
                    self.draw_transformed(it, &[m[0], m[1], m[2], m[3], m[4], m[5] - dy]);
                    continue;
                }
                if it.r.y - dy > vis_h || it.r.y + it.r.h - dy < 0.0 {
                    continue;
                }
                let r = Rect { y: it.r.y - dy, ..it.r };
                let clip = Rect { y: it.clip.y - dy, ..it.clip };
                nb += 1;
                for sh in &it.shadows {
                    self.shadow(r, it.rad, sh, it.a, clip);
                }
                if it.bg[3] > 0 {
                    self.rrect(r, it.rad, rgb(it.bg), it.a * it.bg[3] as f32 / 255.0, clip);
                }
                if it.b.iter().any(|&b| b > 0.0) && it.bc[3] > 0 {
                    let inner = Rect {
                        x: r.x + it.b[3],
                        y: r.y + it.b[0],
                        w: (r.w - it.b[1] - it.b[3]).max(0.0),
                        h: (r.h - it.b[0] - it.b[2]).max(0.0),
                    };
                    self.ring(
                        r,
                        it.rad,
                        Some((inner, it.rad.map(|v| (v - it.b[0]).max(0.0)))),
                        rgb(it.bc),
                        it.a * it.bc[3] as f32 / 255.0,
                        clip,
                    );
                }
                if it.ph && it.bg[3] == 0 && !(it.bc[3] > 0 && it.b.iter().any(|&b| b > 0.0)) {
                    self.rrect(r, it.rad, 0xe5e5e5, it.a, clip);
                }
                if let Some(im) = it.src.as_ref().and_then(|u| imgs.get(u)) {
                    self.image(r, it.rad, im, it.a, clip);
                }
                if let Some(im) = &it.svg {
                    self.image(r, [0.0; 4], im, it.a, clip);
                }
            }
            while ti < sc.texts.len() && sc.texts[ti].0 == layer {
                let t = &sc.texts[ti].2;
                ti += 1;
                ng += self.text(t, if t.fixed { 0.0 } else { scroll }, if t.bold { fb } else { fr }, cache);
            }
        }
        (nb, ng)
    }
}
