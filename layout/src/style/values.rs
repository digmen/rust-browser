//! Значения свойств: длины с единицами, calc(), цвета.

use super::{Calc, Val};
use std::rc::Rc;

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

/// Угол в градусах: `deg`, `grad`, `rad`, `turn` (и голый `0`).
pub(super) fn angle_deg(t: &str) -> Option<f32> {
    let t = t.trim().to_ascii_lowercase();
    let num = |u: &str| t.strip_suffix(u).and_then(|x| x.trim().parse::<f32>().ok());
    num("deg")
        .or_else(|| num("grad").map(|g| g * 0.9))
        .or_else(|| num("rad").map(f32::to_degrees))
        .or_else(|| num("turn").map(|x| x * 360.0))
        .or_else(|| (t == "0").then_some(0.0))
}
