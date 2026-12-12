// Бинарные операции и BigInt.
use super::*;

#[inline(always)]
pub(super) fn binop(op: u32, a: &V, b: &V) -> V {
    if let (V::F(x), V::F(y)) = (a, b) {
        let (x, y) = (*x, *y);
        match op {
            0 => return V::F(x + y), 1 => return V::F(x - y), 2 => return V::F(x * y), 3 => return V::F(x / y),
            4 if x >= 0.0 && y > 0.0 && x < 9.0e15 && y < 9.0e15 && x == x.trunc() && y == y.trunc() => return V::F(((x as i64) % (y as i64)) as f64),
            5 => return V::B(x < y), 6 => return V::B(x > y), 7 => return V::B(x <= y), 8 => return V::B(x >= y),
            9 | 11 => return V::B(x == y), 10 | 12 => return V::B(x != y),
            _ => {}
        }
    }
    binop_slow(op, a, b)
}
pub(super) fn binop_slow(op: u32, a: &V, b: &V) -> V {
    if matches!(a, V::Big(_)) || matches!(b, V::Big(_)) { if let Some(r) = big_bin(op, a, b) { return r; } }
    match op {
        0 => match (a, b) { (V::S(_), _) | (_, V::S(_)) => { let mut s = String::with_capacity(32); push_s(&mut s, a); push_s(&mut s, b); V::S(s.into()) }, _ => V::F(to_n(a) + to_n(b)) },
        1 => V::F(to_n(a) - to_n(b)), 2 => V::F(to_n(a) * to_n(b)), 3 => V::F(to_n(a) / to_n(b)), 4 => V::F(to_n(a) % to_n(b)),
        41 => V::F(to_n(a).powf(to_n(b))),
        5..=8 => {
            let r = if let (V::S(x), V::S(y)) = (a, b) { let o = x.cmp(y); match op { 5 => o.is_lt(), 6 => o.is_gt(), 7 => o.is_le(), _ => o.is_ge() } }
                else { let (x, y) = (to_n(a), to_n(b)); match op { 5 => x < y, 6 => x > y, 7 => x <= y, _ => x >= y } };
            V::B(r)
        }
        9 => V::B(loose_eq(a, b)),
        10 => V::B(!truthy(&binop_slow(9, a, b))), 11 => V::B(seq_eq(a, b)), 12 => V::B(!seq_eq(a, b)),
        13 => V::F((i32_(a) & i32_(b)) as f64), 14 => V::F((i32_(a) | i32_(b)) as f64), 15 => V::F((i32_(a) ^ i32_(b)) as f64),
        16 => V::F(i32_(a).wrapping_shl(i32_(b) as u32 & 31) as f64), 17 => V::F((i32_(a) >> (i32_(b) as u32 & 31)) as f64),
        18 => V::F(((i32_(a) as u32) >> (i32_(b) as u32 & 31)) as f64),
        _ => V::U,
    }
}

// BigInt: 128 бит хватает для всего, что делает YouTube (64-битные поля protobuf)
pub(super) fn big_parse(s: &str) -> Option<i128> {
    let t: String = s.trim().trim_end_matches('n').chars().filter(|c| *c != '_').collect();
    let (neg, t) = if let Some(r) = t.strip_prefix('-') { (true, r.to_string()) } else { (false, t.trim_start_matches('+').to_string()) };
    let l = t.to_ascii_lowercase();
    let v = if let Some(h) = l.strip_prefix("0x") { u128::from_str_radix(h, 16).ok()? as i128 } else if let Some(o) = l.strip_prefix("0o") { i128::from_str_radix(o, 8).ok()? }
        else if let Some(b) = l.strip_prefix("0b") { i128::from_str_radix(b, 2).ok()? } else if l.is_empty() { 0 } else { l.parse::<i128>().ok()? };
    Some(if neg { v.wrapping_neg() } else { v })
}
pub(super) fn big_of(v: &V) -> Option<i128> {
    match v { V::Big(b) => Some(**b), V::B(b) => Some(*b as i128), V::F(f) if f.is_finite() && *f == f.trunc() => Some(*f as i128), V::S(s) => big_parse(s), _ => None }
}
pub(super) fn big_bin(op: u32, a: &V, b: &V) -> Option<V> {
    let big = |x: i128| V::Big(Rc::new(x));
    match op {
        0 if matches!(a, V::S(_)) || matches!(b, V::S(_)) => None,
        5..=8 => { let (x, y) = (big_of(a).map(|v| v as f64).unwrap_or_else(|| to_n(a)), big_of(b).map(|v| v as f64).unwrap_or_else(|| to_n(b)));
            if let (Some(p), Some(q)) = (big_of(a), big_of(b)) { return Some(V::B(match op { 5 => p < q, 6 => p > q, 7 => p <= q, _ => p >= q })); }
            Some(V::B(match op { 5 => x < y, 6 => x > y, 7 => x <= y, _ => x >= y })) }
        9 | 10 | 11 | 12 => None,
        _ => {
            let (x, y) = (big_of(a)?, big_of(b)?);
            Some(match op {
                0 => big(x.wrapping_add(y)), 1 => big(x.wrapping_sub(y)), 2 => big(x.wrapping_mul(y)),
                3 => big(if y == 0 { 0 } else { x.wrapping_div(y) }), 4 => big(if y == 0 { 0 } else { x.wrapping_rem(y) }),
                41 => big(x.wrapping_pow(y.clamp(0, 127) as u32)),
                13 => big(x & y), 14 => big(x | y), 15 => big(x ^ y),
                16 => big(if y >= 0 { x.wrapping_shl(y.min(127) as u32) } else { x >> (-y).min(127) as u32 }),
                17 => big(if y >= 0 { x >> y.min(127) as u32 } else { x.wrapping_shl((-y).min(127) as u32) }),
                _ => return None,
            })
        }
    }
}
pub(super) fn big_as_n(bits: f64, x: i128, signed: bool) -> i128 {
    let n = bits.max(0.0) as u32;
    if n == 0 { return 0; } if n >= 127 { return x; }
    let m = (1i128 << n) - 1; let u = x & m;
    if signed && n > 0 && (u >> (n - 1)) & 1 == 1 { u - (1i128 << n) } else { u }
}
impl VM {
    pub(super) fn bin_slow(&mut self, op: u32, a: &V, b: &V) -> V {
        if op == 0 && cat_over(a, b) { return self.throw_err(2, "Invalid string length"); }
        if op == 39 { return self.op_in(a, b); }
        if op == 40 { return self.op_instanceof(a, b); }
        // Symbol нельзя неявно привести ни к строке, ни к числу (кроме сравнений на равенство)
        if matches!(a, V::Sym(_)) || matches!(b, V::Sym(_)) {
            let to_string = op == 0 && (matches!(a, V::S(_)) || matches!(b, V::S(_)));
            if op <= 4 || op == 41 || (13..=18).contains(&op) || (5..=8).contains(&op) {
                return self.throw_err(1, if to_string { "Cannot convert a Symbol value to a string" } else { "Cannot convert a Symbol value to a number" });
            }
        }
        let obj = |v: &V| matches!(v, V::O(_) | V::C(_) | V::A(_) | V::Re(_));
        let nul = |v: &V| matches!(v, V::U | V::N);
        let conv = match op { 9 | 10 => obj(a) != obj(b) && !nul(a) && !nul(b), 11 | 12 => false, _ => obj(a) || obj(b) };
        if conv {
            let (a, b) = (a.clone(), b.clone());
            // подсказка «default»: у Date она строковая
            let dh = |v: &V| matches!(op, 0 | 9 | 10) && matches!(v, V::O(o) if matches!(o.borrow().kind, Kind::Date(_)));
            let (ha, hb) = (dh(&a), dh(&b));
            let pa = self.to_prim(&a, ha); if self.exc.is_some() { return V::U; }
            let pb = self.to_prim(&b, hb); if self.exc.is_some() { return V::U; }
            if op == 0 && cat_over(&pa, &pb) { return self.throw_err(2, "Invalid string length"); }
            return binop_slow(op, &pa, &pb);
        }
        if op == 0 && (matches!(a, V::A(_)) || matches!(b, V::A(_))) {
            let (x, y) = (self.to_str(a), self.to_str(b)); let mut s = String::with_capacity(x.len() + y.len()); s.push_str(&x); s.push_str(&y); return V::S(s.into());
        }
        binop_slow(op, a, b)
    }
}

// Приписывание строки к переменной (`s += x`) без полного копирования. Если строка принадлежит только этой переменной
// и стеку (счётчик 2) и следующая команда кладёт результат обратно в ту же переменную, строка растёт на месте
// (realloc у mimalloc чаще всего продлевает блок, не копируя): 200 тысяч приписываний перестают быть квадратичными.
const APPEND_MIN: usize = 256;
unsafe fn grow_rc_str(rc: Rc<str>, add: &str) -> Rc<str> {
    use std::alloc::Layout;
    let len = rc.len(); let newlen = len + add.len();
    let data = Rc::into_raw(rc) as *const u8 as *mut u8;
    unsafe {
        let old = Layout::from_size_align_unchecked(16 + len, 8).pad_to_align();
        let new_size = Layout::from_size_align_unchecked(16 + newlen, 8).pad_to_align().size();
        let nb = std::alloc::realloc(data.sub(16), old, new_size);
        if nb.is_null() { std::alloc::handle_alloc_error(Layout::from_size_align_unchecked(new_size, 8)); }
        let nd = nb.add(16);
        std::ptr::copy_nonoverlapping(add.as_ptr(), nd.add(len), add.len());
        Rc::from_raw(std::ptr::slice_from_raw_parts(nd as *const u8, newlen) as *const str)
    }
}
impl VM {
    // true — результат уже лежит в x, обычный путь пропускаем
    #[inline(never)]
    pub(super) fn str_append(&mut self, code: &Code, c: &Cur, x: &mut V, y: &V, slots: *mut V, env: Option<&Rc<Frame>>) -> bool {
        let V::S(xs) = &*x else { return false };
        if xs.len() < APPEND_MIN || Rc::strong_count(xs) != 2 || Rc::weak_count(xs) != 0 { return false; }
        let nxt = { let mut c2 = Cur { pos: c.pos, sp: c.sp, st: c.st }; let t2 = code.next(&mut c2); code.ins[t2 as usize] };
        let tp: *mut V = match nxt.op {
            Op::Store | Op::Tee => unsafe { slots.add(nxt.a as usize) },
            Op::StoreUp | Op::TeeUp => Self::up(env, nxt.a).0,
            Op::GSet => {
                let V::O(g) = &self.global else { return false };
                let hit = { let ob = g.borrow(); ob.props.at(nxt.a).map(|(_, v)| if let V::Acc(a) = v { Some(a.1.clone()) } else { None }) };
                match hit { Some(Some(V::Nat(Nat::GSlotSet(s, i)))) => unsafe { &mut (&mut *self.scripts[s as usize].s.get())[i as usize] as *mut V }, _ => return false }
            }
            _ => return false,
        };
        let tgt = unsafe { &mut *tp };
        match tgt { V::S(ts) if Rc::ptr_eq(ts, xs) => {} _ => return false }
        if std::ptr::eq(y, tp as *const V) { return false; }
        let num;
        let add: &str = match y { V::S(ys) => { if Rc::ptr_eq(ys, xs) { return false; } &ys[..] } V::F(f) => { num = num_str(*f); &num } _ => return false };
        if xs.len() + add.len() > MAX_STR { return false; }
        // освобождаем переменную: у строки остаётся один владелец — стек
        *tgt = V::U;
        let V::S(rc) = std::mem::replace(x, V::U) else { unreachable!() };
        *x = V::S(unsafe { grow_rc_str(rc, add) });
        true
    }
}
