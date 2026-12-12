// Итерация: for-of, spread, Array.from.
use super::*;

impl VM {
    pub(super) fn mk_iter(&self, xs: Vec<V>) -> V { new_o(&self.pr.iter, Kind::Iter(xs, 0)) }
    pub(super) fn iter_result(&self, v: V, done: bool) -> V {
        V::O(Rc::new(RefCell::new(Obj { props: Props::from_vec(vec![(self.kk.value, v), (self.kk.done, V::B(done))]), proto: self.pr.object.clone(), kind: Kind::Plain, hidden: Vec::new() })))
    }
    // всё, что отдаёт перебор for-of / Array.from / spread
    pub(super) fn iterate(&mut self, v: &V) -> Option<Vec<V>> {
        match v {
            V::A(a) => return Some(a.borrow().iter().map(unh).collect()),
            V::S(s) => return Some(s.chars().map(|c| V::S(c.to_string().into())).collect()),
            V::O(o) => {
                let mut ob = o.borrow_mut();
                match &mut ob.kind {
                    Kind::Map(m) => return Some(m.items().into_iter().map(|(k, v)| arr(vec![k, v])).collect()),
                    Kind::Set(m) => return Some(m.items().into_iter().map(|(k, _)| k).collect()),
                    Kind::Iter(xs, i) => { let r = xs[*i..].to_vec(); *i = xs.len(); return Some(r); }
                    Kind::Typed(t) => return Some(t.values().into_iter().map(V::F).collect()),
                    _ => {}
                }
            }
            _ => {}
        }
        let f = if matches!(v, V::U | V::N) { V::U } else { self.get_prop(v, self.kk.iter) };
        if self.exc.is_some() { return None; }
        if !callable(&f) { self.throw_err(1, &format!("{} is not iterable", to_s(v))); return None; }
        let it = self.call_fn(&f, v.clone(), vec![])?;
        if let V::O(o) = &it { if let Kind::Iter(xs, i) = &mut o.borrow_mut().kind { let r = xs[*i..].to_vec(); *i = xs.len(); return Some(r); } }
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
            V::A(a) => Some(a.borrow().clone()),
            V::O(_) if ta_of(v).is_some() => Some(ta_of(v).unwrap().values().into_iter().map(V::F).collect()),
            V::O(_) => {
                let l = self.get_prop(v, self.k_length); let n = self.num(&l); let n = if n.is_nan() { 0 } else { n as usize };
                let mut out = Vec::with_capacity(n.min(1 << 20));
                for i in 0..n { out.push(self.get_elem(v, &V::F(i as f64))); if self.exc.is_some() { return None; } }
                Some(out)
            }
            V::S(s) => Some(s.encode_utf16().map(|u| mkstr(&[u])).collect()),
            _ => Some(vec![]),
        }
    }
}
