// Рисование посчитанной раскладки в буфер пикселей: коробки, рамки, текст.
use crate::layout::{Fonts, Rect, L};
use crate::style::{Pos, Style};
use crate::{css, style, Page};
use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use std::collections::HashMap;
use std::time::Instant;

pub struct Item {
    pub r: Rect,
    pub bg: [u8; 4],
    pub bc: [u8; 4],
    pub b: [f32; 4],
    pub rad: [f32; 4],
    pub a: f32,
    pub clip: Rect,
    pub fixed: bool,
    pub ph: bool,
    pub src: Option<String>,
    pub svg: Option<std::sync::Arc<Img>>,
}
pub struct Txt {
    pub r: Rect,
    pub t: String,
    pub fs: f32,
    pub bold: bool,
    pub c: [u8; 4],
    pub a: f32,
    pub clip: Rect,
    pub fixed: bool,
}
pub struct Scene {
    pub items: Vec<(i32, usize, Item)>,
    pub texts: Vec<(i32, usize, Txt)>,
    pub h: f32,
    pub canvas: u32,
    pub hits: Vec<(i32, usize, Rect, bool, Rect)>,
}

pub fn rgb(c: [u8; 4]) -> u32 {
    (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}
pub fn inter(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    Rect { x, y, w: ((a.x + a.w).min(b.x + b.w) - x).max(0.0), h: ((a.y + a.h).min(b.y + b.h) - y).max(0.0) }
}

pub fn build(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32) -> Scene {
    let t0 = Instant::now();
    if let Ok(path) = std::env::var("SNAP_SAVE") {
        let _ = std::fs::write(path, crate::snapshot::to_html(p));
    }
    let env = css::Env { vw, vh, dpr };
    let (sheet, _) = crate::sheet(p, &env);
    let st: Vec<Style> = style::compute_all(&p.dom, &sheet, &env);
    let mut l = L::new(&p.dom, &st, fonts, vw, vh);
    l.run();
    let dom = &p.dom;
    let n = dom.len();
    let big = Rect { x: -1e6, y: -1e6, w: 2e6, h: 2e6 };
    // для каждого узла: прозрачность, обрезка, «закреплён», слой
    let mut alpha = vec![1.0f32; n];
    let mut clip = vec![big; n];
    let mut fixed = vec![false; n];
    let mut layer = vec![0i32; n];
    let mut items = vec![];
    let mut h = vh;
    let mut hits = vec![];
    for i in 0..n {
        let par = dom[i].parent;
        let (pa, pc, pf, pl) =
            if par == i || i == 0 { (1.0, big, false, 0) } else { (alpha[par], clip[par], fixed[par], layer[par]) };
        let s = &st[i];
        alpha[i] = pa * if dom[i].is_el() { s.opacity } else { 1.0 };
        fixed[i] = pf || (dom[i].is_el() && s.position == Pos::Fixed);
        layer[i] = if dom[i].is_el() && s.position != Pos::Static && s.z != 0 {
            s.z
        } else if dom[i].is_el() && s.position == Pos::Fixed {
            pl.max(1)
        } else {
            pl
        };
        clip[i] = pc;
        let Some(r) = l.rects[i] else { continue };
        if !fixed[i] {
            h = h.max(r.y + r.h);
        }
        // overflow корня (html, body) относится к окну и содержимое не обрезает
        if dom[i].is_el() && s.overflow_hidden && !matches!(dom[i].tag.as_str(), "html" | "body") {
            clip[i] = inter(pc, r);
        }
        if dom[i].is_el() && s.visible && r.w > 0.0 && r.h > 0.0 {
            hits.push((layer[i], i, r, fixed[i], pc));
        }
        if !dom[i].is_el() || !s.visible {
            continue;
        }
        let ph = matches!(dom[i].tag.as_str(), "img" | "video" | "canvas" | "iframe") && r.w > 4.0 && r.h > 4.0;
        // встроенный svg (значки): рисуем его фигуры в картинку размером с коробку
        let svg = if dom[i].tag == "svg" && r.w >= 1.0 && r.h >= 1.0 && r.w * r.h < 400_000.0 {
            crate::svg::collect(dom, &st, i).map(|g| {
                std::sync::Arc::new(crate::svg::raster(&g, (r.w * dpr).round() as u32, (r.h * dpr).round() as u32))
            })
        } else {
            None
        };
        if s.bg[3] == 0 && s.border.iter().all(|&b| b == 0.0) && !ph && svg.is_none() {
            continue;
        }
        let src = if dom[i].tag == "img" && ph {
            dom[i].attr("src").filter(|u| u.starts_with("http") || u.starts_with("//")).map(|u| {
                if u.starts_with("//") {
                    format!("https:{u}")
                } else {
                    u.to_string()
                }
            })
        } else {
            None
        };
        items.push((
            layer[i],
            i,
            Item {
                r,
                bg: s.bg,
                bc: s.border_color,
                b: s.border,
                rad: s.radius.map(|v| if v < 0.0 { -v * r.w.min(r.h) } else { v }),
                a: alpha[i],
                clip: pc,
                fixed: fixed[i],
                ph,
                src,
                svg,
            },
        ));
    }
    let mut texts = vec![];
    for (k, t) in l.texts.iter().enumerate() {
        let s = &st[t.node];
        if !s.visible || s.color[3] == 0 {
            continue;
        }
        let p = dom[t.node].parent;
        texts.push((
            layer[p],
            k,
            Txt {
                r: Rect { x: t.x, y: t.y, w: t.w, h: t.h },
                t: t.text.clone(),
                fs: s.font_size,
                bold: s.bold,
                c: s.color,
                a: alpha[p] * s.color[3] as f32 / 255.0,
                clip: clip[p],
                fixed: fixed[p],
            },
        ));
    }
    // строка ввода: набранный текст или серая подсказка (placeholder)
    for i in 0..n {
        let d = &dom[i];
        if !(d.tag == "input" || d.tag == "textarea") || !st[i].visible {
            continue;
        }
        if matches!(
            d.attr("type").unwrap_or("text"),
            "checkbox" | "radio" | "range" | "hidden" | "submit" | "button" | "image" | "file" | "color"
        ) {
            continue;
        }
        let Some(r) = l.rects[i] else { continue };
        let s = &st[i];
        let (t, c) = match d.attr("value").filter(|v| !v.is_empty()) {
            Some(v) => (v.to_string(), s.color),
            None => (d.attr("placeholder").unwrap_or("").to_string(), [117, 117, 117, 255]),
        };
        let t = if d.attr("data-focus").is_some() { t + "|" } else { t };
        if t.is_empty() || r.w < 8.0 {
            continue;
        }
        let lh = s.font_size * 1.2;
        let pl = if s.border[3] > 0.0 { s.border[3] } else { 0.0 } + 4.0;
        texts.push((
            layer[i],
            l.texts.len() + i,
            Txt {
                r: Rect { x: r.x + pl, y: r.y + ((r.h - lh) / 2.0).max(0.0), w: (r.w - pl * 2.0).max(0.0), h: lh },
                t,
                fs: s.font_size,
                bold: false,
                c,
                a: alpha[i],
                clip: inter(clip[i], r),
                fixed: fixed[i],
            },
        ));
    }
    items.sort_by_key(|x| (x.0, x.1));
    texts.sort_by_key(|x| (x.0, x.1));
    let root_bg = ["html", "body", "ytd-app"]
        .iter()
        .filter_map(|t| dom.iter().position(|d| d.tag == *t))
        .map(|i| st[i].bg)
        .find(|c| c[3] > 0)
        .map(rgb)
        .unwrap_or(0xffffff);
    eprintln!(
        "сцена {:.0}×{:.0}: коробок {} текстов {} за {:.0} мс",
        vw,
        h,
        items.len(),
        texts.len(),
        t0.elapsed().as_secs_f64() * 1000.0
    );
    hits.sort_by_key(|x| (x.0, x.1));
    Scene { items, texts, h, canvas: root_bg, hits }
}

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

pub type Glyphs = HashMap<(char, bool, u32), (i32, i32, usize, usize, Vec<u8>)>;
pub struct Canvas<'a> {
    pub buf: &'a mut [u32],
    pub w: i32,
    pub h: i32,
    pub sc: f32,
}

fn blend(dst: u32, src: u32, a: f32) -> u32 {
    let mix = |sh: u32| {
        let d = ((dst >> sh) & 255) as f32;
        let s = ((src >> sh) & 255) as f32;
        ((d + (s - d) * a).round() as u32) << sh
    };
    mix(16) | mix(8) | mix(0)
}

/// Покрытие точки скруглённым прямоугольником (0..1), радиусы углов: левый-верхний, правый-верхний, правый-нижний, левый-нижний.
fn rcov(fx: f32, fy: f32, x0: f32, y0: f32, x1: f32, y1: f32, rad: &[f32; 4]) -> f32 {
    let mut a = (fx - x0 + 0.5).min(x1 - fx + 0.5).clamp(0.0, 1.0) * (fy - y0 + 0.5).min(y1 - fy + 0.5).clamp(0.0, 1.0);
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let rd = if fy < my {
        if fx < mx {
            rad[0]
        } else {
            rad[1]
        }
    } else if fx < mx {
        rad[3]
    } else {
        rad[2]
    };
    if rd > 0.0 {
        let ccx = if fx < mx {
            if fx < x0 + rd {
                Some(x0 + rd)
            } else {
                None
            }
        } else if fx > x1 - rd {
            Some(x1 - rd)
        } else {
            None
        };
        let ccy = if fy < my {
            if fy < y0 + rd {
                Some(y0 + rd)
            } else {
                None
            }
        } else if fy > y1 - rd {
            Some(y1 - rd)
        } else {
            None
        };
        if let (Some(a1), Some(b1)) = (ccx, ccy) {
            let d = ((fx - a1).powi(2) + (fy - b1).powi(2)).sqrt();
            a = a.min((rd - d + 0.5).clamp(0.0, 1.0));
        }
    }
    a
}

impl Canvas<'_> {
    pub fn rrect(&mut self, r: Rect, rad: [f32; 4], c: u32, alpha: f32, clip: Rect) {
        self.ring(r, rad, None, c, alpha, clip)
    }
    /// Скруглённый прямоугольник; с `hole` — рамка (внешняя форма минус внутренняя), внутренность не трогается.
    pub fn ring(&mut self, r: Rect, rad: [f32; 4], hole: Option<(Rect, [f32; 4])>, c: u32, alpha: f32, clip: Rect) {
        let sc = self.sc;
        let dev = |r: Rect, rad: [f32; 4]| {
            let (x0, y0, x1, y1) = (r.x * sc, r.y * sc, (r.x + r.w) * sc, (r.y + r.h) * sc);
            let half = ((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
            (x0, y0, x1, y1, rad.map(|v| (v * sc).min(half).max(0.0)))
        };
        let (x0, y0, x1, y1, rad) = dev(r, rad);
        let hole = hole.map(|(h, hr)| dev(h, hr));
        let (cx0, cy0, cx1, cy1) = (clip.x * sc, clip.y * sc, (clip.x + clip.w) * sc, (clip.y + clip.h) * sc);
        let iy0 = y0.max(cy0).floor().max(0.0) as i32;
        let iy1 = y1.min(cy1).ceil().min(self.h as f32) as i32;
        let ix0 = x0.max(cx0).floor().max(0.0) as i32;
        let ix1 = x1.min(cx1).ceil().min(self.w as f32) as i32;
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let mut a = rcov(fx, fy, x0, y0, x1, y1, &rad);
                if let Some((hx0, hy0, hx1, hy1, hr)) = &hole {
                    a *= 1.0 - rcov(fx, fy, *hx0, *hy0, *hx1, *hy1, hr);
                }
                let a = a * alpha;
                if a > 0.0 {
                    let p = &mut self.buf[(y * self.w + x) as usize];
                    *p = if a >= 1.0 { c } else { blend(*p, c, a) };
                }
            }
        }
    }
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
    /// Картинка вписывается с обрезкой (как object-fit: cover), углы скругляются.
    pub fn image(&mut self, r: Rect, rad: [f32; 4], im: &Img, alpha: f32, clip: Rect) {
        let sc = self.sc;
        let (x0, y0, x1, y1) = (r.x * sc, r.y * sc, (r.x + r.w) * sc, (r.y + r.h) * sc);
        if x1 <= x0 || y1 <= y0 || im.w == 0 || im.h == 0 {
            return;
        }
        let k = ((x1 - x0) / im.w as f32).max((y1 - y0) / im.h as f32);
        let (ox, oy) = ((im.w as f32 * k - (x1 - x0)) / 2.0, (im.h as f32 * k - (y1 - y0)) / 2.0);
        let half = ((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        let rad = rad.map(|v| (v * sc).min(half).max(0.0));
        let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (cx0, cy0, cx1, cy1) = (clip.x * sc, clip.y * sc, (clip.x + clip.w) * sc, (clip.y + clip.h) * sc);
        let iy0 = y0.max(cy0).floor().max(0.0) as i32;
        let iy1 = y1.min(cy1).ceil().min(self.h as f32) as i32;
        let ix0 = x0.max(cx0).floor().max(0.0) as i32;
        let ix1 = x1.min(cx1).ceil().min(self.w as f32) as i32;
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            let sy = (((fy - y0 + oy) / k) as u32).min(im.h - 1);
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let mut a = alpha;
                let rd = if fy < my {
                    if fx < mx {
                        rad[0]
                    } else {
                        rad[1]
                    }
                } else if fx < mx {
                    rad[3]
                } else {
                    rad[2]
                };
                if rd > 0.0 {
                    let ccx = if fx < mx {
                        if fx < x0 + rd {
                            Some(x0 + rd)
                        } else {
                            None
                        }
                    } else if fx > x1 - rd {
                        Some(x1 - rd)
                    } else {
                        None
                    };
                    let ccy = if fy < my {
                        if fy < y0 + rd {
                            Some(y0 + rd)
                        } else {
                            None
                        }
                    } else if fy > y1 - rd {
                        Some(y1 - rd)
                    } else {
                        None
                    };
                    if let (Some(a1), Some(b1)) = (ccx, ccy) {
                        let d = ((fx - a1).powi(2) + (fy - b1).powi(2)).sqrt();
                        a *= (rd - d + 0.5).clamp(0.0, 1.0);
                    }
                }
                let sx = (((fx - x0 + ox) / k) as u32).min(im.w - 1);
                let i = (sy * im.w + sx) as usize;
                let a = a * im.al[i] as f32 / 255.0;
                if a > 0.0 {
                    let p = &mut self.buf[(y * self.w + x) as usize];
                    *p = if a >= 1.0 { im.px[i] } else { blend(*p, im.px[i], a) };
                }
            }
        }
    }
    pub fn paint(&mut self, sc: &Scene, scroll: f32, fr: &FontVec, fb: &FontVec, cache: &mut Glyphs) -> (usize, usize) {
        self.paint_with(sc, scroll, fr, fb, cache, &HashMap::new())
    }
    pub fn paint_with(
        &mut self,
        sc: &Scene,
        scroll: f32,
        fr: &FontVec,
        fb: &FontVec,
        cache: &mut Glyphs,
        imgs: &Images,
    ) -> (usize, usize) {
        self.buf.fill(sc.canvas);
        let mut nb = 0;
        let mut ng = 0;
        let vis_h = self.h as f32 / self.sc;
        let (mut ii, mut ti) = (0, 0);
        // коробки и текст одного слоя: коробки слоя, затем его текст
        while ii < sc.items.len() || ti < sc.texts.len() {
            let li = sc.items.get(ii).map_or(i32::MAX, |x| x.0);
            let lt = sc.texts.get(ti).map_or(i32::MAX, |x| x.0);
            let layer = li.min(lt);
            while ii < sc.items.len() && sc.items[ii].0 == layer {
                let it = &sc.items[ii].2;
                ii += 1;
                let dy = if it.fixed { 0.0 } else { scroll };
                if it.r.y - dy > vis_h || it.r.y + it.r.h - dy < 0.0 {
                    continue;
                }
                let r = Rect { y: it.r.y - dy, ..it.r };
                let clip = Rect { y: it.clip.y - dy, ..it.clip };
                nb += 1;
                if it.bg[3] > 0 {
                    self.rrect(r, it.rad, rgb(it.bg), it.a * it.bg[3] as f32 / 255.0, clip);
                }
                if it.b.iter().any(|&b| b > 0.0) && it.bc[3] > 0 {
                    let inner = Rect {
                        x: r.x + it.b[3],
                        y: r.y + it.b[0],
                        w: (r.w - it.b[1] - it.b[3]).max(0.0),
                        h: (r.h - it.b[0] - it.b[2]).max(0.0),
                    };
                    self.ring(
                        r,
                        it.rad,
                        Some((inner, it.rad.map(|v| (v - it.b[0]).max(0.0)))),
                        rgb(it.bc),
                        it.a * it.bc[3] as f32 / 255.0,
                        clip,
                    );
                }
                if it.ph && it.bg[3] == 0 && !(it.bc[3] > 0 && it.b.iter().any(|&b| b > 0.0)) {
                    self.rrect(r, it.rad, 0xe5e5e5, it.a, clip);
                }
                if let Some(im) = it.src.as_ref().and_then(|u| imgs.get(u)) {
                    self.image(r, it.rad, im, it.a, clip);
                }
                if let Some(im) = &it.svg {
                    self.image(r, [0.0; 4], im, it.a, clip);
                }
            }
            while ti < sc.texts.len() && sc.texts[ti].0 == layer {
                let t = &sc.texts[ti].2;
                ti += 1;
                ng += self.text(t, if t.fixed { 0.0 } else { scroll }, if t.bold { fb } else { fr }, cache);
            }
        }
        (nb, ng)
    }
}

impl Scene {
    /// Узел под точкой окна (x, y в css-пикселях окна): верхний слой, затем самый поздний в документе.
    pub fn hit(&self, x: f32, y: f32, scroll: f32) -> Option<usize> {
        self.hits
            .iter()
            .rev()
            .find(|(_, _, r, fixed, c)| {
                let py = if *fixed { y } else { y + scroll };
                px_in(r, x, py) && px_in(c, x, py)
            })
            .map(|h| h.1)
    }
}
fn px_in(r: &Rect, x: f32, y: f32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}
