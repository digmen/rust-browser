//! Картинки: загрузка и раскодирование.

use std::collections::HashMap;

/// Картинка, раскодированная в пиксели 0xRRGGBB с прозрачностью.
pub struct Img {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u32>,
    pub al: Vec<u8>,
}
pub type Images = HashMap<String, Img>;

/// Скачать и раскодировать картинку (jpeg, png, webp, gif).
pub fn load_img(url: &str) -> Option<Img> {
    let r = net::get(url)?;
    if r.status >= 400 {
        return None;
    }
    let im = image::load_from_memory(&r.body).ok()?.to_rgba8();
    let (w, h) = im.dimensions();
    let mut px = Vec::with_capacity((w * h) as usize);
    let mut al = Vec::with_capacity((w * h) as usize);
    for p in im.pixels() {
        px.push((p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32);
        al.push(p[3]);
    }
    Some(Img { w, h, px, al })
}
