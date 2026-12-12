//! Рисование текста: глифы из шрифта с кэшем покрытия.

use super::cover::blend;
use super::raster::{Canvas, Glyphs};
use super::scene::{rgb, Txt};
use crate::layout::Rect;
use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};

impl Canvas<'_> {
    pub fn text(&mut self, t: &Txt, dy: f32, f: &FontVec, cache: &mut Glyphs) -> usize {
        let size = t.fs * self.sc;
        let scale = PxScale::from(size * f.height_unscaled() / f.units_per_em().unwrap());
        let sf = f.as_scaled(scale);
        let base = (t.r.y - dy) * self.sc + (t.r.h * self.sc - (sf.ascent() - sf.descent())) / 2.0 + sf.ascent();
        if base < -50.0 || base > self.h as f32 + 50.0 {
            return 0;
        }
        let clip =
            Rect { x: t.clip.x * self.sc, y: (t.clip.y - dy) * self.sc, w: t.clip.w * self.sc, h: t.clip.h * self.sc };
        let mut pen = t.r.x * self.sc;
        let mut prev = None;
        let mut drawn = 0;
        let c = rgb(t.c);
        for ch in t.t.chars() {
            let gid = f.glyph_id(ch);
            if let Some(p) = prev {
                pen += sf.kern(p, gid);
            }
            let (ox, oy, w, h, bmp) = cache.entry((ch, t.bold, (size * 64.0) as u32)).or_insert_with(|| {
                match f.outline_glyph(gid.with_scale_and_position(scale, point(0.0, 0.0))) {
                    Some(og) => {
                        let bb = og.px_bounds();
                        let (w, h) = (bb.width() as usize, bb.height() as usize);
                        let mut bmp = vec![0u8; w * h];
                        og.draw(|x, y, c| {
                            let i = y as usize * w + x as usize;
                            if i < bmp.len() {
                                bmp[i] = (c.min(1.0) * 255.0) as u8;
                            }
                        });
                        (bb.min.x as i32, bb.min.y as i32, w, h, bmp)
                    }
                    None => (0, 0, 0, 0, vec![]),
                }
            });
            let gx = pen.round() as i32 + *ox;
            let gy = base.round() as i32 + *oy;
            if *w > 0 {
                drawn += 1;
            }
            for yy in 0..*h {
                for xx in 0..*w {
                    let a = bmp[yy * *w + xx] as f32 / 255.0 * t.a;
                    let (px, py) = (gx + xx as i32, gy + yy as i32);
                    if a > 0.0
                        && px >= 0
                        && py >= 0
                        && px < self.w
                        && py < self.h
                        && (px as f32) >= clip.x
                        && (px as f32) < clip.x + clip.w
                        && (py as f32) >= clip.y
                        && (py as f32) < clip.y + clip.h
                    {
                        let p = &mut self.buf[(py * self.w + px) as usize];
                        *p = blend(*p, c, a);
                    }
                }
            }
            pen += sf.h_advance(gid);
            prev = Some(gid);
        }
        drawn
    }
}
