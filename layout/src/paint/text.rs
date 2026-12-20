//! Рисование текста: глифы из шрифта с кэшем покрытия.

use super::cover::blend;
use super::raster::{Canvas, Glyphs};
use super::scene::{rgb, Txt};
use super::emoji::{is_zero_width, wanted, Emoji};
use crate::layout::{face_of, face_with, Rect, F_EMOJI, F_FALLBACK};
use ab_glyph::{point, Font, FontVec, GlyphId, PxScale, ScaleFont};
use unicode_segmentation::UnicodeSegmentation;

/// Предел маски одного глифа (сторона и площадь в пикселях): больше — глиф не рисуем, чтобы не зависнуть и не съесть память.
const MAX_GLYPH_SIDE: usize = 1 << 14;
const MAX_GLYPH_PIXELS: usize = 1 << 24;

/// Единица рисования: обычный символ или цветной глиф (символ или целый кластер: флаг, клавиша, оттенок, ZWJ).
enum Unit {
    Ch(char),
    Color(ttf_parser::GlyphId),
}

/// Делит строку на единицы рисования по границам графемных кластеров.
fn units(s: &str, f: &FontVec, emoji: Option<&Emoji>) -> Vec<Unit> {
    let Some(e) = emoji else {
        return s.chars().map(Unit::Ch).collect();
    };
    let mut out = Vec::with_capacity(s.len());
    for g in s.graphemes(true) {
        if g.chars().count() > 1 {
            if let Some(gid) = e.cluster_gid(g) {
                out.push(Unit::Color(gid));
                continue;
            }
        }
        for ch in g.chars() {
            match e.char_gid(ch) {
                Some(gid) if wanted(ch, f.glyph_id(ch).0 != 0) => out.push(Unit::Color(gid)),
                _ => out.push(Unit::Ch(ch)),
            }
        }
    }
    out
}

/// Лицо для кэша глифов по стилю текста (семейство и начертание, см. `layout::face_with`).
pub fn face_key(t: &Txt) -> u8 {
    face_with(t.fam, face_of(t.bold, t.italic, t.mono))
}

impl Canvas<'_> {
    /// Рисует строку одним шрифтом `f`, без запасного.
    pub fn text(&mut self, t: &Txt, dy: f32, f: &FontVec, cache: &mut Glyphs) -> usize {
        self.text_ex(t, dy, f, None, None, face_key(t), cache)
    }

    /// Рисует строку: `f` — основной шрифт лица `face`, `fallback` — запасной для символов, которых нет в `f`,
    /// `emoji` — цветные эмодзи (если файл найден).
    pub fn text_ex(
        &mut self,
        t: &Txt,
        dy: f32,
        f: &FontVec,
        fallback: Option<&FontVec>,
        emoji: Option<&Emoji>,
        face: u8,
        cache: &mut Glyphs,
    ) -> usize {
        let size = t.fs * self.sc;
        let scale_of = |g: &FontVec| PxScale::from(size * g.height_unscaled() / g.units_per_em().unwrap());
        let scale = scale_of(f);
        let sf = f.as_scaled(scale);
        let base = (t.r.y - dy) * self.sc + (t.r.h * self.sc - (sf.ascent() - sf.descent())) / 2.0 + sf.ascent();
        if base < -50.0 || base > self.h as f32 + 50.0 {
            return 0;
        }
        let clip =
            Rect { x: t.clip.x * self.sc, y: (t.clip.y - dy) * self.sc, w: t.clip.w * self.sc, h: t.clip.h * self.sc };
        let mut pen = t.r.x * self.sc;
        // предыдущий символ: (шрифт — основной?, глиф); кернинг только внутри одного шрифта
        let mut prev: Option<(bool, GlyphId)> = None;
        let mut drawn = 0;
        let c = rgb(t.c);
        let trk = crate::fontreg::tracking_em(f, t.fs) * size;
        for u in units(&t.t, f, emoji) {
            let ch = match u {
                Unit::Ch(ch) => {
                    if is_zero_width(ch) {
                        continue;
                    }
                    ch
                }
                Unit::Color(gid) => {
                    if let Some(e) = emoji {
                        // цветной глиф: растр из таблицы sbix, кэш хранит RGBA (лицо F_EMOJI, ключ — номер глифа)
                        let key = char::from_u32(0xF0000 + gid.0 as u32).unwrap_or('\u{FFFD}');
                        let (ox, oy, w, h, rgba) = cache
                            .entry((key, F_EMOJI, (size * 64.0) as u32))
                            .or_insert_with(|| e.raster(gid, size).unwrap_or((0, 0, 0, 0, vec![])));
                        let (gx, gy) = (pen.round() as i32 + *ox, base.round() as i32 + *oy);
                        if *w > 0 {
                            drawn += 1;
                        }
                        for yy in 0..*h {
                            for xx in 0..*w {
                                let i = (yy * *w + xx) * 4;
                                let a = rgba[i + 3] as f32 / 255.0 * t.a;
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
                                    let src = ((rgba[i] as u32) << 16) | ((rgba[i + 1] as u32) << 8) | rgba[i + 2] as u32;
                                    let p = &mut self.buf[(py * self.w + px) as usize];
                                    *p = blend(*p, src, a);
                                }
                            }
                        }
                        pen += e.advance_gid(gid).unwrap_or(0.0) * size;
                    }
                    prev = None;
                    continue;
                }
            };
            let (g, key_face, is_fb) = match fallback {
                Some(fb) if f.glyph_id(ch).0 == 0 && fb.glyph_id(ch).0 != 0 => (fb, F_FALLBACK, true),
                _ => (f, face, false),
            };
            let gscale = if is_fb { scale_of(g) } else { scale };
            let gsf = g.as_scaled(gscale);
            let gid = g.glyph_id(ch);
            if let Some((prev_main, p)) = prev {
                if prev_main && !is_fb {
                    pen += crate::layout::kern::kern_units(f, &crate::layout::kern::script_tag(ch), p, gid) as f32 * size / f.units_per_em().unwrap_or(2048.0);
                }
            }
            let (ox, oy, w, h, bmp) = cache.entry((ch, key_face, (size * 64.0) as u32)).or_insert_with(|| {
                match g.outline_glyph(gid.with_scale_and_position(gscale, point(0.0, 0.0))) {
                    Some(og) => {
                        let bb = og.px_bounds();
                        let (w, h) = (bb.width() as usize, bb.height() as usize);
                        // глиф размером с экран и больше (font-size в 1e35px и т.п.): не строим гигантскую маску, рисуем без него
                        if w == 0 || h == 0 || w > MAX_GLYPH_SIDE || h > MAX_GLYPH_SIDE || w * h > MAX_GLYPH_PIXELS {
                            return (0, 0, 0, 0, vec![]);
                        }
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
            pen += gsf.h_advance(gid) + t.ls * self.sc + if is_fb { 0.0 } else { trk };
            prev = Some((!is_fb, gid));
        }
        drawn
    }
}
