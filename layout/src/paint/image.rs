//! Картинки: адреса, загрузка и раскодирование.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Cursor;

/// Картинка, раскодированная в пиксели 0xRRGGBB с прозрачностью.
pub struct Img {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>,
    pub al: Vec<u8>,
}
pub type Images = HashMap<String, Img>;

/// Полный адрес картинки: `src` относительно адреса страницы `base`.
/// Понимает `data:`, `http(s)://`, `//хост/…`, `/путь`, `путь`, `../путь`.
pub fn resolve(base: &str, src: &str) -> Option<String> {
    let src = src.trim();
    if src.is_empty() {
        return None;
    }
    if src.starts_with("data:") || src.starts_with("http://") || src.starts_with("https://") || src.starts_with("file://") {
        return Some(src.to_string());
    }
    if let Some(rest) = src.strip_prefix("//") {
        let scheme = if base.starts_with("http://") { "http" } else { "https" };
        return Some(format!("{scheme}://{rest}"));
    }
    let (scheme, rest) = base.split_once("://")?;
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let dir = &path[..path.rfind('/').map_or(0, |i| i + 1)];
    let joined = if src.starts_with('/') { src.to_string() } else { format!("{dir}{src}") };
    // убираем «.» и «..» из пути
    let mut parts: Vec<&str> = vec![];
    for seg in joined.split('/') {
        match seg {
            "." => {}
            ".." => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            s => parts.push(s),
        }
    }
    Some(format!("{scheme}://{host}{}", parts.join("/")))
}

fn b64_value(c: u8) -> Option<u32> {
    match c {
        b'A'..=b'Z' => Some((c - b'A') as u32),
        b'a'..=b'z' => Some((c - b'a') as u32 + 26),
        b'0'..=b'9' => Some((c - b'0') as u32 + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

fn base64_decode(s: &str) -> Vec<u8> {
    let (mut out, mut acc, mut bits) = (vec![], 0u32, 0u32);
    for c in s.bytes().filter_map(b64_value) {
        acc = acc << 6 | c;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    out
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

/// Байты картинки без сети: из `data:` или локального файла (`file://`). Для остальных адресов — `None`.
fn local_bytes(url: &str) -> Option<Vec<u8>> {
    if let Some(d) = url.strip_prefix("data:") {
        let (head, body) = d.split_once(',')?;
        return Some(if head.ends_with(";base64") { base64_decode(body) } else { percent_decode(body) });
    }
    std::fs::read(url.strip_prefix("file://")?).ok()
}

thread_local! {
    static SIZES: RefCell<HashMap<String, Option<(u32, u32)>>> = RefCell::new(HashMap::new());
}

/// Собственный размер картинки, если его можно узнать без сети (`data:` и локальные файлы).
/// Раскладка использует его для `<img>` без width/height.
pub fn natural_size(url: &str) -> Option<(u32, u32)> {
    if !url.starts_with("data:") && !url.starts_with("file://") {
        return None;
    }
    SIZES.with(|c| {
        *c.borrow_mut().entry(url.to_string()).or_insert_with(|| {
            let bytes = local_bytes(url)?;
            image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()
        })
    })
}

/// Загрузить и раскодировать картинку (jpeg, png, webp, gif) по полному адресу.
pub fn load_img(url: &str) -> Option<Img> {
    let bytes = match local_bytes(url) {
        Some(b) => b,
        None => {
            let r = net::get(url)?;
            if r.status >= 400 {
                return None;
            }
            r.body
        }
    };
    let im = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = im.dimensions();
    let mut px = Vec::with_capacity((w * h) as usize);
    let mut al = Vec::with_capacity((w * h) as usize);
    for p in im.pixels() {
        px.push((p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32);
        al.push(p[3]);
    }
    Some(Img { w, h, px, al })
}
