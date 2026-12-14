// Приведение типов по правилам JS: число, строка, равенство.
use super::*;

pub(super) fn truthy(v: &V) -> bool { match v { V::U | V::H | V::N => false, V::B(b) => *b, V::F(f) => *f != 0.0 && !f.is_nan(), V::S(s) => !s.is_empty(), V::Big(b) => !num_traits::Zero::is_zero(&**b), _ => true } }
// число в строку по правилам JS (кратчайшие цифры, экспонента вне 1e-7..1e21)
pub(super) fn num_str(f: f64) -> String {
    if f.is_nan() { return "NaN".into(); } if f.is_infinite() { return if f > 0.0 { "Infinity".into() } else { "-Infinity".into() }; }
    if f == 0.0 { return "0".into(); }
    if f == f.trunc() && f.abs() < 1e15 { return format!("{}", f as i64); }
    let e = format!("{:e}", f.abs()); let (m, ex) = e.split_once('e').unwrap();
    let digits: String = m.chars().filter(|c| *c != '.').collect(); let k = digits.len() as i32; let n = ex.parse::<i32>().unwrap() + 1;
    let body = if k <= n && n <= 21 { format!("{}{}", digits, "0".repeat((n - k) as usize)) }
        else if 0 < n && n <= 21 { format!("{}.{}", &digits[..n as usize], &digits[n as usize..]) }
        else if -6 < n && n <= 0 { format!("0.{}{}", "0".repeat((-n) as usize), digits) }
        else { let x = n - 1; format!("{}{}e{}{}", &digits[..1], if k > 1 { format!(".{}", &digits[1..]) } else { String::new() }, if x < 0 { "-" } else { "+" }, x.abs()) };
    if f < 0.0 { format!("-{}", body) } else { body }
}
pub(super) fn push_s(out: &mut String, v: &V) {
    use std::fmt::Write;
    match v {
        V::S(s) => out.push_str(s),
        V::F(f) if *f == f.trunc() && f.abs() < 1e15 => { let _ = write!(out, "{}", *f as i64); }
        _ => out.push_str(&to_s(v)),
    }
}
pub(super) fn to_s(v: &V) -> Str {
    match v {
        V::S(s) => s.clone(), V::F(f) => num_str(*f).into(), V::U | V::H => "undefined".into(), V::N => "null".into(),
        V::B(b) => (if *b { "true" } else { "false" }).into(),
        V::A(a) => { let Ok(_g) = super::array::join_enter(a) else { return "".into() }; a.borrow().iter().map(|x| match x { V::U | V::H | V::N => "".to_string(), x => to_s(x).to_string() }).collect::<Vec<_>>().join(",").into() }
        V::Big(b) => b.to_string().into(), V::O(_) => "[object Object]".into(), V::Re(r) => format!("/{}/{}", super::regexp_proto::escape_source(&r.pat), r.flags).into(), V::Sym(_) => "Symbol()".into(), _ => "function".into(),
    }
}
pub(super) fn to_n(v: &V) -> f64 {
    match v { V::F(f) => *f, V::B(b) => if *b { 1.0 } else { 0.0 }, V::N => 0.0, V::S(s) => str_to_num(s), V::A(_) => str_to_num(&to_s(v)), V::Big(b) => big_f64(b), _ => f64::NAN }
}
pub(super) fn i32_(v: &V) -> i32 { let f = to_n(v); if !f.is_finite() { 0 } else { (f.trunc() as i64 as u64 & 0xffff_ffff) as u32 as i32 } }
// == между примитивами (объекты сюда приходят уже приведёнными)
pub(super) fn loose_eq(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::U | V::N, V::U | V::N) => true, (V::U | V::N, _) | (_, V::U | V::N) => false,
        (V::B(_), _) => loose_eq(&V::F(to_n(a)), b), (_, V::B(_)) => loose_eq(a, &V::F(to_n(b))),
        (V::F(_), V::S(_)) | (V::S(_), V::F(_)) => to_n(a) == to_n(b),
        (V::Big(_), V::F(_) | V::S(_)) | (V::F(_) | V::S(_), V::Big(_)) => big_loose_eq(a, b),
        _ => seq_eq(a, b),
    }
}
pub(super) fn seq_eq(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::U, V::U) | (V::N, V::N) => true, (V::B(x), V::B(y)) => x == y, (V::F(x), V::F(y)) => x == y,
        (V::S(x), V::S(y)) => x == y, (V::A(x), V::A(y)) => Rc::ptr_eq(x, y), (V::O(x), V::O(y)) => Rc::ptr_eq(x, y),
        (V::C(x), V::C(y)) => Rc::ptr_eq(x, y), (V::Re(x), V::Re(y)) => Rc::ptr_eq(x, y), (V::Nat(x), V::Nat(y)) => x == y, (V::Sym(x), V::Sym(y)) => x == y, (V::Big(x), V::Big(y)) => x == y, _ => false,
    }
}
pub(super) fn str_to_num(s: &str) -> f64 {
    let t = s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if t.is_empty() { return 0.0; }
    let b = t.as_bytes();
    if b.len() > 2 && b[0] == b'0' {
        let r = match b[1] | 0x20 { b'x' => 16, b'o' => 8, b'b' => 2, _ => 0 };
        if r > 0 { return t[2..].chars().try_fold(0f64, |acc, c| c.to_digit(r).map(|d| acc * r as f64 + d as f64)).unwrap_or(f64::NAN); }
    }
    match t { "Infinity" | "+Infinity" => return f64::INFINITY, "-Infinity" => return f64::NEG_INFINITY, _ => {} }
    if t.bytes().any(|c| !matches!(c, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) { return f64::NAN; }
    t.parse().unwrap_or(f64::NAN)
}
pub(super) fn radix_str(f: f64, r: u32) -> String {
    if r == 10 || !f.is_finite() { return num_str(f); }
    let neg = f < 0.0; let x = f.abs(); let mut ip = x.trunc(); let mut fp = x - ip;
    let dig = |d: u32| std::char::from_digit(d, r).unwrap();
    let mut s = Vec::new();
    if ip == 0.0 { s.push('0'); }
    while ip >= 1.0 { let d = (ip % r as f64) as u32; s.push(dig(d)); ip = (ip / r as f64).trunc(); }
    s.reverse();
    let mut out: String = s.into_iter().collect();
    if fp > 0.0 { out.push('.'); let mut n = 0; while fp > 0.0 && n < 52 { fp *= r as f64; let d = fp.trunc(); out.push(dig(d as u32)); fp -= d; n += 1; } }
    if neg { format!("-{}", out) } else { out }
}

// Латинские буквы с диакритикой: (составная, основа, метка) — для normalize и localeCompare
const ACCENTS: &str = "ÀA\u{300} ÁA\u{301} ÂA\u{302} ÃA\u{303} ÄA\u{308} ÅA\u{30A} ÇC\u{327} ÈE\u{300} ÉE\u{301} ÊE\u{302} ËE\u{308} ÌI\u{300} ÍI\u{301} ÎI\u{302} ÏI\u{308} ÑN\u{303} ÒO\u{300} ÓO\u{301} ÔO\u{302} ÕO\u{303} ÖO\u{308} ÙU\u{300} ÚU\u{301} ÛU\u{302} ÜU\u{308} ÝY\u{301} àa\u{300} áa\u{301} âa\u{302} ãa\u{303} äa\u{308} åa\u{30A} çc\u{327} èe\u{300} ée\u{301} êe\u{302} ëe\u{308} ìi\u{300} íi\u{301} îi\u{302} ïi\u{308} ñn\u{303} òo\u{300} óo\u{301} ôo\u{302} õo\u{303} öo\u{308} ùu\u{300} úu\u{301} ûu\u{302} üu\u{308} ýy\u{301} ÿy\u{308} ŠS\u{30C} šs\u{30C} ŽZ\u{30C} žz\u{30C} ČC\u{30C} čc\u{30C} ŘR\u{30C} řr\u{30C} ĚE\u{30C} ěe\u{30C} ŇN\u{30C} ňn\u{30C} ĆC\u{301} ćc\u{301} ŃN\u{301} ńn\u{301} ŚS\u{301} śs\u{301} ŹZ\u{301} źz\u{301}";
fn accent_tab() -> Vec<(char, char, char)> { ACCENTS.split(' ').map(|t| { let c: Vec<char> = t.chars().collect(); (c[0], c[1], c[2]) }).collect() }
pub(super) fn normalize_str(s: &str, form: &str) -> String {
    if s.is_ascii() { return s.to_string(); }
    let tab = accent_tab();
    if form == "NFD" || form == "NFKD" {
        let mut o = String::new();
        for c in s.chars() { match tab.iter().find(|t| t.0 == c) { Some(t) => { o.push(t.1); o.push(t.2); } None => o.push(c) } }
        o
    } else {
        let cs: Vec<char> = s.chars().collect(); let mut o = String::new(); let mut i = 0;
        while i < cs.len() {
            if i + 1 < cs.len() { if let Some(t) = tab.iter().find(|t| t.1 == cs[i] && t.2 == cs[i + 1]) { o.push(t.0); i += 2; continue; } }
            o.push(cs[i]); i += 1;
        }
        o
    }
}
// приближение к ICU-сортировке: сперва буквы без учёта регистра и акцентов, затем акценты, затем регистр (строчные раньше)
pub(super) fn locale_cmp(a: &str, b: &str) -> i32 {
    fn keys(s: &str) -> Vec<(u8, char, bool, bool)> {
        normalize_str(s, "NFD").chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(|c| c).collect::<Vec<_>>().iter().map(|&c| {
            let cls = if c.is_alphabetic() { 2 } else if c.is_numeric() { 1 } else { 0 };
            (cls, c.to_lowercase().next().unwrap_or(c), c.is_uppercase(), false)
        }).collect()
    }
    let accents = |s: &str| -> Vec<bool> { let d = normalize_str(s, "NFD"); let mut v = Vec::new(); for c in d.chars() { if ('\u{300}'..='\u{36f}').contains(&c) { if let Some(l) = v.last_mut() { *l = true; } } else { v.push(false); } } v };
    let (ka, kb) = (keys(a), keys(b));
    for (x, y) in ka.iter().zip(kb.iter()) { let c = (x.0, x.1).cmp(&(y.0, y.1)); if c != std::cmp::Ordering::Equal { return if c == std::cmp::Ordering::Less { -1 } else { 1 }; } }
    if ka.len() != kb.len() { return if ka.len() < kb.len() { -1 } else { 1 }; }
    let (aa, ab) = (accents(a), accents(b));
    for (x, y) in aa.iter().zip(ab.iter()) { if x != y { return if !*x { -1 } else { 1 }; } }
    for (x, y) in ka.iter().zip(kb.iter()) { if x.2 != y.2 { return if !x.2 { -1 } else { 1 }; } }
    0
}
// toPrecision (prec = true, p знаков всего) и toExponential (p знаков после точки; None — сколько нужно)
pub(super) fn to_prec_exp(x: f64, p: Option<usize>, prec: bool) -> String {
    if x < 0.0 { return format!("-{}", to_prec_exp(-x, p, prec)); }
    let x = if x == 0.0 { 0.0 } else { x };
    let frac = if prec { p.unwrap().saturating_sub(1) } else { p.unwrap_or(usize::MAX) };
    let r = if frac == usize::MAX { format!("{:e}", x) } else { format!("{:.*e}", frac, x) };
    let (m, e) = r.split_once('e').unwrap(); let mut e: i32 = e.parse().unwrap_or(0);
    let mut digits: String = m.chars().filter(|c| *c != '.').collect();
    // ровно посередине между двумя значениями выбирается большее (Rust округляет к чётному)
    if frac != usize::MAX && x != 0.0 && format!("{:.*e}", frac + 1, x).split_once('e').map_or(false, |(m, _)| m.ends_with('5')) {
        let r3 = format!("{:.*e}", 1100, x);
        let (m3, e3) = r3.split_once('e').unwrap(); let d3: String = m3.chars().filter(|c| *c != '.').collect();
        let n = frac + 1;
        if d3.len() > n && d3.as_bytes()[n] == b'5' && d3[n + 1..].bytes().all(|b| b == b'0') {
            let mut ds: Vec<u8> = d3.as_bytes()[..n].to_vec(); let mut e3: i32 = e3.parse().unwrap_or(0); let mut i = n;
            loop { if i == 0 { ds.insert(0, b'1'); ds.pop(); e3 += 1; break; } i -= 1; if ds[i] == b'9' { ds[i] = b'0'; } else { ds[i] += 1; break; } }
            digits = String::from_utf8(ds).unwrap(); e = e3;
        }
    }
    let sci = |digits: &str, e: i32| { let mut s = digits[..1].to_string(); if digits.len() > 1 { s.push('.'); s.push_str(&digits[1..]); } format!("{}e{}{}", s, if e < 0 { '-' } else { '+' }, e.abs()) };
    if !prec { return sci(&digits, e); }
    let p = p.unwrap() as i32;
    if e < -6 || e >= p { return sci(&digits, e); }
    if e >= 0 { let k = (e + 1) as usize; if k >= digits.len() { digits } else { format!("{}.{}", &digits[..k], &digits[k..]) } }
    else { format!("0.{}{}", "0".repeat((-e - 1) as usize), digits) }
}
pub(super) fn to_fixed(x: f64, d: usize) -> String {
    if !x.is_finite() || x.abs() >= 1e21 { return num_str(x); }
    if x == 0.0 { return format!("{:.*}", d, 0.0f64); }
    if x < 0.0 { return format!("-{}", to_fixed(-x, d)); }
    // ровно посередине между двумя значениями выбирается большее (Rust округляет к чётному); точная запись числа даёт настоящую середину
    let ex = if (x * 10f64.powi(d as i32)).fract() == 0.5 { format!("{:.*}", 1100, x) } else { String::new() };
    if let Some((ip, fp)) = ex.split_once('.') {
        if fp.len() > d && fp.as_bytes()[d] == b'5' && fp[d + 1..].bytes().all(|b| b == b'0') {
            let mut ds: Vec<u8> = ip.bytes().chain(fp.bytes().take(d)).collect(); let mut i = ds.len();
            loop { if i == 0 { ds.insert(0, b'1'); break; } i -= 1; if ds[i] == b'9' { ds[i] = b'0'; } else { ds[i] += 1; break; } }
            let s = String::from_utf8(ds).unwrap(); let k = s.len() - d;
            return if d == 0 { s } else { format!("{}.{}", &s[..k], &s[k..]) };
        }
    }
    format!("{:.*}", d, x)
}
thread_local! { pub(super) static DEFAULT_HINT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
impl VM {
    pub(super) fn to_prim(&mut self, v: &V, string: bool) -> V {
        let dflt = DEFAULT_HINT.with(|h| h.replace(false));
        match v {
            V::O(o) => {
                if let Some(p) = o.borrow().kind.prim() { if !matches!(p, V::Sym(_)) { return p.clone(); } }
                let tpk = self.ks("\u{1}Symbol.toPrimitive");
                let tp = self.get_prop(v, tpk); if self.exc.is_some() { return V::U; }
                if !matches!(tp, V::U | V::N) && !callable(&tp) { return self.throw_err(1, "Symbol.toPrimitive is not a function"); }
                if callable(&tp) {
                    let hint = if string { "string" } else if dflt { "default" } else { "number" };
                    return match self.call_fn(&tp, v.clone(), vec![V::S(hint.into())]) { None => V::U, Some(r) if !matches!(r, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) => r, _ => self.throw_err(1, "Cannot convert object to primitive value") };
                }
                let order = if string { [self.kk.tostring, self.kk.valueof] } else { [self.kk.valueof, self.kk.tostring] };
                for k in order {
                    let f = self.get_prop(v, k);
                    if self.exc.is_some() { return V::U; }
                    if callable(&f) {
                        match self.call_fn(&f, v.clone(), vec![]) { None => return V::U, Some(r) if !matches!(r, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) => return r, _ => {} }
                    }
                }
                self.throw_err(1, "Cannot convert object to primitive value")
            }
            V::C(_) => V::S(self.fn_to_string(v)),
            V::A(_) => V::S(self.to_str(v)),
            V::Re(_) => V::S(to_s(v)),
            _ => v.clone(),
        }
    }
    // строка латиницей → None, иначе её единицы UTF-16; для длинной строки ответ запоминается (одна запись)
    pub(super) fn wide_of(&mut self, st: &Str) -> Option<Rc<[u16]>> {
        if st.len() < 256 { return if st.is_ascii() { None } else { Some(st.encode_utf16().collect::<Vec<u16>>().into()) }; }
        if let Some((k, w)) = &self.scache { if Str::ptr_eq(k, st) { return w.clone(); } }
        let w: Option<Rc<[u16]>> = if st.is_ascii() { None } else { Some(st.encode_utf16().collect::<Vec<u16>>().into()) };
        self.scache = Some((st.clone(), w.clone()));
        w
    }
    pub(super) fn to_str(&mut self, v: &V) -> Str {
        match v {
            V::S(s) => s.clone(),
            V::O(_) => { let p = self.to_prim(v, true); to_s(&p) }
            V::A(a) => {
                // цикл (a[0]=a) даёт пустую строку, слишком глубокая вложенность — RangeError
                let _g = match super::array::join_enter(a) { Ok(g) => g, Err(super::array::JoinEnter::Cycle) => return "".into(), Err(super::array::JoinEnter::TooDeep) => { self.throw_err(2, "Maximum call stack size exceeded"); return "".into(); } };
                let items = a.borrow().clone(); let mut out = String::new();
                for (i, x) in items.iter().enumerate() { if i > 0 { out.push(',') } match x { V::U | V::H | V::N => {} x => { out.push_str(&self.to_str(x)); if self.exc.is_some() { break; } } } }
                out.into()
            }
            V::Sym(k) => format!("Symbol({})", self.sym_desc(*k)).into(),
            V::C(_) => self.fn_to_string(v),
            v => to_s(v),
        }
    }
    pub(super) fn num(&mut self, v: &V) -> f64 { match v { V::Sym(_) => { self.throw_err(1, "Cannot convert a Symbol value to a number"); f64::NAN } V::O(_) => { let p = self.to_prim(v, false); if matches!(p, V::Sym(_)) { return self.num(&p); } to_n(&p) } V::A(_) => { let s = self.to_str(v); str_to_num(&s) } v => to_n(v) } }
}
