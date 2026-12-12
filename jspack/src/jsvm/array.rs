// Методы Array.
use super::*;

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
    pub(super) fn flat_into(&self, xs: &[V], depth: f64, out: &mut Vec<V>) {
        for x in xs { match x { V::A(a) if depth >= 1.0 => { let inner = a.borrow().clone(); self.flat_into(&inner, depth - 1.0, out) } x => out.push(x.clone()) } }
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
            Concat => {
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
                let sep: Rc<str> = match (n, a(0)) { (Join, V::U) | (ArrToString, _) => ",".into(), (_, s) => self.to_str(&s) };
                let items = arc.borrow().clone(); let mut out = String::new();
                for (i, x) in items.iter().enumerate() {
                    if i > 0 { out.push_str(&sep) }
                    match x { V::U | V::H | V::N => {} V::S(s) => out.push_str(s), V::F(_) | V::B(_) => push_s(&mut out, x), x => { let s = self.to_str(x); if self.exc.is_some() { return Some(V::U); } out.push_str(&s) } }
                }
                V::S(out.into())
            }
            Reverse => { arc.borrow_mut().reverse(); this.clone() }
            // «копирующие» варианты (ES2023): работают над копией, исходный массив не меняется
            ToReversed => { let mut v = arc.borrow().clone(); v.reverse(); arr(v) }
            ToSorted | ToSpliced => {
                let c = arr(arc.borrow().clone());
                self.arr_native(if n == ToSorted { Sort } else { Splice }, &c, args);
                c
            }
            ArrWith => {
                let i = self.num(&a(0)); let i = if i < 0.0 { i + len as f64 } else { i };
                if !(i >= 0.0 && (i as usize) < len) { return Some(self.throw_err(2, "Invalid index : out of range")); }
                let mut v = arc.borrow().clone(); v[i as usize] = a(1); arr(v)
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
                let from = match args.get(1) { None => len as f64 - 1.0, Some(v) => { let f = to_n(v).trunc(); if f < 0.0 { len as f64 + f } else { f.min(len as f64 - 1.0) } } };
                if from < 0.0 { return Some(V::F(-1.0)); }
                V::F(arc.borrow()[..=from as usize].iter().rposition(|x| seq_eq(x, &a(0))).map_or(-1.0, |i| i as f64))
            }
            Includes => { let from = rel(args.get(1), len, 0); let t = a(0); V::B(arc.borrow().iter().skip(from).map(unh).any(|x| seq_eq(&x, &t) || matches!((x, &t), (V::F(p), V::F(q)) if p.is_nan() && q.is_nan()))) }
            At => { let i = to_n(&a(0)); let i = if i.is_nan() { 0.0 } else { i.trunc() }; let i = if i < 0.0 { i + len as f64 } else { i }; if i >= 0.0 && (i as usize) < len { arc.borrow()[i as usize].clone() } else { V::U } }
            Fill => { let (b, e) = (rel(args.get(1), len, 0), rel(args.get(2), len, len)); let v = a(0); for x in arc.borrow_mut()[b.min(e)..e].iter_mut() { *x = v.clone(); } this.clone() }
            Keys => self.mk_iter((0..len).map(|i| V::F(i as f64)).collect()),
            Values => self.mk_iter(arc.borrow().iter().map(unh).collect()),
            Entries => self.mk_iter(arc.borrow().iter().enumerate().map(|(i, x)| arr(vec![V::F(i as f64), unh(x)])).collect()),
            Flat => { let d = match a(0) { V::U => 1.0, v => to_n(&v) }; let items = arc.borrow().clone(); let mut out = Vec::new(); self.flat_into(&items, d, &mut out); arr(out) }
            ForEach | Map | Filter | ASome | Every | Find | FindIndex | FindLast | FindLastIndex | FlatMap => {
                let f = a(0); if !callable(&f) { return Some(self.throw_err(1, &format!("{} is not a function", to_s(&f)))); }
                let th = a(1); let mut out = Vec::new();
                let rev = matches!(n, FindLast | FindLastIndex);
                for j in 0..len {
                    let i = if rev { len - 1 - j } else { j };
                    let got = arc.borrow().get(i).cloned();
                    let fnd = matches!(n, Find | FindIndex | FindLast | FindLastIndex);
                    let got = match got { Some(V::H) if fnd => Some(V::U), Some(V::H) => { if n == Map { out.push(V::H); } continue } g => g };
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
                let idx: Vec<usize> = if n == Reduce { (0..len).collect() } else { (0..len).rev().collect() };
                let it = idx.into_iter();
                let mut it = it.filter(|&i| !matches!(arc.borrow().get(i), Some(V::H))).collect::<Vec<_>>().into_iter();
                let mut acc = if args.len() > 1 { a(1) } else { match it.next() { Some(i) => arc.borrow()[i].clone(), None => return Some(self.throw_err(1, "Reduce of empty array with no initial value")) } };
                for i in it {
                    let Some(x) = arc.borrow().get(i).cloned() else { continue };
                    let Some(r) = self.call_fn(&f, V::U, vec![acc, x, V::F(i as f64), this.clone()]) else { return Some(V::U) };
                    acc = r;
                }
                acc
            }
            _ => return None,
        })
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
                while if fwd { k < len } else { k >= 0.0 } {
                    let key = self.ks(&format!("{}", k as u64));
                    if self.has_prop(this, key) { let v = self.get_prop(this, key); if self.exc.is_some() { return V::U; } if seq_eq(&v, &t) { return V::F(k); } }
                    if self.exc.is_some() { return V::U; }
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
}
