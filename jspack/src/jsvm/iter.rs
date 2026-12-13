// Итерация: for-of, spread, Array.from.
use super::*;

// Открытый ленивый перебор: нужен, чтобы вызвать return() итератора при break / return / throw
pub(super) struct OpenIt { pub(super) v: V, pub(super) tok: u64, pub(super) h: usize }
fn same_it(a: &V, b: &V) -> bool { match (a, b) { (V::A(x), V::A(y)) => Rc::ptr_eq(x, y), (V::O(x), V::O(y)) => Rc::ptr_eq(x, y), _ => false } }

impl VM {
    pub(super) fn mk_iter(&self, xs: Vec<V>) -> V { new_o(&self.pr.iter, Kind::Iter(xs, 0)) }
    // t: 0 Array, 1 String, 2 Map, 3 Set, 4 RegExp String — разный toStringTag
    pub(super) fn mk_iter_t(&self, xs: Vec<V>, t: usize) -> V { new_o(&self.itp[t], Kind::Iter(xs, 0)) }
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
            V::A(a) if self.arr_iter_ok() => { if self.guard_arrs != 0 && self.arr_special(a) { let a = a.clone(); return Some(self.arr_values(&a)); } return Some(a.borrow().iter().map(unh).collect()) }
            V::S(s) => return Some(s.chars().map(|c| V::S(c.to_string().into())).collect()),
            V::O(o) => {
                let mut ob = o.borrow_mut();
                match &mut ob.kind {
                    Kind::Map(m) => return Some(m.items().into_iter().map(|(k, v)| arr(vec![k, v])).collect()),
                    Kind::Set(m) => return Some(m.items().into_iter().map(|(k, _)| k).collect()),
                    Kind::Iter(xs, i) if *i != usize::MAX => { let r = xs[*i..].to_vec(); *i = xs.len(); return Some(r); }
                    Kind::Typed(t) => return Some(t.vals_v()),
                    _ => {}
                }
            }
            _ => {}
        }
        let f = if matches!(v, V::U | V::N) { V::U } else { self.get_prop(v, self.kk.iter) };
        if self.exc.is_some() { return None; }
        if !callable(&f) { self.throw_err(1, &format!("{} is not iterable", to_s(v))); return None; }
        let it = self.call_fn(&f, v.clone(), vec![])?;
        if let V::O(o) = &it { if let Kind::Iter(xs, i) = &mut o.borrow_mut().kind { if *i != usize::MAX { let r = xs[*i..].to_vec(); *i = xs.len(); return Some(r); } } }
        let nx = self.get_prop(&it, self.kk.next); if self.exc.is_some() { return None; }
        let mut out = Vec::new();
        for _ in 0..50_000_000 {
            let r = self.call_fn(&nx, it.clone(), vec![])?;
            let d = self.get_prop(&r, self.kk.done); if self.exc.is_some() { return None; }
            if truthy(&d) { break; }
            out.push(self.get_prop(&r, self.kk.value)); if self.exc.is_some() { return None; }
        }
        Some(out)
    }
    pub(super) fn arr_like(&mut self, v: &V) -> Option<Vec<V>> {
        match v {
            V::A(a) => { if self.guard_arrs != 0 && self.arr_special(a) { let a = a.clone(); return Some(self.arr_values(&a)); } Some(a.borrow().clone()) }
            V::O(_) if ta_of(v).is_some() => Some(ta_of(v).unwrap().vals_v()),
            V::O(_) | V::C(_) | V::Re(_) | V::Nat(_) => {
                let l = self.get_prop(v, self.k_length); let n = self.num(&l); let n = if n.is_nan() { 0 } else { n as usize };
                let mut out = Vec::with_capacity(n.min(1 << 20));
                for i in 0..n { out.push(self.get_elem(v, &V::F(i as f64))); if self.exc.is_some() { return None; } }
                Some(out)
            }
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
        if let V::O(ob) = &it { if let Kind::Iter(xs, i) = &mut ob.borrow_mut().kind { if *i != usize::MAX { let r = xs[*i..].to_vec(); *i = xs.len(); return Some(Some(V::It(Rc::new(RefCell::new((r, 0)))))); } } }
        let nx = self.get_prop(&it, self.kk.next); if self.exc.is_some() { return None; }
        Some(Some(arr(vec![it, nx, V::B(false)])))
    }
    // подходит ли значение для ленивого перебора (то, что не имеет быстрого пути в iterate)
    pub(super) fn iter_lazy_kind(o: &V) -> bool {
        matches!(o, V::O(ob) if !matches!(ob.borrow().kind, Kind::Map(_) | Kind::Set(_) | Kind::Iter(..) | Kind::Typed(_) | Kind::Gen(_)))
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
        let (it, nx) = { let r = rec.borrow(); (r[0].clone(), r[1].clone()) };
        let me = V::A(rec.clone());
        let fail = |vm: &mut VM, me: &V| { rec.borrow_mut()[2] = V::B(true); vm.open_remove(me); };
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
    pub(super) fn iter_close_one(&mut self, v: &V) -> Option<V> {
        let saved = self.exc.take();
        let r = match v {
            V::A(rec) => {
                let (it, done) = { let r = rec.borrow(); (r[0].clone(), truthy(&r[2])) };
                if done { None } else {
                    rec.borrow_mut()[2] = V::B(true);
                    let kr = self.ks("return"); let f = self.get_prop(&it, kr);
                    if self.exc.is_some() { self.exc.take() }
                    else if callable(&f) { match self.call_fn(&f, it, vec![]) { Some(_) => None, None => self.exc.take() } } else { None }
                }
            }
            g if gen_of(g).is_some() => match self.gen_resume(g, GIn::Ret(V::U)) { Err(e) => Some(e), Ok(_) => None },
            _ => None,
        };
        self.exc = saved; r
    }
    // закрыть записи, открытые в кадре tok: с индекса `from`, с глубиной обработчиков больше `min_h` (None — все)
    fn close_entries(&mut self, tok: u64, from: usize, min_h: Option<usize>) -> Option<V> {
        let mut todo = Vec::new();
        let mut i = self.open_iters.len();
        while i > from { i -= 1; let e = &self.open_iters[i]; if e.tok == tok && min_h.map_or(true, |m| e.h > m) { todo.push(i); } }
        let mut first = None;
        for i in todo { let e = self.open_iters.remove(i); if let Some(x) = self.iter_close_one(&e.v) { if first.is_none() { first = Some(x); } } }
        first
    }
    pub(super) fn close_frame(&mut self, tok: u64, min_h: Option<usize>) -> Option<V> { self.close_entries(tok, 0, min_h) }
    // конец цикла for-of: закрыть его итератор и всё, что открыто выше (break по метке)
    pub(super) fn iter_end(&mut self, rec: &V, tok: u64) -> Option<V> {
        let p = self.open_iters.iter().rposition(|e| same_it(&e.v, rec))?;
        self.close_entries(tok, p, None)
    }
    // следующая итерация внешнего цикла (continue по метке): закрыть вложенные, открытые выше
    pub(super) fn iter_close_above(&mut self, rec: &V, tok: u64) -> Option<V> {
        let p = self.open_iters.iter().rposition(|e| same_it(&e.v, rec))?;
        self.close_entries(tok, p + 1, None)
    }
    // деструктуризация [a, b] = итерируемое: взять ровно n значений и закрыть итератор. None — обычный путь
    pub(super) fn destructure_take(&mut self, src: &V, n: usize) -> Option<Result<Vec<V>, V>> {
        let r = match gen_of(src) { Some(g) if g.borrow().kind == 1 => src.clone(), _ => { if !Self::iter_lazy_kind(src) { return None; } match self.iter_open(src) { None => return Some(Err(self.exc.take().unwrap_or(V::U))), Some(None) => return None, Some(Some(r)) => r } } };
        let mut out = Vec::new();
        match &r {
            V::It(c) => { let c = c.borrow(); out.extend(c.0.iter().take(n).cloned()); }
            V::A(rec) => {
                for _ in 0..n { match self.iter_step(rec) { Ok(Some(v)) => out.push(v), Ok(None) => return Some(Ok(out)), Err(e) => return Some(Err(e)) } }
                if let Some(e) = self.iter_close_one(&r) { return Some(Err(e)); }
            }
            g => {
                for _ in 0..n { match self.gen_resume(g, GIn::Next(V::U)) { Ok(GStep::Yielded(v)) => out.push(v), Ok(GStep::Done(_)) => return Some(Ok(out)), Err(e) => return Some(Err(e)) } }
                if let Some(e) = self.iter_close_one(g) { return Some(Err(e)); }
            }
        }
        Some(Ok(out))
    }
}
