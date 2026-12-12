// BigInt произвольной точности (num-bigint): разбор, сравнения, арифметика, приведение разрядности.
use super::*;
use num_traits::{FromPrimitive, Signed, ToPrimitive, Zero};
use std::cmp::Ordering;

pub(super) type Bi = num_bigint::BigInt;
// предел размера, как у V8: 2^30 бит
const MAX_BITS: u64 = 1 << 30;
type BErr = (u32, &'static str);
const E_SIZE: BErr = (2, "Maximum BigInt size exceeded");

// строка → BigInt по правилам StringToBigInt: пробелы по краям, пустая = 0, 0x/0o/0b без знака, десятичная со знаком
pub(super) fn bi_parse(s: &str) -> Option<Bi> {
    let t = s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if t.is_empty() { return Some(Bi::zero()); }
    let (neg, body) = match t.as_bytes()[0] { b'-' => (true, &t[1..]), b'+' => (false, &t[1..]), _ => (false, t) };
    let lower = body.to_ascii_lowercase();
    let (radix, digits) = if !t.starts_with(['-', '+']) {
        if let Some(r) = lower.strip_prefix("0x") { (16, r.to_string()) } else if let Some(r) = lower.strip_prefix("0o") { (8, r.to_string()) } else if let Some(r) = lower.strip_prefix("0b") { (2, r.to_string()) } else { (10, lower.clone()) }
    } else { (10, lower.clone()) };
    if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) { return None; }
    let v = Bi::parse_bytes(digits.as_bytes(), radix)?;
    Some(if neg { -v } else { v })
}
pub(super) fn big_of(v: &V) -> Option<Bi> {
    match v {
        V::Big(b) => Some((**b).clone()), V::B(b) => Some(Bi::from(*b as u8)),
        V::F(f) if f.is_finite() && *f == f.trunc() => Bi::from_f64(*f),
        V::S(s) => bi_parse(s), _ => None,
    }
}
pub(super) fn big_f64(b: &Bi) -> f64 { b.to_f64().unwrap_or(if b.is_negative() { f64::NEG_INFINITY } else { f64::INFINITY }) }
// точное сравнение BigInt с числом
pub(super) fn cmp_bf(b: &Bi, f: f64) -> Option<Ordering> {
    if f.is_nan() { return None; }
    if f == f64::INFINITY { return Some(Ordering::Less); }
    if f == f64::NEG_INFINITY { return Some(Ordering::Greater); }
    let fl = f.floor(); let bf = Bi::from_f64(fl)?;
    Some(match b.cmp(&bf) { Ordering::Equal => if f > fl { Ordering::Less } else { Ordering::Equal }, o => o })
}
// a < b и т.п., когда хотя бы один — BigInt; None — «не сравнимы» (всё ложно)
fn big_cmp(a: &V, b: &V) -> Option<Ordering> {
    match (a, b) {
        (V::Big(x), V::Big(y)) => Some(x.cmp(y)),
        (V::Big(x), V::S(s)) => bi_parse(s).map(|y| (**x).cmp(&y)),
        (V::S(s), V::Big(y)) => bi_parse(s).map(|x| x.cmp(y)),
        (V::Big(x), o) => cmp_bf(x, to_n(o)),
        (o, V::Big(y)) => cmp_bf(y, to_n(o)).map(|c| c.reverse()),
        _ => None,
    }
}
pub(super) fn big_loose_eq(a: &V, b: &V) -> bool { big_cmp(a, b) == Some(Ordering::Equal) }

fn bits_of(x: &Bi) -> u64 { x.bits() }
fn shift(x: &Bi, y: &Bi, left: bool) -> Result<Bi, BErr> {
    // left: сдвиг влево на y (отрицательный y — вправо)
    let left = if y.is_negative() { !left } else { left };
    let n = y.abs();
    if left {
        if x.is_zero() { return Ok(Bi::zero()); }
        let n = n.to_u64().filter(|n| *n <= MAX_BITS && bits_of(x) + n <= MAX_BITS).ok_or(E_SIZE)?;
        Ok(x << (n as usize))
    } else {
        match n.to_u64() { Some(n) if n <= bits_of(x) + 1 => Ok(x >> (n as usize)), _ => Ok(if x.is_negative() { Bi::from(-1) } else { Bi::zero() }) }
    }
}
// Ok(None) — не наш случай (строки, равенство и т.п.)
pub(super) fn big_bin(op: u32, a: &V, b: &V) -> Result<Option<V>, BErr> {
    let (ab, bb) = (matches!(a, V::Big(_)), matches!(b, V::Big(_)));
    if !ab && !bb { return Ok(None); }
    match op {
        0 if matches!(a, V::S(_)) || matches!(b, V::S(_)) => return Ok(None),
        5..=8 => { return Ok(Some(V::B(match big_cmp(a, b) { None => false, Some(o) => match op { 5 => o.is_lt(), 6 => o.is_gt(), 7 => o.is_le(), _ => o.is_ge() } }))); }
        0..=4 | 41 | 13..=18 => {}
        _ => return Ok(None),
    }
    let (V::Big(x), V::Big(y)) = (a, b) else { return Err((1, "Cannot mix BigInt and other types, use explicit conversions")) };
    let (x, y): (&Bi, &Bi) = (x, y);
    let r = match op {
        0 => x + y, 1 => x - y,
        2 => { if bits_of(x) + bits_of(y) > MAX_BITS { return Err(E_SIZE); } x * y }
        3 | 4 => { if y.is_zero() { return Err((2, "Division by zero")); } if op == 3 { x / y } else { x % y } }
        41 => {
            if y.is_negative() { return Err((2, "Exponent must be non-negative")); }
            match y.to_u32() {
                Some(e) => { if !x.is_zero() && bits_of(x).saturating_mul(e as u64) > MAX_BITS { return Err(E_SIZE); } x.pow(e) }
                None => { if x.is_zero() || *x == Bi::from(1) { x.clone() } else if *x == Bi::from(-1) { if y.bit(0) { x.clone() } else { Bi::from(1) } } else { return Err(E_SIZE); } }
            }
        }
        13 => x & y, 14 => x | y, 15 => x ^ y,
        16 => shift(x, y, true)?, 17 => shift(x, y, false)?,
        _ => return Err((1, "BigInts have no unsigned right shift, use >> instead")),
    };
    Ok(Some(V::Big(Rc::new(r))))
}
// BigInt.asIntN / asUintN
pub(super) fn big_as_n(bits: f64, x: &Bi, signed: bool) -> Bi {
    let n = if bits.is_nan() { 0 } else { bits.max(0.0).min(MAX_BITS as f64) as u64 };
    if n == 0 { return Bi::zero(); }
    let one = Bi::from(1);
    let m = (&one << (n as usize)) - 1u32;
    let u = x & &m;
    if signed && u.bit(n - 1) { u - (&one << (n as usize)) } else { u }
}
pub(super) fn big_radix(x: &Bi, r: u32) -> String { x.to_str_radix(r) }
impl VM {
    // арифметика со смешением типов: бросает TypeError/RangeError, как V8
    pub(super) fn big_arith(&mut self, op: u32, a: &V, b: &V) -> Option<V> {
        match big_bin(op, a, b) { Ok(r) => r, Err((k, m)) => { self.throw_err(k as u8, m); Some(V::U) } }
    }
    pub(super) fn numx(&mut self, v: &V) -> f64 {
        if matches!(v, V::Big(_)) { self.throw_err(1, "Cannot convert a BigInt value to a number"); return f64::NAN; }
        self.num(v)
    }
}

// ---------- BigInt64Array / BigUint64Array ----------
// В типизированных массивах значения ходят как f64; у видов 9 (BigInt64) и 10 (BigUint64) это «сырые» 64 бита (f64::from_bits),
// настоящий BigInt получается только на границе: чтение элемента, итерация, запись из JS.
pub(super) fn big_from_bits(bits: u64, t: u8) -> V {
    V::Big(Rc::new(if t == 9 { Bi::from(bits as i64) } else { Bi::from(bits) }))
}
pub(super) fn big_wrap64(x: &Bi) -> u64 { (x & Bi::from(u64::MAX)).to_u64().unwrap_or(0) }
impl VM {
    // значение, которое пойдёт в ta_write для вида t
    pub(super) fn ta_conv(&mut self, t: u8, v: &V) -> f64 {
        if t < 9 { return self.num(v); }
        let v = if matches!(v, V::O(_) | V::A(_)) { let p = self.to_prim(v, false); if self.exc.is_some() { return 0.0; } p } else { v.clone() };
        let r = match &v {
            V::Big(b) => Some((**b).clone()), V::B(b) => Some(Bi::from(*b as u8)),
            V::S(s) => match bi_parse(s) { Some(b) => Some(b), None => { self.throw_err(3, &format!("Cannot convert {} to a BigInt", s)); return 0.0; } },
            _ => None,
        };
        match r { Some(b) => f64::from_bits(big_wrap64(&b)), None => { let s = to_s(&v); self.throw_err(1, &format!("Cannot convert {} to a BigInt", s)); 0.0 } }
    }
    pub(super) fn ta_big_sort(&mut self, ta: &TA) {
        let mut xs = ta.vals_v();
        xs.sort_by(|a, b| match (a, b) { (V::Big(x), V::Big(y)) => x.cmp(y), _ => Ordering::Equal });
        for (i, v) in xs.iter().enumerate() { let f = self.ta_conv(ta.t, v); ta.set(i, f); }
    }
}
