// Свойства объектов: чтение, запись, прототипы, дескрипторы, перечисление ключей.
use super::*;

// Массив плотный (Vec): гигантский индекс или длина съели бы гигабайты. Предел длины и предел «дыры» за концом.
pub(super) const MAX_DENSE: usize = 1 << 25;
#[inline(always)]
pub(super) fn arr_grow_ok(cur: usize, new_len: usize) -> bool { new_len <= MAX_DENSE && new_len <= cur + (1 << 23) }
// Разреженный массив: индекс, за который нельзя вырастить Vec, лежит в свойствах (arr_extra) под своим ключом;
// логическая length хранится там же под служебным ключом SPARSE_LEN (он не попадает в список ключей).
pub(super) const SPARSE_LEN: u32 = u32::MAX - 50;
impl VM {
    pub(super) fn elem_key(&mut self, k: &V) -> Result<usize, u32> {
        match k {
            V::F(f) if *f >= 0.0 && *f == f.trunc() && *f < 4.0e9 => Ok(*f as usize),
            V::Sym(k) => Err(*k),
            V::S(s) if is_index(s) => Ok(s.parse().unwrap()),
            V::O(_) | V::A(_) => { let s = self.to_str(k); Err(self.key(s)) }
            v => { let s = to_s(v); Err(self.key(s)) }
        }
    }
    pub(super) fn get_prop(&mut self, o: &V, k: u32) -> V {
        let prev = std::mem::replace(&mut self.dbg_key, k);
        match o {
            V::O(m) => {
                let r = { let mb = m.borrow(); mb.props.at(k).map(|(_, v)| v.clone()) };
                match r {
                    Some(V::Acc(a)) => self.call_getter(a.0.clone(), o),
                    Some(v) => v,
                    None => {
                        if (k == self.k_length || k == self.kk.name) && matches!(m.borrow().kind, Kind::NatD(..)) && !m.borrow().hidden.contains(&FMAT) { self.natd_mat(m); self.dbg_key = prev; return self.get_prop(o, k); }
                        let p = { let mb = m.borrow(); if let Kind::Proxy(_) = &mb.kind { drop(mb); return self.px_get(m, k, o); } if let Some(V::S(s)) = mb.kind.prim() { if k == self.k_length { return V::F(s.encode_utf16().count() as f64); } let t = &self.keys[k as usize]; if t.as_bytes().first().map_or(false, |b| b.is_ascii_digit()) && is_index(t) { let i: usize = t.parse().unwrap(); if let Some(u) = s.encode_utf16().nth(i) { return mkstr(&[u]); } } }
                            if let Kind::Typed(t) = &mb.kind { let ks = &self.keys[k as usize]; if is_index(ks) { return t.get(ks.parse().unwrap_or(usize::MAX)); } } mb.proto.clone() };
                        self.lookup(p, k, o)
                    }
                }
            }
            V::A(a) => {
                if k == self.k_length { return V::F(self.arr_len(a)); }
                let t = &self.keys[k as usize];
                if t.as_bytes().first().map_or(false, |b| b.is_ascii_digit()) && is_index(t) { let i: usize = t.parse().unwrap(); let mut r = a.borrow().get(i).map_or(V::U, unh); if matches!(r, V::U) { if let Some(x) = self.arr_sparse_at(a, i) { r = x; } } if let V::Acc(g) = &r { return self.call_getter(g.0.clone(), o); } if matches!(r, V::U) && !matches!(a.borrow().get(i), Some(x) if !matches!(x, V::H)) && self.proto_idx() { let p = self.arr_proto(a); return self.lookup(p, k, o); } return r; }
                if let Some(ps) = self.arr_extra(a) { if let Some((_, v)) = ps.iter().find(|(x, _)| *x == k) { let v = v.clone(); return if let V::Acc(acc) = v { self.call_getter(acc.0.clone(), o) } else { v }; } }
                let p = self.arr_proto(a); self.lookup(p, k, o)
            }
            V::S(s) => {
                if k == self.k_length { return V::F(if s.is_ascii() { s.len() } else { s.encode_utf16().count() } as f64); }
                let t = &self.keys[k as usize];
                if t.as_bytes().first().map_or(false, |b| b.is_ascii_digit()) && is_index(t) {
                    let i: usize = t.parse().unwrap();
                    return if s.is_ascii() { s.get(i..i + 1).map_or(V::U, |c| V::S(c.into())) } else { s.encode_utf16().nth(i).map_or(V::U, |u| mkstr(&[u])) };
                }
                let p = self.pr.string.clone(); self.lookup(p, k, o)
            }
            V::C(c) => {
                if k == self.kk.prototype { return self.fn_prototype(c); }
                if k == self.k_length && !Self::fn_mat(c) && c.obj.get().map_or(true, |m| m.borrow().props.pos(k).is_none()) { return V::F(self.fns[c.fid as usize].flen as f64); }
                let p = match c.obj.get() { Some(m) => V::O(m.clone()), None => self.fproto(c) };
                let r = self.lookup(p, k, o);
                if k == self.kk.name && !Self::fn_mat(c) && c.obj.get().map_or(true, |m| !m.borrow().props.pos(k).is_some()) { let n = self.fns[c.fid as usize].name; return V::S(if n == u32::MAX { "".into() } else { self.keys[n as usize].clone() }); }
                r
            }
            V::Re(r) => match &*self.keys[k as usize] {
                "lastIndex" => Self::re_last_get(r),
                _ => { let p = match r.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.regexp.clone() }; self.lookup(p, k, o) }
            },
            V::Nat(n) if self.nat_objs.contains_key(n) => { let m = self.nat_objs[n].clone(); self.get_prop(&V::O(m), k) }
            V::Nat(n) if k == self.kk.name || k == self.k_length => {
                if k == self.kk.name { if let Some(&nk) = self.nat_names.get(n) { return V::S(self.keys[nk as usize].clone()); } } else { if let Some(&l) = self.nat_len.get(n) { return V::F(l as f64); } }
                let p = self.proto_of(o); let r = self.lookup(p, k, o);
                if matches!(r, V::U) { if k == self.kk.name { V::S("".into()) } else { V::F(0.0) } } else { r }
            }
            V::U | V::N => {
                let mut msg = format!("Cannot read properties of {} (reading '{}')", if matches!(o, V::U) { "undefined" } else { "null" }, self.key_disp(k));
                if self.dbg_on { msg += &self.dbg_ctx(prev); }
                self.throw_err(1, &msg)
            }
            _ => { let p = self.proto_of(o); self.lookup(p, k, o) }
        }
    }
    pub(super) fn lookup(&mut self, mut p: V, k: u32, recv: &V) -> V {
        // быстрый обход цепочки обычных объектов по голым указателям (без счёта ссылок на каждом шаге); цепочку держит `p`, пока мы тут, и код не выполняется
        if let V::O(m0) = &p {
            let mut cur: *const RefCell<Obj> = Rc::as_ptr(m0);
            for _ in 0..10000 {
                let mb = unsafe { &*cur }.borrow();
                if let Some((_, v)) = mb.props.at(k) { if matches!(v, V::Acc(_)) { break; } return v.clone(); }
                if let Kind::Proxy(_) = &mb.kind { break; }
                match &mb.proto { V::O(n) => cur = Rc::as_ptr(n), V::N | V::U => return V::U, _ => break }
            }
        }
        for _ in 0..10000 {
            let nx = match &p {
                V::O(m) => {
                    let mb = m.borrow();
                    if let Some((_, v)) = mb.props.at(k) { let v = v.clone(); drop(mb); return match v { V::Acc(a) => self.call_getter(a.0.clone(), recv), v => v }; }
                    if let Kind::Proxy(_) = &mb.kind { drop(mb); let m = m.clone(); return self.px_get(&m, k, recv); }
                    mb.proto.clone()
                }
                V::C(c) => match c.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.function.clone() },
                V::A(a) => {
                    if k == self.k_length { return V::F(self.arr_len(a)); }
                    let t = &self.keys[k as usize];
                    if t.as_bytes().first().map_or(false, |b| b.is_ascii_digit()) && is_index(t) { let i: usize = t.parse().unwrap(); if let Some(x) = a.borrow().get(i) { if !matches!(x, V::H) { let x = x.clone(); return if let V::Acc(g) = x { self.call_getter(g.0.clone(), recv) } else { x }; } } }
                    else if let Some(ps) = self.arr_extra(a) { if let Some((_, v)) = ps.iter().find(|(x, _)| *x == k) { let v = v.clone(); return if let V::Acc(acc) = v { self.call_getter(acc.0.clone(), recv) } else { v }; } }
                    self.arr_proto(a)
                }
                _ => return V::U,
            };
            p = nx;
        }
        V::U
    }
    pub(super) fn call_setter(&mut self, s: V, recv: &V, v: V) { if matches!(s, V::U) { return; } let _ = self.call_fn(&s, recv.clone(), vec![v]); }
    pub(super) fn set_prop(&mut self, o: &V, k: u32, v: V) {
        if let Some(t) = self.fn_obj(o, k) { return self.set_prop(&t, k, v); }
        match o {
            V::O(m) => {
                let mut px = false;
                let acc = {
                    let mut mb = m.borrow_mut();
                    let ro = mb.is_ro(k);
                    match mb.props.at_mut(k) { Some(x) => { if let V::Acc(a) = &x.1 { Some(a.1.clone()) } else { if !ro { x.1 = v; drop(mb); return; } drop(mb); self.set_fail(o, k, 0); return; } } None => { px = matches!(mb.kind, Kind::Proxy(_)); None } }
                };
                if let Some(st) = acc { if matches!(st, V::U) { self.set_fail(o, k, 1); } else { self.call_setter(st, o, v); } return; }
                if px { self.px_set(m, k, v, o); return; }
                if self.keys[k as usize].starts_with("\u{1}#") { let mut found = false; let mut cur = m.borrow().proto.clone(); let mut n = 0; while let V::O(pm) = cur { let (hit, ro, nx) = { let pb = pm.borrow(); (pb.props.pos(k).is_some(), pb.is_ro(k), pb.proto.clone()) }; if hit { found = true; if ro { self.set_fail(o, k, 0); return; } break; } cur = nx; n += 1; if n > 64 { break; } }
                    if !found { let nm = self.keys[k as usize].clone(); self.throw_err(1, &format!("Cannot write private member {} to an object whose class did not declare it", pdisp(&nm))); return; } }
                // Proxy в цепочке прототипов, раньше любого объекта с таким свойством: запись идёт в его ловушку set с получателем o (OrdinarySet, шаг 2.b)
                if self.n_proxy > 0 {
                    let mut cur = m.borrow().proto.clone(); let mut n = 0;
                    while let V::O(pm) = cur {
                        let (is_px, hit, nx) = { let pb = pm.borrow(); (matches!(pb.kind, Kind::Proxy(_)), pb.props.pos(k).is_some(), pb.proto.clone()) };
                        if is_px { self.px_set(&pm, k, v, o); return; }
                        if hit { break; }
                        cur = nx; n += 1; if n > 64 { break; }
                    }
                }
                if self.n_setters > 0 || k == self.kk.proto { if let Some(st) = self.find_setter(o, k) { if matches!(st, V::U) { self.set_fail(o, k, 1); } else if matches!(st, V::H) { self.set_fail(o, k, 0); } else { self.call_setter(st, o, v); } return; } }
                let mut mb = m.borrow_mut(); if mb.no_ext() { drop(mb); self.set_fail(o, k, 2); return; } mb.props.push((k, v));
            }
            V::A(a) => {
                if k == self.k_length {
                    if self.guard_arrs != 0 && self.arr_flags(a, usize::MAX - k as usize) & 1 != 0 { self.set_fail(o, k, 0); return; }
                    if self.guard_arrs != 0 && self.arr_st(a) >= 2 { let cur = a.borrow().len(); let n = self.num(&v); if n as usize != cur { self.set_fail(o, k, 0); return; } }
                    let n = self.num(&v); let cur = a.borrow().len(); if n < 0.0 || n != n.trunc() || n > 4.0e9 || n as usize > MAX_DENSE { self.throw_err(2, "Invalid array length"); return; }
                    if (n as usize) < cur && self.arr_special(a) { if !self.arr_trim(a, n as usize) { self.set_fail(o, k, 0); return; } return; }
                    a.borrow_mut().resize(n as usize, V::H); return;
                }
                let t = &self.keys[k as usize];
                if is_index(t) { let i: usize = t.parse().unwrap(); let cur = a.borrow().len(); if self.guard_arrs != 0 && self.arr_write_blocked(a, i, cur, &v) { return; } if i >= cur && !arr_grow_ok(cur, i.saturating_add(1)) { self.throw_err(2, "Invalid array length"); return; } let mut ab = a.borrow_mut(); if i >= ab.len() { ab.resize(i + 1, V::H); } ab[i] = v; return; }
                if let Some(V::Acc(acc)) = self.arr_extra(a).and_then(|ps| ps.iter().find(|(x, _)| *x == k).map(|x| x.1.clone())) { if matches!(acc.1, V::U) { self.set_fail(o, k, 1); } else { self.call_setter(acc.1.clone(), o, v); } return; }
                if self.guard_arrs != 0 && (self.arr_flags(a, usize::MAX - k as usize) & 1 != 0 || self.arr_st(a) >= 3) { self.set_fail(o, k, 0); return; }
                let a = a.clone(); self.arr_set_extra(&a, k, v);
            }
            V::C(c) => { if k == self.kk.prototype { self.define_own(o, k, v, true); return; } let m = self.fobj(c); let mo = V::O(m); self.set_prop(&mo, k, v) }
            V::Re(r) if &*self.keys[k as usize] == "lastIndex" => { if Self::re_last_ro(r) { self.set_fail(o, k, 0); } else { Self::re_last_store(r, v); } }
            V::Re(r) => { let m = self.reobj(r); let mo = V::O(m); self.set_prop(&mo, k, v) }
            V::U | V::N => {
                let msg = format!("Cannot set properties of {} (setting '{}')", if matches!(o, V::U) { "undefined" } else { "null" }, self.key_disp(k));
                self.throw_err(1, &msg);
            }
            // примитив: сеттер из прототипа вызывается с примитивом как this, иначе запись отвергнута (строгий код бросит TypeError)
            V::S(_) | V::F(_) | V::B(_) | V::Sym(_) | V::Big(_) => {
                if let Some(st) = self.find_setter(o, k) { if matches!(st, V::U) { self.set_fail(o, k, 1); } else if matches!(st, V::H) { self.set_fail(o, k, 0); } else { self.call_setter(st, o, v); } return; }
                self.set_fail(o, k, 3);
            }
            _ => {}
        }
    }
    // запись отвергнута: запоминаем причину, строгий код бросит TypeError, нестрогий промолчит
    pub(super) fn set_fail(&mut self, o: &V, k: u32, why: u8) {
        if self.ro_fail.is_some() { return; }
        let kd = self.key_disp(k); let od = if matches!(o, V::A(_)) { "[object Array]".to_string() } else { "#<Object>".to_string() };
        let m = match why { 0 => format!("Cannot assign to read only property '{}' of object '{}'", kd, od), 1 => format!("Cannot set property {} of {} which has only a getter", kd, od), 3 => format!("Cannot create property '{}' on primitive value", kd), _ => format!("Cannot add property {}, object is not extensible", kd) };
        self.ro_fail = Some(Box::new(m));
    }
    // delete: false, если свойство нельзя настроить (заморожен/запечатан/defineProperty без configurable)
    pub(super) fn delete_key(&mut self, o: &V, kid: u32) -> bool {
        if let Some(t) = self.fn_obj(o, kid) { return self.delete_key(&t, kid); }
        let m = match o { V::O(m) => m.clone(), V::C(c) => match c.obj.get() { Some(m) => m.clone(), None => return true }, V::Re(r) => match r.obj.get() { Some(m) => m.clone(), None => return true }, V::A(_) => return kid != self.k_length && self.del_prop(o, kid), V::S(_) => return kid != self.k_length, _ => return true };
        let mut mb = m.borrow_mut();
        if mb.props.pos(kid).is_none() { return true; }
        if mb.is_nc(kid) { return false; }
        mb.props.retain(|(k, _)| *k != kid); mb.forget_key(kid); true
    }
    pub(super) fn init_acc(&mut self, o: &V, k: u32, set: u32, f: V) {
        let fo; let o = if let V::C(c) = o { fo = V::O(self.fobj(c)); &fo } else { o };
        let V::O(m) = o else { return };
        let mut mb = m.borrow_mut();
        let old = mb.props.pos(k);
        let (g, st) = match old.map(|i| &mb.props[i].1) { Some(V::Acc(a)) => (a.0.clone(), a.1.clone()), _ => (V::U, V::U) };
        self.n_setters += 1; let acc = if set == 1 { (g, f) } else { (f, st) };
        let nv = V::Acc(Rc::new(acc));
        match old { Some(i) => *mb.props.val_mut(i) = nv, None => mb.props.push((k, nv)) }
    }
    pub(super) fn get_elem(&mut self, o: &V, k: &V) -> V {
        match (o, self.elem_key(k)) {
            (V::A(a), Ok(i)) => { let mut r = a.borrow().get(i).map_or(V::U, unh); if matches!(r, V::U) { if let Some(x) = self.arr_sparse_at(a, i) { r = x; } } if let V::Acc(g) = &r { return self.call_getter(g.0.clone(), o); } if matches!(r, V::U) && self.proto_idx() && !matches!(a.borrow().get(i), Some(x) if !matches!(x, V::H)) { let k = self.key(i.to_string().into()); return self.get_prop(o, k); } r }
            (V::S(s), Ok(i)) => s.encode_utf16().nth(i).map_or(V::U, |u| V::S(String::from_utf16_lossy(&[u]).into())),
            (V::O(m), Ok(i)) if matches!(m.borrow().kind, Kind::Typed(_)) => { if let Kind::Typed(t) = &m.borrow().kind { t.get(i) } else { V::U } }
            (_, Ok(i)) => { let k = self.key(i.to_string().into()); self.get_prop(o, k) }
            (_, Err(k)) => self.get_prop(o, k),
        }
    }
    #[inline(always)]
    pub(super) fn get_elem_fast(&mut self, o: &V, k: &V) -> V {
        match (o, k) {
            (V::A(arr), V::F(x)) if *x >= 0.0 && *x == x.trunc() && *x < 4.0e9 => { let r = arr.borrow().get(*x as usize).map_or(V::U, unh); if let V::Acc(g) = &r { let g = g.0.clone(); return self.call_getter(g, o); } if matches!(r, V::U) { return self.get_elem(o, k); } r }
            _ => self.get_elem(o, k),
        }
    }
    #[inline(always)]
    pub(super) fn set_elem_fast(&mut self, o: &V, k: &V, v: V) {
        match (o, k) {
            (V::A(arr), V::F(x)) if *x >= 0.0 && *x == x.trunc() && *x < 4.0e9 => {
                let i = *x as usize; let cur = arr.borrow().len();
                if self.guard_arrs != 0 && self.arr_write_blocked(arr, i, cur, &v) { return; }
                if i >= cur && !arr_grow_ok(cur, i + 1) { self.throw_err(2, "Invalid array length"); return; }
                let mut arr = arr.borrow_mut();
                if i < arr.len() { set_v(&mut arr[i], v) } else { arr.resize(i + 1, V::H); arr[i] = v; }
            }
            _ => self.set_elem(o, k, v),
        }
    }
    pub(super) fn set_elem(&mut self, o: &V, k: &V, v: V) {
        match (o, self.elem_key(k)) {
            (V::A(a), Ok(i)) => { let cur = a.borrow().len(); if self.guard_arrs != 0 && self.arr_write_blocked(a, i, cur, &v) { return; } if i >= cur && !arr_grow_ok(cur, i.saturating_add(1)) { self.throw_err(2, "Invalid array length"); return; } let mut a = a.borrow_mut(); if i >= a.len() { a.resize(i + 1, V::H); } a[i] = v; }
            (V::O(m), Ok(i)) if matches!(m.borrow().kind, Kind::Typed(_)) => { let t = if let Kind::Typed(t) = &m.borrow().kind { t.clone() } else { unreachable!() }; let x = self.ta_conv(t.t, &v); t.set(i, x); }
            (_, Ok(i)) => { let k = self.key(i.to_string().into()); self.set_prop(o, k, v) }
            (_, Err(k)) => self.set_prop(o, k, v),
        }
    }
    pub(super) fn proto_of(&self, v: &V) -> V {
        match v {
            V::O(o) => o.borrow().proto.clone(),
            V::C(c) => c.obj.get().map_or_else(|| self.fproto(c), |o| o.borrow().proto.clone()),
            V::A(a) => self.arr_proto(a), V::Nat(_) => self.pr.function.clone(), V::Re(r) => r.obj.get().map_or(self.pr.regexp.clone(), |o| o.borrow().proto.clone()),
            V::S(_) => self.pr.string.clone(), V::F(_) => self.pr.number.clone(), V::B(_) => self.pr.boolean.clone(), V::Big(_) => self.pr.bigint.clone(), V::Sym(_) => self.pr.symbol.clone(),
            _ => V::N,
        }
    }
    pub(super) fn op_instanceof(&mut self, v: &V, f: &V) -> V {
        if matches!(f, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) {
            let hk = self.ks("\u{1}Symbol.hasInstance");
            let h = self.get_prop(f, hk);
            if callable(&h) { return match self.call_fn(&h, f.clone(), vec![v.clone()]) { Some(r) => V::B(truthy(&r)), None => V::U }; }
        }
        if !callable(f) { return self.throw_err(1, "Right-hand side of 'instanceof' is not callable"); }
        let hk = self.ks("\u{1}Symbol.hasInstance"); let h = self.get_prop(f, hk);
        if callable(&h) { let r = self.call_fn(&h, f.clone(), vec![v.clone()]).unwrap_or(V::U); return V::B(truthy(&r)); }
        let f = match f { V::O(o) => match &o.borrow().kind { Kind::Bound(b) => b.0.clone(), _ => f.clone() }, _ => f.clone() };
        let p = self.get_prop(&f, self.kk.prototype);
        if !matches!(v, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) { return V::B(false); }
        let mut q = self.proto_of(v);
        for _ in 0..10000 { if matches!(q, V::N | V::U) { break; } if seq_eq(&q, &p) { return V::B(true); } q = self.proto_of(&q); }
        V::B(false)
    }
    pub(super) fn has_prop(&mut self, o: &V, k: u32) -> bool {
        let mut p = o.clone();
        for _ in 0..10000 {
            if let V::O(m) = &p { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); return self.px_has(&m, k); } }
            if self.own_has(&p, k) { return true; }
            p = self.proto_of(&p); if matches!(p, V::N | V::U) { return false; }
        }
        false
    }
    // собственные name и length у функций: у замыканий и встроенных они вычисляются; при первом обращении «как к своим» кладём их в объект функции
    pub(super) fn fn_mat(c: &Rc<Clo>) -> bool { c.obj.get().map_or(false, |m| m.borrow().hidden.contains(&FMAT)) }
    // Некоторые функции хранят свойства вне V: для обращений к ним возвращаем объект-представитель (None — обычное значение)
    pub(super) fn fn_obj(&mut self, o: &V, k: u32) -> Option<V> {
        match o {
            V::Nat(n) => Some(V::O(self.nat_obj(*n))),
            V::O(m) if (k == self.kk.name || k == self.k_length) && matches!(m.borrow().kind, Kind::NatD(..)) => { self.natd_mat(m); None }
            V::C(c) if k == self.kk.name || k == self.k_length => { self.mat_fn(c); None }
            _ => None,
        }
    }
    pub(super) fn mat_fn(&mut self, c: &Rc<Clo>) {
        if Self::fn_mat(c) { return; }
        let m = self.fobj(c);
        let (kl, kn) = (self.k_length, self.kk.name);
        let f = &self.fns[c.fid as usize]; let len = f.flen as f64; let n = f.name;
        let nm: Str = if n == u32::MAX { "".into() } else { self.keys[n as usize].clone() };
        let mut mb = m.borrow_mut(); mb.hidden.push(FMAT);
        for (k, v) in [(kl, V::F(len)), (kn, V::S(nm))] {
            if mb.props.pos(k).is_none() { mb.props.push((k, v)); mb.hidden.push(k); mb.set_flag(k, RO_BIT, true); }
        }
    }
    // SetFunctionName для вычисляемого ключа: безымянной функции даём имя ключа
    pub(super) fn set_fn_name(&mut self, v: &V, key: u32, pre: &str) {
        if let V::C(c) = v {
            if self.fns[c.fid as usize].name != u32::MAX { return; }
            self.mat_fn(c);
            let nm: Str = if self.sym_key(key) { let d = self.sym_desc(key); if d.is_empty() { "".into() } else { format!("[{d}]").into() } } else { self.keys[key as usize].clone() };
            let nm: Str = if pre.is_empty() { nm } else { format!("{pre}{nm}").into() };
            let m = self.fobj(c); let kn = self.kk.name;
            let mut mb = m.borrow_mut();
            if let Some(e) = mb.props.at_mut(kn) { e.1 = V::S(nm); }
        }
    }
    // внутренние функции с данными (разрешатели промиса и т.п.): собственные length и name создаются при первом обращении
    pub(super) fn natd_mat(&mut self, m: &Rc<RefCell<Obj>>) {
        let (kl, kn) = (self.k_length, self.kk.name);
        let len = match &m.borrow().kind { Kind::NatD(b) => match b.0 { Nat::PFn(k) => match k { 0..=7 => 1.0, 10 => 2.0, _ => 0.0 }, _ => 0.0 }, _ => 0.0 };
        let mut mb = m.borrow_mut();
        if mb.hidden.contains(&FMAT) { return; }
        mb.hidden.push(FMAT);
        for (k, v) in [(kl, V::F(len)), (kn, V::S("".into()))] { mb.props.push((k, v)); mb.hidden.push(k); mb.set_flag(k, RO_BIT, true); }
    }
    pub(super) fn nat_obj(&mut self, n: Nat) -> Rc<RefCell<Obj>> {
        if let Some(m) = self.nat_objs.get(&n) { return m.clone(); }
        let fp = self.pr.function.clone();
        let V::O(m) = new_o(&fp, Kind::Plain) else { unreachable!() };
        let (kl, kn) = (self.k_length, self.kk.name);
        let len = self.nat_len.get(&n).copied().unwrap_or(0) as f64;
        let nm: Str = self.nat_names.get(&n).map_or("".into(), |&k| self.keys[k as usize].clone());
        { let mut mb = m.borrow_mut(); for (k, v) in [(kl, V::F(len)), (kn, V::S(nm))] { mb.props.push((k, v)); mb.hidden.push(k); mb.set_flag(k, RO_BIT, true); } }
        self.nat_objs.insert(n, m.clone()); m
    }
    // длины встроенных функций из таблицы (сверена с node 22): путь\tдлина
    pub(super) fn apply_arity(&mut self) {
        let (kl, kn) = (self.k_length, self.kk.name);
        { let fp = self.pr.function.clone(); self.define_own(&fp, kl, V::F(0.0), true); self.define_own(&fp, kn, V::S("".into()), true); if let V::O(m) = &fp { let mut mb = m.borrow_mut(); mb.set_flag(kl, RO_BIT, true); mb.set_flag(kn, RO_BIT, true); } }
        for line in include_str!("arity.txt").lines() {
            let Some((path, len)) = line.split_once('\t') else { continue };
            let Ok(len) = len.parse::<u32>() else { continue };
            let mut cur = self.global.clone();
            for part in path.split('.') { let k = self.ks(part); cur = self.get_prop(&cur, k); if matches!(cur, V::U | V::N) { break; } }
            match &cur {
                V::Nat(n) => { self.nat_len.insert(*n, len); }
                V::O(m) if matches!(m.borrow().kind, Kind::Fn(_)) => { let mut mb = m.borrow_mut(); if mb.props.pos(kl).is_none() { mb.props.push((kl, V::F(len as f64))); mb.hidden.push(kl); mb.set_flag(kl, RO_BIT, true); } if let Some(i) = mb.props.pos(kn) { let _ = i; mb.set_flag(kn, RO_BIT, true); } }
                _ => {}
            }
        }
    }
    pub(super) fn own_has(&mut self, o: &V, k: u32) -> bool {
        if let Some(t) = self.fn_obj(o, k) { return self.own_has(&t, k); }
        match o {
            V::O(m) => { let mb = m.borrow(); if mb.props.pos(k).is_some() { return true; } if let Some(V::S(s)) = mb.kind.prim() { if k == self.k_length { return true; } let t = &self.keys[k as usize]; if is_index(t) && t.parse::<usize>().unwrap() < s.encode_utf16().count() { return true; } } if let Kind::Typed(t) = &mb.kind { let ks = &self.keys[k as usize]; if is_index(ks) { return ks.parse::<usize>().map_or(false, |i| !matches!(t.get(i), V::U)); } } if let Kind::Proxy(p) = &mb.kind { let t = p.0.clone(); drop(mb); return self.own_has(&t, k); } false }
            V::C(c) => (k == self.kk.prototype && self.fn_has_proto(c)) || c.obj.get().map_or(false, |m| m.borrow().props.pos(k).is_some()),
            V::Re(r) => &*self.keys[k as usize] == "lastIndex" || r.obj.get().map_or(false, |m| m.borrow().props.pos(k).is_some()),
            V::A(a) => k == self.k_length || { let s = &self.keys[k as usize]; is_index(s) && s.parse::<usize>().ok().and_then(|i| a.borrow().get(i).map(|x| !matches!(x, V::H))).unwrap_or(false) } || self.arr_extra(a).map_or(false, |ps| ps.iter().any(|(x, _)| *x == k)),
            V::S(s) => k == self.k_length || { let t = &self.keys[k as usize]; is_index(t) && t.parse::<usize>().unwrap() < s.encode_utf16().count() },
            _ => false,
        }
    }
    pub(super) fn op_in(&mut self, k: &V, o: &V) -> V {
        if !matches!(o, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { return self.throw_err(1, "Cannot use 'in' operator to search for a key in a non-object"); }
        let kid = match self.elem_key(k) { Ok(i) => { if let V::A(a) = o { if a.borrow().get(i).map_or(false, |x| !matches!(x, V::H)) { return V::B(true); } if !self.proto_idx() { return V::B(false); } } self.ks(&i.to_string()) } Err(k) => k };
        V::B(self.has_prop(o, kid))
    }
    // прототип массива: обычно Array.prototype, у экземпляров подкласса Array — свой
    pub(super) fn arr_proto(&self, a: &Rc<RefCell<Vec<V>>>) -> V {
        if self.arr_protos.is_empty() { return self.pr.array.clone(); }
        self.arr_protos.get(&(Rc::as_ptr(a) as usize)).map_or_else(|| self.pr.array.clone(), |e| e.1.clone())
    }
    pub(super) fn set_arr_proto(&mut self, a: &Rc<RefCell<Vec<V>>>, p: V) {
        let key = Rc::as_ptr(a) as usize;
        if matches!(&p, V::O(o) if Rc::ptr_eq(o, match &self.pr.array { V::O(x) => x, _ => unreachable!() })) { self.arr_protos.remove(&key); return; }
        if self.arr_protos.len() >= 4096 && self.arr_protos.len().is_power_of_two() { self.arr_protos.retain(|_, e| e.0.strong_count() > 0); }
        self.arr_protos.insert(key, (Rc::downgrade(a), p));
    }
    pub(super) fn arr_extra(&self, a: &Rc<RefCell<Vec<V>>>) -> Option<&Vec<(u32, V)>> {
        if self.arr_props.is_empty() { return None; }
        self.arr_props.get(&(Rc::as_ptr(a) as usize)).map(|e| &e.1)
    }
    pub(super) fn arr_set_extra(&mut self, a: &Rc<RefCell<Vec<V>>>, k: u32, v: V) {
        if self.arr_props.len() > self.arr_props_gc { self.arr_props.retain(|_, e| e.0.strong_count() > 0); self.arr_props_gc = self.arr_props.len() * 2 + 1024; }
        let e = self.arr_props.entry(Rc::as_ptr(a) as usize).or_insert_with(|| (Rc::downgrade(a), Vec::new()));
        match e.1.iter_mut().find(|(x, _)| *x == k) { Some(x) => x.1 = v, None => e.1.push((k, v)) }
    }
    // объект, в котором лежат свойства функции (создаётся при первой записи)
    pub(super) fn reobj(&self, r: &Rc<ReObj>) -> Rc<RefCell<Obj>> {
        r.obj.get_or_init(|| Rc::new(RefCell::new(Obj { props: Props::default(), proto: self.pr.regexp.clone(), kind: Kind::Plain, hidden: Hidden::new() }))).clone()
    }
    // прототип самой функции: у генераторов и async-функций свой (с constructor GeneratorFunction / AsyncFunction)
    pub(super) fn fproto(&self, c: &Rc<Clo>) -> V {
        let k = self.fns[c.fid as usize].kind & 3;
        if k == 0 || self.pr.fkind.is_empty() { self.pr.function.clone() } else { self.pr.fkind[k as usize - 1].clone() }
    }
    // чтение o.#x у объекта без такого поля: TypeError (поле с значением undefined существует, и это не ошибка)
    pub(super) fn priv_brand(&mut self, o: &V, k: u32) {
        let name = self.keys[k as usize].clone();
        if !name.starts_with("\u{1}#") { return; }
        if matches!(o, V::U | V::N) { return; }
        if matches!(self.op_in(&V::S(name.clone()), o), V::B(true)) {
            let mut cur = match o { V::O(m) => V::O(m.clone()), V::C(c) => V::O(self.fobj(c)), _ => return };
            for _ in 0..64 { let V::O(pm) = &cur else { break }; let (g, nx) = { let pb = pm.borrow(); (pb.props.at(k).map(|x| matches!(&x.1, V::Acc(a) if matches!(a.0, V::U))), pb.proto.clone()) }; match g { Some(true) => { self.throw_err(1, &format!("'{}' was defined without a getter", pdisp(&name))); return; } Some(false) => return, None => {} } cur = nx; }
            return;
        }
        self.throw_err(1, &format!("Cannot read private member {} from an object whose class did not declare it", pdisp(&name)));
    }
    pub(super) fn fobj(&self, c: &Rc<Clo>) -> Rc<RefCell<Obj>> {
        c.obj.get_or_init(|| Rc::new(RefCell::new(Obj { props: Props::default(), proto: self.fproto(c), kind: Kind::Plain, hidden: Hidden::new() }))).clone()
    }
    // у стрелок, async-функций и методов (кроме генераторов) своего свойства prototype нет
    pub(super) fn fn_has_proto(&mut self, c: &Rc<Clo>) -> bool {
        let f = &self.fns[c.fid as usize]; !(f.arrow || f.kind & 3 == 2 || (f.kind & 5 == 4))
    }
    pub(super) fn fn_prototype(&mut self, c: &Rc<Clo>) -> V {
        let o = self.fobj(c); let kp = self.kk.prototype;
        if let Some((_, v)) = o.borrow().props.at(kp) { return v.clone(); }
        if !self.fn_has_proto(c) { return V::U; }
        let p = new_o(&self.pr.object, Kind::Plain);
        if let V::O(pm) = &p { let kc = self.kk.constructor; pm.borrow_mut().props.push((kc, V::C(c.clone()))); pm.borrow_mut().hidden.push(kc); }
        let mut ob = o.borrow_mut(); ob.props.push((kp, p.clone())); ob.hidden.push(kp);
        drop(ob); self.note_ctor(c);
        p
    }
    pub(super) fn call_getter(&mut self, g: V, recv: &V) -> V { if matches!(g, V::U) { return V::U; } self.call_fn(&g, recv.clone(), vec![]).unwrap_or(V::U) }
    pub(super) fn find_setter(&self, o: &V, k: u32) -> Option<V> {
        let mut p = self.proto_of(o);
        for _ in 0..1000 {
            let nx = match &p {
                V::O(m) => { let mb = m.borrow(); if let Some((_, v)) = mb.props.at(k) { return if let V::Acc(a) = v { Some(a.1.clone()) } else if mb.is_ro(k) { Some(V::H) } else { None }; } mb.proto.clone() }
                V::C(c) => match c.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.function.clone() },
                _ => return None,
            };
            p = nx;
        }
        None
    }
    pub(super) fn define_own(&mut self, o: &V, k: u32, v: V, hidden: bool) {
        if let Some(t) = self.fn_obj(o, k) { return self.define_own(&t, k, v, hidden); }
        let m = match o { V::O(m) => m.clone(), V::C(c) => self.fobj(c), V::Re(r) => self.reobj(r), V::A(a) => { let a = a.clone(); let ks = self.keys[k as usize].clone(); if is_index(&ks) { let i: usize = ks.parse().unwrap(); if arr_grow_ok(a.borrow().len(), i + 1) { Self::arr_raw_put(&a, i, v); } else { self.arr_sparse_put(&a, k, i, v); } return; } return self.set_elem(&V::A(a), &V::S(ks), v); } _ => return };
        let mut mb = m.borrow_mut();
        match mb.props.at_mut(k) { Some(x) => x.1 = v, None => mb.props.push((k, v)) }
        if hidden { if !mb.hidden.contains(&k) { mb.hidden.push(k) } } else { mb.hidden.retain(|x| *x != k) }
    }
    // собственные ключи: целые по возрастанию, затем строки в порядке добавления; символьные пропускаются
    pub(super) fn own_keys(&mut self, o: &V, enum_only: bool) -> Vec<u32> {
        if let Some(t) = self.fn_obj(o, self.k_length) { return self.own_keys(&t, enum_only); }
        let raw: Vec<u32> = match o {
            V::O(m) if matches!(m.borrow().kind, Kind::Proxy(_)) => { let m = m.clone(); self.px_own_keys(&m, enum_only) }
            V::O(m) => { let mb = m.borrow(); let mut v: Vec<u32> = Vec::new();
                if let Some(V::S(s)) = mb.kind.prim() { let n = s.encode_utf16().count(); drop(mb); for i in 0..n { v.push(self.ks(&i.to_string())); } if !enum_only { v.push(self.k_length); } }
                let mb = m.borrow(); v.extend(mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k))); v }
            V::C(c) => match c.obj.get() { Some(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() } None => vec![] },
            V::Re(r) => match r.obj.get() { Some(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() } None => vec![] },
            V::A(a) => { let sp = enum_only && self.arr_special(a); let idx: Vec<usize> = a.borrow().iter().enumerate().filter(|(_, x)| !matches!(x, V::H)).map(|(i, _)| i).filter(|i| !sp || self.arr_flags(a, *i) & 2 == 0).collect(); let mut v: Vec<u32> = idx.into_iter().map(|i| self.ks(&i.to_string())).collect(); if let Some(ps) = self.arr_extra(a) { let ps: Vec<u32> = ps.iter().map(|x| x.0).filter(|k| *k != SPARSE_LEN).collect(); for k in ps { let fi = { let t = &self.keys[k as usize]; if is_index(t) { t.parse::<usize>().unwrap() } else { usize::MAX - k as usize } }; if sp && self.arr_flags(a, fi) & 2 != 0 { continue; } v.push(k); } } if !enum_only { v.push(self.k_length) } v }
            V::S(s) => { let mut v: Vec<u32> = (0..s.encode_utf16().count()).map(|i| self.ks(&i.to_string())).collect(); if !enum_only { v.push(self.k_length); } v }
            _ => vec![],
        };
        let mut ints: Vec<(u64, u32)> = Vec::new(); let mut rest = Vec::new();
        for k in raw { if self.sym_key(k) { continue; } let s = &self.keys[k as usize]; if is_index(s) { ints.push((s.parse().unwrap(), k)) } else { rest.push(k) } }
        if ints.is_empty() { return rest; }
        ints.sort(); let mut out: Vec<u32> = ints.into_iter().map(|x| x.1).collect(); out.extend(rest); out
    }
    // собственные ключи-символы (без приватных имён); enum_only — только перечислимые
    pub(super) fn own_sym_keys(&mut self, o: &V, enum_only: bool) -> Vec<u32> {
        let raw: Vec<u32> = match o {
            V::O(m) if matches!(m.borrow().kind, Kind::Proxy(_)) => { let m = m.clone(); self.px_own_keys(&m, enum_only) }
            V::O(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() }
            V::C(c) => match c.obj.get() { Some(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() } None => vec![] },
            V::Re(r) => match r.obj.get() { Some(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() } None => vec![] },
            _ => vec![],
        };
        raw.into_iter().filter(|k| self.sym_key(*k) && !self.keys[*k as usize].starts_with("\u{1}#")).collect()
    }
    pub(super) fn for_in_keys(&mut self, o: &V) -> Vec<V> {
        if let V::A(a) = o { if self.arr_extra(a).is_none() { return (0..a.borrow().len()).map(|i| V::S(i.to_string().into())).collect(); } }
        let mut seen: FxHashSet<u32> = FxHashSet::default(); let mut out = Vec::new(); let mut p = o.clone();
        for _ in 0..1000 {
            if matches!(p, V::U | V::N) { break; }
            let all = self.own_keys(&p, false); let en = self.own_keys(&p, true);
            for k in all { if seen.insert(k) && en.contains(&k) { out.push(V::S(self.keys[k as usize].clone())) } }
            p = self.proto_of(&p);
        }
        out
    }
    pub(super) fn obj_tag(&self, v: &V) -> &'static str {
        match v {
            V::U => "Undefined", V::N => "Null", V::A(_) => "Array", V::S(_) => "String", V::F(_) => "Number", V::B(_) => "Boolean",
            V::C(_) | V::Nat(_) => "Function", V::Re(_) => "RegExp", V::Sym(_) => "Symbol",
            V::O(o) => match &o.borrow().kind { Kind::Proxy(p) => self.obj_tag(&p.0), Kind::Fn(_) | Kind::Bound(_) | Kind::NatD(..) => "Function", Kind::Promise(_) => "Promise", Kind::Err => "Error", Kind::Date(_) => "Date", Kind::Map(_) => "Map", Kind::Set(_) => "Set", Kind::Iter(..) => "Array Iterator", Kind::MapIter(mi) => if matches!(&mi.src, V::O(o) if matches!(o.borrow().kind, Kind::Set(_))) { "Set Iterator" } else { "Map Iterator" }, Kind::Prim(p) => match &**p { V::S(_) => "String", V::F(_) => "Number", V::B(_) => "Boolean", _ => "Object" }, _ => "Object" },
            _ => "Object",
        }
    }
    pub(super) fn descriptor(&mut self, o: &V, k: u32) -> V {
        if let Some(t) = self.fn_obj(o, k) { return self.descriptor(&t, k); }
        if let V::O(m) = o { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); return self.px_gopd(&m, k); } }
        // (значение, перечислимо, записываемо, настраиваемо)
        let mut found: Option<(V, bool, bool, bool)> = None;
        let from_obj = |m: &Rc<RefCell<Obj>>| { let mb = m.borrow(); mb.props.at(k).map(|(_, v)| (v.clone(), !mb.hidden.contains(&k), !mb.is_ro(k), !mb.is_nc(k))) };
        match o {
            V::O(m) => { found = from_obj(m);
                if found.is_none() { let sl = if let Some(V::S(s)) = m.borrow().kind.prim() { Some(s.encode_utf16().count()) } else { None };
                    if let Some(n) = sl { let t = &self.keys[k as usize]; if k == self.k_length { found = Some((V::F(n as f64), false, false, false)); } else if is_index(t) && t.parse::<usize>().unwrap() < n { let v = self.get_prop(o, k); found = Some((v, true, false, false)); } } } }
            V::C(c) => {
                if k == self.kk.prototype && self.fn_has_proto(c) { let pv = self.fn_prototype(c); let m = self.fobj(c); let (w, cf) = { let mb = m.borrow(); (!mb.is_ro(k), !mb.is_nc(k)) }; found = Some((pv, false, w, cf && false)); }
                else { found = c.obj.get().and_then(|m| from_obj(m)); if found.is_none() && (k == self.kk.name || k == self.k_length) { let v = self.get_prop(o, k); found = Some((v, false, false, true)); } }
            }
            V::Re(r) => { found = r.obj.get().and_then(|m| from_obj(m)); if found.is_none() && &*self.keys[k as usize] == "lastIndex" { found = Some((Self::re_last_get(r), false, !Self::re_last_ro(r), false)); } }
            V::A(a) => if self.own_has(o, k) {
                let st = self.arr_st(a);
                let ks = self.keys[k as usize].clone();
                if k != self.k_length && is_index(&ks) {
                    let i: usize = ks.parse().unwrap(); let fl = self.arr_flags(a, i);
                    let raw = match a.borrow().get(i).map(unh) { Some(x) => x, None => self.arr_sparse_at(a, i).unwrap_or(V::U) };
                    found = Some((raw, fl & 2 == 0, fl & 1 == 0 && st < 3, fl & 4 == 0 && st < 2));
                } else if k != self.k_length && self.arr_special(a) {
                    let fl = self.arr_flags(a, usize::MAX - k as usize);
                    let raw = self.arr_extra(a).and_then(|ps| ps.iter().find(|(x, _)| *x == k).map(|x| x.1.clone())).unwrap_or(V::U);
                    found = Some((raw, fl & 2 == 0, fl & 1 == 0 && st < 3, fl & 4 == 0 && st < 2));
                } else {
                let v = self.get_prop(o, k);
                found = Some((v, k != self.k_length, st < 3 && !(k == self.k_length && self.arr_flags(a, usize::MAX - k as usize) & 1 != 0), k != self.k_length && st < 2));
                }
            },
            V::S(_) => if self.own_has(o, k) { let v = self.get_prop(o, k); found = Some((v, k != self.k_length, false, false)); },
            _ => {}
        }
        let Some((v, en, wr, cf)) = found else { return V::U };
        // пространство имён модуля: свойство-геттер ModGet выглядит данными (значение читается сейчас, TDZ даёт ReferenceError)
        let (v, wr) = match &v { V::Acc(acc) if matches!(acc.0, V::Nat(Nat::ModGet(..))) => { let g = self.get_prop(o, k); if self.exc.is_some() { return V::U; } (g, true) } _ => (v, wr) };
        let d = new_o(&self.pr.object, Kind::Plain);
        let (kv, kg, kset, ke, kc, kw) = (self.kk.value, self.kk.get, self.kk.set, self.kk.enumerable, self.kk.configurable, self.kk.writable);
        if let V::O(dm) = &d {
            let mut dm = dm.borrow_mut();
            match v { V::Acc(acc) => { dm.props.push((kg, acc.0.clone())); dm.props.push((kset, acc.1.clone())); } v => { dm.props.push((kv, v)); dm.props.push((kw, V::B(wr))); } }
            dm.props.push((ke, V::B(en))); dm.props.push((kc, V::B(cf)));
        }
        d
    }
    // состояние массива (0 обычный, 1 не расширяется, 2 запечатан, 3 заморожен)
    #[inline] pub(super) fn arr_st(&self, a: &Rc<RefCell<Vec<V>>>) -> u8 {
        if self.arr_state.is_empty() { return 0; }
        match self.arr_state.get(&(Rc::as_ptr(a) as usize)) { Some((w, s)) if w.strong_count() > 0 => *s, _ => 0 }
    }
    // guard: писать в такой массив нельзя (пользовательский freeze/seal); у шаблонных строк только пометка для isFrozen
    // запись в массив по индексу отвергнута? (заморожен — любая; запечатан/не расширяется — только за конец)
    // признаки отдельных элементов массива (defineProperty по индексу): 1 только чтение, 2 не перечислим, 4 не настраиваем, 8 доступ или признаки заданы
    pub(super) fn arr_flags(&self, a: &Rc<RefCell<Vec<V>>>, i: usize) -> u8 {
        if self.arr_attr.is_empty() { return 0; }
        match self.arr_attr.get(&(Rc::as_ptr(a) as usize)) { Some((w, v)) if w.strong_count() > 0 => v.iter().find(|x| x.0 == i).map_or(0, |x| x.1), _ => 0 }
    }
    // есть ли у Array.prototype или Object.prototype числовые свойства: тогда дыры массива читаются с прототипа
    // (пересчёт только когда число свойств изменилось)
    pub(super) fn proto_idx(&mut self) -> bool {
        let (la, lo) = match (&self.pr.array, &self.pr.object) { (V::O(a), V::O(o)) => (a.borrow().props.v.len(), o.borrow().props.v.len()), _ => return false };
        if (la, lo) != (self.pidx.0, self.pidx.1) {
            let has = [&self.pr.array, &self.pr.object].iter().any(|p| matches!(p, V::O(m) if m.borrow().props.v.iter().any(|x| { let t = &self.keys[x.0 as usize]; t.as_bytes().first().map_or(false, |b| b.is_ascii_digit()) && is_index(t) })));
            self.pidx = (la, lo, has);
        }
        self.pidx.2
    }
    pub(super) fn arr_special(&self, a: &Rc<RefCell<Vec<V>>>) -> bool {
        !self.arr_attr.is_empty() && matches!(self.arr_attr.get(&(Rc::as_ptr(a) as usize)), Some((w, v)) if w.strong_count() > 0 && !v.is_empty())
    }
    // уменьшение length: несмываемые (nonconfigurable) элементы не удаляются; false — остановились раньше
    pub(super) fn arr_trim(&mut self, a: &Rc<RefCell<Vec<V>>>, n: usize) -> bool {
        let cur = a.borrow().len(); let mut keep = n;
        for i in (n..cur).rev() { if self.arr_flags(a, i) & 4 != 0 { keep = i + 1; break; } }
        a.borrow_mut().truncate(keep); keep == n
    }
    pub(super) fn arr_set_flags(&mut self, a: &Rc<RefCell<Vec<V>>>, i: usize, f: u8) {
        let key = Rc::as_ptr(a) as usize;
        if f == 0 { if let Some(e) = self.arr_attr.get_mut(&key) { e.1.retain(|x| x.0 != i); } return; }
        if self.arr_attr.len() > 256 { self.arr_attr.retain(|_, e| e.0.strong_count() > 0); }
        let e = self.arr_attr.entry(key).or_insert_with(|| (Rc::downgrade(a), Vec::new()));
        if e.0.strong_count() == 0 { e.0 = Rc::downgrade(a); e.1.clear(); }
        match e.1.iter_mut().find(|x| x.0 == i) { Some(x) => x.1 = f, None => e.1.push((i, f)) }
        if !self.arr_guard_attr { self.arr_guard_attr = true; self.guard_arrs += 1; }
    }
    // логическая длина: у разреженного массива может быть больше, чем у Vec
    pub(super) fn arr_len(&self, a: &Rc<RefCell<Vec<V>>>) -> f64 {
        let n = a.borrow().len() as f64;
        match self.arr_extra(a).and_then(|ps| ps.iter().find(|x| x.0 == SPARSE_LEN)) { Some((_, V::F(f))) => f.max(n), _ => n }
    }
    // значение разреженного элемента с индексом i (только за концом Vec)
    pub(super) fn arr_sparse_at(&self, a: &Rc<RefCell<Vec<V>>>, i: usize) -> Option<V> {
        let ex = self.arr_extra(a)?;
        if i < a.borrow().len() { return None; }
        let s = i.to_string();
        ex.iter().find(|x| x.0 != SPARSE_LEN && &*self.keys[x.0 as usize] == s.as_str()).map(|x| x.1.clone())
    }
    // запись по индексу, который не помещается в плотный Vec: свойство в arr_extra, length = i + 1 если больше
    pub(super) fn arr_sparse_put(&mut self, a: &Rc<RefCell<Vec<V>>>, k: u32, i: usize, v: V) {
        let cur = self.arr_len(a);
        self.arr_set_extra(a, k, v);
        if (i + 1) as f64 > cur { self.arr_set_extra(a, SPARSE_LEN, V::F((i + 1) as f64)); }
    }
    pub(super) fn arr_raw_put(a: &Rc<RefCell<Vec<V>>>, i: usize, v: V) { let mut ab = a.borrow_mut(); if i >= ab.len() { ab.resize(i + 1, V::H); } ab[i] = v; }
    // значения элементов с вызовом геттеров
    pub(super) fn arr_values(&mut self, a: &Rc<RefCell<Vec<V>>>) -> Vec<V> {
        let o = V::A(a.clone()); let raw: Vec<V> = a.borrow().clone();
        raw.into_iter().map(|x| match x { V::H => V::U, V::Acc(g) => self.call_getter(g.0.clone(), &o), x => x }).collect()
    }
    pub(super) fn arr_write_blocked(&mut self, a: &Rc<RefCell<Vec<V>>>, i: usize, cur: usize, v: &V) -> bool {
        if i >= cur && self.arr_flags(a, usize::MAX - self.k_length as usize) & 1 != 0 { let m = format!("Cannot add property {}, object is not extensible", i); if self.ro_fail.is_none() { self.ro_fail = Some(Box::new(m)); } return true; }
        if self.arr_special(a) {
            let cell = a.borrow().get(i).cloned();
            if let Some(V::Acc(acc)) = &cell {
                if matches!(acc.1, V::U) { let m = format!("Cannot set property {} of [object Array] which has only a getter", i); if self.ro_fail.is_none() { self.ro_fail = Some(Box::new(m)); } return true; }
                self.call_setter(acc.1.clone(), &V::A(a.clone()), v.clone()); return true;
            }
            if i < cur && self.arr_flags(a, i) & 1 != 0 { let m = format!("Cannot assign to read only property '{}' of object '[object Array]'", i); if self.ro_fail.is_none() { self.ro_fail = Some(Box::new(m)); } return true; }
        }
        let st = self.arr_st(a); if st == 0 { return false; }
        let hole = i < cur && matches!(a.borrow()[i], V::H);
        let bad = st >= 3 && !hole || (i >= cur || hole) && st >= 1;
        if bad { let m = if i >= cur || hole { format!("Cannot add property {}, object is not extensible", i) } else { format!("Cannot assign to read only property '{}' of object '[object Array]'", i) }; if self.ro_fail.is_none() { self.ro_fail = Some(Box::new(m)); } }
        bad
    }
    pub(super) fn arr_set_st(&mut self, a: &Rc<RefCell<Vec<V>>>, st: u8, guard: bool) {
        if guard { self.guard_arrs += 1; }
        if self.arr_state.len() > 256 { self.arr_state.retain(|_, e| e.0.strong_count() > 0); }
        let e = self.arr_state.entry(Rc::as_ptr(a) as usize).or_insert_with(|| (Rc::downgrade(a), 0));
        e.0 = Rc::downgrade(a); if st > e.1 { e.1 = st; }
    }
    // ObjectDefineProperties: сначала читаются и проверяются все описания, потом свойства определяются
    pub(super) fn define_props(&mut self, o: &V, props: &V) {
        if matches!(props, V::U | V::N) { self.throw_err(1, "Cannot convert undefined or null to object"); return; }
        let mut ks = self.own_keys(props, true); ks.extend(self.own_sym_keys(props, true));
        let mut descs: Vec<(u32, V)> = Vec::new();
        for k in ks {
            let x = self.get_prop(props, k); if self.exc.is_some() { return; }
            if !matches!(x, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) { self.throw_err(1, "Property description must be an object"); return; }
            descs.push((k, x));
        }
        for (k, x) in descs { self.define_by_desc(o, k, &x); if self.exc.is_some() { return; } }
    }
    pub(super) fn define_by_desc(&mut self, o: &V, k: u32, d: &V) {
        if let Some(t) = self.fn_obj(o, k) { return self.define_by_desc(&t, k, d); }
        if !matches!(d, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) { self.throw_err(1, "Property description must be an object"); return; }
        if let V::O(m) = o { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); if !self.px_define(&m, k, d) && self.exc.is_none() { let nm = self.key_disp(k); self.throw_err(1, &format!("'defineProperty' on proxy: trap returned falsish for property '{}'", nm)); } return; } }
        if let V::A(a) = o { if k == self.k_length {
            let lk = usize::MAX - self.k_length as usize; let ro = self.arr_flags(a, lk) & 1 != 0;
            let (xg, xs, xe, xc, xw) = (self.has_prop(d, self.kk.get), self.has_prop(d, self.kk.set), self.has_prop(d, self.kk.enumerable), self.has_prop(d, self.kk.configurable), self.has_prop(d, self.kk.writable));
            if xg || xs { self.throw_err(1, "Cannot redefine property: length"); return; }
            if xe && { let e = self.get_prop(d, self.kk.enumerable); truthy(&e) } { self.throw_err(1, "Cannot redefine property: length"); return; }
            if xc && { let e = self.get_prop(d, self.kk.configurable); truthy(&e) } { self.throw_err(1, "Cannot redefine property: length"); return; }
            let wv = if xw { let e = self.get_prop(d, self.kk.writable); Some(truthy(&e)) } else { None };
            if ro && wv == Some(true) { self.throw_err(1, "Cannot redefine property: length"); return; }
            if ro && self.has_prop(d, self.kk.value) { let nv = self.get_prop(d, self.kk.value); let nn = self.num(&nv); if self.exc.is_some() { return; } if nn != a.borrow().len() as f64 { self.throw_err(1, "Cannot redefine property: length"); return; } }
            if ro { return; }
            let (hv, vd) = (self.has_prop(d, self.kk.value), self.get_prop(d, self.kk.value));
            if hv && self.exc.is_none() { let n = self.num(&vd); if self.exc.is_some() { return; } let cur = a.borrow().len();
                if n < 0.0 || n != n.trunc() || n > 4.0e9 || n as usize > MAX_DENSE { self.throw_err(2, "Invalid array length"); return; }
                if (n as usize) < cur && self.arr_special(a) && !self.arr_trim(a, n as usize) { self.throw_err(1, "Cannot redefine property: length"); return; } }
            if hv && self.exc.is_none() { self.set_prop(o, k, vd); if self.exc.is_some() { return; } }
            if wv == Some(false) { self.arr_set_flags(a, lk, 1 | 4 | 2 | 8); }
            return; } }
        let (kg, kset, kv, ke, kc, kw) = (self.kk.get, self.kk.set, self.kk.value, self.kk.enumerable, self.kk.configurable, self.kk.writable);
        let (hg, hs, hv, he, hc, hw) = (self.has_prop(d, kg), self.has_prop(d, kset), self.has_prop(d, kv), self.has_prop(d, ke), self.has_prop(d, kc), self.has_prop(d, kw));
        let gv = if hg { self.get_prop(d, kg) } else { V::U }; let sv = if hs { self.get_prop(d, kset) } else { V::U };
        if (hg && !matches!(gv, V::U) && !callable(&gv)) { self.throw_err(1, &format!("Getter must be a function: {}", to_s(&gv))); return; }
        if (hs && !matches!(sv, V::U) && !callable(&sv)) { self.throw_err(1, &format!("Setter must be a function: {}", to_s(&sv))); return; }
        if (hg || hs) && (hv || hw) { self.throw_err(1, "Invalid property descriptor. Cannot both specify accessors and a value or writable attribute"); return; }
        let ev = if he { let e = self.get_prop(d, ke); truthy(&e) } else { false };
        let cv = if hc { let e = self.get_prop(d, kc); truthy(&e) } else { false };
        let wv = if hw { let e = self.get_prop(d, kw); truthy(&e) } else { false };
        let vv = if hv { self.get_prop(d, kv) } else { V::U };
        // объект, в котором лежат признаки свойства (у массивов и строк признаков нет)
        let cell: Option<Rc<RefCell<Obj>>> = match o { V::O(m) => Some(m.clone()), V::C(c) => Some(self.fobj(c)), V::Re(r) => Some(self.reobj(r)), _ => None };
        let ai: Option<(Rc<RefCell<Vec<V>>>, usize)> = match o { V::A(a) if k != self.k_length => { let ks = &self.keys[k as usize]; if is_index(ks) { Some((a.clone(), ks.parse().unwrap())) } else { Some((a.clone(), usize::MAX - k as usize)) } } _ => None };
        let existed = self.own_has(o, k);
        let cur: Option<(V, bool, bool, bool)> = if existed { let dsc = self.descriptor(o, k); if matches!(dsc, V::U) { None } else { let (a, b, c, e) = (self.get_prop(&dsc, kv), self.get_prop(&dsc, ke), self.get_prop(&dsc, kw), self.get_prop(&dsc, kc)); let g = self.has_prop(&dsc, kg); let acc = if g { Some((self.get_prop(&dsc, kg), self.get_prop(&dsc, kset))) } else { None }; Some((if let Some((x, y)) = acc { V::Acc(Rc::new((x, y))) } else { a }, truthy(&b), truthy(&c), truthy(&e))) } } else { None };
        if let Some((cvv, cen, cwr, ccf)) = &cur {
            if !*ccf && (cell.is_some() || ai.is_some()) {
                let is_acc = matches!(cvv, V::Acc(_));
                let mut bad = (hc && cv) || (he && ev != *cen);
                if (hg || hs) && !is_acc { bad = true; }
                if (hv || hw) && is_acc { bad = true; }
                if !bad { if let V::Acc(a) = cvv { if (hg && !seq_eq(&gv, &a.0)) || (hs && !seq_eq(&sv, &a.1)) { bad = true; } } else if !*cwr { if (hw && wv) || (hv && !same_value(&vv, cvv)) { bad = true; } } }
                if bad { self.throw_err(1, &format!("Cannot redefine property: {}", self.key_disp(k))); return; }
            }
        } else if let Some((a, _)) = &ai { if self.arr_st(a) >= 1 { self.throw_err(1, &format!("Cannot define property {}, object is not extensible", self.key_disp(k))); return; } } else if let Some(m) = &cell { if m.borrow().no_ext() { self.throw_err(1, &format!("Cannot define property {}, object is not extensible", self.key_disp(k))); return; } }
        let (cur_v, cen, cwr, ccf) = match &cur { Some(x) => (Some(x.0.clone()), x.1, x.2, x.3), None => (None, false, false, false) };
        let en = if he { ev } else { cen }; let cf = if hc { cv } else { ccf };
        if hg || hs || (!hv && !hw && matches!(cur_v, Some(V::Acc(_)))) {
            let old = match &cur_v { Some(V::Acc(a)) => Some((a.0.clone(), a.1.clone())), _ => None };
            let g = if hg { gv } else { old.as_ref().map_or(V::U, |x| x.0.clone()) };
            let s = if hs { sv } else { old.as_ref().map_or(V::U, |x| x.1.clone()) };
            self.n_setters += 1;
            self.define_own(o, k, V::Acc(Rc::new((g, s))), !en);
            if let Some(m) = &cell { let mut mb = m.borrow_mut(); mb.set_flag(k, RO_BIT, false); mb.set_flag(k, NC_BIT, !cf); }
            if let Some((a, i)) = &ai { self.arr_set_flags(a, *i, 8 | if en { 0 } else { 2 } | if cf { 0 } else { 4 }); }
        } else {
            let wr = if hw { wv } else if matches!(cur_v, Some(V::Acc(_))) { false } else { cwr };
            let v = if hv { vv } else if let Some(V::Acc(_)) = cur_v { V::U } else if let Some(c) = cur_v { c } else { V::U };
            if let V::Re(r) = o { if &*self.keys[k as usize] == "lastIndex" { Self::re_last_store(r, v); r.lro.set(!wr); return; } }
            if !wr { self.n_setters += 1; }
            self.define_own(o, k, v, !en);
            if let Some(m) = &cell { let mut mb = m.borrow_mut(); mb.set_flag(k, RO_BIT, !wr); mb.set_flag(k, NC_BIT, !cf); }
            if let Some((a, i)) = &ai { let f = (if wr { 0 } else { 1 }) | if en { 0 } else { 2 } | if cf { 0 } else { 4 }; self.arr_set_flags(a, *i, if f == 0 { 0 } else { f | 8 }); }
        }
    }
    // ошибка при смене прототипа: нерасширяемый объект или цикл в цепочке
    pub(super) fn proto_set_error(&self, o: &V, p: &V) -> Option<&'static str> {
        if let V::O(m) = o { if !m.borrow().hidden.is_empty() && m.borrow().hidden.contains(&NOEXT) && !same_value(&m.borrow().proto, p) { return Some("#<Object> is not extensible"); } }
        let mut cur = p.clone();
        for _ in 0..100000 { if matches!(cur, V::N | V::U) { return None; } if same_ref(&cur, o) { return Some("Cyclic __proto__ value"); } cur = self.proto_of(&cur); }
        None
    }
    // список аргументов из array-like объекта; не объект — TypeError (Reflect.apply/construct)
    pub(super) fn list_from(&mut self, v: &V) -> Option<Vec<V>> {
        if !matches!(v, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) { self.throw_err(1, "CreateListFromArrayLike called on non-object"); return None; }
        let r = self.arr_like(v); if self.exc.is_some() { None } else { r }
    }
    // цель Reflect.* должна быть объектом
    pub(super) fn r_obj(&mut self, v: &V) -> bool {
        if matches!(v, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) { return true; }
        self.throw_err(1, "Reflect method called on non-object"); false
    }
    pub(super) fn prop_key(&mut self, v: &V) -> u32 {
        match v {
            V::Sym(k) => *k,
            V::O(_) | V::A(_) | V::C(_) | V::Re(_) => { let p = self.to_prim(v, true); match &p { V::Sym(k) => *k, p => { let s = self.to_str(p); self.ks(&s) } } }
            v => { let s = self.to_str(v); self.ks(&s) }
        }
    }

}

pub(super) fn same_value(a: &V, b: &V) -> bool { match (a, b) { (V::F(p), V::F(q)) => (p.is_nan() && q.is_nan()) || (p == q && p.is_sign_negative() == q.is_sign_negative()), _ => seq_eq(a, b) } }
pub(super) fn same_ref(a: &V, b: &V) -> bool { match (a, b) { (V::O(x), V::O(y)) => Rc::ptr_eq(x, y), (V::C(x), V::C(y)) => Rc::ptr_eq(x, y), _ => false } }
