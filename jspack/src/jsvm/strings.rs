// Строковые методы над единицами UTF-16 и над байтами (для латиницы).
use super::*;

pub(super) fn u16s(v: &V) -> Vec<u16> { match v { V::S(s) => s.encode_utf16().collect(), v => to_s(v).encode_utf16().collect() } }
pub(super) fn mkstr(u: &[u16]) -> V { V::S(String::from_utf16_lossy(u).into()) }
pub(super) fn find16(h: &[u16], n: &[u16], from: usize) -> Option<usize> {
    if n.is_empty() { return if from <= h.len() { Some(from) } else { None }; }
    if n.len() > h.len() { return None; }
    (from..=h.len() - n.len()).find(|&i| &h[i..i + n.len()] == n)
}
pub(super) trait Unit: Copy + Ord + Into<u32> { fn pat(v: &V) -> Vec<Self>; fn mk(s: &[Self]) -> V; fn sp() -> Self; }
impl Unit for u16 { fn pat(v: &V) -> Vec<u16> { u16s(v) } fn mk(s: &[u16]) -> V { mkstr(s) } fn sp() -> u16 { 32 } }
// u8 — только для строк латиницей (вызывающий проверил, что и строка, и аргументы ASCII)
impl Unit for u8 { fn pat(v: &V) -> Vec<u8> { match v { V::S(s) => s.as_bytes().to_vec(), v => to_s(v).as_bytes().to_vec() } } fn mk(s: &[u8]) -> V { V::S(std::str::from_utf8(s).unwrap_or("").into()) } fn sp() -> u8 { 32 } }
pub(super) fn find_u<T: PartialEq>(h: &[T], n: &[T], from: usize) -> Option<usize> {
    if n.is_empty() { return if from <= h.len() { Some(from) } else { None }; }
    if n.len() > h.len() { return None; }
    (from..=h.len() - n.len()).find(|&i| &h[i..i + n.len()] == n)
}
// Предел длины строки (как в V8: 2^29 - 24)
pub(super) const MAX_STR: usize = (1 << 29) - 24;
#[inline(always)]
pub(super) fn cat_over(x: &V, y: &V) -> bool {
    match (x, y) { (V::S(a), V::S(b)) => a.len() + b.len() > MAX_STR, (V::S(a), _) | (_, V::S(a)) => a.len() > MAX_STR - 64, _ => false }
}
// Проверка, что результат repeat/padStart/padEnd/concat не превысит предел; Some(сообщение) — бросить RangeError
pub(super) fn str_len_error(n: Nat, st: &str, args: &[V]) -> Option<String> {
    use Nat::*;
    let a0 = args.first().map_or(f64::NAN, |v| match v { V::U => f64::NAN, v => to_n(v) });
    match n {
        Repeat => {
            let k = if args.is_empty() { 0.0 } else { a0 };
            if k < 0.0 || k.is_infinite() { return Some(format!("Invalid count value: {}", num_str(k))); }
            let k = if k.is_nan() { 0.0 } else { k.trunc() };
            if !st.is_empty() && k * st.len() as f64 > MAX_STR as f64 { return Some("Invalid string length".into()); }
            None
        }
        PadStart | PadEnd => { let w = if a0.is_nan() { 0.0 } else { a0 }; if w > MAX_STR as f64 { Some("Invalid string length".into()) } else { None } }
        Concat => { let tot: usize = st.len() + args.iter().map(|x| if let V::S(s) = x { s.len() } else { 0 }).sum::<usize>(); if tot > MAX_STR { Some("Invalid string length".into()) } else { None } }
        _ => None,
    }
}
pub(super) fn str_native<T: Unit>(n: Nat, s: &[T], st: &str, args: &[V]) -> V {
    use Nat::*;
    let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
    let len = s.len();
    match n {
        IndexOf => { let from = clampi(args.get(1), len, 0); V::F(find_u(s, &T::pat(&a(0)), from).map_or(-1.0, |i| i as f64)) }
        LastIndexOf => {
            let p = T::pat(&a(0)); let from = match args.get(1).map(to_n) { Some(f) if !f.is_nan() => (f.max(0.0) as usize).min(len), _ => len };
            if p.len() > len { return V::F(-1.0); }
            V::F((0..=from.min(len - p.len())).rev().find(|&i| s[i..i + p.len()] == p[..]).map_or(-1.0, |i| i as f64))
        }
        Includes => V::B(find_u(s, &T::pat(&a(0)), clampi(args.get(1), len, 0)).is_some()),
        Slice => { let (b, e) = (rel(args.first(), len, 0), rel(args.get(1), len, len)); if b < e { T::mk(&s[b..e]) } else { V::S("".into()) } }
        Substring => {
            let c = |x: Option<&V>, d: usize| match x { None | Some(V::U) => d, Some(v) => { let f = to_n(v); if f.is_nan() || f < 0.0 { 0 } else { (f as usize).min(len) } } };
            let (x, y) = (c(args.first(), 0), c(args.get(1), len)); T::mk(&s[x.min(y)..x.max(y)])
        }
        Substr => {
            let b = rel(args.first(), len, 0);
            let l = match args.get(1) { None | Some(V::U) => len - b, Some(v) => { let f = to_n(v); if f.is_nan() || f <= 0.0 { 0 } else { (f as usize).min(len - b) } } };
            T::mk(&s[b..b + l])
        }
        ToLower => V::S(st.to_lowercase().into()), ToUpper => V::S(st.to_uppercase().into()),
        Trim => V::S(st.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}').into()),
        TrimStart => V::S(st.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}').into()),
        TrimEnd => V::S(st.trim_end_matches(|c: char| c.is_whitespace() || c == '\u{feff}').into()),
        CharAt => { let i = args.first().map_or(0.0, to_n); let i = if i.is_nan() { 0.0 } else { i.trunc() }; if i >= 0.0 && (i as usize) < len { T::mk(&s[i as usize..i as usize + 1]) } else { V::S("".into()) } }
        CharCodeAt => { let i = args.first().map_or(0.0, to_n); let i = if i.is_nan() { 0.0 } else { i.trunc() }; if i >= 0.0 && (i as usize) < len { V::F(s[i as usize].into() as f64) } else { V::F(f64::NAN) } }
        CodePointAt => {
            let i = args.first().map_or(0.0, to_n); let i = if i.is_nan() { 0.0 } else { i.trunc() };
            if i < 0.0 || i as usize >= len { return V::U; }
            let i = i as usize; let c: u32 = s[i].into();
            if (0xd800..0xdc00).contains(&c) && i + 1 < len && (0xdc00..0xe000).contains(&(s[i + 1].into())) { V::F((((c - 0xd800) << 10) + (Into::<u32>::into(s[i + 1]) - 0xdc00) + 0x10000) as f64) } else { V::F(c as f64) }
        }
        At => { let i = to_n(&a(0)); let i = if i.is_nan() { 0.0 } else { i.trunc() }; let i = if i < 0.0 { i + len as f64 } else { i }; if i >= 0.0 && (i as usize) < len { T::mk(&s[i as usize..i as usize + 1]) } else { V::U } }
        StartsWith => { let p = T::pat(&a(0)); let at = clampi(args.get(1), len, 0); V::B(s[at..].starts_with(&p)) }
        EndsWith => { let p = T::pat(&a(0)); let e = clampi(args.get(1), len, len); V::B(s[..e].ends_with(&p)) }
        PadStart | PadEnd => {
            let want = to_n(&a(0)); let want = if want.is_nan() { 0 } else { want as usize };
            let fill = match a(1) { V::U => vec![T::sp()], v => T::pat(&v) };
            if want <= len || fill.is_empty() { return T::mk(s); }
            let pad: Vec<T> = fill.iter().cycle().take(want - len).copied().collect();
            let mut out = Vec::with_capacity(want);
            if n == PadStart { out.extend(&pad); out.extend(s); } else { out.extend(s); out.extend(&pad); }
            T::mk(&out)
        }
        Repeat => { let k = to_n(&a(0)); if k < 0.0 || k.is_infinite() { return V::U; } V::S(st.repeat(if k.is_nan() { 0 } else { k as usize }).into()) }
        LocaleCompare => { let o = T::pat(&a(0)); V::F(match s.cmp(&o[..]) { std::cmp::Ordering::Less => -1.0, std::cmp::Ordering::Equal => 0.0, _ => 1.0 }) }
        Concat => { let mut out = st.to_string(); for x in args { push_s(&mut out, x); } V::S(out.into()) }
        Normalize => {
            use icu_normalizer::{ComposingNormalizerBorrowed as C, DecomposingNormalizerBorrowed as D};
            let f = match a(0) { V::U => "NFC".to_string(), v => { let mut t = String::new(); push_s(&mut t, &v); t } };
            V::S(match f.as_str() { "NFC" => C::new_nfc().normalize(st), "NFD" => D::new_nfd().normalize(st), "NFKC" => C::new_nfkc().normalize(st), "NFKD" => D::new_nfkd().normalize(st), _ => return V::U }.into_owned().into())
        }
        StrValue => V::S(st.into()),
        _ => V::U,
    }
}
