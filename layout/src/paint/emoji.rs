//! Цветные эмодзи Apple: растровые PNG из таблицы sbix системного `Apple Color Emoji.ttc`.
//! Файл большой (около 180 МБ), поэтому читается через mmap, а не целиком в память.
//!
//! Составные эмодзи (флаги, клавиши, оттенки кожи, ZWJ-последовательности) шрифт отдаёт одним глифом,
//! только лигатуры лежат в таблице morx, а не в GSUB. Поэтому глиф ищется по имени в таблице post:
//! `u1F1F0_u1F1EC` (флаг КГ), `u0031_u20E3` (клавиша 1), `u1F44D.3` (👍 с 3-м оттенком кожи),
//! `u1F9D1_u1F4BB.0` (🧑‍💻). Если глифа с таким именем нет, кластер рисуется по символам, как раньше.

use image::{imageops::FilterType, ImageFormat};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use ttf_parser::{Face, GlyphId, RasterImageFormat};

pub const SYS_EMOJI: &str = "/System/Library/Fonts/Apple Color Emoji.ttc";

/// Размер strike, из которого берётся растр (в таблице sbix Apple есть 160 px на em).
const STRIKE_PPEM: u16 = 160;

pub struct Emoji {
    data: memmap2::Mmap,
    /// Кластер → глиф (None — глифа нет). Один и тот же кластер приходит на каждом кадре.
    names: RefCell<HashMap<String, Option<GlyphId>>>,
}

/// Символы без ширины и без рисунка: вариационные селекторы, соединитель, клавиша.
pub fn is_zero_width(ch: char) -> bool {
    matches!(ch as u32, 0xFE0E | 0xFE0F | 0x200D | 0x20E3)
}

/// Символы, которые могут быть эмодзи (диапазоны Unicode с эмодзи-символами).
pub fn is_emoji(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1F000..=0x1FAFF
            | 0x2194..=0x2199
            | 0x21A9..=0x21AA
            | 0x231A..=0x231B
            | 0x2328
            | 0x23CF
            | 0x23E9..=0x23FA
            | 0x24C2
            | 0x25AA..=0x25FE
            | 0x2600..=0x27BF
            | 0x2934..=0x2935
            | 0x2B05..=0x2B55
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
    )
}

/// Рисовать ли символ эмодзи. Символы из основного шрифта (меньше U+1F000) остаются текстом,
/// если основной шрифт их знает: иначе ✓, ☺ и т. п. стали бы цветными.
pub fn wanted(ch: char, main_has_glyph: bool) -> bool {
    is_emoji(ch) && (ch as u32 >= 0x1F000 || !main_has_glyph)
}

/// Имена глифов для кластера в порядке проверки: `основа.N`, затем `основа`.
/// Основа — кодовые точки кластера в верхнем регистре через `_`, без селекторов вариантов (FE0E/FE0F)
/// и соединителя (200D). Оттенок кожи (1F3FB–1F3FF) не входит в основу: его номер (1–5) идёт после точки.
pub fn glyph_names(cluster: &str) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut skin = 0u32;
    for ch in cluster.chars() {
        match ch as u32 {
            0xFE0E | 0xFE0F | 0x200D => {}
            cp @ 0x1F3FB..=0x1F3FF => skin = cp - 0x1F3FA,
            cp => parts.push(format!("u{:04X}", cp)),
        }
    }
    if parts.is_empty() {
        return Vec::new();
    }
    let base = parts.join("_");
    vec![format!("{}.{}", base, skin), base]
}

impl Emoji {
    /// Открывает файл шрифта эмодзи. Нет файла или он не читается — None (эмодзи рисуются как текст).
    pub fn load(path: &str) -> Option<Emoji> {
        let file = File::open(path).ok()?;
        // SAFETY: системный файл только для чтения; карта живёт, пока жив `Emoji`.
        let data = unsafe { memmap2::Mmap::map(&file) }.ok()?;
        Face::parse(&data, 0).ok()?;
        Some(Emoji { data, names: RefCell::new(HashMap::new()) })
    }

    fn face(&self) -> Option<Face<'_>> {
        Face::parse(&self.data, 0).ok()
    }

    /// Глиф цветного растра для одного символа (None — у символа нет цветного рисунка).
    pub fn char_gid(&self, ch: char) -> Option<GlyphId> {
        let face = self.face()?;
        let gid = face.glyph_index(ch)?;
        face.glyph_raster_image(gid, STRIKE_PPEM)?;
        Some(gid)
    }

    /// Глиф цветного растра для кластера из нескольких символов (флаг, клавиша, оттенок, ZWJ).
    /// Кластер с текстовым селектором FE0E не рисуется цветом. None — такого глифа нет.
    pub fn cluster_gid(&self, cluster: &str) -> Option<GlyphId> {
        if cluster.contains('\u{FE0E}') {
            return None;
        }
        if let Some(hit) = self.names.borrow().get(cluster) {
            return *hit;
        }
        let names = glyph_names(cluster);
        let gid = self.face().and_then(|face| {
            names.iter().find_map(|name| {
                let gid = face.glyph_index_by_name(name)?;
                face.glyph_raster_image(gid, STRIKE_PPEM).map(|_| gid)
            })
        });
        self.names.borrow_mut().insert(cluster.to_string(), gid);
        gid
    }

    /// Ширина цветного глифа в долях em.
    pub fn advance_gid(&self, gid: GlyphId) -> Option<f32> {
        let face = self.face()?;
        let adv = face.glyph_hor_advance(gid)?;
        Some(adv as f32 / face.units_per_em() as f32)
    }

    /// Ширина цветного символа в долях em, если у него есть цветной рисунок.
    pub fn advance_em(&self, ch: char) -> Option<f32> {
        self.advance_gid(self.char_gid(ch)?)
    }

    /// Ширина цветного кластера в долях em, если для него есть цветной глиф.
    pub fn cluster_advance_em(&self, cluster: &str) -> Option<f32> {
        self.advance_gid(self.cluster_gid(cluster)?)
    }

    /// Цветной растр глифа при размере `px` пикселей на em.
    /// Результат: смещение левого верхнего угла от точки (перо, базовая линия), ширина, высота, RGBA-байты.
    pub fn raster(&self, gid: GlyphId, px: f32) -> Option<(i32, i32, usize, usize, Vec<u8>)> {
        let face = self.face()?;
        let img = face.glyph_raster_image(gid, STRIKE_PPEM)?;
        if !matches!(img.format, RasterImageFormat::PNG) {
            return None;
        }
        let src = image::load_from_memory_with_format(img.data, ImageFormat::Png).ok()?.to_rgba8();
        let k = px / img.pixels_per_em.max(1) as f32;
        let w = ((img.width as f32 * k).round() as u32).max(1);
        let h = ((img.height as f32 * k).round() as u32).max(1);
        let out = image::imageops::resize(&src, w, h, FilterType::Triangle);
        let ox = (img.x as f32 * k).round() as i32;
        let oy = -((img.y as f32 + img.height as f32) * k).round() as i32;
        Some((ox, oy, w as usize, h as usize, out.into_raw()))
    }
}

#[cfg(test)]
mod tests {
    use super::glyph_names;

    #[test]
    fn names_follow_font_convention() {
        assert_eq!(glyph_names("\u{1F44D}\u{1F3FD}"), vec!["u1F44D.3", "u1F44D"]);
        assert_eq!(glyph_names("\u{1F1F0}\u{1F1EC}"), vec!["u1F1F0_u1F1EC.0", "u1F1F0_u1F1EC"]);
        assert_eq!(glyph_names("1\u{FE0F}\u{20E3}"), vec!["u0031_u20E3.0", "u0031_u20E3"]);
        assert_eq!(glyph_names("\u{1F9D1}\u{200D}\u{1F4BB}"), vec!["u1F9D1_u1F4BB.0", "u1F9D1_u1F4BB"]);
        assert!(glyph_names("\u{FE0F}").is_empty());
    }
}
