//! `linear-gradient()` и `radial-gradient()`: направление или форма, положение и цветовые остановки. Конические не разбираются.

use super::values::{parse_color, parse_len, Ctx};
use super::Val;

/// Куда направлен градиент.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dir {
    /// угол в градусах: 0 — вверх, 90 — вправо, по часовой стрелке
    Angle(f32),
    /// `to right`, `to bottom left`…: по каждой оси −1, 0 или 1 (вправо и вниз — плюс)
    To(i8, i8),
}

/// Положение остановки на линии градиента.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    Auto,
    Pct(f32),
    Px(f32),
}

/// Размер радиального градиента: ключевое слово или явные радиусы (px; для круга оба равны).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RSize {
    ClosestSide,
    FarthestSide,
    ClosestCorner,
    FarthestCorner,
    Len(f32, f32),
}

/// Радиальный градиент: круг или эллипс, размер и центр `(доля, сдвиг px)` по x и y.
#[derive(Clone, Debug, PartialEq)]
pub struct Radial {
    pub circle: bool,
    pub size: RSize,
    pub at: [(f32, f32); 2],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gradient {
    pub dir: Dir,
    pub stops: Vec<(At, [u8; 4])>,
    /// `Some` — радиальный градиент; тогда `dir` не используется
    pub radial: Option<Radial>,
}

impl Gradient {
    /// Единичный вектор линии градиента для коробки `w`×`h` (y вниз).
    pub fn direction(&self, w: f32, h: f32) -> (f32, f32) {
        match self.dir {
            Dir::Angle(a) => {
                let r = a.to_radians();
                (r.sin(), -r.cos())
            }
            // угол «к углу»: линия перпендикулярна диагонали, не проходящей через этот угол
            Dir::To(sx, sy) if sx != 0 && sy != 0 => {
                let (dx, dy) = (sx as f32 * h, sy as f32 * w);
                let n = (dx * dx + dy * dy).sqrt().max(1e-6);
                (dx / n, dy / n)
            }
            Dir::To(sx, sy) => (sx as f32, sy as f32),
        }
    }

    /// Остановки в пикселях вдоль линии длиной `len`: пропущенные положения разнесены поровну, порядок не убывает.
    pub fn resolve(&self, len: f32) -> Vec<(f32, [u8; 4])> {
        let n = self.stops.len();
        let mut pos: Vec<Option<f32>> = self
            .stops
            .iter()
            .map(|(a, _)| match *a {
                At::Auto => None,
                At::Pct(p) => Some(p / 100.0 * len),
                At::Px(p) => Some(p),
            })
            .collect();
        if pos[0].is_none() {
            pos[0] = Some(0.0);
        }
        if pos[n - 1].is_none() {
            pos[n - 1] = Some(len.max(pos[0].unwrap()));
        }
        let mut i = 0;
        while i < n {
            if pos[i].is_some() {
                i += 1;
                continue;
            }
            let from = i - 1;
            let mut to = i;
            while pos[to].is_none() {
                to += 1;
            }
            let (a, b) = (pos[from].unwrap(), pos[to].unwrap());
            for k in from + 1..to {
                pos[k] = Some(a + (b - a) * (k - from) as f32 / (to - from) as f32);
            }
            i = to;
        }
        let mut last = f32::MIN;
        self.stops
            .iter()
            .zip(pos)
            .map(|((_, c), p)| {
                last = last.max(p.unwrap());
                (last, *c)
            })
            .collect()
    }
}

fn direction(part: &str) -> Option<Dir> {
    if let Some(a) = super::values::angle_deg(part) {
        return Some(Dir::Angle(a));
    }
    let lower = part.trim().to_ascii_lowercase();
    let rest = lower.strip_prefix("to ")?;
    let (mut sx, mut sy) = (0i8, 0i8);
    for w in rest.split_ascii_whitespace() {
        match w {
            "left" => sx = -1,
            "right" => sx = 1,
            "top" => sy = -1,
            "bottom" => sy = 1,
            _ => return None,
        }
    }
    Some(Dir::To(sx, sy))
}

/// Положение по одной оси: ключевое слово, % или px. Возвращает (доля, сдвиг px).
fn pos_axis(t: &str, c: &Ctx) -> Option<(f32, f32)> {
    Some(match t {
        "left" | "top" => (0.0, 0.0),
        "center" => (0.5, 0.0),
        "right" | "bottom" => (1.0, 0.0),
        _ => match t.strip_suffix('%') {
            Some(p) => (p.parse::<f32>().ok()? / 100.0, 0.0),
            None => match parse_len(t, c)? {
                Val::Px(x) => (0.0, x),
                _ => return None,
            },
        },
    })
}

/// Первая часть `radial-gradient(...)`, если это форма, размер и `at` (а не цвет). Иначе `None`.
fn radial_head(p: &str, c: &Ctx) -> Option<Radial> {
    let toks: Vec<String> = p.split_ascii_whitespace().map(|t| t.to_ascii_lowercase()).collect();
    if toks.is_empty() {
        return None;
    }
    let mut circle: Option<bool> = None;
    let mut size: Vec<String> = vec![];
    let mut at: Option<Vec<String>> = None;
    for t in toks {
        if let Some(a) = at.as_mut() {
            a.push(t);
            continue;
        }
        match t.as_str() {
            "circle" => circle = Some(true),
            "ellipse" => circle = Some(false),
            "at" => at = Some(vec![]),
            "closest-side" | "farthest-side" | "closest-corner" | "farthest-corner" => size.push(t.clone()),
            _ => {
                if parse_len(&t, c).is_none() {
                    return None;
                }
                size.push(t.clone());
            }
        }
    }
    let size = match size.as_slice() {
        [] => RSize::FarthestCorner,
        [k] if k == "closest-side" => RSize::ClosestSide,
        [k] if k == "farthest-side" => RSize::FarthestSide,
        [k] if k == "closest-corner" => RSize::ClosestCorner,
        [k] if k == "farthest-corner" => RSize::FarthestCorner,
        [a] => match parse_len(a, c)? {
            Val::Px(x) => {
                circle.get_or_insert(true);
                RSize::Len(x, x)
            }
            _ => return None,
        },
        [a, b] => match (parse_len(a, c)?, parse_len(b, c)?) {
            (Val::Px(x), Val::Px(y)) => RSize::Len(x, y),
            _ => return None,
        },
        _ => return None,
    };
    let center = match at.as_deref() {
        None => [(0.5, 0.0), (0.5, 0.0)],
        Some([x]) => {
            let x = pos_axis(x, c)?;
            [x, (0.5, 0.0)]
        }
        Some([x, y]) => [pos_axis(x, c)?, pos_axis(y, c)?],
        _ => return None,
    };
    Some(Radial { circle: circle.unwrap_or(false), size, at: center })
}

/// Первый `linear-gradient(...)` или `radial-gradient(...)` из значения `background-image` (или `background`).
/// `cur` — цвет текста для `currentcolor`.
pub fn parse(v: &str, c: &Ctx, cur: [u8; 4]) -> Option<Gradient> {
    let low = v.to_ascii_lowercase();
    let lin = low.find("linear-gradient(");
    let rad = low.find("radial-gradient(");
    let (at, radial) = match (lin, rad) {
        (Some(a), Some(b)) if b < a => (b, true),
        (Some(a), _) => (a, false),
        (None, Some(b)) => (b, true),
        (None, None) => return None,
    };
    if low[..at].ends_with("repeating-") {
        return None;
    }
    let open = at + if radial { "radial-gradient".len() } else { "linear-gradient".len() };
    let mut depth = 0;
    let mut end = None;
    for (i, ch) in v[open..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(open + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let inner = &v[open + 1..end?];
    let mut parts = crate::css::split_top(inner, b',');
    let (dir, radial_info) = if radial {
        let info = match parts.first().and_then(|p| radial_head(p, c)) {
            Some(r) => {
                parts.remove(0);
                r
            }
            None => Radial { circle: false, size: RSize::FarthestCorner, at: [(0.5, 0.0), (0.5, 0.0)] },
        };
        (Dir::Angle(180.0), Some(info))
    } else {
        let dir = match parts.first().and_then(|p| direction(p)) {
            Some(d) => {
                parts.remove(0);
                d
            }
            None => Dir::Angle(180.0),
        };
        (dir, None)
    };
    let mut stops = vec![];
    for part in parts {
        let toks: Vec<&str> = crate::css::split_top(part.trim(), b' ').into_iter().filter(|t| !t.is_empty()).collect();
        let Some(col) = toks.first().and_then(|t| parse_color(t, cur)) else { continue };
        let places: Vec<At> = toks[1..]
            .iter()
            .filter_map(|t| match t.strip_suffix('%') {
                Some(p) => p.parse().ok().map(At::Pct),
                None => match parse_len(t, c) {
                    Some(Val::Px(x)) => Some(At::Px(x)),
                    _ => None,
                },
            })
            .collect();
        if places.is_empty() {
            stops.push((At::Auto, col));
        }
        for p in places.into_iter().take(2) {
            stops.push((p, col));
        }
    }
    (stops.len() >= 2).then_some(Gradient { dir, stops, radial: radial_info })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> Ctx {
        Ctx { fs: 16.0, rem: 16.0, vw: 800.0, vh: 600.0 }
    }

    #[test]
    fn directions_and_stops() {
        let g = parse("linear-gradient(to right, #f00, #00f 50%, rgb(0, 255, 0))", &ctx(), [0, 0, 0, 255]).unwrap();
        assert_eq!(g.dir, Dir::To(1, 0));
        let s = g.resolve(200.0);
        assert_eq!(s.iter().map(|x| x.0).collect::<Vec<_>>(), vec![0.0, 100.0, 200.0]);
        assert_eq!(s[2].1, [0, 255, 0, 255]);
    }

    #[test]
    fn default_direction_is_down() {
        let g = parse("linear-gradient(#fff, #000)", &ctx(), [0; 4]).unwrap();
        assert_eq!(g.dir, Dir::Angle(180.0));
    }

    #[test]
    fn auto_stops_are_spread_evenly() {
        let g = parse("linear-gradient(90deg, red 10px, blue, blue, green 70px)", &ctx(), [0; 4]).unwrap();
        let s: Vec<f32> = g.resolve(100.0).iter().map(|x| x.0).collect();
        assert_eq!(s, vec![10.0, 30.0, 50.0, 70.0]);
    }
}
