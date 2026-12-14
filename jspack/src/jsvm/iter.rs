// Итерация: for-of, spread, Array.from.
use super::*;

// Открытый ленивый перебор: нужен, чтобы вызвать return() итератора при break / return / throw
pub(super) struct OpenIt { pub(super) v: V, pub(super) tok: u64, pub(super) h: usize }
fn same_it(a: &V, b: &V) -> bool { match (a, b) { (V::A(x), V::A(y)) => Rc::ptr_eq(x, y), (V::O(x), V::O(y)) => Rc::ptr_eq(x, y), _ => false } }

impl VM {
    pub(super) fn mk_iter(&self, xs: Vec<V>) -> V { new_o(&self.pr.iter, Kind::Iter(Box::new(IterSt { xs, i: 0 }))) }
    // t: 0 Array, 1 String, 2 Map, 3 Set, 4 RegExp String — разный toStringTag
    pub(super) fn mk_iter_t(&self, xs: Vec<V>, t: usize) -> V { new_o(&self.itp[t], Kind::Iter(Box::new(IterSt { xs, i: 0 }))) }
    // шаг живого итератора Map/Set: Some(значение) или None в конце (после конца итератор остаётся завершённым)
    pub(super) fn map_iter_step(&mut self, it: &Rc<RefCell<Obj>>) -> Option<V> {
        let (src, pos, mode) = match &it.borrow().kind { Kind::MapIter(b) => (b.src.clone(), b.pos.clone(), b.mode), _ => return None };
        let i0 = pos.get(); if i0 == usize::MAX { return None; }
        if let V::A(a) = &src {
            let len = a.borrow().len(); if i0 >= len { pos.set(usize::MAX); return None; }
            pos.set(i0 + 1);
            let x = a.borrow()[i0].clone();
            let x = match x { V::H => self.arr_hole(&src, i0).unwrap_or(V::U), V::Acc(g) => self.call_getter(g.0.clone(), &src), x => x };
            return Some(match mode { 0 => V::F(i0 as f64), 1 => x, _ => arr(vec![V::F(i0 as f64), x]) });
        }
        let V::O(so) = &src else { return None };
        let sb = so.borrow();
        let (d, set) = match &sb.kind { Kind::Map(d) => (d, false), Kind::Set(d) => (d, true), _ => return None };
        let mut i = i0;
        while i < d.ents.len() {
            if let Some((k, v)) = &d.ents[i] {
                pos.set(i + 1);
                let k = k.clone(); let v = v.clone(); drop(sb);
                return Some(match (mode, set) { (0, _) | (1, true) => k, (1, false) => v, (_, true) => arr(vec![k.clone(), k]), _ => arr(vec![k, v]) });
            }
            i += 1;
        }
        pos.set(usize::MAX); None
    }
    // остаток живого итератора разом (spread, Array.from, new Set(it))
    pub(super) fn map_iter_rest(&mut self, it: &Rc<RefCell<Obj>>) -> Vec<V> {
        let mut out = Vec::new(); while let Some(v) = self.map_iter_step(it) { out.push(v); } out
    }
    // можно ли держать значение слабой ссылкой (ключ WeakMap, значение WeakSet): объект или незарегистрированный символ
    pub(super) fn can_weak(&self, v: &V) -> bool {
        matches!(v, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) || matches!(v, V::Sym(k) if !self.keys[*k as usize].starts_with("\u{1}for:"))
    }
    // по шагам обойти итерируемое: f вызывается на каждом значении; false — исключение (итератор при этом закрыт)
    pub(super) fn each_lazy(&mut self, src: &V, f: &mut dyn FnMut(&mut VM, V) -> bool) -> bool {
        let r = match self.iter_open(src) {
            None => return false,
            Some(None) => { self.throw_err(1, &format!("{} is not iterable", to_s(src))); return false }
            Some(Some(r)) => r,
        };
        match &r {
            V::It(c) => loop {
                let v = { let mut b = c.borrow_mut(); if b.1 < b.0.len() { b.1 += 1; Some(b.0[b.1 - 1].clone()) } else { None } };
                match v { Some(v) => { if !f(self, v) { return false } } None => break }
            },
            V::A(rec) => loop {
                match self.iter_step(rec) {
                    Ok(Some(v)) => { if !f(self, v) { let saved = self.exc.take(); let _ = self.iter_close_one(&r); self.exc = saved; return false } }
                    Ok(None) => break,
                    Err(e) => { self.exc = Some(e); return false }
                }
            },
            g => loop {
                match self.gen_resume(g, GIn::Next(V::U)) {
                    Ok(GStep::Yielded(v)) => { if !f(self, v) { let saved = self.exc.take(); let _ = self.iter_close_one(g); self.exc = saved; return false } }
                    Ok(GStep::Done(_)) => break,
                    Err(e) => { self.exc = Some(e); return false }
                }
            },
        }
        true
    }
    pub(super) fn iter_result(&self, v: V, done: bool) -> V {
        V::O(Rc::new(RefCell::new(Obj { props: Props::from_vec(vec![(self.kk.value, v), (self.kk.done, V::B(done))]), proto: self.pr.object.clone(), kind: Kind::Plain, hidden: Hidden::new() })))
    }
    // всё, что отдаёт перебор for-of / Array.from / spread
    // Array.prototype[Symbol.iterator] не подменён: массивы можно обходить напрямую
    pub(super) fn arr_iter_ok(&mut self) -> bool {
        let ap = self.pr.array.clone(); let k = self.kk.iter;
        matches!(self.get_prop(&ap, k), V::Nat(Nat::Values))
    }
    pub(super) fn iterate(&mut self, v: &V) -> Option<Vec<V>> {
        match v {
            V::A(a) if self.arr_iter_ok() => { if self.guard_arrs != 0 && self.arr_special(a) { let a = a.clone(); return Some(self.arr_values(&a)); } if self.proto_idx() && a.borrow().iter().any(|x| matches!(x, V::H)) { let t = V::A(a.clone()); let n = a.borrow().len(); let mut out = Vec::with_capacity(n); for i in 0..n { let x = a.borrow()[i].clone(); out.push(if matches!(x, V::H) { self.arr_hole(&t, i).unwrap_or(V::U) } else { x }); if self.exc.is_some() { return None; } } return Some(out); } return Some(a.borrow().iter().map(unh).collect()) }
            V::S(s) => return Some(s.chars().map(|c| V::S(c.to_string().into())).collect()),
            V::O(o) => {
                let mut ob = o.borrow_mut();
                match &mut ob.kind {
                    Kind::Map(m) => return Some(m.items().into_iter().map(|(k, v)| arr(vec![k, v])).collect()),
                    Kind::Set(m) => return Some(m.items().into_iter().map(|(k, _)| k).collect()),
                    Kind::Iter(b) if b.i != usize::MAX => { let r = b.xs[b.i..].to_vec(); b.i = b.xs.len(); return Some(r); }
                    Kind::Typed(t) => return Some(t.vals_v()),
                    _ => {}
                }
                if matches!(ob.kind, Kind::MapIter(..)) { drop(ob); return Some(self.map_iter_rest(o)); }
            }
            _ => {}
        }
        let f = if matches!(v, V::U | V::N) { V::U } else { self.get_prop(v, self.kk.iter) };
        if self.exc.is_some() { return None; }
        if !callable(&f) { self.throw_err(1, &format!("{} is not iterable", to_s(v))); return None; }
        let it = self.call_fn(&f, v.clone(), vec![])?;
        if !matches!(it, V::O(_) | V::C(_) | V::A(_)) { self.throw_err(1, "Result of the Symbol.iterator method is not an object"); return None; }
        if let V::O(o) = &it { if let Kind::Iter(b) = &mut o.borrow_mut().kind { if b.i != usize::MAX { let r = b.xs[b.i..].to_vec(); b.i = b.xs.len(); return Some(r); } } }
        if let V::O(o) = &it { if matches!(o.borrow().kind, Kind::MapIter(..)) { return Some(self.map_iter_rest(o)); } }
        let nx = self.get_prop(&it, self.kk.next); if self.exc.is_some() { return None; }
        let mut out = Vec::new();
        for _ in 0..50_000_000 {
            let r = self.call_fn(&nx, it.clone(), vec![])?;
            if !matches!(r, V::O(_) | V::A(_) | V::C(_)) { let m = format!("Iterator result {} is not an object", to_s(&r)); self.throw_err(1, &m); return None; }
            let d = self.get_prop(&r, self.kk.done); if self.exc.is_some() { return None; }
            if truthy(&d) { break; }
            out.push(self.get_prop(&r, self.kk.value)); if self.exc.is_some() { return None; }
        }
        Some(out)
    }
    // ToLength(Get(v, "length")) один раз; None — исключение уже брошено
    pub(super) fn arr_like_len(&mut self, v: &V) -> Option<f64> {
        let l = self.get_prop(v, self.k_length); let n = self.num(&l); if self.exc.is_some() { return None; }
        Some(if n.is_nan() || n <= 0.0 { 0.0 } else { n.trunc().min(9007199254740991.0) })
    }
    // плотная копия элементов array-like; длина больше 4e7 — RangeError, а не перебор до 2**53
    pub(super) fn arr_like_n(&mut self, v: &V, n: f64) -> Option<Vec<V>> {
        if n > 4.0e7 { self.throw_err(2, "Invalid array length"); return None; }
        let n = n as usize;
        let mut out = Vec::with_capacity(n.min(1 << 20));
        for i in 0..n { out.push(self.get_elem(v, &V::F(i as f64))); if self.exc.is_some() { return None; } }
        Some(out)
    }
    pub(super) fn arr_like(&mut self, v: &V) -> Option<Vec<V>> {
        match v {
            V::A(a) => { if self.guard_arrs != 0 && self.arr_special(a) { let a = a.clone(); return Some(self.arr_values(&a)); } if self.proto_idx() && a.borrow().iter().any(|x| matches!(x, V::H)) { let t = V::A(a.clone()); let n = a.borrow().len(); let mut out = Vec::with_capacity(n); for i in 0..n { let x = a.borrow()[i].clone(); out.push(if matches!(x, V::H) { self.arr_hole(&t, i).unwrap_or(V::H) } else { x }); if self.exc.is_some() { return None; } } return Some(out); } Some(a.borrow().clone()) }
            V::O(_) if ta_of(v).is_some() => Some(ta_of(v).unwrap().vals_v()),
            V::O(_) | V::C(_) | V::Re(_) | V::Nat(_) => { let n = self.arr_like_len(v)?; self.arr_like_n(v, n) }
            V::S(s) => Some(s.encode_utf16().map(|u| mkstr(&[u])).collect()),
            _ => Some(vec![]),
        }
    }

    // Открыть перебор объекта: Some(Some(запись)) — ленивая запись (V::A [итератор, next, done]) или генератор; Some(None) — перебирать обычным путём; None — исключение
    pub(super) fn iter_open(&mut self, o: &V) -> Option<Option<V>> {
        let f = self.get_prop(o, self.kk.iter); if self.exc.is_some() { return None; }
        if !callable(&f) { return Some(None); }
        let it = self.call_fn(&f, o.clone(), vec![])?;
        if !matches!(it, V::O(_) | V::C(_) | V::A(_)) { self.throw_err(1, "Result of the Symbol.iterator method is not an object"); return None; }
        if let Some(g) = gen_of(&it) { if g.borrow().kind == 1 { return Some(Some(it)); } }
        if let V::O(ob) = &it { if let Kind::Iter(b) = &mut ob.borrow_mut().kind { if b.i != usize::MAX { let r = b.xs[b.i..].to_vec(); b.i = b.xs.len(); return Some(Some(V::It(Rc::new(RefCell::new((r, 0)))))); } } }
        let nx = self.get_prop(&it, self.kk.next); if self.exc.is_some() { return None; }
        Some(Some(arr(vec![it, nx, V::B(false)])))
    }
    // подходит ли значение для ленивого перебора (то, что не имеет быстрого пути в iterate)
    pub(super) fn iter_lazy_kind(o: &V) -> bool {
        matches!(o, V::O(ob) if !matches!(ob.borrow().kind, Kind::Iter(..) | Kind::Typed(_) | Kind::Gen(_)))
    }
    pub(super) fn open_add(&mut self, v: &V, tok: u64, h: usize) {
        if matches!(v, V::It(_)) { return; }
        self.open_iters.push(OpenIt { v: v.clone(), tok, h });
    }
    pub(super) fn open_remove(&mut self, v: &V) {
        if let Some(p) = self.open_iters.iter().rposition(|e| same_it(&e.v, v)) { self.open_iters.remove(p); }
    }
    // следующее значение ленивой записи: Ok(Some(v)), Ok(None) — конец, Err(e) — исключение
    pub(super) fn iter_step(&mut self, rec: &Rc<RefCell<Vec<V>>>) -> Result<Option<V>, V> {
        let (it, nx) = { let r = rec.borrow(); if r.len() > 2 && truthy(&r[2]) { return Ok(None); } (r[0].clone(), r[1].clone()) };
        let me = V::A(rec.clone());
        let fail = |vm: &mut VM, me: &V| { rec.borrow_mut()[2] = V::B(true); vm.open_remove(me); };
        // живой итератор Map/Set со стандартным next: без объекта-результата
        if let (V::Nat(Nat::ItNext), V::O(o)) = (&nx, &it) { if matches!(o.borrow().kind, Kind::MapIter(..)) { return match self.map_iter_step(o) { Some(v) => Ok(Some(v)), None => { fail(self, &me); Ok(None) } }; } }
        let Some(r) = self.call_fn(&nx, it, vec![]) else { fail(self, &me); return Err(self.exc.take().unwrap_or(V::U)); };
        if !matches!(r, V::O(_) | V::A(_) | V::C(_)) { fail(self, &me); let m = format!("Iterator result {} is not an object", to_s(&r)); self.throw_err(1, &m); return Err(self.exc.take().unwrap_or(V::U)); }
        let d = self.get_prop(&r, self.kk.done);
        if self.exc.is_some() { fail(self, &me); return Err(self.exc.take().unwrap_or(V::U)); }
        if truthy(&d) { fail(self, &me); return Ok(None); }
        let v = self.get_prop(&r, self.kk.value);
        if self.exc.is_some() { fail(self, &me); return Err(self.exc.take().unwrap_or(V::U)); }
        Ok(Some(v))
    }
    // закрыть один итератор: вызвать return(); Some(e) — return() бросил
    pub(super) fn iter_close_one(&mut self, v: &V) -> Option<V> { self.iter_close_n(v, false) }
    // normal=true: штатное завершение — return() обязан вернуть объект
    pub(super) fn iter_close_n(&mut self, v: &V, normal: bool) -> Option<V> {
        let saved = self.exc.take();
        let r = match v {
            V::A(rec) => {
                let (it, done) = { let r = rec.borrow(); (r[0].clone(), truthy(&r[2])) };
                if done { None } else {
                    rec.borrow_mut()[2] = V::B(true);
                    let kr = self.ks("return"); let f = self.get_prop(&it, kr);
                    if self.exc.is_some() { self.exc.take() }
                    else if callable(&f) { match self.call_fn(&f, it, vec![]) { Some(r) => if normal && !matches!(r, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) { self.throw_err(1, "Iterator result is not an object"); self.exc.take() } else { None }, None => self.exc.take() } } else { None }
                }
            }
            g if gen_of(g).is_some() => match self.gen_resume(g, GIn::Ret(V::U)) { Err(e) => Some(e), Ok(_) => None },
            _ => None,
        };
        self.exc = saved; r
    }
    // закрыть записи, открытые в кадре tok: с индекса `from`, с глубиной обработчиков больше `min_h` (None — все)
    fn close_entries(&mut self, tok: u64, from: usize, min_h: Option<usize>, normal: bool) -> Option<V> {
        let mut todo = Vec::new();
        let mut i = self.open_iters.len();
        while i > from { i -= 1; let e = &self.open_iters[i]; if e.tok == tok && min_h.map_or(true, |m| e.h > m) { todo.push(i); } }
        let mut first = None;
        for i in todo { let e = self.open_iters.remove(i); if let Some(x) = self.iter_close_n(&e.v, normal) { if first.is_none() { first = Some(x); } } }
        first
    }
    pub(super) fn close_frame(&mut self, tok: u64, min_h: Option<usize>, normal: bool) -> Option<V> { self.close_entries(tok, 0, min_h, normal) }
    // конец цикла for-of: закрыть его итератор и всё, что открыто выше (break по метке)
    pub(super) fn iter_end(&mut self, rec: &V, tok: u64) -> Option<V> {
        let p = self.open_iters.iter().rposition(|e| same_it(&e.v, rec))?;
        self.close_entries(tok, p, None, true)
    }
    // следующая итерация внешнего цикла (continue по метке): закрыть вложенные, открытые выше
    pub(super) fn iter_close_above(&mut self, rec: &V, tok: u64) -> Option<V> {
        let p = self.open_iters.iter().rposition(|e| same_it(&e.v, rec))?;
        self.close_entries(tok, p + 1, None, true)
    }
    // деструктуризация [a, b] = итерируемое: взять ровно n значений и закрыть итератор. None — обычный путь
    pub(super) fn destructure_take(&mut self, src: &V, n: usize) -> Option<Result<Vec<V>, V>> {
        let r = match gen_of(src) { Some(g) if g.borrow().kind == 1 => src.clone(), _ => { if !Self::iter_lazy_kind(src) { return None; } match self.iter_open(src) { None => return Some(Err(self.exc.take().unwrap_or(V::U))), Some(None) => return None, Some(Some(r)) => r } } };
        let mut out = Vec::new();
        match &r {
            V::It(c) => { let c = c.borrow(); out.extend(c.0.iter().take(n).cloned()); }
            V::A(rec) => {
                for _ in 0..n { match self.iter_step(rec) { Ok(Some(v)) => out.push(v), Ok(None) => return Some(Ok(out)), Err(e) => return Some(Err(e)) } }
                if let Some(e) = self.iter_close_n(&r, true) { return Some(Err(e)); }
            }
            g => {
                for _ in 0..n { match self.gen_resume(g, GIn::Next(V::U)) { Ok(GStep::Yielded(v)) => out.push(v), Ok(GStep::Done(_)) => return Some(Ok(out)), Err(e) => return Some(Err(e)) } }
                if let Some(e) = self.iter_close_n(g, true) { return Some(Err(e)); }
            }
        }
        Some(Ok(out))
    }
    // остаток записи перебора (для ...rest в деструктуризации); Err — исключение
    pub(super) fn iter_rest(&mut self, rec: &V) -> Result<Vec<V>, V> {
        match rec {
            V::It(c) => { let mut c = c.borrow_mut(); let i = c.1; c.1 = c.0.len(); Ok(c.0[i.min(c.0.len())..].to_vec()) }
            V::A(r) => {
                if r.borrow().len() == 2 {
                    let mut rb = r.borrow_mut(); let i = match rb[1] { V::F(f) => f as usize, _ => 0 };
                    let out: Vec<V> = if let V::A(src) = &rb[0] { src.borrow().iter().skip(i).map(unh).collect() } else { vec![] };
                    rb[1] = V::F(1e15); return Ok(out);
                }
                let mut out = Vec::new();
                loop { match self.iter_step(r) { Ok(Some(v)) => out.push(v), Ok(None) => return Ok(out), Err(e) => return Err(e) } }
            }
            g => {
                let mut out = Vec::new();
                loop { match self.gen_resume(g, GIn::Next(V::U)) { Ok(GStep::Yielded(v)) => out.push(v), Ok(GStep::Done(_)) => { self.open_remove(g); return Ok(out) } Err(e) => { self.open_remove(g); return Err(e) } } }
            }
        }
    }
}
