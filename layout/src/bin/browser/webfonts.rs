//! Шрифты сайтов из @font-face: превращаем файл в sfnt, который понимает ab_glyph.
//! ttf и otf отдаются как есть; woff (WOFF 1.0) распаковывается; woff2 декодирует крейт wuff (Brotli + glyf/loca).
//! Подключение к раскладке и рисованию — отдельный шаг; до него модуль не вызывается.
#![allow(dead_code)]

use ab_glyph::FontVec;

/// Файл шрифта → байты sfnt. None — формат не поддержан или файл повреждён.
pub fn to_sfnt(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.starts_with(b"wOFF") {
        woff1_to_sfnt(bytes)
    } else if bytes.starts_with(b"wOF2") {
        woff2_to_sfnt(bytes)
    } else if bytes.starts_with(&[0, 1, 0, 0]) || bytes.starts_with(b"OTTO") || bytes.starts_with(b"true") {
        Some(bytes.to_vec())
    } else {
        None
    }
}

/// Готовое лицо шрифта из файла (ttf, otf или woff).
pub fn load_face(bytes: &[u8]) -> Option<FontVec> {
    FontVec::try_from_vec(to_sfnt(bytes)?).ok()
}

/// Больше такого файла шрифта не берём.
const MAX_FACE: usize = 4 << 20;

/// Скачивает лица из очереди реестра (`layout::fontreg::take_pending`) и кладёт их туда.
/// true — хоть одно загрузилось, и страницу надо построить заново.
pub fn fetch(faces: Vec<(u8, usize, String)>) -> bool {
    let mut any = false;
    for (fam, k, url) in faces {
        let Some(r) = net::get(&url).filter(|r| r.status == 200 && r.body.len() <= MAX_FACE) else {
            continue;
        };
        if let Some(font) = load_face(&r.body) {
            layout::fontreg::put(fam, k, font);
            any = true;
        }
    }
    any
}

fn u32_at(b: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_be_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize)
}

fn u16_at(b: &[u8], o: usize) -> Option<usize> {
    Some(u16::from_be_bytes(b.get(o..o + 2)?.try_into().ok()?) as usize)
}

/// Контрольная сумма таблицы sfnt: сумма 32-битных слов, при нехватке дополненных нулями.
fn checksum(d: &[u8]) -> u32 {
    d.chunks(4).fold(0u32, |s, c| {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        s.wrapping_add(u32::from_be_bytes(w))
    })
}

/// WOFF2: wuff (MIT, чистый Rust) распаковывает Brotli и восстанавливает таблицы glyf/loca.
fn woff2_to_sfnt(b: &[u8]) -> Option<Vec<u8>> {
    wuff::decompress_woff2(b).ok()
}

/// WOFF 1.0: заголовок 44 байта, записи таблиц по 20 байт; таблица сжата zlib, если comp < orig.
fn woff1_to_sfnt(b: &[u8]) -> Option<Vec<u8>> {
    let flavor = b.get(4..8)?.to_vec();
    let n = u16_at(b, 12)?;
    if n == 0 {
        return None;
    }
    let mut tables: Vec<([u8; 4], Vec<u8>)> = Vec::with_capacity(n);
    for i in 0..n {
        let e = 44 + 20 * i;
        let tag: [u8; 4] = b.get(e..e + 4)?.try_into().ok()?;
        let off = u32_at(b, e + 4)?;
        let comp = u32_at(b, e + 8)?;
        let orig = u32_at(b, e + 12)?;
        let raw = b.get(off..off + comp)?;
        let data = if comp < orig { miniz_oxide::inflate::decompress_to_vec_zlib(raw).ok()? } else { raw.to_vec() };
        if data.len() != orig {
            return None;
        }
        tables.push((tag, data));
    }
    // таблицы в sfnt идут по возрастанию тега
    tables.sort_by(|a, b| a.0.cmp(&b.0));
    // поля для двоичного поиска по таблицам: наибольшая степень двойки не больше n
    let mut pow2 = 1usize;
    let mut log2 = 0usize;
    while pow2 * 2 <= n {
        pow2 *= 2;
        log2 += 1;
    }
    let base = 12 + 16 * n;
    let mut out = Vec::with_capacity(b.len() + base);
    out.extend_from_slice(&flavor);
    out.extend_from_slice(&(n as u16).to_be_bytes());
    out.extend_from_slice(&((pow2 * 16) as u16).to_be_bytes());
    out.extend_from_slice(&(log2 as u16).to_be_bytes());
    out.extend_from_slice(&(((n - pow2) * 16) as u16).to_be_bytes());
    let mut dir = Vec::with_capacity(16 * n);
    let mut body = Vec::new();
    for (tag, data) in &tables {
        dir.extend_from_slice(tag);
        dir.extend_from_slice(&checksum(data).to_be_bytes());
        dir.extend_from_slice(&((base + body.len()) as u32).to_be_bytes());
        dir.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
    }
    out.extend_from_slice(&dir);
    out.extend_from_slice(&body);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ttf_passes_through() {
        let raw = [0u8, 1, 0, 0, 0, 0, 0, 0];
        assert_eq!(to_sfnt(&raw), Some(raw.to_vec()));
    }

    #[test]
    fn font_face_rules_are_kept_with_family_weight_and_sources() {
        use layout::css::{Env, Sheet};
        let env = Env { vw: 800.0, vh: 600.0, dpr: 1.0 };
        let mut sheet = Sheet::default();
        sheet.add_css(
            "@font-face { font-family: \"Brand Sans\", sans-serif; font-weight: 100 900; font-style: italic; \
             src: local(Brand), url(a.woff2) format(\"woff2\"), url('b.ttf') format('truetype'); }\n\
             @font-face { font-family: Plain; src: url(p.otf); }\n\
             @font-face { font-family: Nothing; src: local(X); }\n\
             p { color: red }",
            &env,
            1,
        );
        assert_eq!(sheet.font_faces.len(), 2);
        let f = &sheet.font_faces[0];
        assert_eq!(f.family, "brand sans");
        assert_eq!(f.weight, (100, 900));
        assert!(f.italic);
        assert_eq!(f.src.len(), 2);
        assert_eq!(f.src[0].url, "a.woff2");
        assert_eq!(f.src[0].format, "woff2");
        assert_eq!(f.src[1].url, "b.ttf");
        let g = &sheet.font_faces[1];
        assert_eq!((g.family.as_str(), g.weight, g.italic), ("plain", (400, 400), false));
        assert_eq!(g.src[0].format, "");
        // обычные правила по-прежнему разбираются
        assert_eq!(sheet.rules.len(), 1);
    }

    #[test]
    fn woff2_broken_file_is_none() {
        assert_eq!(to_sfnt(b"wOF2\0\0\0\0"), None);
        // настоящий файл, обрезанный наполовину
        let full = include_bytes!("testdata/roboto-subset.woff2");
        assert_eq!(to_sfnt(&full[..full.len() / 2]), None);
    }

    #[test]
    fn woff2_subset_loads_as_face() {
        // Roboto (Apache-2.0), подмножество из трёх символов «Abc», сжато fonttools: таблица glyf преобразована
        use ab_glyph::Font;
        let woff2 = include_bytes!("testdata/roboto-subset.woff2");
        let sfnt = to_sfnt(woff2).expect("woff2 должен распаковаться");
        assert_eq!(&sfnt[0..4], &[0, 1, 0, 0]);
        let face = load_face(woff2).expect("ab_glyph должен открыть результат");
        let a = face.glyph_id('A');
        assert_ne!(a.0, 0, "в подмножестве есть A");
        assert_eq!(face.glyph_id('Z').0, 0, "Z в подмножестве нет");
        assert!(face.h_advance_unscaled(a) > 0.0);
        // контур берётся из восстановленного glyf/loca
        let og = face.outline_glyph(a.with_scale(20.0)).expect("у A есть контур");
        let b = og.px_bounds();
        assert!(b.width() > 0.0 && b.height() > 0.0);
    }

    #[test]
    fn woff1_unpacks_stored_and_compressed_tables() {
        // две таблицы: одна хранится как есть, вторая сжата zlib
        let plain = b"abcdefgh".to_vec();
        let packed_src = b"xxxxxxxxxxxxxxxxxxxxxxxxxxxxxx".to_vec();
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(&packed_src, 6);
        assert!(packed.len() < packed_src.len());
        let mut w = Vec::new();
        w.extend_from_slice(b"wOFF");
        w.extend_from_slice(&[0, 1, 0, 0]);
        w.extend_from_slice(&[0, 0, 0, 0]); // length (не проверяем)
        w.extend_from_slice(&2u16.to_be_bytes());
        w.extend_from_slice(&[0, 0]);
        w.extend_from_slice(&[0; 28]); // остальные поля заголовка: до 44 байт всего
        let data_start = 44 + 40;
        let p1 = data_start as u32;
        let p2 = p1 + plain.len() as u32;
        for (tag, off, comp, orig) in [
            (b"aaaa", p1, plain.len() as u32, plain.len() as u32),
            (b"bbbb", p2, packed.len() as u32, packed_src.len() as u32),
        ] {
            w.extend_from_slice(tag);
            w.extend_from_slice(&off.to_be_bytes());
            w.extend_from_slice(&comp.to_be_bytes());
            w.extend_from_slice(&orig.to_be_bytes());
            w.extend_from_slice(&[0; 4]);
        }
        w.extend_from_slice(&plain);
        w.extend_from_slice(&packed);
        let out = to_sfnt(&w).expect("woff1 должен распаковаться");
        assert_eq!(&out[0..4], &[0, 1, 0, 0]);
        assert_eq!(u16::from_be_bytes([out[4], out[5]]), 2);
        // данные первой таблицы лежат там, куда указала запись каталога
        let off1 = u32::from_be_bytes([out[12 + 8], out[12 + 9], out[12 + 10], out[12 + 11]]) as usize;
        assert_eq!(&out[off1..off1 + 8], &plain[..]);
        let off2 = u32::from_be_bytes([out[28 + 8], out[28 + 9], out[28 + 10], out[28 + 11]]) as usize;
        assert_eq!(&out[off2..off2 + packed_src.len()], &packed_src[..]);
    }
}
