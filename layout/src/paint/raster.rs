//! Холст: заливка скруглённых прямоугольников, рамки, картинки и обход сцены по слоям.

use super::cover::{corner_cov, put, Shape};
use super::image::{Images, Img};
use super::scene::{rgb, Item, Scene};
use crate::layout::{face_font, resolve_face, Extra, Rect};
use crate::style::xform::{apply, invert, mul, Mat};
use ab_glyph::FontVec;
use std::collections::HashMap;

/// кэш растровых глифов: (символ, лицо шрифта, размер × 64)
pub type Glyphs = HashMap<(char, u8, u32), (i32, i32, usize, usize, Vec<u8>)>;
pub struct Canvas<'a> {
    pub buf: &'a mut [u32],
    pub w: i32,
    pub h: i32,
    pub sc: f32,
}

/// Внутренний край рамки (padding box) и его скругления: внешние радиусы минус толщина рамки.
pub(super) fn inner_edge(r: Rect, rad: [f32; 4], b: [f32; 4]) -> (Rect, [f32; 4]) {
    let inner = Rect {
        x: r.x + b[3],
        y: r.y + b[0],
        w: (r.w - b[1] - b[3]).max(0.0),
        h: (r.h - b[0] - b[2]).max(0.0),
    };
    (inner, rad.map(|v| (v - b[0]).max(0.0)))
}

/// Место картинки фона внутри коробки `r`: размер из `background-size` (нет — по самой картинке), сдвиг по `background-position`.
fn place_rect(p: &crate::style::BgPlace, r: Rect, iw: u32, ih: u32) -> Rect {
    let (iw, ih) = (iw.max(1) as f32, ih.max(1) as f32);
    let (w, h) = match (p.w, p.h) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * ih / iw),
        (None, Some(h)) => (h * iw / ih, h),
        (None, None) => (iw, ih),
    };
    Rect { x: r.x + p.x.0 * (r.w - w) + p.x.1, y: r.y + p.y.0 * (r.h - h) + p.y.1, w, h }
}

impl Canvas<'_> {
    /// Пиксели холста, которых касается прямоугольник (в пикселях холста) внутри обрезки `clip` (css-пиксели).
    pub(super) fn span(&self, x0: f32, y0: f32, x1: f32, y1: f32, clip: Rect) -> (i32, i32, i32, i32) {
        let sc = self.sc;
        let (cx0, cy0, cx1, cy1) = (clip.x * sc, clip.y * sc, (clip.x + clip.w) * sc, (clip.y + clip.h) * sc);
        (
            x0.max(cx0).floor().max(0.0) as i32,
            x1.min(cx1).ceil().min(self.w as f32) as i32,
            y0.max(cy0).floor().max(0.0) as i32,
            y1.min(cy1).ceil().min(self.h as f32) as i32,
        )
    }

    pub fn rrect(&mut self, r: Rect, rad: [f32; 4], c: u32, alpha: f32, clip: Rect) {
        self.ring(r, rad, None, c, alpha, clip)
    }

    /// Скруглённый прямоугольник; с `hole` — рамка (внешняя форма минус внутренняя), внутренность не трогается.
    pub fn ring(&mut self, r: Rect, rad: [f32; 4], hole: Option<(Rect, [f32; 4])>, c: u32, alpha: f32, clip: Rect) {
        self.ring_with(r, rad, hole, clip, |_, _| (c, alpha))
    }

    /// Как `ring`, но цвет и непрозрачность каждой точки (в пикселях холста) выбирает `paint`.
    fn ring_with(
        &mut self,
        r: Rect,
        rad: [f32; 4],
        hole: Option<(Rect, [f32; 4])>,
        clip: Rect,
        paint: impl Fn(f32, f32) -> (u32, f32),
    ) {
        let outer = Shape::new(r, rad, self.sc);
        let hole = hole.map(|(h, hr)| Shape::new(h, hr, self.sc));
        let (ix0, ix1, iy0, iy1) = self.span(outer.x0, outer.y0, outer.x1, outer.y1, clip);
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let mut a = outer.cov(fx, fy);
                if let Some(h) = &hole {
                    a *= 1.0 - h.cov(fx, fy);
                }
                if a > 0.0 {
                    let (c, k) = paint(fx, fy);
                    let a = a * k;
                    if a > 0.0 {
                        put(&mut self.buf[(y * self.w + x) as usize], c, a);
                    }
                }
            }
        }
    }

    /// Рамка коробки `r`: у каждой стороны свой цвет `cols` (порядок: верх, право, низ, лево) и толщина `b`.
    /// Стыки сторон идут по диагонали от внешнего угла к внутреннему, как в браузерах.
    pub fn border(&mut self, r: Rect, rad: [f32; 4], b: [f32; 4], cols: &[[u8; 4]; 4], alpha: f32, clip: Rect) {
        let hole = Some(inner_edge(r, rad, b));
        let drawn: Vec<usize> = (0..4).filter(|&i| b[i] > 0.0).collect();
        if drawn.iter().all(|&i| cols[i] == cols[drawn[0]]) {
            let c = cols[drawn[0]];
            self.ring(r, rad, hole, rgb(c), alpha * c[3] as f32 / 255.0, clip);
            return;
        }
        let sc = self.sc;
        let (x0, y0, x1, y1) = (r.x * sc, r.y * sc, (r.x + r.w) * sc, (r.y + r.h) * sc);
        let w = b.map(|v| v * sc);
        let colors = cols.map(|c| (rgb(c), alpha * c[3] as f32 / 255.0));
        self.ring_with(r, rad, hole, clip, |fx, fy| {
            // сторона, к которой точка ближе всего в долях её толщины
            let near = |d: f32, t: f32| if t > 0.0 { d / t } else { f32::INFINITY };
            let score = [near(fy - y0, w[0]), near(x1 - fx, w[1]), near(y1 - fy, w[2]), near(fx - x0, w[3])];
            let mut side = 0;
            for i in 1..4 {
                if score[i] < score[side] {
                    side = i;
                }
            }
            colors[side]
        });
    }

    /// Как `ring`, но коробка повёрнута/растянута матрицей `m` (css-пиксели страницы → css-пиксели окна).
    /// Каждая точка холста переводится обратно в координаты коробки, покрытие считается там же.
    pub fn xring(&mut self, r: Rect, rad: [f32; 4], hole: Option<(Rect, [f32; 4])>, c: u32, alpha: f32, m: &Mat) {
        let sc = self.sc;
        let dev = mul(&[sc, 0.0, 0.0, sc, 0.0, 0.0], m);
        let Some(inv) = invert(&dev) else { return };
        // k — во сколько раз коробка растянута: сглаживание краёв берём в масштабе экрана
        let k = (dev[0] * dev[3] - dev[1] * dev[2]).abs().sqrt();
        let corners =
            [(r.x, r.y), (r.x + r.w, r.y), (r.x, r.y + r.h), (r.x + r.w, r.y + r.h)].map(|(x, y)| apply(&dev, x, y));
        let minx = corners.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        let maxx = corners.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        let miny = corners.iter().map(|p| p.1).fold(f32::MAX, f32::min);
        let maxy = corners.iter().map(|p| p.1).fold(f32::MIN, f32::max);
        let (ix0, ix1) = (minx.floor().max(0.0) as i32, maxx.ceil().min(self.w as f32) as i32);
        let (iy0, iy1) = (miny.floor().max(0.0) as i32, maxy.ceil().min(self.h as f32) as i32);
        let outer = Shape::new(r, rad, k);
        let hole = hole.map(|(h, hr)| Shape::new(h, hr, k));
        for y in iy0..iy1 {
            for x in ix0..ix1 {
                let (lx, ly) = apply(&inv, x as f32 + 0.5, y as f32 + 0.5);
                let (fx, fy) = (lx * k, ly * k);
                let mut a = outer.cov(fx, fy);
                if let Some(h) = &hole {
                    a *= 1.0 - h.cov(fx, fy);
                }
                let a = a * alpha;
                if a > 0.0 {
                    put(&mut self.buf[(y * self.w + x) as usize], c, a);
                }
            }
        }
    }

    /// Коробка под scale/rotate: фон и рамка рисуются через матрицу (рамка — цветом первой видимой стороны,
    /// градиент — первым цветом), картинка — в охватывающий прямоугольник.
    pub(super) fn draw_transformed(&mut self, it: &Item, m: &Mat) {
        if it.bg[3] > 0 {
            self.xring(it.r, it.rad, None, rgb(it.bg), it.a * it.bg[3] as f32 / 255.0, m);
        } else if let Some(c) = it.grad.as_ref().and_then(|g| g.stops.first()).map(|s| s.1) {
            self.xring(it.r, it.rad, None, rgb(c), it.a * c[3] as f32 / 255.0, m);
        }
        if let Some(c) = it.visible_border_color() {
            let hole = Some(inner_edge(it.r, it.rad, it.b));
            self.xring(it.r, it.rad, hole, rgb(c), it.a * c[3] as f32 / 255.0, m);
        }
    }

    /// Картинка вписывается с обрезкой (как object-fit: cover), углы скругляются.
    pub fn image(&mut self, r: Rect, rad: [f32; 4], im: &Img, alpha: f32, clip: Rect) {
        let shape = Shape::new(r, rad, self.sc);
        let Shape { x0, y0, x1, y1, rad } = shape;
        if x1 <= x0 || y1 <= y0 || im.w == 0 || im.h == 0 {
            return;
        }
        let k = ((x1 - x0) / im.w as f32).max((y1 - y0) / im.h as f32);
        let (ox, oy) = ((im.w as f32 * k - (x1 - x0)) / 2.0, (im.h as f32 * k - (y1 - y0)) / 2.0);
        let (ix0, ix1, iy0, iy1) = self.span(x0, y0, x1, y1, clip);
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            let sy = (((fy - y0 + oy) / k) as u32).min(im.h - 1);
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let a = alpha * corner_cov(fx, fy, x0, y0, x1, y1, &rad);
                let sx = (((fx - x0 + ox) / k) as u32).min(im.w - 1);
                let i = (sy * im.w + sx) as usize;
                let a = a * im.al[i] as f32 / 255.0;
                if a > 0.0 {
                    put(&mut self.buf[(y * self.w + x) as usize], im.px[i], a);
                }
            }
        }
    }

    /// Картинка растянута на прямоугольник `dst` (css-пиксели); видна только внутри коробки `r` (углы скругляются).
    pub fn image_fit(&mut self, r: Rect, rad: [f32; 4], dst: Rect, im: &Img, alpha: f32, clip: Rect) {
        let sc = self.sc;
        let Shape { x0, y0, x1, y1, rad } = Shape::new(r, rad, sc);
        let (dx0, dy0, dw, dh) = (dst.x * sc, dst.y * sc, dst.w * sc, dst.h * sc);
        if x1 <= x0 || y1 <= y0 || im.w == 0 || im.h == 0 || dw <= 0.0 || dh <= 0.0 {
            return;
        }
        let (ix0, ix1, iy0, iy1) = self.span(x0.max(dx0), y0.max(dy0), x1.min(dx0 + dw), y1.min(dy0 + dh), clip);
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            let sy = (((fy - dy0) / dh * im.h as f32) as u32).min(im.h - 1);
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let a = alpha * corner_cov(fx, fy, x0, y0, x1, y1, &rad);
                let sx = (((fx - dx0) / dw * im.w as f32) as u32).min(im.w - 1);
                let i = (sy * im.w + sx) as usize;
                let a = a * im.al[i] as f32 / 255.0;
                if a > 0.0 {
                    put(&mut self.buf[(y * self.w + x) as usize], im.px[i], a);
                }
            }
        }
    }

    /// Нарисовать одну коробку без преобразования; `dy` — прокрутка.
    pub(super) fn draw_item(&mut self, it: &Item, dy: f32, imgs: &Images) {
        let r = Rect { y: it.r.y - dy, ..it.r };
        let clip = Rect { y: it.clip.y - dy, ..it.clip };
        for sh in it.shadows.iter().filter(|s| !s.inset) {
            self.shadow(r, it.rad, sh, it.a, clip);
        }
        if it.bg[3] > 0 {
            self.rrect(r, it.rad, rgb(it.bg), it.a * it.bg[3] as f32 / 255.0, clip);
        }
        if let Some(g) = &it.grad {
            self.gradient(r, it.rad, g, it.a, clip);
        }
        for sh in it.shadows.iter().filter(|s| s.inset) {
            self.inset_shadow(r, it.rad, it.b, sh, it.a, clip);
        }
        let bordered = it.visible_border_color().is_some();
        if bordered {
            self.border(r, it.rad, it.b, &it.bcs, it.a, clip);
        }
        // серая плашка только пока картинка грузится: прозрачные места загруженной картинки не должны сереть
        let loaded = it.src.as_ref().is_some_and(|u| imgs.contains_key(u)) || it.svg.is_some();
        if it.ph && it.bg[3] == 0 && it.grad.is_none() && !bordered && !loaded {
            self.rrect(r, it.rad, 0xe5e5e5, it.a, clip);
        }
        if let Some(im) = it.src.as_ref().and_then(|u| imgs.get(u)) {
            match it.place {
                Some(p) => {
                    let dst = place_rect(&p, r, im.w, im.h);
                    self.image_fit(r, it.rad, dst, im, it.a, clip);
                }
                None => self.image(r, it.rad, im, it.a, clip),
            }
        }
        if let Some(im) = &it.svg {
            self.image(r, [0.0; 4], im, it.a, clip);
        }
        if let Some(k) = it.mark {
            self.mark(r, k, it.a, clip);
        }
    }

    pub fn paint(&mut self, sc: &Scene, scroll: f32, fr: &FontVec, fb: &FontVec, cache: &mut Glyphs) -> (usize, usize) {
        self.paint_with(sc, scroll, fr, fb, &Extra::default(), cache, &HashMap::new())
    }

    pub fn paint_with(
        &mut self,
        sc: &Scene,
        scroll: f32,
        fr: &FontVec,
        fb: &FontVec,
        ex: &Extra,
        cache: &mut Glyphs,
        imgs: &Images,
    ) -> (usize, usize) {
        self.buf.fill(sc.canvas);
        // есть группы композитинга (прозрачность, filter, clip-path): отдельный путь с холстами групп
        if !sc.groups.is_empty() {
            return super::group::paint_grouped(self, sc, scroll, fr, fb, ex, cache, imgs);
        }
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
                nb += 1;
                self.draw_item(it, dy, imgs);
            }
            while ti < sc.texts.len() && sc.texts[ti].0 == layer {
                let t = &sc.texts[ti].2;
                ti += 1;
                let face = resolve_face(ex, super::text::face_key(t));
                let main = face_font(ex, fr, fb, face);
                let dy = if t.fixed { 0.0 } else { scroll };
                ng += self.text_ex(t, dy, main, ex.fallback.as_ref(), ex.emoji.as_ref(), face, cache);
            }
        }
        (nb, ng)
    }
}
