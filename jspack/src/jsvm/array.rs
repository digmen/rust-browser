// Методы Array.
use super::*;

// Защита рекурсии при превращении массива в строку (join, String(a), a + ""): в стеке лежат адреса собираемых сейчас массивов.
thread_local! { static JOIN_STACK: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) }; }
pub(super) const JOIN_MAX_DEPTH: usize = 5000;
pub(super) const FLAT_MAX_DEPTH: usize = 5000;
pub(super) struct JoinGuard;
impl Drop for JoinGuard { fn drop(&mut self) { JOIN_STACK.with(|s| { s.borrow_mut().pop(); }); } }
pub(super) enum JoinEnter { Cycle, TooDeep }
pub(super) fn join_enter(a: &Rc<RefCell<Vec<V>>>) -> Result<JoinGuard, JoinEnter> {
    let p = Rc::as_ptr(a) as usize;
    JOIN_STACK.with(|s| {
        let mut s = s.borrow_mut();
        if s.contains(&p) { return Err(JoinEnter::Cycle); }
        if s.len() >= JOIN_MAX_DEPTH { return Err(JoinEnter::TooDeep); }
        s.push(p); Ok(JoinGuard)
    })
}

impl VM {
    pub(super) fn cmpv(&mut self, f: &V, a: &V, b: &V) -> std::cmp::Ordering {
        use std::cmp::Ordering::*;
        if self.exc.is_some() { return Equal; }
        match (a, b) { (V::U, V::U) => return Equal, (V::U, _) => return Greater, (_, V::U) => return Less, _ => {} }
        if matches!(f, V::U) {
            if let (V::F(x), V::F(y)) = (a, b) { if x == y { return Equal; } }
            let (x, y) = (self.to_str(a), self.to_str(b));
            return x.encode_utf16().cmp(y.encode_utf16());
        }
        let r = self.call_fn(f, V::U, vec![a.clone(), b.clone()]).map_or(0.0, |r| self.num(&r));
        if r < 0.0 { Less } else if r > 0.0 { Greater } else { Equal }
    }
    pub(super) fn msort(&mut self, v: Vec<V>, f: &V) -> Vec<V> {
        if v.len() <= 1 { return v; }
        if v.len() <= 8 {
            let mut v = v;
            for i in 1..v.len() { let mut j = i; while j > 0 && self.cmpv(f, &v[j - 1], &v[j]) == std::cmp::Ordering::Greater { v.swap(j - 1, j); j -= 1; } }
            return v;
        }
        let mut v = v; let right = v.split_off(v.len() / 2);
        let (l, r) = (self.msort(v, f), self.msort(right, f));
        let mut out = Vec::with_capacity(l.len() + r.len());
        let (mut li, mut ri) = (l.into_iter().peekable(), r.into_iter().peekable());
        loop {
            match (li.peek(), ri.peek()) {
                (Some(x), Some(y)) => { if self.cmpv(f, x, y) == std::cmp::Ordering::Greater { out.push(ri.next().unwrap()) } else { out.push(li.next().unwrap()) } }
                (Some(_), None) => out.push(li.next().unwrap()), (None, Some(_)) => out.push(ri.next().unwrap()), (None, None) => break,
            }
        }
        out
    }
    // false — вложенность глубже FLAT_MAX_DEPTH (в том числе цикл a[0]=a при flat(Infinity)): вызывающий бросает RangeError
    pub(super) fn flat_into(&self, xs: &[V], depth: f64, out: &mut Vec<V>, lvl: usize) -> bool {
        if lvl > FLAT_MAX_DEPTH { return false; }
        for x in xs { match x { V::A(a) if depth >= 1.0 => { let inner = a.borrow().clone(); if !self.flat_into(&inner, depth - 1.0, out, lvl + 1) { return false; } } x => out.push(x.clone()) } }
        true
    }
    pub(super) fn arr_native(&mut self, n: Nat, this: &V, args: &[V]) -> Option<V> {
        use Nat::*;
        let V::A(arc) = this else { return None };
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        let len = arc.borrow().len();
        Some(match n {
            Push => { let mut v = arc.borrow_mut(); v.extend_from_slice(args); V::F(v.len() as f64) }
            Pop => arc.borrow_mut().pop().unwrap_or(V::U),
            Shift => { let mut v = arc.borrow_mut(); if v.is_empty() { V::U } else { v.remove(0) } }
            Unshift => { let mut v = arc.borrow_mut(); v.splice(0..0, args.iter().cloned()); V::F(v.len() as f64) }
            Slice => { let v = arc.borrow(); let (b, e) = (rel(args.first(), len, 0), rel(args.get(1), len, len)); arr(if b < e { v[b..e].to_vec() } else { vec![] }) }
            Splice => {
                let st = rel(args.first(), len, 0);
                let dc = match args.len() { 0 => 0, 1 => len - st, _ => { let f = self.num(&args[1]); if f.is_nan() || f < 0.0 { 0 } else { (f as usize).min(len - st) } } };
                let removed: Vec<V> = arc.borrow_mut().splice(st..st + dc, args.iter().skip(2).cloned()).collect(); arr(removed)
            }
            ACat => {
                let mut v = arc.borrow().clone();
                let cs = self.ks("\u{1}Symbol.isConcatSpreadable");
                for x in args {
                    if let V::O(_) | V::A(_) = x {
                        let f = self.get_prop(x, cs);
                        if !matches!(f, V::U) {
                            if truthy(&f) {
                                match x {
                                    V::A(y) => v.extend(y.borrow().iter().cloned()),
                                    _ => { let ln = self.get_prop(x, self.k_length); let ln = self.num(&ln); let ln = if ln.is_nan() || ln < 0.0 { 0 } else { (ln as usize).min(super::object::MAX_DENSE) };
                                        for i in 0..ln { let ik = self.ks(&i.to_string()); let e = self.get_prop(x, ik); v.push(e); } }
                                }
                            } else { v.push(x.clone()); }
                            continue;
                        }
                    }
                    match x { V::A(y) => v.extend(y.borrow().iter().cloned()), x => v.push(x.clone()) }
                }
                arr(v)
            }
            Join | ArrToString => {
                // массив, который уже собирается выше по стеку (a[0]=a), даёт пустую строку, как в Chrome; слишком глубокая вложенность — RangeError
                let _g = match join_enter(arc) { Ok(g) => g, Err(JoinEnter::Cycle) => return Some(V::S("".into())), Err(JoinEnter::TooDeep) => return Some(self.throw_err(2, "Maximum call stack size exceeded")) };
                let sep: Str = match (n, a(0)) { (Join, V::U) | (ArrToString, _) => ",".into(), (_, s) => self.to_str(&s) };
                let items = arc.borrow().clone(); let mut out = String::new();
                for (i, x) in items.iter().enumerate() {
                    if i > 0 { out.push_str(&sep) }
                    match x { V::U | V::H | V::N => {} V::S(s) => out.push_str(s), V::F(_) | V::B(_) => push_s(&mut out, x), x => { let s = self.to_str(x); if self.exc.is_some() { return Some(V::U); } out.push_str(&s) } }
                }
                V::S(out.into())
            }
            Reverse => { arc.borrow_mut().reverse(); this.clone() }
            // «копирующие» варианты (ES2023): работают над копией, исходный массив не меняется
            ToReversed => { let mut v: Vec<V> = arc.borrow().iter().map(unh).collect(); v.reverse(); arr(v) }
            ToSorted | ToSpliced => {
                let c = arr(arc.borrow().iter().map(unh).collect());
                self.arr_native(if n == ToSorted { Sort } else { Splice }, &c, args);
                c
            }
            ArrWith => {
                let i = self.num(&a(0)); let i = if i < 0.0 { i + len as f64 } else { i };
                if !(i >= 0.0 && (i as usize) < len) { return Some(self.throw_err(2, "Invalid index : out of range")); }
                let mut v: Vec<V> = arc.borrow().iter().map(unh).collect(); v[i as usize] = a(1); arr(v)
            }
            CopyWithin => {
                let t = rel(args.first(), len, 0); let s = rel(args.get(1), len, 0); let e = rel(args.get(2), len, len);
                let cnt = e.saturating_sub(s).min(len - t.min(len));
                let mut v = arc.borrow_mut(); let src: Vec<V> = v[s..s + cnt].to_vec();
                for (i, x) in src.into_iter().enumerate() { v[t + i] = x; }
                drop(v); this.clone()
            }
            Sort => {
                let f = a(0); if !matches!(f, V::U) && !callable(&f) { return Some(self.throw_err(1, "The comparison function must be either a function or undefined")); }
                let (v, hs): (Vec<V>, Vec<V>) = arc.borrow().iter().cloned().partition(|x| !matches!(x, V::H)); let mut v = self.msort(v, &f); if self.exc.is_some() { return Some(V::U); } v.extend(hs); *arc.borrow_mut() = v; this.clone()
            }
            IndexOf => { let from = rel(args.get(1), len, 0); V::F(arc.borrow().iter().skip(from).position(|x| !matches!(x, V::H) && seq_eq(x, &a(0))).map_or(-1.0, |i| (i + from) as f64)) }
            LastIndexOf => {
                if len == 0 { return Some(V::F(-1.0)); }
                let from = match args.get(1) { None => len as f64 - 1.0, Some(v) => { let f = to_n(v); let f = if f.is_nan() { 0.0 } else { f.trunc() }; if f < 0.0 { len as f64 + f } else { f.min(len as f64 - 1.0) } } };
                if from < 0.0 { return Some(V::F(-1.0)); }
                V::F(arc.borrow()[..=from as usize].iter().rposition(|x| seq_eq(x, &a(0))).map_or(-1.0, |i| i as f64))
            }
            Includes => { let from = rel(args.get(1), len, 0); let t = a(0); V::B(arc.borrow().iter().skip(from).map(unh).any(|x| seq_eq(&x, &t) || matches!((x, &t), (V::F(p), V::F(q)) if p.is_nan() && q.is_nan()))) }
            At => { let i = to_n(&a(0)); let i = if i.is_nan() { 0.0 } else { i.trunc() }; let i = if i < 0.0 { i + len as f64 } else { i }; if i >= 0.0 && (i as usize) < len { let v = arc.borrow()[i as usize].clone(); if matches!(v, V::H) { self.arr_hole(this, i as usize).unwrap_or(V::U) } else { v } } else { V::U } }
            Fill => { let (b, e) = (rel(args.get(1), len, 0), rel(args.get(2), len, len)); let v = a(0); for x in arc.borrow_mut()[b.min(e)..e].iter_mut() { *x = v.clone(); } this.clone() }
            Keys | Values | Entries => { let mode = match n { Keys => 0u8, Values => 1, _ => 2 }; new_o(&self.pr.iter, Kind::MapIter(Box::new(MapIt { src: this.clone(), pos: Rc::new(std::cell::Cell::new(0usize)), mode }))) }
            Flat => { let d = match a(0) { V::U => 1.0, v => to_n(&v) }; let items = arc.borrow().clone(); let mut out = Vec::new(); if !self.flat_into(&items, d, &mut out, 0) { return Some(self.throw_err(2, "Maximum call stack size exceeded")); } arr(out) }
            ForEach | Map | Filter | ASome | Every | Find | FindIndex | FindLast | FindLastIndex | FlatMap => {
                let f = a(0); if !callable(&f) { return Some(self.throw_err(1, &format!("{} is not a function", to_s(&f)))); }
                let th = a(1); let mut out = Vec::new();
                let rev = matches!(n, FindLast | FindLastIndex);
                for j in 0..len {
                    let i = if rev { len - 1 - j } else { j };
                    let got = arc.borrow().get(i).cloned();
                    let fnd = matches!(n, Find | FindIndex | FindLast | FindLastIndex);
                    let got = match got { Some(V::H) => match self.arr_hole(this, i) { Some(v) => Some(v), None if fnd => Some(V::U), None => { if n == Map { out.push(V::H); } continue } }, g => g };
                    let Some(x) = got.or_else(|| if matches!(n, Find | FindIndex | FindLast | FindLastIndex) { Option::Some(V::U) } else { None }) else { continue };
                    let Some(r) = self.call_fn(&f, th.clone(), vec![x.clone(), V::F(i as f64), this.clone()]) else { return Some(V::U) };
                    match n {
                        Map => out.push(r),
                        FlatMap => match r { V::A(y) => out.extend(y.borrow().iter().cloned()), r => out.push(r) },
                        Filter => if truthy(&r) { out.push(x) },
                        ASome => if truthy(&r) { return Some(V::B(true)) },
                        Every => if !truthy(&r) { return Some(V::B(false)) },
                        Find | FindLast => if truthy(&r) { return Some(x) },
                        FindIndex | FindLastIndex => if truthy(&r) { return Some(V::F(i as f64)) },
                        _ => {}
                    }
                }
                match n { Map | Filter | FlatMap => arr(out), ASome => V::B(false), Every => V::B(true), FindIndex | FindLastIndex => V::F(-1.0), _ => V::U }
            }
            Reduce | ReduceRight => {
                let f = a(0); if !callable(&f) { return Some(self.throw_err(1, "reduce callback is not a function")); }
                // элементы читаются по ходу работы: функция может менять массив
                let fwd = n == Reduce;
                let mut j = 0usize;
                let mut next = |vm: &mut VM, j: &mut usize| -> Option<(usize, V)> {
                    while *j < len {
                        let i = if fwd { *j } else { len - 1 - *j }; *j += 1;
                        let got = arc.borrow().get(i).cloned();
                        match got { Some(V::H) | None => { if let Some(v) = vm.arr_hole(this, i) { return Some((i, v)); } } Some(x) => return Some((i, x)) }
                    }
                    None
                };
                let mut acc = if args.len() > 1 { a(1) } else { match next(self, &mut j) { Some((_, x)) => x, None => return Some(self.throw_err(1, "Reduce of empty array with no initial value")) } };
                while let Some((i, x)) = next(self, &mut j) {
                    let Some(r) = self.call_fn(&f, V::U, vec![acc, x, V::F(i as f64), this.clone()]) else { return Some(V::U) };
                    acc = r;
                }
                acc
            }
            _ => return None,
        })
    }

    // дыра массива: значение берётся с Array.prototype / Object.prototype, если там есть такой индекс
    pub(super) fn arr_hole(&mut self, this: &V, i: usize) -> Option<V> {
        if !self.proto_idx() { return None; }
        let key = self.ks(&i.to_string());
        if !self.has_prop(this, key) { return None; }
        Some(self.get_prop(this, key))
    }
    // Методы перебора по правилам спецификации для любых объектов (не плотных массивов): наличие, значение и this берутся у самого объекта
    pub(super) fn arr_generic(&mut self, n: Nat, this: &V, args: &[V]) -> V {
        use Nat::*;
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        if matches!(this, V::U | V::N) { return self.throw_err(1, "Array.prototype method called on null or undefined"); }
        let kl = self.k_length; let l = self.get_prop(this, kl); if self.exc.is_some() { return V::U; }
        let l = self.num(&l); if self.exc.is_some() { return V::U; }
        let len: f64 = if l.is_nan() || l <= 0.0 { 0.0 } else { l.trunc().min(9007199254740991.0) };
        let reduce = matches!(n, Reduce | ReduceRight);
        let f = a(0);
        if !matches!(n, IndexOf | LastIndexOf) && !callable(&f) { return self.throw_err(1, &format!("{} is not a function", to_s(&f))); }
        let th = a(1);
        let mut out: Vec<V> = Vec::new();
        match n {
            IndexOf | LastIndexOf => {
                if len == 0.0 { return V::F(-1.0); }
                let fwd = n == IndexOf;
                let start: f64 = if fwd {
                    let r = if args.len() > 1 { let x = self.num(&a(1)); if x.is_nan() { 0.0 } else { x.trunc() } } else { 0.0 };
                    if r >= 0.0 { r } else { (len + r).max(0.0) }
                } else {
                    let r = if args.len() > 1 { let x = self.num(&a(1)); if x.is_nan() { 0.0 } else { x.trunc() } } else { len - 1.0 };
                    if r >= 0.0 { r.min(len - 1.0) } else { len + r }
                };
                if self.exc.is_some() { return V::U; }
                let mut k = start;
                let t = a(0);
                // длинный диапазон (больше 4e7 индексов) не перебираем до конца: после 2**20 шагов RangeError
                let mut budget: u32 = if (if fwd { len - start } else { start + 1.0 }) > 4.0e7 { 1 << 20 } else { u32::MAX };
                while if fwd { k < len } else { k >= 0.0 } {
                    let key = self.ks(&format!("{}", k as u64));
                    if self.has_prop(this, key) { let v = self.get_prop(this, key); if self.exc.is_some() { return V::U; } if seq_eq(&v, &t) { return V::F(k); } }
                    if self.exc.is_some() { return V::U; }
                    budget -= 1; if budget == 0 { return self.throw_err(2, "Invalid array length"); }
                    if fwd { k += 1.0 } else { k -= 1.0 }
                }
                return V::F(-1.0);
            }
            Reduce | ReduceRight => {
                let fwd = n == Reduce;
                let mut k: f64 = if fwd { 0.0 } else { len - 1.0 };
                let in_range = |k: f64| if fwd { k < len } else { k >= 0.0 };
                let mut acc;
                if args.len() > 1 { acc = a(1); } else {
                    let mut found = None;
                    while in_range(k) {
                        let key = self.ks(&format!("{}", k as u64));
                        let h = self.has_prop(this, key); if self.exc.is_some() { return V::U; }
                        if h { let v = self.get_prop(this, key); if self.exc.is_some() { return V::U; } found = Some(v); }
                        if fwd { k += 1.0 } else { k -= 1.0 }
                        if found.is_some() { break; }
                    }
                    match found { Some(v) => acc = v, None => return self.throw_err(1, "Reduce of empty array with no initial value") }
                }
                while in_range(k) {
                    let key = self.ks(&format!("{}", k as u64));
                    let h = self.has_prop(this, key); if self.exc.is_some() { return V::U; }
                    if h {
                        let v = self.get_prop(this, key); if self.exc.is_some() { return V::U; }
                        let Some(r) = self.call_fn(&f, V::U, vec![acc, v, V::F(k), this.clone()]) else { return V::U };
                        acc = r;
                    }
                    if fwd { k += 1.0 } else { k -= 1.0 }
                }
                return acc;
            }
            _ => {}
        }
        let _ = reduce;
        if n == Map { if len > 4.0e7 { return self.throw_err(2, "Invalid array length"); } out.resize(len as usize, V::H); }
        let mut k = 0.0;
        while k < len {
            let key = self.ks(&format!("{}", k as u64));
            let h = self.has_prop(this, key); if self.exc.is_some() { return V::U; }
            if h {
                let v = self.get_prop(this, key); if self.exc.is_some() { return V::U; }
                let Some(r) = self.call_fn(&f, th.clone(), vec![v.clone(), V::F(k), this.clone()]) else { return V::U };
                match n {
                    Map => out[k as usize] = r,
                    Filter => if truthy(&r) { out.push(v) },
                    ASome => if truthy(&r) { return V::B(true) },
                    Every => if !truthy(&r) { return V::B(false) },
                    _ => {}
                }
            }
            k += 1.0;
        }
        match n { Map | Filter => arr(out), ASome => V::B(false), Every => V::B(true), _ => V::U }
    }

    // Методы Array.prototype на любом объекте-не-массиве (array-like) по шагам спецификации: наличие, чтение, запись и удаление идут через сам объект
    fn gi(&mut self, o: &V, k: f64) -> V { self.get_elem(o, &V::F(k)) }
    fn hi(&mut self, o: &V, k: f64) -> bool { let key = self.ks(&format!("{}", k as u64)); self.has_prop(o, key) }
    fn si(&mut self, o: &V, k: f64, v: V) -> bool { self.set_elem(o, &V::F(k), v); if self.ro_fail.is_some() { let m = self.ro_fail.take().unwrap(); self.throw_err(1, &m); } self.exc.is_none() }
    fn di(&mut self, o: &V, k: f64) -> bool { let key = self.ks(&format!("{}", k as u64)); if !self.delete_key(o, key) { self.throw_err(1, &format!("Cannot delete property '{}' of {}", k as u64, to_s(o))); } self.exc.is_none() }
    fn sl(&mut self, o: &V, len: f64) -> bool { let kl = self.k_length; self.set_prop(o, kl, V::F(len)); if self.ro_fail.is_some() { let m = self.ro_fail.take().unwrap(); self.throw_err(1, &m); } self.exc.is_none() }
    fn toi(&mut self, v: &V) -> f64 { let f = self.num(v); if f.is_nan() { 0.0 } else { f.trunc() } }
    fn rel_f(&mut self, v: Option<&V>, len: f64, def: f64) -> f64 { match v { None | Some(V::U) => def, Some(v) => { let f = self.toi(v); if f < 0.0 { (len + f).max(0.0) } else { f.min(len) } } } }
    fn snap_holes(&mut self, o: &V, len: f64) -> Option<Vec<V>> {
        if len > 4.0e7 { self.throw_err(2, "Invalid array length"); return None; }
        let mut out = Vec::with_capacity(len as usize);
        for i in 0..len as u64 { if self.hi(o, i as f64) { let v = self.gi(o, i as f64); out.push(v); } else { out.push(V::H); } if self.exc.is_some() { return None; } }
        Some(out)
    }
    pub(super) fn arr_generic_mut(&mut self, n: Nat, this: &V, args: &[V]) -> V {
        use Nat::*;
        const MAXL: f64 = 9007199254740991.0;
        if matches!(this, V::U | V::N) { return self.throw_err(1, "Array.prototype method called on null or undefined"); }
        if n == Sort { let f = args.first().cloned().unwrap_or(V::U); if !matches!(f, V::U) && !callable(&f) { return self.throw_err(1, "The comparison function must be either a function or undefined"); } }
        let boxed;
        let this = if matches!(this, V::B(_) | V::F(_) | V::Sym(_) | V::Big(_) | V::S(_)) && n == Sort || matches!(this, V::B(_) | V::F(_) | V::Sym(_) | V::Big(_)) { let p = self.proto_of(this); boxed = new_o(&p, Kind::Prim(Box::new(this.clone()))); &boxed } else { this };
        let kl = self.k_length; let l = self.get_prop(this, kl); if self.exc.is_some() { return V::U; }
        let l = self.toi(&l); if self.exc.is_some() { return V::U; }
        let len = l.clamp(0.0, MAXL);
        let o = this.clone();
        macro_rules! t { ($e:expr) => { if !$e { return V::U; } } }
        match n {
            Push => {
                let c = args.len() as f64;
                if len + c > MAXL { return self.throw_err(1, "Pushing elements past 2^53-1 length"); }
                for (i, v) in args.iter().enumerate() { t!(self.si(&o, len + i as f64, v.clone())); }
                t!(self.sl(&o, len + c)); V::F(len + c)
            }
            Pop => {
                if len == 0.0 { t!(self.sl(&o, 0.0)); return V::U; }
                let v = self.gi(&o, len - 1.0); if self.exc.is_some() { return V::U; }
                t!(self.di(&o, len - 1.0)); t!(self.sl(&o, len - 1.0)); v
            }
            Shift => {
                if len == 0.0 { t!(self.sl(&o, 0.0)); return V::U; }
                let first = self.gi(&o, 0.0); if self.exc.is_some() { return V::U; }
                let mut k = 1.0;
                while k < len {
                    if self.hi(&o, k) { let v = self.gi(&o, k); if self.exc.is_some() { return V::U; } t!(self.si(&o, k - 1.0, v)); } else { if self.exc.is_some() { return V::U; } t!(self.di(&o, k - 1.0)); }
                    k += 1.0;
                }
                t!(self.di(&o, len - 1.0)); t!(self.sl(&o, len - 1.0)); first
            }
            Unshift => {
                let c = args.len() as f64;
                if c > 0.0 {
                    if len + c > MAXL { return self.throw_err(1, "Unshifting elements past 2^53-1 length"); }
                    let mut k = len;
                    while k > 0.0 {
                        if self.hi(&o, k - 1.0) { let v = self.gi(&o, k - 1.0); if self.exc.is_some() { return V::U; } t!(self.si(&o, k + c - 1.0, v)); } else { if self.exc.is_some() { return V::U; } t!(self.di(&o, k + c - 1.0)); }
                        k -= 1.0;
                    }
                    for (j, v) in args.iter().enumerate() { t!(self.si(&o, j as f64, v.clone())); }
                }
                t!(self.sl(&o, len + c)); V::F(len + c)
            }
            Splice => {
                let start = self.rel_f(args.first(), len, 0.0); if self.exc.is_some() { return V::U; }
                let ic = args.len().saturating_sub(2) as f64;
                let dc = match args.len() { 0 => 0.0, 1 => len - start, _ => { let d = self.toi(&args[1]); if self.exc.is_some() { return V::U; } d.clamp(0.0, len - start) } };
                if len + ic - dc > MAXL { return self.throw_err(1, "Invalid array length"); }
                // ArrayCreate(dc) для результата: больше 2**32-1 — RangeError до любых записей; слишком большие dc и сдвиг не перебираем плотно
                if dc > 4294967295.0 || dc > 4.0e7 || (ic != dc && len - start - dc > 4.0e7) { return self.throw_err(2, "Invalid array length"); }
                let mut removed = Vec::new();
                for k in 0..dc as u64 { let from = start + k as f64; if self.hi(&o, from) { let v = self.gi(&o, from); if self.exc.is_some() { return V::U; } removed.push(v); } else { removed.push(V::H); } if self.exc.is_some() { return V::U; } }
                let items: Vec<V> = args.iter().skip(2).cloned().collect();
                if ic < dc {
                    let mut k = start;
                    while k < len - dc {
                        let (from, to) = (k + dc, k + ic);
                        if self.hi(&o, from) { let v = self.gi(&o, from); if self.exc.is_some() { return V::U; } t!(self.si(&o, to, v)); } else { if self.exc.is_some() { return V::U; } t!(self.di(&o, to)); }
                        k += 1.0;
                    }
                    let mut k = len;
                    while k > len - dc + ic { t!(self.di(&o, k - 1.0)); k -= 1.0; }
                } else if ic > dc {
                    let mut k = len - dc;
                    while k > start {
                        let (from, to) = (k + dc - 1.0, k + ic - 1.0);
                        if self.hi(&o, from) { let v = self.gi(&o, from); if self.exc.is_some() { return V::U; } t!(self.si(&o, to, v)); } else { if self.exc.is_some() { return V::U; } t!(self.di(&o, to)); }
                        k -= 1.0;
                    }
                }
                for (i, v) in items.into_iter().enumerate() { t!(self.si(&o, start + i as f64, v)); }
                t!(self.sl(&o, len - dc + ic));
                arr(removed)
            }
            Reverse => {
                let mid = (len / 2.0).floor(); let mut lower = 0.0;
                while lower != mid {
                    let upper = len - lower - 1.0;
                    let le = self.hi(&o, lower); if self.exc.is_some() { return V::U; }
                    let lv = if le { self.gi(&o, lower) } else { V::U }; if self.exc.is_some() { return V::U; }
                    let ue = self.hi(&o, upper); if self.exc.is_some() { return V::U; }
                    let uv = if ue { self.gi(&o, upper) } else { V::U }; if self.exc.is_some() { return V::U; }
                    match (le, ue) {
                        (true, true) => { t!(self.si(&o, lower, uv)); t!(self.si(&o, upper, lv)); }
                        (false, true) => { t!(self.si(&o, lower, uv)); t!(self.di(&o, upper)); }
                        (true, false) => { t!(self.di(&o, lower)); t!(self.si(&o, upper, lv)); }
                        _ => {}
                    }
                    lower += 1.0;
                }
                o
            }
            Fill => {
                let v = args.first().cloned().unwrap_or(V::U);
                let mut k = self.rel_f(args.get(1), len, 0.0); if self.exc.is_some() { return V::U; }
                let fin = self.rel_f(args.get(2), len, len); if self.exc.is_some() { return V::U; }
                while k < fin { t!(self.si(&o, k, v.clone())); k += 1.0; }
                o
            }
            CopyWithin => {
                let mut to = self.rel_f(args.first(), len, 0.0); if self.exc.is_some() { return V::U; }
                let mut from = self.rel_f(args.get(1), len, 0.0); if self.exc.is_some() { return V::U; }
                let fin = self.rel_f(args.get(2), len, len); if self.exc.is_some() { return V::U; }
                let mut count = (fin - from).min(len - to);
                let dir = if from < to && to < from + count { from += count - 1.0; to += count - 1.0; -1.0 } else { 1.0 };
                while count > 0.0 {
                    if self.hi(&o, from) { let v = self.gi(&o, from); if self.exc.is_some() { return V::U; } t!(self.si(&o, to, v)); } else { if self.exc.is_some() { return V::U; } t!(self.di(&o, to)); }
                    from += dir; to += dir; count -= 1.0;
                }
                o
            }
            FindLast | FindLastIndex => {
                let f = args.first().cloned().unwrap_or(V::U);
                if !callable(&f) { return self.throw_err(1, &format!("{} is not a function", to_s(&f))); }
                let th = args.get(1).cloned().unwrap_or(V::U);
                let mut k = len - 1.0;
                while k >= 0.0 {
                    let v = self.gi(&o, k); if self.exc.is_some() { return V::U; }
                    let Some(r) = self.call_fn(&f, th.clone(), vec![v.clone(), V::F(k), o.clone()]) else { return V::U };
                    if truthy(&r) { return if n == FindLast { v } else { V::F(k) }; }
                    k -= 1.0;
                }
                if n == FindLast { V::U } else { V::F(-1.0) }
            }
            Sort => {
                let f = args.first().cloned().unwrap_or(V::U);
                if !matches!(f, V::U) && !callable(&f) { return self.throw_err(1, "The comparison function must be either a function or undefined"); }
                let Some(sn) = self.snap_holes(&o, len) else { return V::U };
                let vals: Vec<V> = sn.iter().filter(|x| !matches!(x, V::H)).cloned().collect();
                let cnt = vals.len();
                let sorted = self.msort(vals, &f); if self.exc.is_some() { return V::U; }
                for (i, v) in sorted.into_iter().enumerate() { t!(self.si(&o, i as f64, v)); }
                let mut k = cnt as f64;
                while k < len { if self.hi(&o, k) { t!(self.di(&o, k)); } k += 1.0; }
                o
            }
            Flat | FlatMap | ToSorted | ToReversed | ToSpliced | ArrWith | ArrToString => {
                if n == ArrToString {
                    let kj = self.ks("join"); let j = self.get_prop(&o, kj); if self.exc.is_some() { return V::U; }
                    if callable(&j) { return self.call_fn(&j, o.clone(), vec![]).unwrap_or(V::U); }
                    let ot = self.pr.object.clone(); let kts = self.ks("toString"); let f = self.get_prop(&ot, kts);
                    return self.call_fn(&f, o.clone(), vec![]).unwrap_or(V::U);
                }
                if matches!(n, Flat | FlatMap) {
                    if n == FlatMap && !callable(args.first().unwrap_or(&V::U)) { return self.throw_err(1, "flatMap mapper function is not callable"); }
                    let Some(sn) = self.snap_holes(&o, len) else { return V::U };
                    return self.arr_native(n, &arr(sn), args).unwrap_or(V::U);
                }
                let mut sn = Vec::new();
                if len > 4.0e7 { return self.throw_err(2, "Invalid array length"); }
                if n == ToSorted { let f = args.first().cloned().unwrap_or(V::U); if !matches!(f, V::U) && !callable(&f) { return self.throw_err(1, "The comparison function must be either a function or undefined"); } }
                for i in 0..len as u64 { let v = self.gi(&o, i as f64); if self.exc.is_some() { return V::U; } sn.push(v); }
                self.arr_native(n, &arr(sn), args).unwrap_or(V::U)
            }
            _ => V::U,
        }
    }

    // Slice и Includes на array-like с length больше 4e7 (до 2**53-1): по спецификации, без плотной копии. len уже прочитан один раз.
    pub(super) fn arr_huge(&mut self, n: Nat, this: &V, args: &[V], len: f64) -> V {
        use Nat::*;
        match n {
            Slice => {
                let k0 = self.rel_f(args.first(), len, 0.0); if self.exc.is_some() { return V::U; }
                let fin = self.rel_f(args.get(1), len, len); if self.exc.is_some() { return V::U; }
                let count = (fin - k0).max(0.0);
                let sp = match self.species_create(this, count) { Ok(x) => x, Err(()) => return V::U };
                // ArrayCreate(count): больше 2**32-1 — RangeError; плотный результат больше 2**22 элементов тоже не строим
                if (sp.is_none() && count > 4294967295.0) || count > 4194304.0 { return self.throw_err(2, "Invalid array length"); }
                let mut res = Vec::new(); let mut k = k0;
                while k < fin {
                    let key = self.ks(&format!("{}", k as u64));
                    let h = self.has_prop(this, key); if self.exc.is_some() { return V::U; }
                    if h { let v = self.get_prop(this, key); if self.exc.is_some() { return V::U; } res.push(v); } else { res.push(V::H); }
                    k += 1.0;
                }
                match sp { Some(c) => self.species_fill(&c, &res, true), None => arr(res) }
            }
            Includes => {
                let t = args.first().cloned().unwrap_or(V::U);
                let nn = match args.get(1) { None => 0.0, Some(v) => { let x = self.toi(v); if self.exc.is_some() { return V::U; } x } };
                let mut k = if nn >= 0.0 { nn } else { (len + nn).max(0.0) };
                let mut budget: u32 = 1 << 20;
                while k < len {
                    let v = self.gi(this, k); if self.exc.is_some() { return V::U; }
                    if seq_eq(&v, &t) || matches!((&v, &t), (V::F(p), V::F(q)) if p.is_nan() && q.is_nan()) { return V::B(true); }
                    budget -= 1; if budget == 0 { return self.throw_err(2, "Invalid array length"); }
                    k += 1.0;
                }
                V::B(false)
            }
            _ => V::U,
        }
    }

    // CreateDataPropertyOrThrow
    pub(super) fn create_data(&mut self, o: &V, k: u32, v: V) -> bool {
        let d = new_o(&self.pr.object, Kind::Plain);
        for (kk, vv) in [(self.kk.value, v), (self.kk.writable, V::B(true)), (self.kk.enumerable, V::B(true)), (self.kk.configurable, V::B(true))] { self.define_own(&d, kk, vv, false); }
        self.define_by_desc(o, k, &d); self.exc.is_none()
    }
    // ArraySpeciesCreate для массива this: None — обычный массив, Some(объект) — результат Construct(C, [len])
    // IsArray со сквозным разбором прокси; None — отозванный прокси (брошен TypeError)
    pub(super) fn is_array_v(&mut self, v: &V) -> Option<bool> {
        let mut cur = v.clone();
        for _ in 0..64 {
            let nx = match &cur { V::O(o) => match &o.borrow().kind { Kind::Proxy(p) => Some((p.0.clone(), matches!(p.1, V::N))), _ => None }, _ => None };
            match nx { Some((t, rev)) => { if rev { self.throw_err(1, "Cannot perform 'IsArray' on a proxy that has been revoked"); return None; } cur = t } None => break }
        }
        Some(matches!(cur, V::A(_)))
    }
    // Array.prototype.concat по спецификации: любой this, Symbol.isConcatSpreadable, прокси, array-like, species
    pub(super) fn concat_generic(&mut self, this: &V, args: &[V]) -> V {
        const MAXL: f64 = 9007199254740991.0;
        if matches!(this, V::U | V::N) { return self.throw_err(1, "Array.prototype.concat called on null or undefined"); }
        let o = if matches!(this, V::O(_) | V::A(_) | V::C(_) | V::Nat(_) | V::Re(_)) { this.clone() } else { let p = self.proto_of(this); new_o(&p, Kind::Prim(Box::new(this.clone()))) };
        let sp = match self.species_create(&o, 0.0) { Ok(x) => x, Err(()) => return V::U };
        let cs = self.ks("\u{1}Symbol.isConcatSpreadable"); let kl = self.k_length;
        let mut res: Vec<V> = Vec::new(); let mut n = 0.0f64;
        let items: Vec<V> = std::iter::once(o.clone()).chain(args.iter().cloned()).collect();
        for e in items {
            let mut spread = false;
            if matches!(e, V::O(_) | V::A(_) | V::C(_) | V::Nat(_) | V::Re(_)) {
                let f = self.get_prop(&e, cs); if self.exc.is_some() { return V::U; }
                spread = if matches!(f, V::U) { match self.is_array_v(&e) { Some(b) => b, None => return V::U } } else { truthy(&f) };
            }
            if spread {
                let l = self.get_prop(&e, kl); if self.exc.is_some() { return V::U; }
                let l = self.toi(&l); if self.exc.is_some() { return V::U; }
                let len = l.clamp(0.0, MAXL);
                if n + len > MAXL { return self.throw_err(1, "Invalid array length"); }
                let mut k = 0.0;
                while k < len {
                    let key = self.ks(&format!("{}", k as u64));
                    if self.has_prop(&e, key) {
                        let v = self.get_prop(&e, key); if self.exc.is_some() { return V::U; }
                        if let Some(c) = &sp { let ck = self.ks(&format!("{}", (n + k) as u64)); if !self.create_data(c, ck, v) { return V::U; } }
                        else { let at = (n + k) as usize; if at >= super::object::MAX_DENSE { return self.throw_err(2, "Invalid array length"); } while res.len() < at { res.push(V::H); } res.push(v); }
                    }
                    if self.exc.is_some() { return V::U; }
                    k += 1.0;
                }
                n += len;
            } else {
                if n >= MAXL { return self.throw_err(1, "Invalid array length"); }
                if let Some(c) = &sp { let ck = self.ks(&format!("{}", n as u64)); if !self.create_data(c, ck, e) { return V::U; } }
                else { let at = n as usize; if at >= super::object::MAX_DENSE { return self.throw_err(2, "Invalid array length"); } while res.len() < at { res.push(V::H); } res.push(e); }
                n += 1.0;
            }
        }
        match sp {
            Some(c) => { self.set_prop(&c, kl, V::F(n)); if self.ro_fail.is_some() { let m = self.ro_fail.take().unwrap(); return self.throw_err(1, &m); } if self.exc.is_some() { return V::U; } c }
            None => { if n > super::object::MAX_DENSE as f64 { return self.throw_err(2, "Invalid array length"); } while (res.len() as f64) < n { res.push(V::H); } arr(res) }
        }
    }
    pub(super) fn species_create(&mut self, this: &V, len: f64) -> Result<Option<V>, ()> {
        match self.is_array_v(this) { None => return Err(()), Some(false) => return Ok(None), _ => {} }
        let kc = self.kk.constructor;
        let mut c = self.get_prop(this, kc); if self.exc.is_some() { return Err(()); }
        let is_arr = |c: &V| matches!(c, V::O(o) if matches!(o.borrow().kind, Kind::Fn(Nat::ArrayCtor)));
        if is_arr(&c) { return Ok(None); }
        if matches!(c, V::O(_) | V::C(_) | V::Nat(_)) {
            let sp = self.ks("\u{1}Symbol.species"); c = self.get_prop(&c, sp); if self.exc.is_some() { return Err(()); }
            if matches!(c, V::N) { c = V::U; }
        }
        if matches!(c, V::U) || is_arr(&c) { return Ok(None); }
        if !self.is_ctor(&c) { self.throw_err(1, "object.constructor[Symbol.species] is not a constructor"); return Err(()); }
        let r = self.construct_with(c.clone(), vec![V::F(len)], c);
        if self.exc.is_some() { return Err(()); }
        Ok(Some(r))
    }
    // Заполнить результат species-конструктора готовым вектором (дыры пропускаются); set_len — записать length в конце
    pub(super) fn species_fill(&mut self, a: &V, res: &[V], set_len: bool) -> V {
        for (i, v) in res.iter().enumerate() {
            if matches!(v, V::H) { continue; }
            let k = self.ks(&format!("{}", i)); if !self.create_data(a, k, v.clone()) { return V::U; }
        }
        if set_len { let kl = self.k_length; self.set_prop(a, kl, V::F(res.len() as f64)); if self.ro_fail.is_some() { let m = self.ro_fail.take().unwrap(); return self.throw_err(1, &m); } if self.exc.is_some() { return V::U; } }
        a.clone()
    }
}
