// Свойства объектов: чтение, запись, прототипы, дескрипторы, перечисление ключей.
use super::*;

// Массив плотный (Vec): гигантский индекс или длина съели бы гигабайты. Предел длины и предел «дыры» за концом.
pub(super) const MAX_DENSE: usize = 1 << 25;
#[inline(always)]
pub(super) fn arr_grow_ok(cur: usize, new_len: usize) -> bool { new_len <= MAX_DENSE && new_len <= cur + (1 << 23) }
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
                        let p = { let mb = m.borrow(); if let Kind::Proxy(_) = &mb.kind { drop(mb); return self.px_get(m, k, o); } if k == self.k_length { if let Kind::Prim(V::S(s)) = &mb.kind { return V::F(s.encode_utf16().count() as f64); } }
                            if let Kind::Typed(t) = &mb.kind { let ks = &self.keys[k as usize]; if is_index(ks) { return t.get(ks.parse().unwrap_or(usize::MAX)); } } mb.proto.clone() };
                        self.lookup(p, k, o)
                    }
                }
            }
            V::A(a) => {
                if k == self.k_length { return V::F(a.borrow().len() as f64); }
                let t = &self.keys[k as usize];
                if t.as_bytes().first().map_or(false, |b| b.is_ascii_digit()) && is_index(t) { let i: usize = t.parse().unwrap(); return a.borrow().get(i).map_or(V::U, unh); }
                if let Some(ps) = self.arr_extra(a) { if let Some((_, v)) = ps.iter().find(|(x, _)| *x == k) { let v = v.clone(); return if let V::Acc(acc) = v { self.call_getter(acc.0.clone(), o) } else { v }; } }
                let p = self.pr.array.clone(); self.lookup(p, k, o)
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
                let p = match c.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.function.clone() };
                let r = self.lookup(p, k, o);
                if matches!(r, V::U) && k == self.k_length { return V::F(self.fns[c.fid as usize].nparams as f64); }
                if k == self.kk.name && c.obj.get().map_or(true, |m| !m.borrow().props.pos(k).is_some()) { let n = self.fns[c.fid as usize].name; return V::S(if n == u32::MAX { "".into() } else { self.keys[n as usize].clone() }); }
                r
            }
            V::Re(r) => match &*self.keys[k as usize] {
                "lastIndex" => V::F(r.last.get() as f64),
                "source" => V::S(r.pat.clone()), "flags" => V::S(r.flags.clone()), "global" => V::B(r.flags.contains('g')),
                "ignoreCase" => V::B(r.flags.contains('i')), "multiline" => V::B(r.flags.contains('m')), "sticky" => V::B(r.flags.contains('y')), "unicode" => V::B(r.flags.contains('u')), "dotAll" => V::B(r.flags.contains('s')), "hasIndices" => V::B(r.flags.contains('d')), "unicodeSets" => V::B(r.flags.contains('v')),
                _ => { let p = match r.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.regexp.clone() }; self.lookup(p, k, o) }
            },
            V::Nat(n) if k == self.kk.name || k == self.k_length => {
                if k == self.kk.name { if let Some(&nk) = self.nat_names.get(n) { return V::S(self.keys[nk as usize].clone()); } }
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
        for _ in 0..10000 {
            let nx = match &p {
                V::O(m) => {
                    let mb = m.borrow();
                    if let Some((_, v)) = mb.props.at(k) { let v = v.clone(); drop(mb); return match v { V::Acc(a) => self.call_getter(a.0.clone(), recv), v => v }; }
                    if let Kind::Proxy(_) = &mb.kind { drop(mb); let m = m.clone(); return self.px_get(&m, k, recv); }
                    mb.proto.clone()
                }
                V::C(c) => match c.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.function.clone() },
                _ => return V::U,
            };
            p = nx;
        }
        V::U
    }
    pub(super) fn call_setter(&mut self, s: V, recv: &V, v: V) { if matches!(s, V::U) { return; } let _ = self.call_fn(&s, recv.clone(), vec![v]); }
    pub(super) fn set_prop(&mut self, o: &V, k: u32, v: V) {
        match o {
            V::O(m) => {
                let mut px = false;
                let acc = {
                    let mut mb = m.borrow_mut();
                    let fz = !mb.hidden.is_empty() && mb.hidden.iter().any(|&h| h == FROZEN || h == (k | RO));
                    match mb.props.at_mut(k) { Some(x) => { if let V::Acc(a) = &x.1 { Some(a.1.clone()) } else { if !fz { x.1 = v; } return; } } None => { px = matches!(mb.kind, Kind::Proxy(_)); None } }
                };
                if let Some(st) = acc { self.call_setter(st, o, v); return; }
                if px { self.px_set(m, k, v, o); return; }
                if self.n_setters > 0 || k == self.kk.proto { if let Some(st) = self.find_setter(o, k) { self.call_setter(st, o, v); return; } }
                let mut mb = m.borrow_mut(); if !mb.hidden.is_empty() && mb.hidden.contains(&NOEXT) { return; } mb.props.push((k, v));
            }
            V::A(a) => {
                if k == self.k_length {
                    let n = self.num(&v); let cur = a.borrow().len(); if n < 0.0 || n != n.trunc() || n > 4.0e9 || n as usize > MAX_DENSE { self.throw_err(2, "Invalid array length"); return; }
                    a.borrow_mut().resize(n as usize, V::H); return;
                }
                let t = &self.keys[k as usize];
                if is_index(t) { let i: usize = t.parse().unwrap(); let cur = a.borrow().len(); if i >= cur && !arr_grow_ok(cur, i.saturating_add(1)) { return; } let mut ab = a.borrow_mut(); if i >= ab.len() { ab.resize(i + 1, V::H); } ab[i] = v; return; }
                let a = a.clone(); self.arr_set_extra(&a, k, v);
            }
            V::C(c) => { if k == self.kk.prototype { self.define_own(o, k, v, true); return; } let m = self.fobj(c); let mo = V::O(m); self.set_prop(&mo, k, v) }
            V::Re(r) if &*self.keys[k as usize] == "lastIndex" => r.last.set(to_n(&v).max(0.0) as usize),
            V::Re(r) => { let m = self.reobj(r); let mo = V::O(m); self.set_prop(&mo, k, v) }
            V::U | V::N => {
                let msg = format!("Cannot set properties of {} (setting '{}')", if matches!(o, V::U) { "undefined" } else { "null" }, self.key_disp(k));
                self.throw_err(1, &msg);
            }
            _ => {}
        }
    }
    pub(super) fn init_acc(&mut self, o: &V, k: u32, set: u32, f: V) {
        let fo; let o = if let V::C(c) = o { fo = V::O(self.fobj(c)); &fo } else { o };
        let V::O(m) = o else { return };
        let mut mb = m.borrow_mut();
        let old = mb.props.pos(k);
        let (g, st) = match old.map(|i| &mb.props[i].1) { Some(V::Acc(a)) => (a.0.clone(), a.1.clone()), _ => (V::U, V::U) };
        let acc = if set == 1 { self.n_setters += 1; (g, f) } else { (f, st) };
        let nv = V::Acc(Rc::new(acc));
        match old { Some(i) => *mb.props.val_mut(i) = nv, None => mb.props.push((k, nv)) }
    }
    pub(super) fn get_elem(&mut self, o: &V, k: &V) -> V {
        match (o, self.elem_key(k)) {
            (V::A(a), Ok(i)) => a.borrow().get(i).map_or(V::U, unh),
            (V::S(s), Ok(i)) => s.encode_utf16().nth(i).map_or(V::U, |u| V::S(String::from_utf16_lossy(&[u]).into())),
            (V::O(m), Ok(i)) if matches!(m.borrow().kind, Kind::Typed(_)) => { if let Kind::Typed(t) = &m.borrow().kind { t.get(i) } else { V::U } }
            (_, Ok(i)) => { let k = self.key(i.to_string().into()); self.get_prop(o, k) }
            (_, Err(k)) => self.get_prop(o, k),
        }
    }
    #[inline(always)]
    pub(super) fn get_elem_fast(&mut self, o: &V, k: &V) -> V {
        match (o, k) {
            (V::A(arr), V::F(x)) if *x >= 0.0 && *x == x.trunc() && *x < 4.0e9 => arr.borrow().get(*x as usize).map_or(V::U, unh),
            _ => self.get_elem(o, k),
        }
    }
    #[inline(always)]
    pub(super) fn set_elem_fast(&mut self, o: &V, k: &V, v: V) {
        match (o, k) {
            (V::A(arr), V::F(x)) if *x >= 0.0 && *x == x.trunc() && *x < 4.0e9 => {
                let i = *x as usize; let cur = arr.borrow().len();
                if i >= cur && !arr_grow_ok(cur, i + 1) { return; }
                let mut arr = arr.borrow_mut();
                if i < arr.len() { set_v(&mut arr[i], v) } else { arr.resize(i + 1, V::H); arr[i] = v; }
            }
            _ => self.set_elem(o, k, v),
        }
    }
    pub(super) fn set_elem(&mut self, o: &V, k: &V, v: V) {
        match (o, self.elem_key(k)) {
            (V::A(a), Ok(i)) => { let cur = a.borrow().len(); if i >= cur && !arr_grow_ok(cur, i.saturating_add(1)) { return; } let mut a = a.borrow_mut(); if i >= a.len() { a.resize(i + 1, V::H); } a[i] = v; }
            (V::O(m), Ok(i)) if matches!(m.borrow().kind, Kind::Typed(_)) => { let t = if let Kind::Typed(t) = &m.borrow().kind { t.clone() } else { unreachable!() }; let x = self.ta_conv(t.t, &v); t.set(i, x); }
            (_, Ok(i)) => { let k = self.key(i.to_string().into()); self.set_prop(o, k, v) }
            (_, Err(k)) => self.set_prop(o, k, v),
        }
    }
    pub(super) fn proto_of(&self, v: &V) -> V {
        match v {
            V::O(o) => o.borrow().proto.clone(),
            V::C(c) => c.obj.get().map_or(self.pr.function.clone(), |o| o.borrow().proto.clone()),
            V::A(_) => self.pr.array.clone(), V::Nat(_) => self.pr.function.clone(), V::Re(r) => r.obj.get().map_or(self.pr.regexp.clone(), |o| o.borrow().proto.clone()),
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
        let f = match f { V::O(o) => match &o.borrow().kind { Kind::Bound(b) => b.0.clone(), _ => f.clone() }, _ => f.clone() };
        let p = self.get_prop(&f, self.kk.prototype);
        if !matches!(v, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { return V::B(false); }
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
    pub(super) fn own_has(&mut self, o: &V, k: u32) -> bool {
        match o {
            V::O(m) => { let mb = m.borrow(); if mb.props.pos(k).is_some() { return true; } if let Kind::Proxy(p) = &mb.kind { let t = p.0.clone(); drop(mb); return self.own_has(&t, k); } false }
            V::C(c) => k == self.kk.prototype || c.obj.get().map_or(false, |m| m.borrow().props.pos(k).is_some()),
            V::Re(r) => &*self.keys[k as usize] == "lastIndex" || r.obj.get().map_or(false, |m| m.borrow().props.pos(k).is_some()),
            V::A(a) => k == self.k_length || { let s = &self.keys[k as usize]; is_index(s) && s.parse::<usize>().ok().and_then(|i| a.borrow().get(i).map(|x| !matches!(x, V::H))).unwrap_or(false) } || self.arr_extra(a).map_or(false, |ps| ps.iter().any(|(x, _)| *x == k)),
            V::S(s) => k == self.k_length || { let t = &self.keys[k as usize]; is_index(t) && t.parse::<usize>().unwrap() < s.encode_utf16().count() },
            _ => false,
        }
    }
    pub(super) fn op_in(&mut self, k: &V, o: &V) -> V {
        if !matches!(o, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { return self.throw_err(1, "Cannot use 'in' operator to search for a key in a non-object"); }
        let kid = match self.elem_key(k) { Ok(i) => { if let V::A(a) = o { return V::B(a.borrow().get(i).map_or(false, |x| !matches!(x, V::H))); } self.ks(&i.to_string()) } Err(k) => k };
        V::B(self.has_prop(o, kid))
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
    pub(super) fn fobj(&self, c: &Rc<Clo>) -> Rc<RefCell<Obj>> {
        c.obj.get_or_init(|| Rc::new(RefCell::new(Obj { props: Props::default(), proto: self.pr.function.clone(), kind: Kind::Plain, hidden: Hidden::new() }))).clone()
    }
    pub(super) fn fn_prototype(&mut self, c: &Rc<Clo>) -> V {
        let o = self.fobj(c); let kp = self.kk.prototype;
        if let Some((_, v)) = o.borrow().props.at(kp) { return v.clone(); }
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
                V::O(m) => { let mb = m.borrow(); if let Some((_, v)) = mb.props.at(k) { return if let V::Acc(a) = v { Some(a.1.clone()) } else { None }; } mb.proto.clone() }
                V::C(c) => match c.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.function.clone() },
                _ => return None,
            };
            p = nx;
        }
        None
    }
    pub(super) fn define_own(&mut self, o: &V, k: u32, v: V, hidden: bool) {
        let m = match o { V::O(m) => m.clone(), V::C(c) => self.fobj(c), V::Re(r) => self.reobj(r), V::A(a) => { let a = a.clone(); return self.set_elem(&V::A(a), &V::S(self.keys[k as usize].clone()), v); } _ => return };
        let mut mb = m.borrow_mut();
        match mb.props.at_mut(k) { Some(x) => x.1 = v, None => mb.props.push((k, v)) }
        if hidden { if !mb.hidden.contains(&k) { mb.hidden.push(k) } } else { mb.hidden.retain(|x| *x != k) }
    }
    // собственные ключи: целые по возрастанию, затем строки в порядке добавления; символьные пропускаются
    pub(super) fn own_keys(&mut self, o: &V, enum_only: bool) -> Vec<u32> {
        let raw: Vec<u32> = match o {
            V::O(m) if matches!(m.borrow().kind, Kind::Proxy(_)) => { let m = m.clone(); self.px_own_keys(&m, enum_only) }
            V::O(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() }
            V::C(c) => match c.obj.get() { Some(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() } None => vec![] },
            V::Re(r) => match r.obj.get() { Some(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() } None => vec![] },
            V::A(a) => { let idx: Vec<usize> = a.borrow().iter().enumerate().filter(|(_, x)| !matches!(x, V::H)).map(|(i, _)| i).collect(); let mut v: Vec<u32> = idx.into_iter().map(|i| self.ks(&i.to_string())).collect(); if let Some(ps) = self.arr_extra(a) { v.extend(ps.iter().map(|x| x.0)) } if !enum_only { v.push(self.k_length) } v }
            V::S(s) => (0..s.encode_utf16().count()).map(|i| self.ks(&i.to_string())).collect(),
            _ => vec![],
        };
        let mut ints: Vec<(u64, u32)> = Vec::new(); let mut rest = Vec::new();
        for k in raw { if self.sym_key(k) { continue; } let s = &self.keys[k as usize]; if is_index(s) { ints.push((s.parse().unwrap(), k)) } else { rest.push(k) } }
        if ints.is_empty() { return rest; }
        ints.sort(); let mut out: Vec<u32> = ints.into_iter().map(|x| x.1).collect(); out.extend(rest); out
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
            V::O(o) => match &o.borrow().kind { Kind::Proxy(p) => self.obj_tag(&p.0), Kind::Fn(_) | Kind::Bound(_) | Kind::NatD(..) => "Function", Kind::Promise(_) => "Promise", Kind::Err => "Error", Kind::Date(_) => "Date", Kind::Map(_) => "Map", Kind::Set(_) => "Set", Kind::Iter(..) => "Array Iterator", _ => "Object" },
            _ => "Object",
        }
    }
    pub(super) fn descriptor(&mut self, o: &V, k: u32) -> V {
        if let V::O(m) = o { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); return self.px_gopd(&m, k); } }
        let (mut wr, mut cf) = (true, true);
        if let V::O(m) = o { let mb = m.borrow(); if !mb.hidden.is_empty() { let fz = mb.hidden.contains(&FROZEN); wr = !(fz || mb.hidden.contains(&(k | RO))); cf = !fz; } }
        let found: Option<(V, bool)> = match o {
            V::O(m) => { let mb = m.borrow(); mb.props.at(k).map(|(_, v)| (v.clone(), !mb.hidden.contains(&k))) }
            V::C(c) => { if k == self.kk.prototype { Some((self.fn_prototype(c), false)) } else { c.obj.get().and_then(|m| { let mb = m.borrow(); mb.props.at(k).map(|(_, v)| (v.clone(), !mb.hidden.contains(&k))) }) } }
            V::A(_) | V::S(_) => if self.own_has(o, k) { let v = self.get_prop(o, k); Some((v, k != self.k_length)) } else { None },
            _ => None,
        };
        let Some((v, en)) = found else { return V::U };
        let d = new_o(&self.pr.object, Kind::Plain);
        let (kv, kg, kset, ke, kc, kw) = (self.kk.value, self.kk.get, self.kk.set, self.kk.enumerable, self.kk.configurable, self.kk.writable);
        if let V::O(dm) = &d {
            let mut dm = dm.borrow_mut();
            match v { V::Acc(acc) => { dm.props.push((kg, acc.0.clone())); dm.props.push((kset, acc.1.clone())); } v => { dm.props.push((kv, v)); dm.props.push((kw, V::B(wr))); } }
            dm.props.push((ke, V::B(en))); dm.props.push((kc, V::B(cf)));
        }
        d
    }
    pub(super) fn define_by_desc(&mut self, o: &V, k: u32, d: &V) {
        if !matches!(d, V::O(_)) { self.throw_err(1, "Property description must be an object"); return; }
        if let V::O(m) = o { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); if !self.px_define(&m, k, d) && self.exc.is_none() { let nm = self.key_disp(k); self.throw_err(1, &format!("'defineProperty' on proxy: trap returned falsish for property '{}'", nm)); } return; } }
        let (kg, kset, kv, ke) = (self.kk.get, self.kk.set, self.kk.value, self.kk.enumerable);
        let hg = self.has_prop(d, kg); let hs = self.has_prop(d, kset);
        let existed = self.own_has(o, k);
        if let V::O(m) = o { let mb = m.borrow(); if !mb.hidden.is_empty() {
            let (ne, fz) = (mb.hidden.contains(&NOEXT), mb.hidden.contains(&FROZEN)); drop(mb);
            if (ne && !existed) || (fz && existed) { let nm = self.keys[k as usize].to_string(); self.throw_err(1, &if existed { format!("Cannot redefine property: {}", nm) } else { format!("Cannot define property {}, object is not extensible", nm) }); return; }
        } }
        let en = if self.has_prop(d, ke) { let e = self.get_prop(d, ke); truthy(&e) } else if existed { match o { V::O(m) => !m.borrow().hidden.contains(&k), _ => true } } else { false };
        if hg || hs {
            let old = match o { V::O(m) => m.borrow().props.at(k).and_then(|(_, v)| if let V::Acc(a) = v { Some((a.0.clone(), a.1.clone())) } else { None }), _ => None };
            let g = if hg { self.get_prop(d, kg) } else { old.as_ref().map_or(V::U, |x| x.0.clone()) };
            let s = if hs { self.get_prop(d, kset) } else { old.as_ref().map_or(V::U, |x| x.1.clone()) };
            if !matches!(s, V::U) { self.n_setters += 1; }
            self.define_own(o, k, V::Acc(Rc::new((g, s))), !en);
        } else {
            let v = if self.has_prop(d, kv) { self.get_prop(d, kv) } else if existed { self.get_prop(o, k) } else { V::U };
            let kw = self.kk.writable; let ro_old = if let V::O(m) = o { m.borrow().hidden.contains(&(k | RO)) } else { false };
            let wr = if self.has_prop(d, kw) { let w = self.get_prop(d, kw); truthy(&w) } else if existed { !ro_old } else { false };
            self.define_own(o, k, v, !en);
            if let V::O(m) = o { let mut mb = m.borrow_mut(); mb.hidden.retain(|x| *x != (k | RO)); if !wr { mb.hidden.push(k | RO); } }
        }
    }
    // ошибка при смене прототипа: нерасширяемый объект или цикл в цепочке
    pub(super) fn proto_set_error(&self, o: &V, p: &V) -> Option<&'static str> {
        if let V::O(m) = o { if !m.borrow().hidden.is_empty() && m.borrow().hidden.contains(&NOEXT) && !same_ref(&m.borrow().proto, p) { return Some("#<Object> is not extensible"); } }
        let mut cur = p.clone();
        for _ in 0..100000 { if matches!(cur, V::N | V::U) { return None; } if same_ref(&cur, o) { return Some("Cyclic __proto__ value"); } cur = self.proto_of(&cur); }
        None
    }
    pub(super) fn prop_key(&mut self, v: &V) -> u32 { match v { V::Sym(k) => *k, v => { let s = self.to_str(v); self.ks(&s) } } }

}

pub(super) fn same_ref(a: &V, b: &V) -> bool { match (a, b) { (V::O(x), V::O(y)) => Rc::ptr_eq(x, y), (V::C(x), V::C(y)) => Rc::ptr_eq(x, y), _ => false } }
