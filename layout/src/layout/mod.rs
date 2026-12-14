//! Раскладка: по дереву и стилям считает прямоугольник каждого узла и положение кусков текста.
//!
//! Здесь типы (`Rect`, `TextFrag`, `Fonts`, структура `L`) и точка входа `run`;
//! сами алгоритмы разложены по файлам, все они — методы `L`:
//! `sizing` (размеры), `block` (поток), `inline` (строки), `flex`, `abs` (absolute/fixed).

mod abs;
mod block;
mod ellipsis;
mod flex;
mod grid;
mod inline;
mod sizing;
mod table;
pub(crate) use sizing::SELECT_ARROW;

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
    /// Адрес страницы: от него считаются относительные адреса картинок.
    pub base: String,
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
            base: String::new(),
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
        self.apply_ellipsis();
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
            // поля ввода и списки не сохраняют пропорции: их высота от ширины не зависит
            let control = matches!(self.dom[n].tag.as_str(), "input" | "select" | "textarea");
            if iw > 0.0 && ih > 0.0 && !control {
                cw * ih / iw
            } else {
                ih
            }
        } else {
            match s.display {
                Disp::Flex | Disp::InlineFlex => self.flex(n, cx, cy, cw, ch),
                Disp::Grid | Disp::InlineGrid => self.grid(n, cx, cy, cw, ch),
                Disp::Table => self.table(n, cx, cy, cw, ch),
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
}
