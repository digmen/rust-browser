//! Картинки: адреса, загрузка и раскодирование.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Mutex, OnceLock};

/// Картинка, раскодированная в пиксели 0xRRGGBB с прозрачностью.
pub struct Img {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>,
    pub al: Vec<u8>,
}
pub type Images = HashMap<String, Img>;

/// Цвет и непрозрачность картинки в точке `(sx, sy)` (в пикселях картинки, центр пикселя — `i + 0.5`).
/// Билинейно, как Chrome при растягивании: четыре соседних пикселя, взвешенные их непрозрачностью, края зажаты.
pub(super) fn sample(im: &Img, sx: f32, sy: f32) -> (u32, f32) {
    let (w, h) = (im.w as i64, im.h as i64);
    let (fx, fy) = (sx - 0.5, sy - 0.5);
    let (x0, y0) = (fx.floor(), fy.floor());
    let (tx, ty) = (fx - x0, fy - y0);
    let (x0, y0) = (x0 as i64, y0 as i64);
    let (mut r, mut g, mut b, mut wa, mut wt) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (dy, wy) in [(0i64, 1.0 - ty), (1, ty)] {
        for (dx, wx) in [(0i64, 1.0 - tx), (1, tx)] {
            let w_ = wx * wy;
            if w_ <= 0.0 {
                continue;
            }
            let x = (x0 + dx).clamp(0, w - 1) as usize;
            let y = (y0 + dy).clamp(0, h - 1) as usize;
            let i = y * im.w as usize + x;
            let a = im.al[i] as f32 / 255.0 * w_;
            let p = im.px[i];
            r += ((p >> 16) & 255) as f32 * a;
            g += ((p >> 8) & 255) as f32 * a;
            b += (p & 255) as f32 * a;
            wa += a;
            wt += w_;
        }
    }
    if wa <= 0.0 {
        return (0, 0.0);
    }
    let c = ((r / wa).round() as u32) << 16 | ((g / wa).round() as u32) << 8 | (b / wa).round() as u32;
    (c, wa / wt)
}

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
pub(super) fn local_bytes(url: &str) -> Option<Vec<u8>> {
    if let Some(d) = url.strip_prefix("data:") {
        let (head, body) = d.split_once(',')?;
        return Some(if head.ends_with(";base64") { base64_decode(body) } else { percent_decode(body) });
    }
    std::fs::read(url.strip_prefix("file://")?).ok()
}

thread_local! {
    static SIZES: RefCell<HashMap<String, Option<(u32, u32)>>> = RefCell::new(HashMap::new());
}

/// Что известно о картинках из сети: размеры (`None` — не скачалась) и байты, скачанные для замера размера.
#[derive(Default)]
struct Known {
    sizes: HashMap<String, Option<(u32, u32)>>,
    bytes: HashMap<String, Vec<u8>>,
    bytes_total: usize,
}

/// Байты, скачанные для замера, хранятся не больше этого объёма (потом их забирает загрузка картинки).
const KEEP_BYTES: usize = 24 << 20;

fn known() -> &'static Mutex<Known> {
    static K: OnceLock<Mutex<Known>> = OnceLock::new();
    K.get_or_init(|| Mutex::new(Known::default()))
}

/// Собственный размер картинки, если его можно узнать без сети (`data:` и локальные файлы)
/// или он уже замерен (`probe_sizes`, загрузка). Раскладка использует его для `<img>` без width/height.
pub fn natural_size(url: &str) -> Option<(u32, u32)> {
    if let Some(sz) = known().lock().ok()?.sizes.get(url) {
        return *sz;
    }
    if !url.starts_with("data:") && !url.starts_with("file://") {
        return None;
    }
    SIZES.with(|c| {
        *c.borrow_mut().entry(url.to_string()).or_insert_with(|| {
            let bytes = local_bytes(url)?;
            if crate::svg::is_svg_file(&bytes) {
                return crate::svg::file_size(&bytes);
            }
            image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()
        })
    })
}

/// Размер картинки по её байтам: растровая читается по заголовку, svg разбирается.
fn dims_of(bytes: &[u8]) -> Option<(u32, u32)> {
    if crate::svg::is_svg_file(bytes) {
        return crate::svg::file_size(bytes);
    }
    image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.into_dimensions().ok()
}

fn fetch(url: &str) -> Option<Vec<u8>> {
    match local_bytes(url) {
        Some(b) => Some(b),
        None => {
            let r = net::get(url)?;
            if r.status >= 400 {
                return None;
            }
            Some(r.body)
        }
    }
}

/// Адреса картинок страницы, размер которых раскладке пока неизвестен (нет ни атрибутов width и height, ни замера).
pub fn unsized_img_urls(page: &crate::Page) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for nd in page.dom.iter().filter(|n| n.tag == "img") {
        let sized = nd.attr("width").is_some() && nd.attr("height").is_some();
        let Some(u) = nd.attr("src").and_then(|u| resolve(&page.url, u)) else { continue };
        if sized || u.starts_with("data:") || u.starts_with("file://") || out.contains(&u) {
            continue;
        }
        let seen = known().lock().map_or(true, |k| k.sizes.contains_key(&u));
        if !seen {
            out.push(u);
        }
    }
    out.truncate(60);
    out
}

/// Качает картинки (по 8 потоков) и запоминает их размеры, чтобы раскладка дала им место.
/// Возвращает `true`, если узнан хотя бы один новый размер: страницу стоит разложить заново.
pub fn probe_sizes(urls: &[String]) -> bool {
    let next = Mutex::new(0usize);
    let learned = Mutex::new(false);
    std::thread::scope(|sc| {
        for _ in 0..urls.len().min(8) {
            sc.spawn(|| loop {
                let i = {
                    let mut n = next.lock().unwrap();
                    *n += 1;
                    *n - 1
                };
                let Some(u) = urls.get(i) else { return };
                let bytes = fetch(u);
                let size = bytes.as_deref().and_then(dims_of);
                let mut k = known().lock().unwrap();
                k.sizes.insert(u.clone(), size);
                if size.is_some() {
                    *learned.lock().unwrap() = true;
                    if let Some(b) = bytes {
                        if k.bytes_total + b.len() <= KEEP_BYTES {
                            k.bytes_total += b.len();
                            k.bytes.insert(u.clone(), b);
                        }
                    }
                }
            });
        }
    });
    let l = *learned.lock().unwrap();
    l
}

/// Режим проверки без окна: скачанные картинки остаются в кэше байтов, и каждая следующая отрисовка
/// той же страницы не качает их заново (иначе один щелчок ждёт сеть на каждую картинку). В окне выключен.
static KEEP_LOADED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn keep_loaded_bytes(on: bool) {
    KEEP_LOADED.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Загрузить и раскодировать картинку (jpeg, png, webp, gif, svg) по полному адресу.
pub fn load_img(url: &str) -> Option<Img> {
    let keep = KEEP_LOADED.load(std::sync::atomic::Ordering::Relaxed);
    let kept = {
        let mut k = known().lock().ok()?;
        if keep {
            k.bytes.get(url).cloned()
        } else {
            let b = k.bytes.remove(url);
            if let Some(b) = &b {
                k.bytes_total = k.bytes_total.saturating_sub(b.len());
            }
            b
        }
    };
    let bytes = match kept {
        Some(b) => b,
        None => {
            let b = fetch(url)?;
            if keep {
                if let Ok(mut k) = known().lock() {
                    if !k.bytes.contains_key(url) && k.bytes_total + b.len() <= KEEP_BYTES {
                        k.bytes_total += b.len();
                        k.bytes.insert(url.to_string(), b.clone());
                    }
                }
            }
            b
        }
    };
    if crate::svg::is_svg_file(&bytes) {
        let im = crate::svg::file_img(&bytes)?;
        known().lock().ok()?.sizes.insert(url.to_string(), Some((im.w, im.h)));
        return Some(im);
    }
    let im = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let (w, h) = im.dimensions();
    known().lock().ok()?.sizes.insert(url.to_string(), Some((w, h)));
    let mut px = Vec::with_capacity((w * h) as usize);
    let mut al = Vec::with_capacity((w * h) as usize);
    for p in im.pixels() {
        px.push((p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32);
        al.push(p[3]);
    }
    Some(Img { w, h, px, al })
}

/// Значок из `mask-image: url(data:image/svg+xml,…)`: форма из svg, цвет — `color`, размер — коробка.
pub(super) fn mask_icon(base: &str, url: &str, color: [u8; 4], w: u32, h: u32) -> Option<std::sync::Arc<Img>> {
    let u = resolve(base, url)?;
    if !u.starts_with("data:") || color[3] == 0 {
        return None;
    }
    let bytes = local_bytes(&u)?;
    let mut im = crate::svg::file_img_at(&bytes, w, h)?;
    let c = (color[0] as u32) << 16 | (color[1] as u32) << 8 | color[2] as u32;
    for (p, a) in im.px.iter_mut().zip(im.al.iter_mut()) {
        *p = c;
        *a = (*a as u32 * color[3] as u32 / 255) as u8;
    }
    Some(std::sync::Arc::new(im))
}
