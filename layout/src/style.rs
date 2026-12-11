// Каскад: какие правила подошли, переменные var(), сокращённые свойства и вычисленный стиль для раскладки.
use crate::css::{Dom, Env, Sheet};
use crate::html::Node;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub enum Calc {
    Px(f32),
    Pct(f32),
    Num(f32),
    Add(Box<Calc>, Box<Calc>),
    Sub(Box<Calc>, Box<Calc>),
    Mul(Box<Calc>, Box<Calc>),
    Div(Box<Calc>, Box<Calc>),
    Min(Vec<Calc>),
    Max(Vec<Calc>),
    Clamp(Box<[Calc; 3]>),
}

impl Calc {
    pub fn eval(&self, base: Option<f32>) -> Option<f32> {
        Some(match self {
            Calc::Px(x) | Calc::Num(x) => *x,
            Calc::Pct(p) => base? * p / 100.0,
            Calc::Add(a, b) => a.eval(base)? + b.eval(base)?,
            Calc::Sub(a, b) => a.eval(base)? - b.eval(base)?,
            Calc::Mul(a, b) => a.eval(base)? * b.eval(base)?,
            Calc::Div(a, b) => {
                let d = b.eval(base)?;
                if d == 0.0 {
                    return None;
                }
                a.eval(base)? / d
            }
            Calc::Min(v) => {
                v.iter().map(|x| x.eval(base)).collect::<Option<Vec<_>>>()?.into_iter().fold(f32::INFINITY, f32::min)
            }
            Calc::Max(v) => v
                .iter()
                .map(|x| x.eval(base))
                .collect::<Option<Vec<_>>>()?
                .into_iter()
                .fold(f32::NEG_INFINITY, f32::max),
            Calc::Clamp(c) => {
                let (lo, v, hi) = (c[0].eval(base)?, c[1].eval(base)?, c[2].eval(base)?);
                v.min(hi).max(lo)
            }
        })
    }
    fn has_pct(&self) -> bool {
        match self {
            Calc::Pct(_) => true,
            Calc::Px(_) | Calc::Num(_) => false,
            Calc::Add(a, b) | Calc::Sub(a, b) | Calc::Mul(a, b) | Calc::Div(a, b) => a.has_pct() || b.has_pct(),
            Calc::Min(v) | Calc::Max(v) => v.iter().any(Calc::has_pct),
            Calc::Clamp(c) => c.iter().any(Calc::has_pct),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Val {
    Auto,
    None,
    Px(f32),
    Pct(f32),
    Calc(Rc<Calc>),
    Content,
}

impl Val {
    pub fn resolve(&self, base: Option<f32>) -> Option<f32> {
        match self {
            Val::Px(x) => Some(*x),
            Val::Pct(p) => base.map(|b| b * p / 100.0),
            Val::Calc(c) => c.eval(base),
            _ => None,
        }
    }
    pub fn or0(&self, base: f32) -> f32 {
        self.resolve(Some(base)).unwrap_or(0.0)
    }
    pub fn is_auto(&self) -> bool {
        matches!(self, Val::Auto | Val::Content)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Disp {
    None,
    Block,
    Inline,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    Contents,
    WebkitBox,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pos {
    Static,
    Relative,
    Absolute,
    Fixed,
    Sticky,
}

#[derive(Clone)]
pub struct Style {
    pub display: Disp,
    pub position: Pos,
    pub border_box: bool,
    pub width: Val,
    pub height: Val,
    pub min_w: Val,
    pub min_h: Val,
    pub max_w: Val,
    pub max_h: Val,
    pub margin: [Val; 4],
    pub padding: [Val; 4],
    pub border: [f32; 4],
    pub inset: [Val; 4],
    pub column: bool,
    pub reverse: bool,
    pub wrap: bool,
    pub grow: f32,
    pub shrink: f32,
    pub basis: Val,
    pub justify: u8,
    pub align_items: u8,
    pub align_self: u8,
    pub gap_row: Val,
    pub gap_col: Val,
    pub order: i32,
    pub font_size: f32,
    pub line_height: f32,
    pub bold: bool,
    pub nowrap: bool,
    pub pre: bool,
    pub text_align: u8,
    pub overflow_hidden: bool,
    pub visible: bool,
    pub color: [u8; 4],
    pub bg: [u8; 4],
    pub border_color: [u8; 4],
    pub radius: [f32; 4],
    pub aspect: Option<f32>,
    pub tr: Option<(Val, Val)>,
    pub line_clamp: u32,
    pub opacity: f32,
    pub z: i32,
    pub float: u8,
    pub custom: Rc<HashMap<String, String>>,
}

impl Style {
    pub fn initial() -> Style {
        let z = || [Val::Px(0.0), Val::Px(0.0), Val::Px(0.0), Val::Px(0.0)];
        Style {
            display: Disp::Inline,
            position: Pos::Static,
            border_box: false,
            width: Val::Auto,
            height: Val::Auto,
            min_w: Val::Auto,
            min_h: Val::Auto,
            max_w: Val::None,
            max_h: Val::None,
            margin: z(),
            padding: z(),
            border: [0.0; 4],
            inset: [Val::Auto, Val::Auto, Val::Auto, Val::Auto],
            column: false,
            reverse: false,
            wrap: false,
            grow: 0.0,
            shrink: 1.0,
            basis: Val::Auto,
            justify: 0,
            align_items: 0,
            align_self: 255,
            gap_row: Val::Px(0.0),
            gap_col: Val::Px(0.0),
            order: 0,
            font_size: 16.0,
            line_height: -1.2,
            bold: false,
            nowrap: false,
            pre: false,
            text_align: 0,
            overflow_hidden: false,
            visible: true,
            color: [0, 0, 0, 255],
            bg: [0, 0, 0, 0],
            border_color: [0, 0, 0, 0],
            radius: [0.0; 4],
            aspect: None,
            tr: None,
            line_clamp: 0,
            opacity: 1.0,
            z: 0,
            float: 0,
            custom: Rc::new(HashMap::new()),
        }
    }
    /// высота строки в пикселях
    pub fn lh(&self) -> f32 {
        if self.line_height < 0.0 {
            -self.line_height * self.font_size
        } else {
            self.line_height
        }
    }
    pub fn out_of_flow(&self) -> bool {
        matches!(self.position, Pos::Absolute | Pos::Fixed)
    }
    pub fn positioned(&self) -> bool {
        self.position != Pos::Static
    }
}

// ---------- значения ----------

pub struct Ctx {
    pub fs: f32,
    pub rem: f32,
    pub vw: f32,
    pub vh: f32,
}

fn unit_px(num: f32, unit: &str, c: &Ctx) -> Option<Calc> {
    Some(Calc::Px(match unit {
        "px" => num,
        "" => return Some(Calc::Num(num)),
        "%" => return Some(Calc::Pct(num)),
        "em" => num * c.fs,
        "rem" => num * c.rem,
        "ex" | "ch" => num * c.fs * 0.5,
        "lh" => num * c.fs * 1.2,
        "rlh" => num * c.rem * 1.2,
        "vw" | "svw" | "lvw" | "dvw" | "cqw" | "cqi" => num * c.vw / 100.0,
        "vh" | "svh" | "lvh" | "dvh" | "cqh" | "cqb" => num * c.vh / 100.0,
        "vmin" | "cqmin" => num * c.vw.min(c.vh) / 100.0,
        "vmax" | "cqmax" => num * c.vw.max(c.vh) / 100.0,
        "pt" => num * 4.0 / 3.0,
        "pc" => num * 16.0,
        "in" => num * 96.0,
        "cm" => num * 96.0 / 2.54,
        "mm" => num * 96.0 / 25.4,
        "q" => num * 96.0 / 101.6,
        _ => return None,
    }))
}

struct P<'a> {
    s: &'a [u8],
    i: usize,
    c: &'a Ctx,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
            self.i += 1;
        }
    }
    fn peek(&self) -> u8 {
        *self.s.get(self.i).unwrap_or(&0)
    }
    fn expr(&mut self) -> Option<Calc> {
        let mut l = self.term()?;
        loop {
            self.ws();
            match self.peek() {
                b'+' => {
                    self.i += 1;
                    let r = self.term()?;
                    l = Calc::Add(Box::new(l), Box::new(r));
                }
                b'-' => {
                    self.i += 1;
                    let r = self.term()?;
                    l = Calc::Sub(Box::new(l), Box::new(r));
                }
                _ => return Some(l),
            }
        }
    }
    fn term(&mut self) -> Option<Calc> {
        let mut l = self.factor()?;
        loop {
            self.ws();
            match self.peek() {
                b'*' => {
                    self.i += 1;
                    let r = self.factor()?;
                    l = Calc::Mul(Box::new(l), Box::new(r));
                }
                b'/' => {
                    self.i += 1;
                    let r = self.factor()?;
                    l = Calc::Div(Box::new(l), Box::new(r));
                }
                _ => return Some(l),
            }
        }
    }
    fn list(&mut self) -> Option<Vec<Calc>> {
        let mut v = vec![];
        loop {
            v.push(self.expr()?);
            self.ws();
            match self.peek() {
                b',' => self.i += 1,
                b')' => {
                    self.i += 1;
                    return Some(v);
                }
                _ => return None,
            }
        }
    }
    fn factor(&mut self) -> Option<Calc> {
        self.ws();
        let c = self.peek();
        if c == b'(' {
            self.i += 1;
            let e = self.expr()?;
            self.ws();
            if self.peek() != b')' {
                return None;
            }
            self.i += 1;
            return Some(e);
        }
        if c.is_ascii_alphabetic() {
            let st = self.i;
            while self.i < self.s.len() && (self.s[self.i].is_ascii_alphanumeric() || self.s[self.i] == b'-') {
                self.i += 1;
            }
            let name = std::str::from_utf8(&self.s[st..self.i]).ok()?.to_ascii_lowercase();
            if self.peek() != b'(' {
                return None;
            }
            self.i += 1;
            let v = self.list()?;
            return match name.as_str() {
                "calc" | "-webkit-calc" if v.len() == 1 => v.into_iter().next(),
                "min" => Some(Calc::Min(v)),
                "max" => Some(Calc::Max(v)),
                "clamp" if v.len() == 3 => {
                    let mut it = v.into_iter();
                    Some(Calc::Clamp(Box::new([it.next()?, it.next()?, it.next()?])))
                }
                _ => None,
            };
        }
        let st = self.i;
        if c == b'-' || c == b'+' {
            self.i += 1;
        }
        if !(self.peek().is_ascii_digit() || self.peek() == b'.') {
            self.i = st;
            if c == b'-' {
                self.i += 1;
                let f = self.factor()?;
                return Some(Calc::Mul(Box::new(Calc::Num(-1.0)), Box::new(f)));
            }
            return None;
        }
        while self.i < self.s.len() && (self.s[self.i].is_ascii_digit() || self.s[self.i] == b'.') {
            self.i += 1;
        }
        if self.i < self.s.len()
            && (self.s[self.i] == b'e' || self.s[self.i] == b'E')
            && self.s.get(self.i + 1).map_or(false, |x| x.is_ascii_digit() || *x == b'-')
        {
            self.i += 2;
            while self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
                self.i += 1;
            }
        }
        let num: f32 = std::str::from_utf8(&self.s[st..self.i]).ok()?.parse().ok()?;
        let us = self.i;
        while self.i < self.s.len() && (self.s[self.i].is_ascii_alphabetic() || self.s[self.i] == b'%') {
            self.i += 1;
        }
        let unit = std::str::from_utf8(&self.s[us..self.i]).ok()?.to_ascii_lowercase();
        unit_px(num, &unit, self.c)
    }
}

pub fn parse_len(v: &str, c: &Ctx) -> Option<Val> {
    let v = v.trim();
    match v.to_ascii_lowercase().as_str() {
        "auto" => return Some(Val::Auto),
        "none" => return Some(Val::None),
        "fit-content"
        | "min-content"
        | "max-content"
        | "-webkit-fit-content"
        | "-moz-fit-content"
        | "-webkit-min-content"
        | "-webkit-max-content" => return Some(Val::Content),
        "-webkit-fill-available" | "stretch" | "-moz-available" => return Some(Val::Pct(100.0)),
        _ => {}
    }
    let mut p = P { s: v.as_bytes(), i: 0, c };
    let e = p.expr()?;
    p.ws();
    if p.i != v.len() {
        return None;
    }
    Some(match e {
        Calc::Px(x) => Val::Px(x),
        Calc::Num(x) if x == 0.0 => Val::Px(0.0),
        Calc::Num(_) => return None,
        Calc::Pct(x) => Val::Pct(x),
        e => {
            if e.has_pct() {
                Val::Calc(Rc::new(e))
            } else {
                Val::Px(e.eval(None)?)
            }
        }
    })
}

pub fn parse_num(v: &str, c: &Ctx) -> Option<f32> {
    let mut p = P { s: v.trim().as_bytes(), i: 0, c };
    match p.expr()? {
        Calc::Num(x) => Some(x),
        e => match e.eval(None) {
            Some(x) if !e.has_pct() => Some(x),
            _ => None,
        },
    }
}

pub fn parse_color(v: &str, cur: [u8; 4]) -> Option<[u8; 4]> {
    let v = v.trim().to_ascii_lowercase();
    if let Some(h) = v.strip_prefix('#') {
        let d: Vec<u8> = h.chars().filter_map(|c| c.to_digit(16).map(|x| x as u8)).collect();
        if d.len() != h.len() {
            return None;
        }
        return match d.len() {
            3 => Some([d[0] * 17, d[1] * 17, d[2] * 17, 255]),
            4 => Some([d[0] * 17, d[1] * 17, d[2] * 17, d[3] * 17]),
            6 => Some([d[0] * 16 + d[1], d[2] * 16 + d[3], d[4] * 16 + d[5], 255]),
            8 => Some([d[0] * 16 + d[1], d[2] * 16 + d[3], d[4] * 16 + d[5], d[6] * 16 + d[7]]),
            _ => None,
        };
    }
    if let Some(p) = v.find('(') {
        let f = &v[..p];
        let inner = v[p + 1..].trim_end_matches(')');
        let parts: Vec<&str> =
            inner.split(|c: char| c == ',' || c == '/' || c.is_whitespace()).filter(|s| !s.is_empty()).collect();
        let num = |s: &str, scale: f32| -> f32 {
            if let Some(x) = s.strip_suffix('%') {
                x.parse::<f32>().unwrap_or(0.0) * scale / 100.0
            } else {
                s.parse().unwrap_or(0.0)
            }
        };
        if f == "rgb" || f == "rgba" {
            if parts.len() < 3 {
                return None;
            }
            let a = parts.get(3).map(|s| num(s, 1.0)).unwrap_or(1.0);
            return Some([
                num(parts[0], 255.0).clamp(0.0, 255.0) as u8,
                num(parts[1], 255.0).clamp(0.0, 255.0) as u8,
                num(parts[2], 255.0).clamp(0.0, 255.0) as u8,
                (a.clamp(0.0, 1.0) * 255.0) as u8,
            ]);
        }
        if f == "hsl" || f == "hsla" {
            if parts.len() < 3 {
                return None;
            }
            let h = parts[0].trim_end_matches("deg").parse::<f32>().unwrap_or(0.0) / 360.0;
            let s = num(parts[1], 1.0);
            let l = num(parts[2], 1.0);
            let a = parts.get(3).map(|s| num(s, 1.0)).unwrap_or(1.0);
            let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
            let pp = 2.0 * l - q;
            let hue = |mut t: f32| {
                if t < 0.0 {
                    t += 1.0
                }
                if t > 1.0 {
                    t -= 1.0
                }
                if t < 1.0 / 6.0 {
                    pp + (q - pp) * 6.0 * t
                } else if t < 0.5 {
                    q
                } else if t < 2.0 / 3.0 {
                    pp + (q - pp) * (2.0 / 3.0 - t) * 6.0
                } else {
                    pp
                }
            };
            return Some([
                (hue(h + 1.0 / 3.0) * 255.0) as u8,
                (hue(h) * 255.0) as u8,
                (hue(h - 1.0 / 3.0) * 255.0) as u8,
                (a * 255.0) as u8,
            ]);
        }
        return None;
    }
    Some(match v.as_str() {
        "transparent" => [0, 0, 0, 0],
        "currentcolor" => cur,
        "black" => [0, 0, 0, 255],
        "white" => [255, 255, 255, 255],
        "red" => [255, 0, 0, 255],
        "green" => [0, 128, 0, 255],
        "blue" => [0, 0, 255, 255],
        "gray" | "grey" => [128, 128, 128, 255],
        "yellow" => [255, 255, 0, 255],
        "orange" => [255, 165, 0, 255],
        "silver" => [192, 192, 192, 255],
        "canvas" => [255, 255, 255, 255],
        "canvastext" => [0, 0, 0, 255],
        "inherit" | "initial" | "unset" => return None,
        _ => return None,
    })
}

// ---------- var() ----------

pub fn subst(v: &str, vars: &HashMap<String, String>, depth: u32) -> Option<String> {
    if !v.contains("var(") {
        return Some(v.to_string());
    }
    if depth > 24 {
        return None;
    }
    let mut out = String::new();
    let mut rest = v;
    while let Some(p) = rest.find("var(") {
        out.push_str(&rest[..p]);
        let b = rest.as_bytes();
        let (mut i, mut d) = (p + 4, 1);
        while i < b.len() {
            if b[i] == b'(' {
                d += 1
            } else if b[i] == b')' {
                d -= 1;
                if d == 0 {
                    break;
                }
            }
            i += 1;
        }
        let inner = &rest[p + 4..i.min(rest.len())];
        let (name, fb) = match crate::css::split_top(inner, b',').as_slice() {
            [n] => (n.trim(), None),
            [n, ..] => (n.trim(), Some(inner[inner.find(',').unwrap() + 1..].trim())),
            _ => ("", None),
        };
        let got = vars.get(name).filter(|x| !x.trim().is_empty() || x.is_empty()).cloned();
        match got.or_else(|| fb.map(String::from)) {
            Some(x) => out.push_str(&subst(&x, vars, depth + 1)?),
            None => return None,
        }
        rest = &rest[(i + 1).min(rest.len())..];
    }
    out.push_str(rest);
    Some(out)
}

// ---------- сокращённые свойства ----------

fn four(v: &str) -> [String; 4] {
    let p: Vec<&str> = crate::css::split_top(v, b' ').into_iter().map(str::trim).filter(|s| !s.is_empty()).collect();
    let g = |i: usize| p.get(i).copied().unwrap_or("0").to_string();
    match p.len() {
        1 => [g(0), g(0), g(0), g(0)],
        2 => [g(0), g(1), g(0), g(1)],
        3 => [g(0), g(1), g(2), g(1)],
        _ => [g(0), g(1), g(2), g(3)],
    }
}
const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];

fn border_width_of(v: &str) -> Option<String> {
    for t in v.split_ascii_whitespace() {
        let t0 = t.to_ascii_lowercase();
        if t0 == "none" || t0 == "hidden" {
            return Some("0".into());
        }
        if matches!(t0.as_str(), "thin") {
            return Some("1px".into());
        }
        if matches!(t0.as_str(), "medium") {
            return Some("3px".into());
        }
        if matches!(t0.as_str(), "thick") {
            return Some("5px".into());
        }
        if t0.starts_with(|c: char| c.is_ascii_digit() || c == '.') || t0.starts_with("calc(") {
            return Some(t.to_string());
        }
    }
    None
}
fn border_color_of(v: &str) -> Option<String> {
    v.split_ascii_whitespace().find(|t| parse_color(t, [0; 4]).is_some()).map(String::from)
}
fn border_style_of(v: &str) -> Option<String> {
    v.split_ascii_whitespace()
        .find(|t| {
            matches!(
                *t,
                "solid" | "dashed" | "dotted" | "double" | "groove" | "ridge" | "inset" | "outset" | "none" | "hidden"
            )
        })
        .map(String::from)
}

pub fn expand(name: &str, v: &str, out: &mut Vec<(String, String)>) {
    let mut put = |k: String, x: String| out.push((k, x));
    match name {
        "margin" | "padding" => {
            let f = four(v);
            for i in 0..4 {
                put(format!("{}-{}", name, SIDES[i]), f[i].clone());
            }
        }
        "inset" => {
            let f = four(v);
            for i in 0..4 {
                put(SIDES[i].to_string(), f[i].clone());
            }
        }
        "margin-inline" | "padding-inline" | "margin-block" | "padding-block" => {
            let base = &name[..name.find('-').unwrap()];
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            let (a, b) =
                (p.first().copied().unwrap_or("0"), p.get(1).copied().unwrap_or(p.first().copied().unwrap_or("0")));
            let (s1, s2) = if name.ends_with("inline") { ("left", "right") } else { ("top", "bottom") };
            put(format!("{}-{}", base, s1), a.into());
            put(format!("{}-{}", base, s2), b.into());
        }
        "margin-inline-start" | "padding-inline-start" => {
            put(format!("{}-left", &name[..name.find('-').unwrap()]), v.into())
        }
        "margin-inline-end" | "padding-inline-end" => {
            put(format!("{}-right", &name[..name.find('-').unwrap()]), v.into())
        }
        "margin-block-start" | "padding-block-start" => {
            put(format!("{}-top", &name[..name.find('-').unwrap()]), v.into())
        }
        "margin-block-end" | "padding-block-end" => {
            put(format!("{}-bottom", &name[..name.find('-').unwrap()]), v.into())
        }
        "inset-inline-start" => put("left".into(), v.into()),
        "inset-inline-end" => put("right".into(), v.into()),
        "inset-block-start" => put("top".into(), v.into()),
        "inset-block-end" => put("bottom".into(), v.into()),
        "inset-inline" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("left".into(), p[0].into());
            put("right".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "inset-block" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("top".into(), p[0].into());
            put("bottom".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "inline-size" => put("width".into(), v.into()),
        "block-size" => put("height".into(), v.into()),
        "min-inline-size" => put("min-width".into(), v.into()),
        "max-inline-size" => put("max-width".into(), v.into()),
        "min-block-size" => put("min-height".into(), v.into()),
        "max-block-size" => put("max-height".into(), v.into()),
        "border-width" => {
            let f = four(v);
            for i in 0..4 {
                put(format!("border-{}-width", SIDES[i]), f[i].clone());
            }
        }
        "border-style" => {
            let f = four(v);
            for i in 0..4 {
                put(format!("border-{}-style", SIDES[i]), f[i].clone());
            }
        }
        "border-color" => {
            let f = four(v);
            for i in 0..4 {
                put(format!("border-{}-color", SIDES[i]), f[i].clone());
            }
        }
        "border"
        | "border-top"
        | "border-right"
        | "border-bottom"
        | "border-left"
        | "border-inline"
        | "border-block"
        | "border-inline-start"
        | "border-inline-end"
        | "border-block-start"
        | "border-block-end" => {
            let sides: Vec<&str> = match name {
                "border" => SIDES.to_vec(),
                "border-inline" => vec!["left", "right"],
                "border-block" => vec!["top", "bottom"],
                "border-inline-start" => vec!["left"],
                "border-inline-end" => vec!["right"],
                "border-block-start" => vec!["top"],
                "border-block-end" => vec!["bottom"],
                n => vec![&n[7..]],
            };
            let w = border_width_of(v).unwrap_or_else(|| "3px".into());
            let st = border_style_of(v).unwrap_or_else(|| "none".into());
            let c = border_color_of(v).unwrap_or_else(|| "currentcolor".into());
            for s in sides {
                put(format!("border-{}-width", s), w.clone());
                put(format!("border-{}-style", s), st.clone());
                put(format!("border-{}-color", s), c.clone());
            }
        }
        "flex" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            let (g, s, b) = match p.as_slice() {
                ["none"] => ("0", "0", "auto"),
                ["auto"] => ("1", "1", "auto"),
                ["initial"] => ("0", "1", "auto"),
                [x] if x.parse::<f32>().is_ok() => (*x, "1", "0%"),
                [x] => ("1", "1", *x),
                [x, y] if y.parse::<f32>().is_ok() => (*x, *y, "0%"),
                [x, y] => (*x, "1", *y),
                [x, y, z, ..] => (*x, *y, *z),
                [] => ("0", "1", "auto"),
            };
            put("flex-grow".into(), g.into());
            put("flex-shrink".into(), s.into());
            put("flex-basis".into(), b.into());
        }
        "flex-flow" => {
            for t in v.split_ascii_whitespace() {
                if t.contains("wrap") {
                    put("flex-wrap".into(), t.into())
                } else {
                    put("flex-direction".into(), t.into())
                }
            }
        }
        "gap" | "grid-gap" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("row-gap".into(), p.first().unwrap_or(&"0").to_string());
            put("column-gap".into(), p.get(1).or(p.first()).unwrap_or(&"0").to_string());
        }
        "grid-row-gap" => put("row-gap".into(), v.into()),
        "grid-column-gap" => put("column-gap".into(), v.into()),
        "place-items" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("align-items".into(), p[0].into());
            put("justify-items".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "place-content" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("align-content".into(), p[0].into());
            put("justify-content".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "place-self" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("align-self".into(), p[0].into());
            put("justify-self".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "overflow" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("overflow-x".into(), p[0].into());
            put("overflow-y".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "background" => {
            let c = crate::css::split_top(v, b' ')
                .into_iter()
                .rev()
                .find(|t| parse_color(t, [0; 4]).is_some())
                .unwrap_or("transparent");
            put("background-color".into(), c.trim().into());
            if let Some(g) = crate::css::split_top(v, b' ').into_iter().find(|t| t.contains("gradient(")) {
                put("background-image".into(), g.trim().into());
            }
        }
        "border-radius" => put("border-radius".into(), v.split('/').next().unwrap_or("0").trim().into()),
        "font" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            for (i, t) in p.iter().enumerate() {
                if matches!(
                    *t,
                    "bold" | "bolder" | "500" | "600" | "700" | "800" | "900" | "normal" | "400" | "300" | "lighter"
                ) && i + 1 < p.len()
                {
                    put("font-weight".into(), t.to_string());
                }
                if t.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == 'v') && !t.parse::<f32>().is_ok()
                    || t.starts_with("calc")
                    || t.starts_with("var")
                {
                    let (sz, lh) = match t.split_once('/') {
                        Some((a, b)) => (a, Some(b)),
                        None => (*t, None),
                    };
                    put("font-size".into(), sz.into());
                    put("line-height".into(), lh.unwrap_or("normal").into());
                    break;
                }
            }
        }
        "-webkit-box-orient" => put("-webkit-box-orient".into(), v.into()),
        _ => put(name.to_string(), v.to_string()),
    }
}

// ---------- каскад ----------

pub const INHERITED: &[&str] = &[
    "font-size",
    "line-height",
    "font-weight",
    "color",
    "white-space",
    "visibility",
    "text-align",
    "font-family",
    "font-style",
    "letter-spacing",
    "word-break",
    "overflow-wrap",
    "word-wrap",
    "text-transform",
    "direction",
    "cursor",
    "list-style-type",
    "white-space-collapse",
    "text-wrap",
    "text-wrap-mode",
];

pub fn compute_all(dom: &[Node], sheet: &Sheet, env: &Env) -> Vec<Style> {
    let mut out: Vec<Style> = Vec::with_capacity(dom.len());
    let d = Dom { n: dom };
    let mut cand = vec![];
    let root = Style::initial();
    for e in 0..dom.len() {
        let nd = &dom[e];
        if !nd.is_el() {
            let p = if e == 0 { root.clone() } else { out[nd.parent].clone() };
            out.push(p);
            continue;
        }
        let parent = if nd.parent == e { &root } else { &out[nd.parent] };
        sheet.candidates(nd, &mut cand);
        let mut hits: Vec<(u8, u8, u32, u32, usize, usize)> = vec![];
        for &ri in &cand {
            let r = &sheet.rules[ri as usize];
            if d.matches(&r.sel, e) {
                for (di, dc) in r.decls.iter().enumerate() {
                    hits.push((dc.imp as u8, r.origin, r.spec, r.order, ri as usize, di));
                }
            }
        }
        let inline = nd.attr("style").map(crate::css::parse_decls).unwrap_or_default();
        for (di, dc) in inline.iter().enumerate() {
            hits.push((dc.imp as u8, 2, u32::MAX, u32::MAX, usize::MAX, di));
        }
        hits.sort_unstable_by_key(|h| (h.0, h.1, h.2, h.3, h.5));
        // атрибуты HTML, которые действуют как стили (border, cellpadding, bgcolor…): ниже любых правил
        let hint = presentation_hints(nd, dom, e);
        for (di, _) in hint.iter().enumerate() {
            hits.push((0, 0, 0, 0, usize::MAX - 1, di));
        }
        hits.sort_unstable_by_key(|h| (h.0, h.1, h.2, h.3, h.5));
        let decl = |h: &(u8, u8, u32, u32, usize, usize)| -> (&str, &str) {
            if h.4 == usize::MAX - 1 {
                let x = &hint[h.5];
                (x.name.as_str(), x.value.as_str())
            } else if h.4 == usize::MAX {
                let x = &inline[h.5];
                (x.name.as_str(), x.value.as_str())
            } else {
                let x = &sheet.rules[h.4].decls[h.5];
                (x.name.as_str(), x.value.as_str())
            }
        };
        // 1) переменные
        let mut custom = parent.custom.clone();
        let mut own = false;
        for h in &hits {
            let (n, v) = decl(h);
            if let Some(_) = n.strip_prefix("--") {
                Rc::make_mut(&mut custom).insert(n.to_string(), v.to_string());
                own = true;
            }
        }
        if own {
            let snapshot = (*custom).clone();
            let keys: Vec<String> =
                hits.iter().map(|h| decl(h).0).filter(|n| n.starts_with("--")).map(String::from).collect();
            let m = Rc::make_mut(&mut custom);
            for k in keys {
                if let Some(v) = snapshot.get(&k) {
                    if v.contains("var(") {
                        match subst(v, &snapshot, 0) {
                            Some(x) => {
                                m.insert(k, x);
                            }
                            None => {
                                m.remove(&k);
                            }
                        }
                    }
                }
            }
        }
        // 2) обычные свойства
        let mut map: HashMap<String, String> = HashMap::new();
        let mut buf = vec![];
        for h in &hits {
            let (n, v) = decl(h);
            if n.starts_with("--") {
                continue;
            }
            let Some(v) = subst(v, &custom, 0) else { continue };
            buf.clear();
            expand(n, &v, &mut buf);
            for (k, x) in buf.drain(..) {
                map.insert(k, x);
            }
        }
        // наследуемые свойства берутся из стиля родителя; inherit — просто не трогать, initial — начальное значение
        for k in INHERITED {
            match map.get(*k).map(|s| s.trim().to_ascii_lowercase()) {
                Some(ref x) if x == "inherit" || x == "unset" || x == "revert" || x == "revert-layer" => {
                    map.remove(*k);
                }
                Some(ref x) if x == "initial" => {
                    let iv = match *k {
                        "font-size" => "16px",
                        "line-height" | "white-space" | "font-weight" => "normal",
                        "color" => "black",
                        "visibility" => "visible",
                        "text-align" => "left",
                        _ => "",
                    };
                    if iv.is_empty() {
                        map.remove(*k);
                    } else {
                        map.insert(k.to_string(), iv.into());
                    }
                }
                _ => {}
            }
        }
        let st = compute(&map, parent, custom, env, nd, dom, e);
        out.push(st);
    }
    out
}

/// первый цвет градиента: linear-gradient(to right, #fff 0%, ...) → #fff
fn gradient_first(g: &str) -> Option<[u8; 4]> {
    let open = g.find('(')?;
    let inner = &g[open + 1..g.rfind(')')?];
    for part in crate::css::split_top(inner, b',') {
        let t = part.trim();
        if let Some(tok) = crate::css::split_top(t, b' ').into_iter().next() {
            if let Some(c) = parse_color(&tok.to_ascii_lowercase(), [0; 4]) {
                return Some(c);
            }
        }
    }
    None
}

fn presentation_hints(nd: &Node, dom: &[Node], e: usize) -> Vec<crate::css::Decl> {
    let mut v = vec![];
    let mut add = |n: &str, x: String| v.push(crate::css::Decl { name: n.into(), value: x, imp: false });
    let px = |a: &str| -> String {
        if a.ends_with('%') || a.ends_with("px") {
            a.to_string()
        } else {
            format!("{}px", a.trim())
        }
    };
    let tag = nd.tag.as_str();
    if let Some(c) = nd.attr("bgcolor") {
        add("background-color", c.to_string());
    }
    if tag == "font" {
        if let Some(c) = nd.attr("color") {
            add("color", c.to_string());
        }
    }
    if matches!(tag, "table" | "td" | "th" | "tr") {
        if let Some(w) = nd.attr("width").filter(|w| !w.is_empty()) {
            add("width", px(w));
        }
        if let Some(a) = nd.attr("align") {
            if tag != "table" {
                add("text-align", a.to_string());
            } else if a == "center" {
                add("margin-left", "auto".into());
                add("margin-right", "auto".into());
            }
        }
    }
    if tag == "table" {
        if let Some(b) = nd.attr("border").and_then(|b| b.trim().parse::<f32>().ok()).filter(|b| *b > 0.0) {
            add("border", format!("{b}px solid #808080"));
        }
    }
    if matches!(tag, "td" | "th") {
        // родительская таблица: border и cellpadding
        let mut t = nd.parent;
        let mut up = 0;
        while up < 4 && t != 0 && dom[t].tag != "table" {
            if dom[t].parent == t {
                break;
            }
            t = dom[t].parent;
            up += 1;
        }
        if dom[t].tag == "table" {
            if dom[t].attr("border").and_then(|b| b.trim().parse::<f32>().ok()).map_or(false, |b| b > 0.0) {
                add("border", "1px solid #808080".into());
            }
            if let Some(cp) = dom[t].attr("cellpadding") {
                add("padding", px(cp));
            }
        }
    }
    let _ = e;
    v
}

fn kw(map: &HashMap<String, String>, k: &str) -> Option<String> {
    map.get(k).map(|s| s.trim().to_ascii_lowercase())
}

fn compute(
    map: &HashMap<String, String>,
    parent: &Style,
    custom: Rc<HashMap<String, String>>,
    env: &Env,
    nd: &Node,
    _dom: &[Node],
    _e: usize,
) -> Style {
    let mut s = Style::initial();
    s.custom = custom;
    // наследуемые
    s.font_size = parent.font_size;
    s.line_height = parent.line_height;
    s.bold = parent.bold;
    s.color = parent.color;
    s.nowrap = parent.nowrap;
    s.pre = parent.pre;
    s.visible = parent.visible;
    s.text_align = parent.text_align;
    let rem = 10.0f32.max(0.0);
    let _ = rem;
    let pc = Ctx { fs: parent.font_size, rem: ROOT_FS.with(|r| *r.borrow()), vw: env.vw, vh: env.vh };
    if let Some(v) = kw(map, "font-size") {
        let f = match v.as_str() {
            "xx-small" => Some(9.0),
            "x-small" => Some(10.0),
            "small" => Some(13.0),
            "medium" => Some(16.0),
            "large" => Some(18.0),
            "x-large" => Some(24.0),
            "xx-large" => Some(32.0),
            "smaller" => Some(parent.font_size / 1.2),
            "larger" => Some(parent.font_size * 1.2),
            _ => parse_len(&v, &pc).and_then(|l| l.resolve(Some(parent.font_size))),
        };
        if let Some(f) = f {
            s.font_size = f.max(0.0);
        }
    }
    if nd.tag == "html" {
        ROOT_FS.with(|r| *r.borrow_mut() = s.font_size);
    }
    let c = Ctx { fs: s.font_size, rem: ROOT_FS.with(|r| *r.borrow()), vw: env.vw, vh: env.vh };
    if let Some(v) = kw(map, "line-height") {
        if v == "normal" {
            s.line_height = -1.2;
        } else if let Some(n) = v.parse::<f32>().ok() {
            s.line_height = -n;
        } else if let Some(l) = parse_len(&v, &c) {
            if let Some(x) = l.resolve(Some(s.font_size)) {
                s.line_height = x;
            }
        } else if let Some(n) = parse_num(&v, &c) {
            s.line_height = -n;
        }
    }
    if let Some(v) = kw(map, "font-weight") {
        s.bold = match v.as_str() {
            "bold" | "bolder" => true,
            "normal" | "lighter" => false,
            x => x.parse::<f32>().map(|w| w >= 500.0).unwrap_or(s.bold),
        };
    }
    if let Some(v) = kw(map, "color") {
        if let Some(col) = parse_color(&v, parent.color) {
            s.color = col;
        }
    }
    if let Some(v) = kw(map, "white-space").or_else(|| kw(map, "text-wrap-mode")).or_else(|| kw(map, "text-wrap")) {
        match v.as_str() {
            "nowrap" => {
                s.nowrap = true;
                s.pre = false
            }
            "pre" => {
                s.nowrap = true;
                s.pre = true
            }
            "pre-wrap" | "break-spaces" => {
                s.nowrap = false;
                s.pre = true
            }
            "pre-line" | "normal" | "wrap" => {
                s.nowrap = false;
                s.pre = false
            }
            _ => {}
        }
    }
    if let Some(v) = kw(map, "visibility") {
        s.visible = v == "visible";
    }
    if let Some(v) = kw(map, "text-align") {
        s.text_align = match v.as_str() {
            "center" | "-webkit-center" => 1,
            "right" | "end" | "-webkit-right" => 2,
            _ => 0,
        };
    }
    // ненаследуемые
    if let Some(v) = kw(map, "display") {
        let first = v.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
        s.display = match first.as_str() {
            "none" => Disp::None,
            "block" | "list-item" | "flow-root" | "table" | "table-row-group" | "table-header-group"
            | "table-footer-group" | "table-caption" | "block flow" | "block flow-root" | "ruby" => Disp::Block,
            "inline" | "inline flow" => Disp::Inline,
            "inline-block" | "inline-table" | "inline flow-root" | "-webkit-inline-box" => Disp::InlineBlock,
            "flex" | "-webkit-flex" | "block flex" | "-ms-flexbox" => Disp::Flex,
            "inline-flex" | "-webkit-inline-flex" | "inline flex" => Disp::InlineFlex,
            "grid" | "block grid" => Disp::Grid,
            "inline-grid" | "inline grid" => Disp::InlineGrid,
            "contents" => Disp::Contents,
            "-webkit-box" => Disp::WebkitBox,
            "table-row" => Disp::Flex,
            "table-cell" => Disp::Block,
            _ => Disp::Inline,
        };
    }
    if let Some(v) = kw(map, "position") {
        s.position = match v.as_str() {
            "relative" => Pos::Relative,
            "absolute" => Pos::Absolute,
            "fixed" => Pos::Fixed,
            "sticky" | "-webkit-sticky" => Pos::Sticky,
            _ => Pos::Static,
        };
    }
    match kw(map, "box-sizing").as_deref() {
        Some("border-box") => s.border_box = true,
        Some("inherit") => s.border_box = parent.border_box,
        _ => {}
    }
    if kw(map, "display").as_deref() == Some("inherit") {
        s.display = parent.display;
    }
    if kw(map, "position").as_deref() == Some("inherit") {
        s.position = parent.position;
    }
    let len = |k: &str, d: Val| map.get(k).and_then(|v| parse_len(v, &c)).unwrap_or(d);
    s.width =
        if kw(map, "width").as_deref() == Some("inherit") { parent.width.clone() } else { len("width", Val::Auto) };
    s.height =
        if kw(map, "height").as_deref() == Some("inherit") { parent.height.clone() } else { len("height", Val::Auto) };
    s.min_w = len("min-width", Val::Auto);
    s.min_h = len("min-height", Val::Auto);
    s.max_w = len("max-width", Val::None);
    s.max_h = len("max-height", Val::None);
    let mut bc_set = false;
    for i in 0..4 {
        s.margin[i] = len(&format!("margin-{}", SIDES[i]), Val::Px(0.0));
        s.padding[i] = len(&format!("padding-{}", SIDES[i]), Val::Px(0.0));
        s.inset[i] = len(SIDES[i], Val::Auto);
        let style = kw(map, &format!("border-{}-style", SIDES[i])).unwrap_or_else(|| "none".into());
        if style != "none" && style != "hidden" {
            s.border[i] = map
                .get(&format!("border-{}-width", SIDES[i]))
                .and_then(|v| border_width_of(v))
                .and_then(|v| parse_len(&v, &c))
                .and_then(|l| l.resolve(None))
                .unwrap_or(3.0)
                .max(0.0);
            if !bc_set {
                bc_set = true;
                s.border_color = map
                    .get(&format!("border-{}-color", SIDES[i]))
                    .and_then(|v| parse_color(v, s.color))
                    .unwrap_or(s.color);
            }
        }
    }
    if let Some(v) = kw(map, "flex-direction") {
        s.column = v.starts_with("column");
        s.reverse = v.ends_with("reverse");
    }
    if s.display == Disp::WebkitBox {
        if kw(map, "-webkit-box-orient").as_deref() == Some("vertical") {
            s.column = true;
        }
    }
    if let Some(v) = kw(map, "flex-wrap") {
        s.wrap = v.starts_with("wrap");
    }
    if let Some(v) = map.get("flex-grow").and_then(|v| parse_num(v, &c)) {
        s.grow = v.max(0.0);
    }
    if let Some(v) = map.get("flex-shrink").and_then(|v| parse_num(v, &c)) {
        s.shrink = v.max(0.0);
    }
    s.basis = match kw(map, "flex-basis").as_deref() {
        Some("content") => Val::Content,
        _ => len("flex-basis", Val::Auto),
    };
    let al = |v: Option<String>, d: u8| -> u8 {
        match v.as_deref().map(|x| x.trim_start_matches("safe ").trim_start_matches("unsafe ")) {
            Some("flex-start") | Some("start") | Some("self-start") | Some("left") => 1,
            Some("flex-end") | Some("end") | Some("self-end") | Some("right") => 2,
            Some("center") => 3,
            Some("space-between") => 4,
            Some("space-around") => 5,
            Some("space-evenly") => 6,
            Some("stretch") | Some("normal") => 0,
            Some("baseline") | Some("first baseline") | Some("last baseline") => 7,
            Some("auto") => 255,
            _ => d,
        }
    };
    s.justify = al(kw(map, "justify-content"), 0);
    s.align_items = al(kw(map, "align-items"), 0);
    s.align_self = al(kw(map, "align-self"), 255);
    s.gap_row = match kw(map, "row-gap").as_deref() {
        Some("normal") | None => Val::Px(0.0),
        Some(v) => parse_len(v, &c).unwrap_or(Val::Px(0.0)),
    };
    s.gap_col = match kw(map, "column-gap").as_deref() {
        Some("normal") | None => Val::Px(0.0),
        Some(v) => parse_len(v, &c).unwrap_or(Val::Px(0.0)),
    };
    s.order = map.get("order").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
    s.overflow_hidden = ["overflow-x", "overflow-y"].iter().any(|k| {
        matches!(kw(map, k).as_deref(), Some("hidden") | Some("auto") | Some("scroll") | Some("clip") | Some("overlay"))
    });
    if let Some(v) = kw(map, "background-color") {
        if let Some(col) = parse_color(&v, s.color) {
            s.bg = col;
        }
    }
    // градиент рисовать пока не умеем: берём первый цвет, чтобы кнопка и плашка не пропадали
    if s.bg[3] == 0 {
        if let Some(g) = map.get("background-image").filter(|g| g.contains("gradient(")) {
            if let Some(c) = gradient_first(g) {
                s.bg = c;
            }
        }
    }
    if let Some(v) = map.get("border-radius") {
        // 1–4 значения как у margin; проценты хранятся отрицательной долей (−0.5 = 50%), px считаются при рисовании
        let vs: Vec<f32> = v
            .split_ascii_whitespace()
            .filter_map(|t| {
                if let Some(p) = t.strip_suffix('%') {
                    p.parse::<f32>().ok().map(|n| -(n / 100.0))
                } else {
                    parse_len(t, &c).and_then(|l| l.resolve(None))
                }
            })
            .collect();
        s.radius = match vs.len() {
            1 => [vs[0]; 4],
            2 => [vs[0], vs[1], vs[0], vs[1]],
            3 => [vs[0], vs[1], vs[2], vs[1]],
            4 => [vs[0], vs[1], vs[2], vs[3]],
            _ => s.radius,
        };
    }
    // transform: только сдвиги translate / translateX / translateY (проценты — от своей коробки)
    if let Some(v) = map.get("transform") {
        let (mut x, mut y) = (Val::Px(0.0), Val::Px(0.0));
        let mut any = false;
        for part in v.split(')') {
            let part = part.trim();
            let Some((f, a)) = part.split_once('(') else { continue };
            let args: Vec<&str> = a.split(',').map(|t| t.trim()).collect();
            let pl = |t: &str| parse_len(t, &c).unwrap_or(Val::Px(0.0));
            match f.trim() {
                "translate" => {
                    x = pl(args[0]);
                    if let Some(b) = args.get(1) {
                        y = pl(b);
                    }
                    any = true;
                }
                "translateX" => {
                    x = pl(args[0]);
                    any = true;
                }
                "translateY" => {
                    y = pl(args[0]);
                    any = true;
                }
                "translate3d" => {
                    x = pl(args[0]);
                    if let Some(b) = args.get(1) {
                        y = pl(b);
                    }
                    any = true;
                }
                _ => {}
            }
        }
        if any {
            s.tr = Some((x, y));
        }
    }
    if let Some(v) = kw(map, "aspect-ratio") {
        let v = v.trim_start_matches("auto").trim();
        let r = if let Some((a, b)) = v.split_once('/') {
            parse_num(a, &c).zip(parse_num(b, &c)).map(|(a, b)| a / b)
        } else {
            parse_num(v, &c)
        };
        s.aspect = r.filter(|x| x.is_finite() && *x > 0.0);
    }
    if let Some(v) = map.get("-webkit-line-clamp").and_then(|v| v.trim().parse().ok()) {
        s.line_clamp = v;
    }
    if let Some(v) = map.get("opacity").and_then(|v| parse_num(v, &c)) {
        s.opacity = v;
    }
    if let Some(v) = map.get("z-index").and_then(|v| v.trim().parse().ok()) {
        s.z = v;
    }
    if let Some(v) = kw(map, "float") {
        s.float = match v.as_str() {
            "left" => 1,
            "right" => 2,
            _ => 0,
        };
    }
    s
}

thread_local! { static ROOT_FS: std::cell::RefCell<f32> = std::cell::RefCell::new(16.0); }
