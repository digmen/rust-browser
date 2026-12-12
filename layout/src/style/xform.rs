//! `transform` со scale / rotate / matrix и `transform-origin`.
//! Чистые сдвиги (translate) раскладка применяет сама, а всё остальное — только при рисовании, как в Chrome:
//! место в потоке не меняется, меняется картинка.

use super::values::{parse_len, Ctx};
use super::Val;

/// Матрица 2×3: x' = a·x + c·y + e, y' = b·x + d·y + f.
pub type Mat = [f32; 6];

/// Сначала `b`, потом `a`.
pub fn mul(a: &Mat, b: &Mat) -> Mat {
    [
        a[0] * b[0] + a[2] * b[1],
        a[1] * b[0] + a[3] * b[1],
        a[0] * b[2] + a[2] * b[3],
        a[1] * b[2] + a[3] * b[3],
        a[0] * b[4] + a[2] * b[5] + a[4],
        a[1] * b[4] + a[3] * b[5] + a[5],
    ]
}

pub fn apply(m: &Mat, x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

/// Обратная матрица (`None`, если вырожденная).
pub fn invert(m: &Mat) -> Option<Mat> {
    let det = m[0] * m[3] - m[1] * m[2];
    if det.abs() < 1e-9 {
        return None;
    }
    let (a, b, c, d) = (m[3] / det, -m[1] / det, -m[2] / det, m[0] / det);
    Some([a, b, c, d, -(a * m[4] + c * m[5]), -(b * m[4] + d * m[5])])
}

#[derive(Clone, Debug)]
enum Op {
    Translate(Val, Val),
    Scale(f32, f32),
    Rotate(f32),
    Matrix(Mat),
}

/// Список преобразований и точка, вокруг которой они действуют.
#[derive(Clone, Debug)]
pub struct XForm {
    ops: Vec<Op>,
    origin: (Val, Val),
}

impl XForm {
    /// Матрица для коробки `w`×`h`; начало координат — левый верхний угол коробки.
    pub fn matrix(&self, w: f32, h: f32) -> Mat {
        let ox = self.origin.0.resolve(Some(w)).unwrap_or(w / 2.0);
        let oy = self.origin.1.resolve(Some(h)).unwrap_or(h / 2.0);
        let mut m = [1.0, 0.0, 0.0, 1.0, ox, oy];
        for op in &self.ops {
            let o = match op {
                Op::Translate(x, y) => {
                    [1.0, 0.0, 0.0, 1.0, x.resolve(Some(w)).unwrap_or(0.0), y.resolve(Some(h)).unwrap_or(0.0)]
                }
                Op::Scale(x, y) => [*x, 0.0, 0.0, *y, 0.0, 0.0],
                Op::Rotate(a) => [a.cos(), a.sin(), -a.sin(), a.cos(), 0.0, 0.0],
                Op::Matrix(m) => *m,
            };
            m = mul(&m, &o);
        }
        mul(&m, &[1.0, 0.0, 0.0, 1.0, -ox, -oy])
    }
}

fn angle(t: &str) -> Option<f32> {
    let t = t.trim();
    let num = |s: &str| s.trim().parse::<f32>().ok();
    if let Some(v) = t.strip_suffix("deg") {
        num(v).map(f32::to_radians)
    } else if let Some(v) = t.strip_suffix("grad") {
        num(v).map(|g| g * std::f32::consts::PI / 200.0)
    } else if let Some(v) = t.strip_suffix("rad") {
        num(v)
    } else if let Some(v) = t.strip_suffix("turn") {
        num(v).map(|x| x * std::f32::consts::TAU)
    } else if t == "0" {
        Some(0.0)
    } else {
        None
    }
}

/// Разбирает `transform` и `transform-origin`. Возвращает `Some`, только если есть что-то кроме сдвига
/// (чистый сдвиг делает раскладка) и всё записано понятными функциями.
pub fn parse(transform: &str, origin: Option<&str>, c: &Ctx) -> Option<XForm> {
    let mut ops = vec![];
    let mut non_translate = false;
    for part in transform.split(')') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (f, a) = part.split_once('(')?;
        let args: Vec<&str> = a.split(',').map(str::trim).collect();
        let pl = |t: &str| parse_len(t, c).unwrap_or(Val::Px(0.0));
        let num = |i: usize| args.get(i).and_then(|t| t.parse::<f32>().ok());
        match f.trim().to_ascii_lowercase().as_str() {
            "translate" | "translate3d" => {
                ops.push(Op::Translate(pl(args[0]), args.get(1).map_or(Val::Px(0.0), |t| pl(t))))
            }
            "translatex" => ops.push(Op::Translate(pl(args[0]), Val::Px(0.0))),
            "translatey" => ops.push(Op::Translate(Val::Px(0.0), pl(args[0]))),
            "scale" | "scale3d" => {
                let x = num(0)?;
                ops.push(Op::Scale(x, num(1).unwrap_or(x)));
                non_translate = true;
            }
            "scalex" => {
                ops.push(Op::Scale(num(0)?, 1.0));
                non_translate = true;
            }
            "scaley" => {
                ops.push(Op::Scale(1.0, num(0)?));
                non_translate = true;
            }
            "rotate" | "rotatez" => {
                ops.push(Op::Rotate(angle(args[0])?));
                non_translate = true;
            }
            "matrix" => {
                if args.len() != 6 {
                    return None;
                }
                let mut m = [0.0; 6];
                for (i, v) in m.iter_mut().enumerate() {
                    *v = num(i)?;
                }
                ops.push(Op::Matrix(m));
                non_translate = true;
            }
            _ => return None,
        }
    }
    if !non_translate {
        return None;
    }
    Some(XForm { ops, origin: parse_origin(origin, c) })
}

/// `transform-origin`: одно или два значения, слова left/right/top/bottom/center, px и %. По умолчанию — центр.
fn parse_origin(v: Option<&str>, c: &Ctx) -> (Val, Val) {
    let half = Val::Pct(50.0);
    let Some(v) = v else { return (half.clone(), half) };
    let toks: Vec<String> = v.split_whitespace().map(|t| t.to_ascii_lowercase()).collect();
    let word = |t: &str| -> Option<Val> {
        match t {
            "left" | "top" => Some(Val::Pct(0.0)),
            "right" | "bottom" => Some(Val::Pct(100.0)),
            "center" => Some(Val::Pct(50.0)),
            _ => parse_len(t, c),
        }
    };
    let vertical = |t: &str| matches!(t, "top" | "bottom");
    match toks.as_slice() {
        [a] if vertical(a) => (half.clone(), word(a).unwrap_or(half)),
        [a] => (word(a).unwrap_or(half.clone()), half),
        [a, b, ..] => {
            // «top left» — слова можно писать в любом порядке
            let (x, y) = if vertical(a) || matches!(b.as_str(), "left" | "right") { (b, a) } else { (a, b) };
            (word(x).unwrap_or(half.clone()), word(y).unwrap_or(half))
        }
        [] => (half.clone(), half),
    }
}
