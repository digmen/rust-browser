// Раскладка: блоки, строки текста, flex, абсолютное и фиксированное позиционирование.
use crate::html::Node;
use crate::style::{Disp, Pos, Style, Val};
use ab_glyph::{Font, FontVec};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Clone, Copy, Default, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub struct TextFrag {
    pub node: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
}

pub struct Fonts {
    reg: FontVec,
    bold: FontVec,
    adv: RefCell<HashMap<(char, bool), f32>>,
}

impl Fonts {
    pub fn load() -> Fonts {
        Fonts::from_files(
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        )
    }
    pub fn from_files(reg: &str, bold: &str) -> Fonts {
        let load = |p: &str| FontVec::try_from_vec(std::fs::read(p).expect("нет шрифта")).unwrap();
        Fonts { reg: load(reg), bold: load(bold), adv: RefCell::new(HashMap::new()) }
    }
    pub fn width(&self, t: &str, fs: f32, bold: bool) -> f32 {
        let f = if bold { &self.bold } else { &self.reg };
        let upm = f.units_per_em().unwrap_or(2048.0);
        let mut c = self.adv.borrow_mut();
        let mut w = 0.0;
        for ch in t.chars() {
            w += *c.entry((ch, bold)).or_insert_with(|| f.h_advance_unscaled(f.glyph_id(ch)) / upm);
        }
        w * fs
    }
}

pub struct L<'a> {
    pub dom: &'a [Node],
    pub st: &'a [Style],
    pub fonts: &'a Fonts,
    pub vw: f32,
    pub vh: f32,
    pub rects: Vec<Option<Rect>>,
    pub texts: Vec<TextFrag>,
    placed: Vec<usize>,
    measure: bool,
    mcache: HashMap<(usize, u32, u32, u32, u32), f32>,
    icache: HashMap<(usize, bool), f32>,
    abs: Vec<Vec<(usize, f32, f32)>>,
    fixed: Vec<(usize, f32, f32)>,
    pub layouts: usize,
    // высота содержимого блока, внутри которого идёт строка: для height: 100% у строчных блоков (картинок)
    run_ch: Option<f32>,
}

enum Pc {
    Word { t: String, w: f32, node: usize },
    Space { w: f32 },
    Atom { node: usize, w: f32, h: f32, m: [f32; 4] },
    Open(usize, f32),
    Close(usize, f32),
    Br,
}

fn rw_active(w: f32, b: f32, y: f32) -> f32 {
    if y < b {
        w
    } else {
        0.0
    }
}
fn col(a: f32, b: f32) -> f32 {
    if a >= 0.0 && b >= 0.0 {
        a.max(b)
    } else if a < 0.0 && b < 0.0 {
        a.min(b)
    } else {
        a + b
    }
}

const REPLACED: &[&str] =
    &["img", "svg", "video", "iframe", "canvas", "embed", "object", "input", "textarea", "select", "audio", "math"];

impl<'a> L<'a> {
    pub fn new(dom: &'a [Node], st: &'a [Style], fonts: &'a Fonts, vw: f32, vh: f32) -> L<'a> {
        L {
            dom,
            st,
            fonts,
            vw,
            vh,
            rects: vec![None; dom.len()],
            texts: vec![],
            placed: vec![],
            measure: false,
            mcache: HashMap::new(),
            icache: HashMap::new(),
            abs: vec![],
            fixed: vec![],
            layouts: 0,
            run_ch: None,
        }
    }

    pub fn run(&mut self) {
        let Some(html) = (0..self.dom.len()).find(|&i| self.dom[i].tag == "html") else { return };
        self.abs.push(vec![]);
        let (vw, vh) = (self.vw, self.vh);
        let st = self.st;
        let w = self.spec_w(html, Some(vw)).unwrap_or(vw - st[html].margin[1].or0(vw) - st[html].margin[3].or0(vw));
        self.layout(html, st[html].margin[3].or0(vw), st[html].margin[0].or0(vw), w, None, vw, Some(vh));
        let items = self.abs.pop().unwrap();
        self.layout_abs(items, Rect { x: 0.0, y: 0.0, w: vw, h: vh });
        while !self.fixed.is_empty() {
            let items = std::mem::take(&mut self.fixed);
            self.layout_abs(items, Rect { x: 0.0, y: 0.0, w: vw, h: vh });
        }
    }

    fn is_text(&self, n: usize) -> bool {
        self.dom[n].tag == "#text"
    }
    fn replaced(&self, n: usize) -> bool {
        REPLACED.contains(&self.dom[n].tag.as_str())
    }

    fn kids(&self, n: usize) -> Vec<usize> {
        let mut v = vec![];
        self.collect(n, &mut v);
        v
    }
    fn collect(&self, n: usize, v: &mut Vec<usize>) {
        for &k in &self.dom[n].kids {
            let nd = &self.dom[k];
            if nd.tag == "#text" {
                v.push(k);
            } else if nd.is_el() {
                match self.st[k].display {
                    Disp::None => {}
                    Disp::Contents => self.collect(k, v),
                    _ => v.push(k),
                }
            }
        }
    }
    fn inline_level(&self, k: usize) -> bool {
        if self.is_text(k) {
            return true;
        }
        let s = &self.st[k];
        !s.out_of_flow()
            && s.float == 0
            && matches!(s.display, Disp::Inline | Disp::InlineBlock | Disp::InlineFlex | Disp::InlineGrid)
    }
    fn blank(&self, k: usize) -> bool {
        self.is_text(k) && !self.st[k].pre && self.dom[k].text.chars().all(char::is_whitespace)
    }

    // ---------- размеры ----------

    fn edges(&self, n: usize, cbw: f32) -> ([f32; 4], [bool; 4], [f32; 4], [f32; 4]) {
        let s = &self.st[n];
        if self.is_text(n) {
            return ([0.0; 4], [false; 4], [0.0; 4], [0.0; 4]);
        }
        let mut m = [0.0; 4];
        let mut ma = [false; 4];
        let mut p = [0.0; 4];
        for i in 0..4 {
            ma[i] = s.margin[i].is_auto();
            m[i] = s.margin[i].or0(cbw);
            p[i] = s.padding[i].or0(cbw).max(0.0);
        }
        (m, ma, p, s.border)
    }
    fn pbh(&self, n: usize, cbw: f32) -> f32 {
        let (_, _, p, b) = self.edges(n, cbw);
        p[1] + p[3] + b[1] + b[3]
    }
    fn pbv(&self, n: usize, cbw: f32) -> f32 {
        let (_, _, p, b) = self.edges(n, cbw);
        p[0] + p[2] + b[0] + b[2]
    }
    // при box-sizing: border-box коробка не меньше своих отступов и рамок (height: 0 + padding-top: 56% = пропорция)
    fn bw(&self, n: usize, v: f32, cbw: f32) -> f32 {
        if self.st[n].border_box {
            v.max(self.pbh(n, cbw))
        } else {
            v + self.pbh(n, cbw)
        }
    }
    fn bh(&self, n: usize, v: f32, cbw: f32) -> f32 {
        if self.st[n].border_box {
            v.max(self.pbv(n, cbw))
        } else {
            v + self.pbv(n, cbw)
        }
    }
    fn clamp_w(&self, n: usize, mut w: f32, cbw: Option<f32>) -> f32 {
        let s = &self.st[n];
        let c = cbw.unwrap_or(0.0);
        if let Some(mx) = s.max_w.resolve(cbw) {
            w = w.min(self.bw(n, mx, c));
        }
        if let Some(mn) = s.min_w.resolve(cbw) {
            w = w.max(self.bw(n, mn, c));
        }
        w.max(self.pbh(n, c))
    }
    fn clamp_h(&self, n: usize, mut h: f32, cbw: f32, cbh: Option<f32>) -> f32 {
        let s = &self.st[n];
        if let Some(mx) = s.max_h.resolve(cbh) {
            h = h.min(self.bh(n, mx, cbw));
        }
        if let Some(mn) = s.min_h.resolve(cbh) {
            h = h.max(self.bh(n, mn, cbw));
        }
        h.max(self.pbv(n, cbw))
    }
    fn spec_w(&self, n: usize, cbw: Option<f32>) -> Option<f32> {
        if self.is_text(n) {
            return None;
        }
        let v = self.st[n].width.resolve(cbw)?;
        Some(self.clamp_w(n, self.bw(n, v, cbw.unwrap_or(0.0)), cbw))
    }
    fn spec_h(&self, n: usize, cbw: f32, cbh: Option<f32>) -> Option<f32> {
        if self.is_text(n) {
            return None;
        }
        let v = self.st[n].height.resolve(cbh)?;
        Some(self.clamp_h(n, self.bh(n, v, cbw), cbw, cbh))
    }

    fn replaced_size(&self, n: usize, cw: Option<f32>) -> (f32, f32) {
        let nd = &self.dom[n];
        let num = |a: &str| nd.attr(a).and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok());
        let fs = self.st[n].font_size;
        match nd.tag.as_str() {
            "svg" => {
                let vb = nd.attr("viewbox").and_then(|v| {
                    let p: Vec<f32> =
                        v.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|x| x.parse().ok()).collect();
                    if p.len() == 4 && p[2] > 0.0 && p[3] > 0.0 {
                        Some((p[2], p[3]))
                    } else {
                        None
                    }
                });
                match (num("width"), num("height"), vb) {
                    (Some(w), Some(h), _) => (w, h),
                    (Some(w), None, Some((a, b))) => (w, w * b / a),
                    (None, Some(h), Some((a, b))) => (h * a / b, h),
                    (None, None, Some((a, b))) => {
                        let w = cw.unwrap_or(300.0);
                        (w, w * b / a)
                    }
                    (w, h, _) => (w.unwrap_or(300.0), h.unwrap_or(150.0)),
                }
            }
            "img" => match (num("width"), num("height")) {
                (Some(w), Some(h)) => (w, h),
                (Some(w), None) => (w, 0.0),
                (None, Some(h)) => (0.0, h),
                _ => (0.0, 0.0),
            },
            "video" | "iframe" | "canvas" | "embed" | "object" => {
                (num("width").unwrap_or(300.0), num("height").unwrap_or(150.0))
            }
            "input" => match nd.attr("type").unwrap_or("text") {
                "checkbox" | "radio" => (13.0, 13.0),
                "range" => (129.0, 16.0),
                _ => (fs * 11.3, (fs * 1.15).round()),
            },
            "textarea" => (fs * 13.5, fs * 2.3),
            "select" => (fs * 5.0, (fs * 1.15).round()),
            _ => (0.0, 0.0),
        }
    }

    // ---------- естественная ширина ----------

    fn text_widths(&self, n: usize) -> (f32, f32) {
        let s = &self.st[n];
        let t = &self.dom[n].text;
        let sp = self.fonts.width(" ", s.font_size, s.bold);
        let words: Vec<&str> = t.split_whitespace().collect();
        if words.is_empty() {
            return (0.0, 0.0);
        }
        let ws: Vec<f32> = words.iter().map(|w| self.fonts.width(w, s.font_size, s.bold)).collect();
        let total = ws.iter().sum::<f32>() + sp * (ws.len() as f32 - 1.0);
        let min = if s.nowrap { total } else { ws.iter().cloned().fold(0.0, f32::max) };
        (min, total)
    }

    fn inline_intrinsic(&mut self, k: usize, maxc: bool) -> f32 {
        if self.is_text(k) {
            let (mn, mx) = self.text_widths(k);
            return if maxc { mx } else { mn };
        }
        let st = self.st;
        let s = &st[k];
        if s.display == Disp::Inline && !self.replaced(k) {
            let (m, _, p, b) = self.edges(k, 0.0);
            let extra = m[1] + m[3] + p[1] + p[3] + b[1] + b[3];
            let mut acc = 0.0f32;
            for c in self.kids(k) {
                if st.get(c).map_or(false, |x| x.out_of_flow()) && !self.is_text(c) {
                    continue;
                }
                let w = self.inline_intrinsic(c, maxc);
                if maxc {
                    acc += w
                } else {
                    acc = acc.max(w)
                }
            }
            return acc + if maxc { extra } else { 0.0 };
        }
        let (m, ..) = self.edges(k, 0.0);
        self.intrinsic(k, maxc) + m[1] + m[3]
    }

    pub fn intrinsic(&mut self, n: usize, maxc: bool) -> f32 {
        if let Some(&v) = self.icache.get(&(n, maxc)) {
            return v;
        }
        let st = self.st;
        let s = &st[n];
        let r = if let (Val::Px(w), false) = (&s.width, self.is_text(n)) {
            self.clamp_w(n, self.bw(n, *w, 0.0), None)
        } else if self.replaced(n) {
            let (w, _) = self.replaced_size(n, None);
            self.clamp_w(n, self.bw(n, w, 0.0), None)
        } else {
            let kids = self.kids(n);
            let mut best = 0.0f32;
            if matches!(s.display, Disp::Flex | Disp::InlineFlex) && !s.column {
                let gap = s.gap_col.resolve(None).unwrap_or(0.0);
                let mut sum = 0.0f32;
                let mut cnt = 0;
                for k in kids {
                    if self.blank(k) || (!self.is_text(k) && st[k].out_of_flow()) {
                        continue;
                    }
                    let (m, ..) = self.edges(k, 0.0);
                    let w = self.intrinsic(k, maxc) + m[1] + m[3];
                    cnt += 1;
                    if maxc || !s.wrap {
                        sum += w
                    } else {
                        best = best.max(w)
                    }
                }
                if maxc || !s.wrap {
                    best = sum + gap * (cnt.max(1) - 1) as f32;
                }
            } else {
                let mut run = 0.0f32;
                for k in kids {
                    if !self.is_text(k) && st[k].out_of_flow() {
                        continue;
                    }
                    if self.inline_level(k) {
                        let w = self.inline_intrinsic(k, maxc);
                        if maxc {
                            run += w
                        } else {
                            best = best.max(w)
                        }
                    } else {
                        best = best.max(run);
                        run = 0.0;
                        let (m, ..) = self.edges(k, 0.0);
                        best = best.max(self.intrinsic(k, maxc) + m[1] + m[3]);
                    }
                }
                best = best.max(run);
            }
            if self.is_text(n) {
                best = if maxc { self.text_widths(n).1 } else { self.text_widths(n).0 };
                best
            } else {
                self.clamp_w(n, best + self.pbh(n, 0.0), None)
            }
        };
        self.icache.insert((n, maxc), r);
        r
    }

    fn fit(&mut self, n: usize, avail: f32) -> f32 {
        let mn = self.intrinsic(n, false);
        let mx = self.intrinsic(n, true);
        mx.min(mn.max(avail))
    }

    // ---------- общий вход ----------

    fn measure(&mut self, n: usize, w: f32, hf: Option<f32>, cbw: f32, cbh: Option<f32>) -> f32 {
        let old = self.measure;
        self.measure = true;
        let h = self.layout(n, 0.0, 0.0, w, hf, cbw, cbh);
        self.measure = old;
        h
    }

    fn push_abs(&mut self, k: usize, x: f32, y: f32) {
        if self.measure {
            return;
        }
        if self.st[k].position == Pos::Fixed {
            self.fixed.push((k, x, y));
        } else if let Some(v) = self.abs.last_mut() {
            v.push((k, x, y));
        }
    }

    fn shift(&mut self, rs: usize, ts: usize, dx: f32, dy: f32) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        for i in rs..self.placed.len() {
            let k = self.placed[i];
            if let Some(r) = &mut self.rects[k] {
                r.x += dx;
                r.y += dy;
            }
        }
        for t in &mut self.texts[ts..] {
            t.x += dx;
            t.y += dy;
        }
    }

    /// Раскладывает n: левый верхний угол рамки (x, y), ширина рамки w. Возвращает высоту рамки.
    pub fn layout(&mut self, n: usize, x: f32, y: f32, w: f32, hf: Option<f32>, cbw: f32, cbh: Option<f32>) -> f32 {
        let key =
            (n, w.to_bits(), hf.map_or(u32::MAX, f32::to_bits), cbw.to_bits(), cbh.map_or(u32::MAX, f32::to_bits));
        if self.measure {
            if let Some(&h) = self.mcache.get(&key) {
                return h;
            }
        }
        self.layouts += 1;
        let st = self.st;
        let s = &st[n];
        let (rs, ts) = (self.placed.len(), self.texts.len());
        let (_, _, p, b) = self.edges(n, cbw);
        let pbv = p[0] + p[2] + b[0] + b[2];
        let cx = x + b[3] + p[3];
        let cy = y + b[0] + p[0];
        let cw = (w - b[1] - b[3] - p[1] - p[3]).max(0.0);
        let positioned = s.positioned() && !self.measure;
        if positioned {
            self.abs.push(vec![]);
        }
        let mut sh = hf.or_else(|| self.spec_h(n, cbw, cbh));
        if sh.is_none() {
            if let Some(a) = s.aspect {
                if s.height.is_auto() {
                    sh = Some(self.clamp_h(n, if s.border_box { w / a } else { cw / a + pbv }, cbw, cbh));
                }
            }
        }
        let ch = sh.map(|h| (h - pbv).max(0.0));
        let content_h = if self.replaced(n) {
            let (iw, ih) = self.replaced_size(n, Some(cbw));
            if iw > 0.0 && ih > 0.0 {
                cw * ih / iw
            } else {
                ih
            }
        } else {
            match s.display {
                Disp::Flex | Disp::InlineFlex => self.flex(n, cx, cy, cw, ch),
                _ => self.flow(n, cx, cy, cw, ch),
            }
        };
        let mut h = sh.unwrap_or(content_h + pbv);
        if hf.is_none() {
            h = self.clamp_h(n, h, cbw, cbh);
        }
        if !self.measure {
            self.rects[n] = Some(Rect { x, y, w, h });
            self.placed.push(n);
        }
        if positioned {
            let items = self.abs.pop().unwrap();
            self.layout_abs(items, Rect { x: x + b[3], y: y + b[0], w: w - b[1] - b[3], h: h - b[0] - b[2] });
        }
        if let (Some((tx, ty)), false) = (&s.tr, self.measure) {
            let (dx, dy) = (tx.resolve(Some(w)).unwrap_or(0.0), ty.resolve(Some(h)).unwrap_or(0.0));
            if dx != 0.0 || dy != 0.0 {
                self.shift(rs, ts, dx, dy);
            }
        }
        if s.position == Pos::Relative && !self.measure {
            let dx = s.inset[3].resolve(Some(cbw)).or_else(|| s.inset[1].resolve(Some(cbw)).map(|r| -r)).unwrap_or(0.0);
            let dy = s.inset[0].resolve(cbh).or_else(|| s.inset[2].resolve(cbh).map(|r| -r)).unwrap_or(0.0);
            self.shift(rs, ts, dx, dy);
        }
        if self.measure {
            self.mcache.insert(key, h);
        }
        h
    }

    fn layout_abs(&mut self, items: Vec<(usize, f32, f32)>, cb: Rect) {
        let st = self.st;
        let mut seen = std::collections::HashSet::new();
        for &(k, sx, sy) in items.iter().rev() {
            if !seen.insert(k) {
                continue;
            }
            let s = &st[k];
            let (m, ma, ..) = self.edges(k, cb.w);
            let l = s.inset[3].resolve(Some(cb.w));
            let r = s.inset[1].resolve(Some(cb.w));
            let t = s.inset[0].resolve(Some(cb.h));
            let bt = s.inset[2].resolve(Some(cb.h));
            let w = if let Some(w) = self.spec_w(k, Some(cb.w)) {
                w
            } else if self.replaced(k) {
                let (iw, _) = self.replaced_size(k, Some(cb.w));
                self.clamp_w(k, self.bw(k, iw, cb.w), Some(cb.w))
            } else if let (Some(l), Some(r)) = (l, r) {
                self.clamp_w(k, cb.w - l - r - m[1] - m[3], Some(cb.w))
            } else {
                let avail = cb.w - l.unwrap_or(0.0) - r.unwrap_or(0.0) - m[1] - m[3];
                let f = self.fit(k, avail);
                self.clamp_w(k, f, Some(cb.w))
            };
            let x = match (l, r) {
                (Some(l), Some(r)) if ma[1] && ma[3] => cb.x + l + (cb.w - l - r - w) / 2.0,
                (Some(l), _) => cb.x + l + m[3],
                (None, Some(r)) => cb.x + cb.w - r - m[1] - w,
                _ => sx + m[3],
            };
            let hf = self.spec_h(k, cb.w, Some(cb.h)).or_else(|| match (t, bt) {
                (Some(t), Some(b)) if s.height.is_auto() && s.aspect.is_none() => {
                    Some(self.clamp_h(k, cb.h - t - b - m[0] - m[2], cb.w, Some(cb.h)))
                }
                _ => None,
            });
            let y0 = match t {
                Some(t) => cb.y + t + m[0],
                None => sy + m[0],
            };
            let (rs, ts) = (self.placed.len(), self.texts.len());
            let h = self.layout(k, x, y0, w, hf, cb.w, Some(cb.h));
            if t.is_none() {
                if let Some(b) = bt {
                    let y = cb.y + cb.h - b - m[2] - h;
                    self.shift(rs, ts, 0.0, y - y0);
                }
            } else if let (Some(tt), Some(b)) = (t, bt) {
                if ma[0] && ma[2] {
                    let y = cb.y + tt + (cb.h - tt - b - h) / 2.0;
                    self.shift(rs, ts, 0.0, y - y0);
                }
            }
        }
    }

    // ---------- блоки ----------

    fn block_w(&mut self, k: usize, cw: f32) -> (f32, f32) {
        let (m, ma, ..) = self.edges(k, cw);
        let st = self.st;
        let s = &st[k];
        let w = if let Some(w) = self.spec_w(k, Some(cw)) {
            w
        } else if self.replaced(k) {
            let (iw, ih) = self.replaced_size(k, Some(cw));
            let w = match (s.height.resolve(None), iw > 0.0 && ih > 0.0) {
                (Some(h), true) => h * iw / ih,
                _ => iw,
            };
            self.clamp_w(k, self.bw(k, w, cw), Some(cw))
        } else if s.float != 0 || self.dom[k].tag == "table" {
            self.fit(k, cw - m[1] - m[3])
        } else {
            self.clamp_w(k, cw - m[1] - m[3], Some(cw))
        };
        let ml = if ma[1] && ma[3] {
            ((cw - w) / 2.0).max(0.0)
        } else if ma[3] && !ma[1] {
            cw - w - m[1]
        } else {
            m[3]
        };
        (w, ml)
    }

    fn flow(&mut self, n: usize, cx: f32, cy: f32, cw: f32, ch: Option<f32>) -> f32 {
        let st = self.st;
        let s = &st[n];
        let clamp = if s.line_clamp > 0 { s.line_clamp } else { 0 };
        let kids = self.kids(n);
        let mut y = cy;
        let mut pend = 0.0f32;
        let mut run: Vec<usize> = vec![];
        // плавающие: ширина и нижняя граница слева и справа; текст и блоки рядом сужаются
        let (mut lw, mut lb, mut rw, mut rb) = (0.0f32, f32::MIN, 0.0f32, f32::MIN);
        macro_rules! eff {
            ($y:expr) => {{
                let l = if $y < lb { lw } else { 0.0 };
                let r = if $y < rb { rw } else { 0.0 };
                (cx + l, (cw - l - r).max(20.0))
            }};
        }
        for k in kids {
            if !self.is_text(k) && st[k].out_of_flow() {
                self.push_abs(k, cx, y + pend.max(0.0));
                continue;
            }
            if self.inline_level(k) {
                run.push(k);
                continue;
            }
            if !run.is_empty() {
                let (ex, ew) = eff!(y + pend.max(0.0));
                self.run_ch = ch;
                let h = self.inline_run(n, &run, ex, y + pend.max(0.0), ew, clamp);
                if h > 0.0 {
                    y += pend.max(0.0) + h;
                    pend = 0.0;
                }
                run.clear();
            }
            let (m, ..) = self.edges(k, cw);
            if st[k].float != 0 && st[k].display != Disp::None {
                let top = y + pend.max(0.0);
                let (ex, ew) = eff!(top);
                let (w, _) = self.block_w(k, ew);
                let w = w.min(ew);
                let total = w + m[1] + m[3];
                let ra = rw_active(rw, rb, top);
                let x = if st[k].float == 1 { ex + m[3] } else { cx + cw - ra - total + m[3] };
                let h = self.layout(k, x, top + m[0], w, None, ew, ch);
                let bottom = top + m[0] + h + m[2];
                if st[k].float == 1 {
                    lw = (if top < lb { lw } else { 0.0 }) + total;
                    lb = bottom;
                } else {
                    rw = ra + total;
                    rb = bottom;
                }
                continue;
            }
            let (ex, ew) = eff!(y + col(pend, m[0]));
            let top = y + col(pend, m[0]);
            let (w, ml) = self.block_w(k, ew);
            let h = self.layout(k, ex + ml, top, w, None, ew, ch);
            y = top + h;
            pend = m[2];
        }
        if !run.is_empty() {
            let (ex, ew) = eff!(y + pend.max(0.0));
            self.run_ch = ch;
            let h = self.inline_run(n, &run, ex, y + pend.max(0.0), ew, clamp);
            if h > 0.0 {
                y += pend.max(0.0) + h;
                pend = 0.0;
            }
        }
        let end = (y + pend.max(0.0)).max(lb).max(rb);
        (end - cy).max(0.0)
    }

    // ---------- строки ----------

    fn collect_inline(&mut self, k: usize, cw: f32, out: &mut Vec<Pc>) {
        let st = self.st;
        if self.is_text(k) {
            let s = &st[k];
            let t = &self.dom[k].text;
            let sp = self.fonts.width(" ", s.font_size, s.bold);
            let push_space = |out: &mut Vec<Pc>| {
                if !matches!(out.last(), Some(Pc::Space { .. }) | None | Some(Pc::Br)) {
                    out.push(Pc::Space { w: sp });
                }
            };
            if s.pre {
                for (i, line) in t.split('\n').enumerate() {
                    if i > 0 {
                        out.push(Pc::Br);
                    }
                    if !line.is_empty() {
                        out.push(Pc::Word {
                            t: line.to_string(),
                            w: self.fonts.width(line, s.font_size, s.bold),
                            node: k,
                        });
                    }
                }
                return;
            }
            if s.nowrap {
                let joined = t.split_whitespace().collect::<Vec<_>>().join(" ");
                if t.starts_with(char::is_whitespace) {
                    push_space(out);
                }
                let nonempty = !joined.is_empty();
                if nonempty {
                    out.push(Pc::Word { w: self.fonts.width(&joined, s.font_size, s.bold), t: joined, node: k });
                }
                if t.ends_with(char::is_whitespace) && nonempty {
                    push_space(out);
                }
                return;
            }
            if t.starts_with(char::is_whitespace) {
                push_space(out);
            }
            let mut first = true;
            for wd in t.split_whitespace() {
                if !first {
                    push_space(out);
                }
                first = false;
                out.push(Pc::Word { t: wd.to_string(), w: self.fonts.width(wd, s.font_size, s.bold), node: k });
            }
            if t.ends_with(char::is_whitespace) && !first {
                push_space(out);
            }
            return;
        }
        let s = &st[k];
        if s.out_of_flow() {
            self.push_abs(k, 0.0, 0.0);
            return;
        }
        if self.dom[k].tag == "br" {
            out.push(Pc::Br);
            return;
        }
        if s.display == Disp::Inline && !self.replaced(k) {
            let (m, _, p, b) = self.edges(k, cw);
            out.push(Pc::Open(k, m[3] + b[3] + p[3]));
            for c in self.kids(k) {
                self.collect_inline(c, cw, out);
            }
            out.push(Pc::Close(k, m[1] + b[1] + p[1]));
            return;
        }
        let (m, ..) = self.edges(k, cw);
        let w = if let Some(w) = self.spec_w(k, Some(cw)) {
            w
        } else if self.replaced(k) {
            let (iw, ih) = self.replaced_size(k, Some(cw));
            let w = match (s.height.resolve(self.run_ch), iw > 0.0 && ih > 0.0) {
                (Some(h), true) => h * iw / ih,
                _ => iw,
            };
            self.clamp_w(k, self.bw(k, w, cw), Some(cw))
        } else {
            let f = self.fit(k, cw - m[1] - m[3]);
            self.clamp_w(k, f, Some(cw))
        };
        let rch = self.run_ch;
        let h = self.measure(k, w, None, cw, rch);
        self.run_ch = rch;
        out.push(Pc::Atom { node: k, w, h, m });
    }

    fn inline_run(&mut self, blk: usize, items: &[usize], cx: f32, cy: f32, cw: f32, clamp: u32) -> f32 {
        let rch = self.run_ch;
        let st = self.st;
        let mut pcs = vec![];
        for &k in items {
            self.collect_inline(k, cw, &mut pcs);
        }
        if !pcs.iter().any(|p| matches!(p, Pc::Word { .. } | Pc::Atom { .. } | Pc::Br)) {
            // пустые строчные элементы: точка без размера
            if !self.measure {
                for p in &pcs {
                    if let Pc::Open(k, _) = p {
                        self.rects[*k] = Some(Rect { x: cx, y: cy, w: 0.0, h: 0.0 });
                        self.placed.push(*k);
                    }
                }
            }
            return 0.0;
        }
        let strut = st[blk].lh();
        let pw = |p: &Pc| match p {
            Pc::Word { w, .. } | Pc::Space { w } => *w,
            Pc::Atom { w, m, .. } => w + m[1] + m[3],
            Pc::Open(_, e) | Pc::Close(_, e) => *e,
            Pc::Br => 0.0,
        };
        // разбивка на строки: (начало, конец, ширина)
        let mut lines: Vec<(usize, usize, f32)> = vec![];
        let (mut start, mut x) = (0usize, 0.0f32);
        let nowrap = st[blk].nowrap;
        for i in 0..pcs.len() {
            let w = pw(&pcs[i]);
            match &pcs[i] {
                Pc::Br => {
                    lines.push((start, i + 1, x));
                    start = i + 1;
                    x = 0.0;
                    continue;
                }
                Pc::Space { .. } if x == 0.0 => {
                    continue;
                }
                Pc::Word { .. } | Pc::Atom { .. } if !nowrap && x > 0.0 && x + w > cw + 0.01 => {
                    let mut lw = x;
                    if let Some(Pc::Space { w: sw }) =
                        pcs[..i].iter().rev().find(|p| !matches!(p, Pc::Open(..) | Pc::Close(..)))
                    {
                        lw -= sw;
                    }
                    lines.push((start, i, lw));
                    start = i;
                    x = 0.0;
                }
                _ => {}
            }
            x += w;
        }
        if start < pcs.len() {
            let mut lw = x;
            if let Some(Pc::Space { w: sw }) = pcs.last() {
                lw -= sw;
            }
            lines.push((start, pcs.len(), lw));
        }
        if clamp > 0 && lines.len() > clamp as usize {
            lines.truncate(clamp as usize);
        }
        let mut y = cy;
        let mut total = 0.0;
        let mut boxes: HashMap<usize, (f32, f32, f32, f32)> = HashMap::new();
        let mut open: Vec<usize> = vec![];
        let align = st[blk].text_align;
        for &(a, b, lw) in &lines {
            let mut lh = strut;
            for p in &pcs[a..b] {
                match p {
                    Pc::Word { node, .. } => lh = lh.max(st[*node].lh()),
                    Pc::Atom { h, m, .. } => lh = lh.max(h + m[0] + m[2]),
                    _ => {}
                }
            }
            let mut x = cx
                + match align {
                    1 => ((cw - lw) / 2.0).max(0.0),
                    2 => (cw - lw).max(0.0),
                    _ => 0.0,
                };
            let mut at_start = true;
            for p in &pcs[a..b] {
                match p {
                    Pc::Space { w } => {
                        if at_start {
                            continue;
                        }
                        x += w;
                    }
                    Pc::Word { t, w, node } => {
                        at_start = false;
                        let th = st[*node].lh();
                        let ty = y + (lh - th) / 2.0;
                        if !self.measure {
                            self.texts.push(TextFrag { node: *node, x, y: ty, w: *w, h: th, text: t.clone() });
                        }
                        for &o in &open {
                            let e = boxes.entry(o).or_insert((x, ty, x + w, ty + th));
                            e.0 = e.0.min(x);
                            e.1 = e.1.min(ty);
                            e.2 = e.2.max(x + w);
                            e.3 = e.3.max(ty + th);
                        }
                        x += w;
                    }
                    Pc::Atom { node, w, h, m } => {
                        at_start = false;
                        let ay = y + lh - h - m[2];
                        if !self.measure {
                            self.layout(*node, x + m[3], ay, *w, None, cw, rch);
                            self.run_ch = rch;
                        }
                        for &o in &open {
                            let e = boxes.entry(o).or_insert((x, ay, x + w, ay + h));
                            e.0 = e.0.min(x);
                            e.1 = e.1.min(ay);
                            e.2 = e.2.max(x + w + m[1] + m[3]);
                            e.3 = e.3.max(ay + h);
                        }
                        x += w + m[1] + m[3];
                    }
                    Pc::Open(k, e) => {
                        open.push(*k);
                        boxes.entry(*k).or_insert((x, y, x, y + st[*k].lh().min(lh)));
                        x += e;
                    }
                    Pc::Close(k, e) => {
                        x += e;
                        if let Some(e2) = boxes.get_mut(k) {
                            e2.2 = e2.2.max(x);
                        }
                        open.retain(|o| o != k);
                    }
                    Pc::Br => {}
                }
            }
            y += lh;
            total += lh;
        }
        if !self.measure {
            for (k, (x0, y0, x1, y1)) in boxes {
                self.rects[k] = Some(Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
                self.placed.push(k);
            }
        }
        total
    }

    // ---------- flex ----------

    fn flex(&mut self, n: usize, cx: f32, cy: f32, cw: f32, ch: Option<f32>) -> f32 {
        let st = self.st;
        let s = &st[n];
        let row = !s.column;
        let mut items: Vec<usize> = vec![];
        for k in self.kids(n) {
            if self.blank(k) {
                continue;
            }
            if !self.is_text(k) && st[k].out_of_flow() {
                self.push_abs(k, cx, cy);
                continue;
            }
            items.push(k);
        }
        items.sort_by_key(|&k| if self.is_text(k) { 0 } else { st[k].order });
        let gm = if row { s.gap_col.or0(cw) } else { s.gap_row.resolve(ch).unwrap_or(0.0) };
        let gc = if row { s.gap_row.resolve(ch).unwrap_or(0.0) } else { s.gap_col.or0(cw) };
        let avail = if row { Some(cw) } else { ch };
        struct It {
            k: usize,
            m: [f32; 4],
            ma: [bool; 4],
            basis: f32,
            min: f32,
            max: f32,
            main: f32,
            cross: f32,
            frozen: bool,
            text: bool,
        }
        let mut its: Vec<It> = vec![];
        for &k in &items {
            let text = self.is_text(k);
            let (m, ma, ..) = self.edges(k, cw);
            let ks = &st[k];
            let stretch = (if ks.align_self == 255 { s.align_items } else { ks.align_self }) == 0;
            let cross_w = |me: &mut Self| -> f32 {
                if text {
                    me.fit(k, cw)
                } else if let Some(w) = me.spec_w(k, Some(cw)) {
                    w
                } else if stretch && !ma[1] && !ma[3] {
                    me.clamp_w(k, cw - m[1] - m[3], Some(cw))
                } else {
                    let f = me.fit(k, cw - m[1] - m[3]);
                    me.clamp_w(k, f, Some(cw))
                }
            };
            let basis = if text {
                None
            } else {
                match &ks.basis {
                    Val::Auto => {
                        if row {
                            self.spec_w(k, Some(cw))
                        } else {
                            self.spec_h(k, cw, ch)
                        }
                    }
                    Val::Content => None,
                    b => b.resolve(avail).map(|v| if row { self.bw(k, v, cw) } else { self.bh(k, v, cw) }),
                }
            };
            let basis = match basis {
                Some(b) => b,
                None => {
                    if row {
                        if text {
                            self.text_widths(k).1
                        } else if self.replaced(k) {
                            let (iw, ih) = self.replaced_size(k, None);
                            let w = match (ks.height.resolve(ch), iw > 0.0 && ih > 0.0) {
                                (Some(h), true) => self.bh(k, h, cw) * iw / ih,
                                _ => iw,
                            };
                            self.bw(k, w, cw)
                        } else {
                            self.intrinsic(k, true)
                        }
                    } else {
                        let w = cross_w(self);
                        if text {
                            self.text_h(k, w)
                        } else {
                            self.measure(k, w, None, cw, ch)
                        }
                    }
                }
            };
            let (min, max) = if text {
                (if row { self.text_widths(k).0 } else { 0.0 }, f32::INFINITY)
            } else if row {
                let mn = match ks.min_w.resolve(Some(cw)) {
                    Some(v) => self.bw(k, v, cw),
                    None => {
                        if ks.overflow_hidden || !ks.min_w.is_auto() {
                            0.0
                        } else {
                            let c = self.intrinsic(k, false);
                            match self.spec_w(k, Some(cw)) {
                                Some(sw) => c.min(sw),
                                None => c,
                            }
                        }
                    }
                };
                (mn, ks.max_w.resolve(Some(cw)).map(|v| self.bw(k, v, cw)).unwrap_or(f32::INFINITY))
            } else {
                let mn = match ks.min_h.resolve(ch) {
                    Some(v) => self.bh(k, v, cw),
                    None => {
                        if ks.overflow_hidden || !ks.min_h.is_auto() {
                            0.0
                        } else {
                            let w = cross_w(self);
                            let c = self.measure(k, w, None, cw, None);
                            match self.spec_h(k, cw, ch) {
                                Some(sh) => c.min(sh),
                                None => c,
                            }
                        }
                    }
                };
                (mn, ks.max_h.resolve(ch).map(|v| self.bh(k, v, cw)).unwrap_or(f32::INFINITY))
            };
            its.push(It {
                k,
                m,
                ma,
                basis,
                min,
                max: max.max(min),
                main: basis.max(min).min(max.max(min)),
                cross: 0.0,
                frozen: false,
                text,
            });
        }
        let mm = |it: &It| if row { it.m[1] + it.m[3] } else { it.m[0] + it.m[2] };
        // строки
        let mut lines: Vec<(usize, usize)> = vec![];
        if s.wrap && avail.is_some() {
            let a = avail.unwrap();
            let (mut st0, mut acc) = (0, 0.0);
            for i in 0..its.len() {
                let w = its[i].main + mm(&its[i]);
                if i > st0 && acc + gm + w > a + 0.01 {
                    lines.push((st0, i));
                    st0 = i;
                    acc = w;
                } else {
                    acc += if i > st0 { gm + w } else { w };
                }
            }
            if st0 < its.len() || its.is_empty() {
                lines.push((st0, its.len()));
            }
        } else {
            lines.push((0, its.len()));
        }
        // гибкие размеры
        if let Some(a) = avail {
            for &(l0, l1) in &lines {
                let line = &mut its[l0..l1];
                let gaps = gm * (line.len().max(1) - 1) as f32;
                let hyp: f32 = line.iter().map(|it| it.main + mm(it)).sum::<f32>() + gaps;
                let grow = hyp < a;
                for it in line.iter_mut() {
                    let f = if grow { st[it.k].grow } else { st[it.k].shrink };
                    let f = if it.text {
                        if grow {
                            0.0
                        } else {
                            1.0
                        }
                    } else {
                        f
                    };
                    it.frozen = f == 0.0 || (grow && it.basis > it.main) || (!grow && it.basis < it.main);
                    if !it.frozen {
                        it.main = it.basis;
                    }
                }
                for _ in 0..12 {
                    if line.iter().all(|it| it.frozen) {
                        break;
                    }
                    let used: f32 =
                        line.iter().map(|it| (if it.frozen { it.main } else { it.basis }) + mm(it)).sum::<f32>() + gaps;
                    let mut free = a - used;
                    let fac = |it: &It| {
                        if it.text {
                            if grow {
                                0.0
                            } else {
                                it.basis
                            }
                        } else if grow {
                            st[it.k].grow
                        } else {
                            st[it.k].shrink * it.basis
                        }
                    };
                    let total: f32 = line.iter().filter(|it| !it.frozen).map(|it| fac(it)).sum();
                    if grow {
                        let gsum: f32 = line.iter().filter(|it| !it.frozen).map(|it| fac(it)).sum();
                        if gsum < 1.0 {
                            free *= gsum.max(0.0);
                        }
                    }
                    let mut viol = 0.0;
                    let mut tgt: Vec<(usize, f32, f32)> = vec![];
                    for (i, it) in line.iter().enumerate() {
                        if it.frozen {
                            continue;
                        }
                        let t = if total > 0.0 { it.basis + free * fac(it) / total } else { it.basis };
                        let c = t.max(it.min).min(it.max);
                        viol += c - t;
                        tgt.push((i, t, c));
                    }
                    for &(i, t, c) in &tgt {
                        let it = &mut line[i];
                        it.main = c;
                        if viol.abs() < 0.01 || (viol > 0.0 && c > t) || (viol < 0.0 && c < t) {
                            it.frozen = true;
                        }
                    }
                }
            }
        }
        // поперечные размеры
        let mut line_cross: Vec<f32> = vec![];
        for &(l0, l1) in &lines {
            let mut lc = 0.0f32;
            for i in l0..l1 {
                let k = its[i].k;
                let m = its[i].m;
                let c = if its[i].text {
                    if row {
                        self.text_h(k, its[i].main)
                    } else {
                        self.fit(k, cw)
                    }
                } else if row {
                    self.measure(k, its[i].main, None, cw, ch)
                } else {
                    let stretch = (if st[k].align_self == 255 { s.align_items } else { st[k].align_self }) == 0;
                    if let Some(w) = self.spec_w(k, Some(cw)) {
                        w
                    } else if stretch && !its[i].ma[1] && !its[i].ma[3] {
                        self.clamp_w(k, cw - m[1] - m[3], Some(cw))
                    } else {
                        let f = self.fit(k, cw - m[1] - m[3]);
                        self.clamp_w(k, f, Some(cw))
                    }
                };
                its[i].cross = c;
                lc = lc.max(c + if row { m[0] + m[2] } else { m[1] + m[3] });
            }
            line_cross.push(lc);
        }
        let cross_avail = if row { ch } else { Some(cw) };
        if lines.len() == 1 {
            if let Some(c) = cross_avail {
                line_cross[0] = c;
            }
        }
        // расстановка
        let mut cpos = 0.0f32;
        let mut main_used_max = 0.0f32;
        for (li, &(l0, l1)) in lines.iter().enumerate() {
            let lc = line_cross[li];
            let cnt = l1 - l0;
            let used: f32 = its[l0..l1].iter().map(|it| it.main + mm(it)).sum::<f32>() + gm * (cnt.max(1) - 1) as f32;
            main_used_max = main_used_max.max(used);
            let total = avail.unwrap_or(used);
            let mut free = total - used;
            let autos: usize =
                its[l0..l1]
                    .iter()
                    .map(|it| {
                        if row {
                            it.ma[1] as usize + it.ma[3] as usize
                        } else {
                            it.ma[0] as usize + it.ma[2] as usize
                        }
                    })
                    .sum();
            let per_auto = if autos > 0 && free > 0.0 {
                let v = free / autos as f32;
                free = 0.0;
                v
            } else {
                0.0
            };
            let (mut pos, between) = match s.justify {
                2 => (free, 0.0),
                3 => (free / 2.0, 0.0),
                4 if free > 0.0 && cnt > 1 => (0.0, free / (cnt - 1) as f32),
                5 if free > 0.0 => (free / cnt as f32 / 2.0, free / cnt as f32),
                6 if free > 0.0 => (free / (cnt + 1) as f32, free / (cnt + 1) as f32),
                _ => (0.0, 0.0),
            };
            for i in l0..l1 {
                let k = its[i].k;
                let m = its[i].m;
                let ma = its[i].ma;
                let (mb, me) = if row {
                    (m[3] + if ma[3] { per_auto } else { 0.0 }, m[1] + if ma[1] { per_auto } else { 0.0 })
                } else {
                    (m[0] + if ma[0] { per_auto } else { 0.0 }, m[2] + if ma[2] { per_auto } else { 0.0 })
                };
                let main_pos = pos + mb;
                let mainv = its[i].main;
                pos += mb + mainv + me + gm + between;
                let al = if self.is_text(k) {
                    s.align_items
                } else if st[k].align_self == 255 {
                    s.align_items
                } else {
                    st[k].align_self
                };
                let (cb_, ce) = if row { (m[0], m[2]) } else { (m[3], m[1]) };
                let (cab, cae) = if row { (ma[0], ma[2]) } else { (ma[3], ma[1]) };
                let mut cross = its[i].cross;
                let auto_cross = if row { st[k].height.is_auto() } else { st[k].width.is_auto() };
                if al == 0 && !cab && !cae && auto_cross && !its[i].text {
                    cross = if row {
                        self.clamp_h(k, lc - cb_ - ce, cw, ch)
                    } else {
                        self.clamp_w(k, lc - cb_ - ce, Some(cw))
                    };
                }
                let cfree = lc - cross - cb_ - ce;
                let coff = if cab && cae {
                    cb_ + cfree / 2.0
                } else if cab {
                    cb_ + cfree
                } else if cae {
                    cb_
                } else {
                    match al {
                        2 => lc - cross - ce,
                        3 => cb_ + cfree / 2.0,
                        _ => cb_,
                    }
                };
                let mut mp = main_pos;
                if s.reverse {
                    mp = total - main_pos - mainv;
                }
                let (x, y, w, hf) = if row {
                    (
                        cx + mp,
                        cy + cpos + coff,
                        mainv,
                        if al == 0 && auto_cross && !cab && !cae { Some(cross) } else { None },
                    )
                } else {
                    (cx + cpos + coff, cy + mp, cross, Some(mainv))
                };
                if its[i].text {
                    if !self.measure {
                        self.inline_run(n, &[k], x, y, w, 0);
                    }
                } else {
                    self.layout(k, x, y, w, hf, cw, ch);
                }
            }
            cpos += lc + gc;
        }
        if row {
            line_cross.iter().sum::<f32>() + gc * (lines.len().max(1) - 1) as f32
        } else {
            ch.unwrap_or(main_used_max)
        }
    }

    fn text_h(&mut self, k: usize, w: f32) -> f32 {
        let old = self.measure;
        self.measure = true;
        let p = self.dom[k].parent;
        let h = self.inline_run(p, &[k], 0.0, 0.0, w, 0);
        self.measure = old;
        h
    }
}
