//! Контуры svg: атрибут `d` элемента path, дуги и эллипсы → ломаные.
//! Кривые Безье дробятся на 10 отрезков, дуги — на отрезки не длиннее 15°.

use super::geom::Pt;

fn is_sep(c: u8) -> bool {
    matches!(c, b' ' | b',' | b'\n' | b'\t' | b'\r')
}

/// Чтение чисел и флагов дуги из строки `d`.
struct Scan<'a> {
    s: &'a str,
    i: usize,
}

impl Scan<'_> {
    fn b(&self) -> &[u8] {
        self.s.as_bytes()
    }
    fn skip_sep(&mut self) {
        while self.i < self.b().len() && is_sep(self.b()[self.i]) {
            self.i += 1;
        }
    }
    fn peek(&self) -> Option<u8> {
        self.b().get(self.i).copied()
    }
    fn digits(&mut self) -> usize {
        let st = self.i;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
        self.i - st
    }
    fn sign(&mut self) {
        if matches!(self.peek(), Some(b'-' | b'+')) {
            self.i += 1;
        }
    }
    fn num(&mut self) -> Option<f32> {
        self.skip_sep();
        let st = self.i;
        self.sign();
        let mut dig = self.digits() > 0;
        if self.peek() == Some(b'.') {
            self.i += 1;
            dig |= self.digits() > 0;
        }
        if !dig {
            self.i = st;
            return None;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            let save = self.i;
            self.i += 1;
            self.sign();
            if self.digits() == 0 {
                self.i = save;
            }
        }
        self.s[st..self.i].parse().ok()
    }
    fn pair(&mut self) -> Option<Pt> {
        Some((self.num()?, self.num()?))
    }
    /// Флаг дуги: один знак `0` или `1`, может стоять вплотную к следующему числу.
    fn flag(&mut self) -> Option<bool> {
        while self.peek().is_some_and(|c| c == b' ' || c == b',') {
            self.i += 1;
        }
        let f = self.peek().filter(|c| matches!(c, b'0' | b'1'))?;
        self.i += 1;
        Some(f == b'1')
    }
}

/// Перо: текущая точка, начало подконтура и последние опорные точки для `S` и `T`.
#[derive(Default)]
struct Pen {
    /// готовые контуры: точки и признак замкнутости (был ли Z)
    polys: Vec<(Vec<Pt>, bool)>,
    cur: Vec<Pt>,
    x: f32,
    y: f32,
    sx: f32,
    sy: f32,
    last_c: Option<Pt>,
    last_q: Option<Pt>,
}

impl Pen {
    fn at(&self) -> Pt {
        (self.x, self.y)
    }
    fn flush(&mut self) {
        self.flush_as(false);
    }
    fn flush_as(&mut self, closed: bool) {
        if !self.cur.is_empty() {
            self.polys.push((std::mem::take(&mut self.cur), closed));
        }
    }
    fn begin_if_empty(&mut self) {
        if self.cur.is_empty() {
            self.cur.push(self.at());
        }
    }
    fn move_to(&mut self, p: Pt) {
        self.flush();
        (self.x, self.y) = p;
        (self.sx, self.sy) = p;
        self.cur.push(p);
        (self.last_c, self.last_q) = (None, None);
    }
    fn line_to(&mut self, p: Pt) {
        (self.x, self.y) = p;
        self.cur.push(p);
        (self.last_c, self.last_q) = (None, None);
    }
    fn close(&mut self) {
        self.flush_as(true);
        (self.x, self.y) = (self.sx, self.sy);
        (self.last_c, self.last_q) = (None, None);
    }
    /// Кубическая кривая до `p3`; `p2` запоминается для `S`.
    fn cubic_to(&mut self, p1: Pt, p2: Pt, p3: Pt) {
        self.begin_if_empty();
        let p0 = self.at();
        const N: usize = 10;
        for k in 1..=N {
            let t = k as f32 / N as f32;
            let u = 1.0 - t;
            let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
            self.cur.push((
                w[0] * p0.0 + w[1] * p1.0 + w[2] * p2.0 + w[3] * p3.0,
                w[0] * p0.1 + w[1] * p1.1 + w[2] * p2.1 + w[3] * p3.1,
            ));
        }
        (self.last_c, self.last_q) = (Some(p2), None);
        (self.x, self.y) = p3;
    }
    /// Квадратичная кривая через управляющую точку `q` (поднимается до кубической).
    fn quad_to(&mut self, q: Pt, p3: Pt) {
        let (x, y) = self.at();
        let p1 = (x + 2.0 / 3.0 * (q.0 - x), y + 2.0 / 3.0 * (q.1 - y));
        let p2 = (p3.0 + 2.0 / 3.0 * (q.0 - p3.0), p3.1 + 2.0 / 3.0 * (q.1 - p3.1));
        self.cubic_to(p1, p2, p3);
        (self.last_c, self.last_q) = (None, Some(q));
    }
    /// Отражение прошлой опорной точки относительно текущей (для `S` и `T`).
    fn reflect(&self, last: Option<Pt>) -> Pt {
        last.map_or(self.at(), |c| (2.0 * self.x - c.0, 2.0 * self.y - c.1))
    }
    fn arc_to(&mut self, rx: f32, ry: f32, rot: f32, large: bool, sweep: bool, p2: Pt) {
        self.begin_if_empty();
        let from = self.at();
        arc(&mut self.cur, from, rx.abs(), ry.abs(), rot, large, sweep, p2);
        (self.x, self.y) = p2;
        (self.last_c, self.last_q) = (None, None);
    }

    /// Выполнить одну команду. Вернёт команду для следующей группы чисел или `None`, если числа кончились.
    fn command(&mut self, cmd: u8, sc: &mut Scan) -> Option<u8> {
        let rel = cmd.is_ascii_lowercase();
        let o = if rel { self.at() } else { (0.0, 0.0) };
        let abs = |p: Pt| (o.0 + p.0, o.1 + p.1);
        match cmd.to_ascii_uppercase() {
            b'M' => {
                let p = abs(sc.pair()?);
                self.move_to(p);
                return Some(if rel { b'l' } else { b'L' });
            }
            b'L' => {
                let p = abs(sc.pair()?);
                self.line_to(p);
            }
            b'H' => {
                let a = sc.num()?;
                self.line_to((o.0 + a, self.y));
            }
            b'V' => {
                let a = sc.num()?;
                self.line_to((self.x, (if rel { self.y } else { 0.0 }) + a));
            }
            b'C' => {
                let (p1, p2, p3) = (abs(sc.pair()?), abs(sc.pair()?), abs(sc.pair()?));
                self.cubic_to(p1, p2, p3);
            }
            b'S' => {
                let (p2, p3) = (abs(sc.pair()?), abs(sc.pair()?));
                let p1 = self.reflect(self.last_c);
                self.cubic_to(p1, p2, p3);
            }
            b'Q' => {
                let (q, p3) = (abs(sc.pair()?), abs(sc.pair()?));
                self.quad_to(q, p3);
            }
            b'T' => {
                let q = self.reflect(self.last_q);
                let p3 = abs(sc.pair()?);
                self.quad_to(q, p3);
            }
            b'A' => {
                let (rx, ry, rot) = (sc.num()?, sc.num()?, sc.num()?);
                let (large, sweep) = (sc.flag()?, sc.flag()?);
                let p2 = abs(sc.pair()?);
                self.arc_to(rx, ry, rot, large, sweep, p2);
            }
            _ => sc.i += 1,
        }
        Some(cmd)
    }
}

/// Контур path `d` → ломаные (кривые и дуги разбиваются на отрезки).
pub fn path(d: &str) -> Vec<(Vec<Pt>, bool)> {
    let mut sc = Scan { s: d, i: 0 };
    let mut pen = Pen::default();
    let mut cmd = b'M';
    loop {
        sc.skip_sep();
        let Some(c) = sc.peek() else { break };
        if c.is_ascii_alphabetic() {
            cmd = c;
            sc.i += 1;
            if matches!(cmd, b'Z' | b'z') {
                pen.close();
                continue;
            }
        }
        let start = sc.i;
        let Some(next) = pen.command(cmd, &mut sc) else { break };
        cmd = next;
        if sc.i == start {
            sc.i += 1;
        }
    }
    pen.flush();
    pen.polys
}

/// Дуга эллипса по концам (как в спецификации SVG, раздел F.6).
pub fn arc(out: &mut Vec<Pt>, p1: Pt, mut rx: f32, mut ry: f32, rot: f32, large: bool, sweep: bool, p2: Pt) {
    if rx == 0.0 || ry == 0.0 || (p1.0 == p2.0 && p1.1 == p2.1) {
        out.push(p2);
        return;
    }
    let (s, c) = rot.to_radians().sin_cos();
    let (dx, dy) = ((p1.0 - p2.0) / 2.0, (p1.1 - p2.1) / 2.0);
    let (x1, y1) = (c * dx + s * dy, -s * dx + c * dy);
    let l = x1 * x1 / (rx * rx) + y1 * y1 / (ry * ry);
    if l > 1.0 {
        let k = l.sqrt();
        rx *= k;
        ry *= k;
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut co = (num / den).max(0.0).sqrt();
    if large == sweep {
        co = -co;
    }
    let (cx1, cy1) = (co * rx * y1 / ry, -co * ry * x1 / rx);
    let (cx, cy) = (c * cx1 - s * cy1 + (p1.0 + p2.0) / 2.0, s * cx1 + c * cy1 + (p1.1 + p2.1) / 2.0);
    let ang = |ux: f32, uy: f32, vx: f32, vy: f32| (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    let t1 = ang(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut dt = ang((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry);
    if !sweep && dt > 0.0 {
        dt -= std::f32::consts::TAU;
    } else if sweep && dt < 0.0 {
        dt += std::f32::consts::TAU;
    }
    let n = ((dt.abs() / (std::f32::consts::PI / 12.0)).ceil() as usize).max(2);
    for k in 1..=n {
        let t = t1 + dt * k as f32 / n as f32;
        let (st, ct) = t.sin_cos();
        out.push((cx + rx * ct * c - ry * st * s, cy + rx * ct * s + ry * st * c));
    }
}

/// Эллипс как многоугольник из 48 вершин.
pub fn ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Pt> {
    const N: usize = 48;
    (0..N)
        .map(|k| {
            let t = k as f32 / N as f32 * std::f32::consts::TAU;
            (cx + rx * t.cos(), cy + ry * t.sin())
        })
        .collect()
}
