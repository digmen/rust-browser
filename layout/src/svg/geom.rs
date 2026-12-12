//! Геометрия svg: матрица 2×3, разбор списков чисел и атрибута `transform`.

pub type Pt = (f32, f32);

/// Матрица `a b c d e f`: x' = a·x + c·y + e, y' = b·x + d·y + f.
#[derive(Clone, Copy)]
pub struct M(pub [f32; 6]);

impl M {
    pub const ID: M = M([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    pub fn mul(self, o: M) -> M {
        let (a, b) = (self.0, o.0);
        M([
            a[0] * b[0] + a[2] * b[1],
            a[1] * b[0] + a[3] * b[1],
            a[0] * b[2] + a[2] * b[3],
            a[1] * b[2] + a[3] * b[3],
            a[0] * b[4] + a[2] * b[5] + a[4],
            a[1] * b[4] + a[3] * b[5] + a[5],
        ])
    }
    pub fn ap(&self, p: Pt) -> Pt {
        let a = self.0;
        (a[0] * p.0 + a[2] * p.1 + a[4], a[1] * p.0 + a[3] * p.1 + a[5])
    }
}

/// Все числа строки по порядку (`viewBox`, `points`, аргументы функций transform).
pub fn nums(s: &str) -> Vec<f32> {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if !(c.is_ascii_digit() || c == b'-' || c == b'+' || c == b'.') {
            i += 1;
            continue;
        }
        let st = i;
        i += 1;
        let mut dot = c == b'.';
        let mut exp = false;
        while i < b.len() {
            let d = b[i];
            if d.is_ascii_digit() {
                i += 1;
            } else if d == b'.' && !dot && !exp {
                dot = true;
                i += 1;
            } else if (d == b'e' || d == b'E') && !exp {
                exp = true;
                i += 1;
                if i < b.len() && (b[i] == b'-' || b[i] == b'+') {
                    i += 1;
                }
            } else {
                break;
            }
        }
        if let Ok(x) = s[st..i].parse() {
            out.push(x);
        }
    }
    out
}

/// Атрибут `transform`: матрицы, сдвиг, масштаб, поворот, наклон — перемножаются слева направо.
pub fn transform(s: &str) -> M {
    let mut m = M::ID;
    for part in s.split(')') {
        let Some((name, args)) = part.split_once('(') else { continue };
        let a = nums(args);
        let g = |i: usize, d: f32| a.get(i).copied().unwrap_or(d);
        let t = match name.trim().trim_start_matches(',').trim() {
            "matrix" if a.len() >= 6 => M([a[0], a[1], a[2], a[3], a[4], a[5]]),
            "translate" => M([1.0, 0.0, 0.0, 1.0, g(0, 0.0), g(1, 0.0)]),
            "scale" => {
                let sx = g(0, 1.0);
                M([sx, 0.0, 0.0, g(1, sx), 0.0, 0.0])
            }
            "rotate" => {
                let (s, c) = g(0, 0.0).to_radians().sin_cos();
                let (cx, cy) = (g(1, 0.0), g(2, 0.0));
                M([1.0, 0.0, 0.0, 1.0, cx, cy]).mul(M([c, s, -s, c, 0.0, 0.0])).mul(M([1.0, 0.0, 0.0, 1.0, -cx, -cy]))
            }
            "skewX" => M([1.0, 0.0, g(0, 0.0).to_radians().tan(), 1.0, 0.0, 0.0]),
            "skewY" => M([1.0, g(0, 0.0).to_radians().tan(), 0.0, 1.0, 0.0, 0.0]),
            _ => M::ID,
        };
        m = m.mul(t);
    }
    m
}
