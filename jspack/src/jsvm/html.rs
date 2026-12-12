// Лексемы HTML для загрузки страницы.
use super::*;

// ---------- лексемы HTML ----------
// [1, имя, [атрибут, значение, ...], самозакрытый] начало тега; [2, имя] конец; [3, текст]; [4, комментарий]; [5, doctype]
pub(super) const RAW_TEXT: &[&str] = &["script", "style", "xmp", "iframe", "noembed", "noframes", "noscript"];
pub(super) const RC_DATA: &[&str] = &["textarea", "title"];

pub(super) fn entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&", "lt" => "<", "gt" => ">", "quot" => "\"", "apos" => "'", "nbsp" => "\u{a0}", "copy" => "©", "reg" => "®", "trade" => "™",
        "hellip" => "…", "mdash" => "—", "ndash" => "–", "laquo" => "«", "raquo" => "»", "lsquo" => "‘", "rsquo" => "’", "ldquo" => "“", "rdquo" => "”",
        "bull" => "•", "middot" => "·", "times" => "×", "divide" => "÷", "deg" => "°", "plusmn" => "±", "para" => "¶", "sect" => "§", "euro" => "€",
        "pound" => "£", "yen" => "¥", "cent" => "¢", "shy" => "\u{ad}", "zwj" => "\u{200d}", "zwnj" => "\u{200c}", "lrm" => "\u{200e}", "rlm" => "\u{200f}",
        "thinsp" => "\u{2009}", "ensp" => "\u{2002}", "emsp" => "\u{2003}", "larr" => "←", "rarr" => "→", "uarr" => "↑", "darr" => "↓", "hearts" => "♥",
        _ => return None,
    })
}

pub(super) fn decode_entities(s: &str) -> String {
    if !s.contains('&') { return s.to_string(); }
    let b = s.as_bytes(); let mut out = String::with_capacity(s.len()); let mut i = 0;
    while i < b.len() {
        if b[i] == b'&' {
            if b.get(i + 1) == Some(&b'#') {
                let (hex, st) = if matches!(b.get(i + 2), Some(b'x') | Some(b'X')) { (true, i + 3) } else { (false, i + 2) };
                let mut j = st; while j < b.len() && (if hex { b[j].is_ascii_hexdigit() } else { b[j].is_ascii_digit() }) { j += 1; }
                if j > st {
                    let n = u32::from_str_radix(&s[st..j], if hex { 16 } else { 10 }).unwrap_or(0xfffd);
                    let n = match n { 0 => 0xfffd, 0x80..=0x9f => [0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039, 0x152, 0x8d, 0x17d, 0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e, 0x178][(n - 0x80) as usize], n => n };
                    out.push(char::from_u32(n).unwrap_or('\u{fffd}'));
                    i = if b.get(j) == Some(&b';') { j + 1 } else { j }; continue;
                }
            } else {
                let mut j = i + 1; while j < b.len() && j - i < 12 && b[j].is_ascii_alphanumeric() { j += 1; }
                if let Some(e) = entity(&s[i + 1..j]) { if b.get(j) == Some(&b';') { out.push_str(e); i = j + 1; continue; } if matches!(&s[i + 1..j], "amp" | "lt" | "gt" | "quot" | "nbsp" | "copy" | "reg") { out.push_str(e); i = j; continue; } }
            }
        }
        let c = s[i..].chars().next().unwrap(); out.push(c); i += c.len_utf8();
    }
    out
}

pub(super) enum Tok { Start(String, Vec<(String, String)>, bool), End(String), Text(String), Comment(String), Doctype(String) }

pub(super) fn html_tokens(s: &str) -> Vec<Tok> {
    let b = s.as_bytes(); let n = b.len(); let mut out = Vec::new(); let mut i = 0; let mut text_from = 0;
    let flush = |out: &mut Vec<Tok>, from: usize, to: usize| if to > from { out.push(Tok::Text(decode_entities(&s[from..to]))) };
    while i < n {
        if b[i] != b'<' { i += 1; continue; }
        if s[i..].starts_with("<!--") {
            flush(&mut out, text_from, i);
            let e = s[i + 4..].find("-->").map_or(n, |x| i + 4 + x);
            out.push(Tok::Comment(s[i + 4..e].to_string())); i = (e + 3).min(n); text_from = i; continue;
        }
        if s[i..].starts_with("<!") || s[i..].starts_with("<?") {
            flush(&mut out, text_from, i);
            let e = s[i..].find('>').map_or(n, |x| i + x);
            let body = &s[i + 2..e];
            if body.len() >= 7 && body[..7].eq_ignore_ascii_case("doctype") { out.push(Tok::Doctype(body[7..].trim().to_string())) } else { out.push(Tok::Comment(body.to_string())) }
            i = (e + 1).min(n); text_from = i; continue;
        }
        let end = b.get(i + 1) == Some(&b'/');
        let st = if end { i + 2 } else { i + 1 };
        if !b.get(st).map_or(false, |c| c.is_ascii_alphabetic()) { i += 1; continue; }
        flush(&mut out, text_from, i);
        let mut j = st; while j < n && !matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'/' | b'>') { j += 1; }
        let name = s[st..j].to_ascii_lowercase();
        // атрибуты
        let mut attrs: Vec<(String, String)> = Vec::new(); let mut selfc = false;
        loop {
            while j < n && matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c') { j += 1; }
            if j >= n { break; }
            if b[j] == b'>' { j += 1; break; }
            if b[j] == b'/' { if b.get(j + 1) == Some(&b'>') { selfc = true; j += 2; break; } j += 1; continue; }
            let a0 = j; j += 1; while j < n && !matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'/' | b'>' | b'=') { j += 1; }
            let an = s[a0..j].to_ascii_lowercase();
            while j < n && matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c') { j += 1; }
            let mut av = String::new();
            if j < n && b[j] == b'=' {
                j += 1; while j < n && matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c') { j += 1; }
                if j < n && (b[j] == b'"' || b[j] == b'\'') { let q = b[j]; let v0 = j + 1; let e = s[v0..].find(q as char).map_or(n, |x| v0 + x); av = decode_entities(&s[v0..e]); j = (e + 1).min(n); }
                else { let v0 = j; while j < n && !matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'>') { j += 1; } av = decode_entities(&s[v0..j]); }
            }
            if !end && !attrs.iter().any(|(k, _)| *k == an) { attrs.push((an, av)); }
        }
        i = j; text_from = i;
        if end { out.push(Tok::End(name)); continue; }
        let raw = RAW_TEXT.contains(&name.as_str()); let rc = RC_DATA.contains(&name.as_str());
        out.push(Tok::Start(name.clone(), attrs, selfc));
        if (raw || rc) && !selfc {
            // текст до </имя
            let mut k = i; let close = loop {
                match s[k..].find("</") { None => break n, Some(x) => {
                    let p = k + x; let q = p + 2 + name.len();
                    if q <= n && s[p + 2..q].eq_ignore_ascii_case(&name) && b.get(q).map_or(true, |c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'/' | b'>')) { break p; }
                    k = p + 2;
                } }
            };
            if close > i { out.push(Tok::Text(if rc { decode_entities(&s[i..close]) } else { s[i..close].to_string() })); }
            if close < n { out.push(Tok::End(name)); i = s[close..].find('>').map_or(n, |x| close + x + 1); } else { i = n; }
            text_from = i;
        }
    }
    flush(&mut out, text_from, n);
    out
}
