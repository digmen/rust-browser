//! Цветные эмодзи Apple: таблица sbix (растровые PNG) из системного `Apple Color Emoji.ttc`.
//! Файл большой (около 180 МБ), поэтому читается через mmap, а не целиком в память.

use image::{imageops::FilterType, ImageFormat};
use std::fs::File;
use ttf_parser::{Face, RasterImageFormat};

pub const SYS_EMOJI: &str = "/System/Library/Fonts/Apple Color Emoji.ttc";

/// Размер strike, из которого берётся растр (в таблице sbix Apple есть 160 px на em).
const STRIKE_PPEM: u16 = 160;

pub struct Emoji {
    data: memmap2::Mmap,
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

impl Emoji {
    /// Открывает файл шрифта эмодзи. Нет файла или он не читается — None (эмодзи рисуются как текст).
    pub fn load(path: &str) -> Option<Emoji> {
        let file = File::open(path).ok()?;
        // SAFETY: системный файл только для чтения; карта живёт, пока жив `Emoji`.
        let data = unsafe { memmap2::Mmap::map(&file) }.ok()?;
        Face::parse(&data, 0).ok()?;
        Some(Emoji { data })
    }

    fn face(&self) -> Option<Face<'_>> {
        Face::parse(&self.data, 0).ok()
    }

    /// Ширина эмодзи в долях em, если у символа есть цветной рисунок.
    pub fn advance_em(&self, ch: char) -> Option<f32> {
        let face = self.face()?;
        let gid = face.glyph_index(ch)?;
        face.glyph_raster_image(gid, STRIKE_PPEM)?;
        let adv = face.glyph_hor_advance(gid)?;
        Some(adv as f32 / face.units_per_em() as f32)
    }

    /// Цветной растр символа при размере `px` пикселей на em.
    /// Результат: смещение левого верхнего угла от точки (перо, базовая линия), ширина, высота, RGBA-байты.
    pub fn raster(&self, ch: char, px: f32) -> Option<(i32, i32, usize, usize, Vec<u8>)> {
        let face = self.face()?;
        let gid = face.glyph_index(ch)?;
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
