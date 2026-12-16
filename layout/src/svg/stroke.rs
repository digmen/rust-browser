//! Обводка фигур svg по спецификации: ширина, концы (butt/round/square), соединения (miter/round/bevel),
//! лимит miter, штрихи (stroke-dasharray и stroke-dashoffset). Обводка строится в координатах пользователя
//! как объединение многоугольников одного направления, поэтому правило nonzero даёт их объединение.

use super::geom::Pt;

#[derive(Clone, Copy, PartialEq)]
pub enum Cap {
    Butt,
    Round,
    Square,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Join {
    Miter,
    Round,
    Bevel,
}

/// Параметры обводки (в координатах пользователя).
pub struct Style {
    pub hw: f32,
    pub cap: Cap,
    pub join: Join,
    pub miter: f32,
    /// штрихи: длины чередующихся отрезка и промежутка; пусто — сплошная линия
    pub dash: Vec<f32>,
    pub dash_off: f32,
}

/// Разбор stroke-dasharray: пусто при none, отрицательных или нулевых значениях; нечётное число повторяется.
pub fn dash_pattern(v: &str) -> Vec<f32> {
    if v.is_empty() || v == "none" {
        return vec![];
    }
    let mut d = super::geom::nums(v);
    if d.is_empty() || d.iter().any(|x| *x < 0.0) || d.iter().sum::<f32>() <= 0.0 {
        return vec![];
    }
    if d.len() % 2 == 1 {
        let again = d.clone();
        d.extend(again);
    }
    d
}

/// Все многоугольники обводки контуров `(точки, замкнут)`.
pub fn stroke(contours: &[(Vec<Pt>, bool)], s: &Style) -> Vec<Vec<Pt>> {
    let mut out = vec![];
    for (pts, closed) in contours {
        let p = dedup(pts, *closed);
        if p.is_empty() {
            continue;
        }
        if p.len() == 1 {
            // точка: видна только с круглым или квадратным концом
            match s.cap {
                Cap::Round => out.push(circle(p[0], s.hw)),
                Cap::Square => out.push(square(p[0], s.hw)),
                Cap::Butt => {}
            }
            continue;
        }
        let closed = *closed && p.len() >= 3;
        let runs = if s.dash.is_empty() { vec![(p, closed)] } else { dashes(&p, closed, &s.dash, s.dash_off) };
        for (r, c) in runs {
            emit(&r, c, s, &mut out);
        }
    }
    out
}

/// Убирает повторы подряд идущих точек (и совпадение последней с первой у замкнутого контура).
fn dedup(pts: &[Pt], closed: bool) -> Vec<Pt> {
    let mut out: Vec<Pt> = vec![];
    for &q in pts {
        if out.last().map_or(true, |l: &Pt| (l.0 - q.0).abs() > 1e-6 || (l.1 - q.1).abs() > 1e-6) {
            out.push(q);
        }
    }
    if closed && out.len() > 1 {
        let (f, l) = (out[0], out[out.len() - 1]);
        if (f.0 - l.0).abs() <= 1e-6 && (f.1 - l.1).abs() <= 1e-6 {
            out.pop();
        }
    }
    out
}

/// Разрезает ломаную на штрихи по шаблону `pat` (чётное число длин), сдвиг `off` — с начала шаблона.
fn dashes(p: &[Pt], closed: bool, pat: &[f32], off: f32) -> Vec<(Vec<Pt>, bool)> {
    let mut pts = p.to_vec();
    if closed {
        pts.push(p[0]);
    }
    let total: f32 = pat.iter().sum();
    let mut o = off % total;
    if o < 0.0 {
        o += total;
    }
    let n = pat.len();
    let mut idx = 0;
    while o > pat[idx] {
        o -= pat[idx];
        idx = (idx + 1) % n;
    }
    let mut rem = pat[idx] - o;
    let mut on = idx % 2 == 0;
    let mut cur: Vec<Pt> = if on { vec![pts[0]] } else { vec![] };
    let mut out = vec![];
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        if len == 0.0 {
            continue;
        }
        let mut t = 0.0;
        loop {
            let left = len - t;
            if rem > left {
                rem -= left;
                if on {
                    cur.push(b);
                }
                break;
            }
            t += rem;
            let k = t / len;
            let q = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
            if on {
                cur.push(q);
                out.push((std::mem::take(&mut cur), false));
            } else {
                cur = vec![q];
            }
            on = !on;
            idx = (idx + 1) % n;
            rem = pat[idx];
        }
    }
    if on && cur.len() >= 2 {
        out.push((cur, false));
    }
    out
}

/// Обводка одной ломаной: отрезки, соединения во внутренних вершинах (у замкнутой — во всех) и концы.
fn emit(p: &[Pt], closed: bool, s: &Style, out: &mut Vec<Vec<Pt>>) {
    let n = p.len();
    let hw = s.hw;
    let segs = if closed { n } else { n - 1 };
    for i in 0..segs {
        let (a, b) = (p[i], p[(i + 1) % n]);
        let d = unit(a, b);
        let nr = (-d.1 * hw, d.0 * hw);
        push_oriented(out, vec![(a.0 + nr.0, a.1 + nr.1), (b.0 + nr.0, b.1 + nr.1), (b.0 - nr.0, b.1 - nr.1), (a.0 - nr.0, a.1 - nr.1)]);
    }
    let joins: Vec<usize> = if closed { (0..n).collect() } else { (1..n - 1).collect() };
    for i in joins {
        join(p[(i + n - 1) % n], p[i], p[(i + 1) % n], s, out);
    }
    if !closed {
        // наружу от конца: направление обратное отрезку у начала, прямое у конца
        cap(p[0], unit(p[1], p[0]), s, out);
        cap(p[n - 1], unit(p[n - 2], p[n - 1]), s, out);
    }
}

/// Единичный вектор от a к b.
fn unit(a: Pt, b: Pt) -> Pt {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l = (dx * dx + dy * dy).sqrt().max(1e-9);
    (dx / l, dy / l)
}

fn join(prev: Pt, c: Pt, next: Pt, s: &Style, out: &mut Vec<Vec<Pt>>) {
    let d1 = unit(prev, c);
    let d2 = unit(c, next);
    let cross = d1.0 * d2.1 - d1.1 * d2.0;
    let dot = d1.0 * d2.0 + d1.1 * d2.1;
    if cross.abs() < 1e-6 && dot > 0.0 {
        return;
    }
    let hw = s.hw;
    // внешняя сторона поворота
    let side = if cross > 0.0 { -1.0 } else { 1.0 };
    let n1 = (-d1.1 * hw * side, d1.0 * hw * side);
    let n2 = (-d2.1 * hw * side, d2.0 * hw * side);
    let a = (c.0 + n1.0, c.1 + n1.1);
    let b = (c.0 + n2.0, c.1 + n2.1);
    match s.join {
        Join::Round => out.push(circle(c, hw)),
        Join::Bevel => push_oriented(out, vec![c, a, b]),
        Join::Miter => {
            let (sx, sy) = (n1.0 + n2.0, n1.1 + n2.1);
            let len = (sx * sx + sy * sy).sqrt();
            // отношение длины острия к ширине: 1 / cos(φ/2), φ — угол поворота
            let ratio = if len > 1e-9 { 2.0 * hw / len } else { f32::MAX };
            if ratio > s.miter || len <= 1e-9 {
                push_oriented(out, vec![c, a, b]);
            } else {
                let k = 2.0 * hw * hw / (len * len);
                let tip = (c.0 + sx * k, c.1 + sy * k);
                push_oriented(out, vec![c, a, tip, b]);
            }
        }
    }
}

/// Конец незамкнутой линии в точке `p`; `dir` — единичный вектор наружу.
fn cap(p: Pt, dir: Pt, s: &Style, out: &mut Vec<Vec<Pt>>) {
    let hw = s.hw;
    match s.cap {
        Cap::Butt => {}
        Cap::Round => out.push(circle(p, hw)),
        Cap::Square => {
            let nr = (-dir.1 * hw, dir.0 * hw);
            let e = (dir.0 * hw, dir.1 * hw);
            push_oriented(
                out,
                vec![
                    (p.0 + nr.0, p.1 + nr.1),
                    (p.0 + nr.0 + e.0, p.1 + nr.1 + e.1),
                    (p.0 - nr.0 + e.0, p.1 - nr.1 + e.1),
                    (p.0 - nr.0, p.1 - nr.1),
                ],
            );
        }
    }
}

fn circle(c: Pt, r: f32) -> Vec<Pt> {
    let k = ((r * 6.0).ceil() as usize).clamp(12, 96);
    (0..k)
        .map(|i| {
            let t = std::f32::consts::TAU * i as f32 / k as f32;
            (c.0 + r * t.cos(), c.1 + r * t.sin())
        })
        .collect()
}

fn square(c: Pt, r: f32) -> Vec<Pt> {
    vec![(c.0 - r, c.1 - r), (c.0 + r, c.1 - r), (c.0 + r, c.1 + r), (c.0 - r, c.1 + r)]
}

/// Кладёт многоугольник с положительной площадью, чтобы объединение nonzero не гасило перекрытия.
fn push_oriented(out: &mut Vec<Vec<Pt>>, mut poly: Vec<Pt>) {
    let n = poly.len();
    let mut area = 0.0;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        area += a.0 * b.1 - b.0 * a.1;
    }
    if area < 0.0 {
        poly.reverse();
    }
    out.push(poly);
}
