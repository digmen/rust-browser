//! Кодировка текста ответа, как в браузере. Порядок выбора:
//! BOM → charset в заголовке Content-Type → для HTML `<meta charset>` или `<meta http-equiv=Content-Type>`
//! в первых 1024 байтах → для CSS правило `@charset` в самом начале файла → UTF-8.
//! Декодирование делает encoding_rs (лицензия MIT OR Apache-2.0, BSD-3-Clause; см. THIRD_PARTY.md).
use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, UTF_8};

/// Какой документ лежит в ответе: от этого зависит, где искать объявление кодировки в тексте.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// HTML (или Content-Type не задан: так страницы и принимает движок): смотрим `<meta>`.
    Html,
    /// Таблица стилей: смотрим `@charset`.
    Css,
    /// Скрипты, JSON, обычный текст: только BOM и заголовок.
    Other,
}

pub fn kind_of(ct: &str) -> Kind {
    let c = ct.trim().to_ascii_lowercase();
    if c.is_empty() || c.starts_with("text/html") || c.starts_with("application/xhtml") {
        Kind::Html
    } else if c.starts_with("text/css") {
        Kind::Css
    } else {
        Kind::Other
    }
}

/// Текст ответа. `ct` — значение заголовка Content-Type (пустая строка, если его нет).
pub fn decode(body: &[u8], ct: &str, kind: Kind) -> String {
    let enc = Encoding::for_bom(body)
        .map(|(e, _)| e)
        .or_else(|| header_charset(ct))
        .or_else(|| match kind {
            Kind::Html => meta_charset(body),
            Kind::Css => css_charset(body),
            Kind::Other => None,
        })
        .unwrap_or(UTF_8);
    // decode() сам снимает BOM; если BOM есть, он перекрывает кодировку (как велит стандарт)
    enc.decode(body).0.into_owned()
}

/// charset=… из заголовка Content-Type (UTF-16 из заголовка не отбрасываем: это решение сервера).
pub fn header_charset(ct: &str) -> Option<&'static Encoding> {
    ct.split(';').skip(1).find_map(|p| {
        let (k, v) = p.split_once('=')?;
        if !k.trim().eq_ignore_ascii_case("charset") {
            return None;
        }
        Encoding::for_label(v.trim().trim_matches(|c| c == '"' || c == '\'').as_bytes())
    })
}

fn is_ws(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c')
}

/// В документе, где кодировка записана в байтах ASCII, UTF-16 не может быть правдой: берём UTF-8.
fn no_utf16(e: &'static Encoding) -> &'static Encoding {
    if e == UTF_16LE || e == UTF_16BE { UTF_8 } else { e }
}

/// Объявление кодировки в HTML: ищем `<meta` в первых 1024 байтах и читаем его атрибуты.
pub fn meta_charset(body: &[u8]) -> Option<&'static Encoding> {
    let b = &body[..body.len().min(1024)];
    let mut i = 0;
    while i + 6 <= b.len() {
        let is_meta = b[i] == b'<'
            && b.get(i + 1..i + 5).is_some_and(|s| s.eq_ignore_ascii_case(b"meta"))
            && b.get(i + 5).is_some_and(|c| is_ws(*c) || *c == b'/');
        if is_meta {
            let (enc, next) = meta_attrs(b, i + 5);
            if let Some(e) = enc {
                return Some(no_utf16(e));
            }
            i = next;
        } else {
            i += 1;
        }
    }
    None
}

/// Разбор атрибутов одного тега `<meta …>`. Возвращает кодировку (если тег её объявляет) и позицию после тега.
fn meta_attrs(b: &[u8], mut i: usize) -> (Option<&'static Encoding>, usize) {
    let mut charset: Option<&[u8]> = None;
    let mut equiv_ct = false;
    let mut content: Option<&[u8]> = None;
    loop {
        while i < b.len() && (is_ws(b[i]) || b[i] == b'/') {
            i += 1;
        }
        if i >= b.len() || b[i] == b'>' {
            break;
        }
        let name_st = i;
        while i < b.len() && !is_ws(b[i]) && !matches!(b[i], b'/' | b'>' | b'=') {
            i += 1;
        }
        let name = b[name_st..i].to_ascii_lowercase();
        while i < b.len() && is_ws(b[i]) {
            i += 1;
        }
        let mut val: &[u8] = b"";
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && is_ws(b[i]) {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                val = &b[vs..i];
                i = (i + 1).min(b.len());
            } else {
                let vs = i;
                while i < b.len() && !is_ws(b[i]) && b[i] != b'>' {
                    i += 1;
                }
                val = &b[vs..i];
            }
        }
        match name.as_slice() {
            b"charset" if charset.is_none() => charset = Some(val),
            b"http-equiv" => equiv_ct = val.eq_ignore_ascii_case(b"content-type"),
            b"content" => content = Some(val),
            _ => {}
        }
    }
    let enc = match charset {
        Some(v) => Encoding::for_label(v),
        None if equiv_ct => content.and_then(charset_in_content),
        None => None,
    };
    (enc, i + 1)
}

/// charset=… внутри значения content, например «text/html; charset=koi8-r».
fn charset_in_content(c: &[u8]) -> Option<&'static Encoding> {
    let p = c.windows(7).position(|w| w.eq_ignore_ascii_case(b"charset"))? + 7;
    let mut i = p;
    while i < c.len() && is_ws(c[i]) {
        i += 1;
    }
    if c.get(i) != Some(&b'=') {
        return None;
    }
    i += 1;
    while i < c.len() && is_ws(c[i]) {
        i += 1;
    }
    if matches!(c.get(i), Some(b'"') | Some(b'\'')) {
        i += 1;
    }
    let vs = i;
    while i < c.len() && !matches!(c[i], b';' | b'"' | b'\'') && !is_ws(c[i]) {
        i += 1;
    }
    Encoding::for_label(&c[vs..i])
}

/// `@charset "имя";` — только если это самое первое в файле правило (так требует CSS).
pub fn css_charset(body: &[u8]) -> Option<&'static Encoding> {
    let rest = body.strip_prefix(b"@charset \"")?;
    let end = rest.iter().position(|&c| c == b'"')?;
    if rest.get(end + 1) != Some(&b';') {
        return None;
    }
    Encoding::for_label(&rest[..end]).map(no_utf16)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CP1251_PRIVET: &[u8] = b"\xCF\xF0\xE8\xE2\xE5\xF2";
    const KOI8R_PRIVET: &[u8] = b"\xF0\xD2\xC9\xD7\xC5\xD4";

    #[test]
    fn windows_1251_by_header() {
        assert_eq!(decode(CP1251_PRIVET, "text/plain; charset=windows-1251", Kind::Other), "Привет");
    }

    #[test]
    fn koi8_r_by_header_with_quotes_and_case() {
        assert_eq!(decode(KOI8R_PRIVET, "text/plain; Charset=\"KOI8-R\"", Kind::Other), "Привет");
    }

    #[test]
    fn utf8_is_the_default() {
        assert_eq!(decode("Привет".as_bytes(), "", Kind::Other), "Привет");
        assert_eq!(decode("Привет".as_bytes(), "text/plain", Kind::Other), "Привет");
    }

    #[test]
    fn shift_jis_and_gbk_by_header() {
        assert_eq!(decode(b"\x93\xFA\x96\x7B", "text/html; charset=Shift_JIS", Kind::Html), "日本");
        assert_eq!(decode(b"\xD6\xD0\xCE\xC4", "text/html; charset=gbk", Kind::Html), "中文");
    }

    #[test]
    fn iso_8859_5_by_header() {
        assert_eq!(decode(b"\xBF\xE0\xD8\xD2\xD5\xE2", "text/plain; charset=iso-8859-5", Kind::Other), "Привет");
    }

    #[test]
    fn utf16_bom_wins_over_header() {
        let b = b"\xFF\xFE\x1F\x04\x40\x04\x38\x04";
        assert_eq!(decode(b, "text/html; charset=windows-1251", Kind::Html), "При");
    }

    #[test]
    fn utf8_bom_is_removed() {
        assert_eq!(decode(b"\xEF\xBB\xBFhi", "text/html", Kind::Html), "hi");
    }

    #[test]
    fn meta_charset_in_html_without_header() {
        let mut page = b"<!DOCTYPE html><html><head><meta charset=\"windows-1251\"></head><body>".to_vec();
        page.extend_from_slice(CP1251_PRIVET);
        page.extend_from_slice(b"</body></html>");
        let text = decode(&page, "text/html", Kind::Html);
        assert!(text.contains("<body>Привет</body>"), "{text}");
    }

    #[test]
    fn meta_http_equiv_content_type() {
        let mut page = b"<html><head><META HTTP-EQUIV='Content-Type' CONTENT='text/html; charset=koi8-r'></head>".to_vec();
        page.extend_from_slice(KOI8R_PRIVET);
        let text = decode(&page, "", Kind::Html);
        assert!(text.ends_with("Привет"), "{text}");
    }

    #[test]
    fn header_wins_over_meta() {
        let mut page = b"<meta charset=\"koi8-r\">".to_vec();
        page.extend_from_slice(CP1251_PRIVET);
        let text = decode(&page, "text/html; charset=windows-1251", Kind::Html);
        assert!(text.ends_with("Привет"), "{text}");
    }

    #[test]
    fn meta_is_not_read_for_scripts() {
        let mut js = b"var s='<meta charset=\"windows-1251\">';".to_vec();
        js.extend_from_slice("Привет'".as_bytes());
        let text = decode(&js, "text/javascript", kind_of("text/javascript"));
        assert!(text.ends_with("Привет'"), "{text}");
        assert!(text.contains("<meta charset=\"windows-1251\">"), "{text}");
    }

    #[test]
    fn css_charset_rule_and_header() {
        let mut css = b"@charset \"windows-1251\";\np::before{content:'".to_vec();
        css.extend_from_slice(CP1251_PRIVET);
        css.extend_from_slice(b"'}");
        let text = decode(&css, "text/css", Kind::Css);
        assert!(text.contains("'Привет'"), "{text}");
        let text = decode(&css, "text/css; charset=utf-8", Kind::Css);
        assert!(!text.contains("Привет"), "заголовок должен перекрыть @charset: {text}");
    }

    #[test]
    fn unknown_label_falls_back_to_utf8() {
        assert_eq!(decode("Привет".as_bytes(), "text/plain; charset=no-such-enc", Kind::Other), "Привет");
    }
}
