// Proxy и согласованность Reflect: ловушки get/set/has/deleteProperty/ownKeys/getOwnPropertyDescriptor/defineProperty/
// getPrototypeOf/apply/construct. Прокси — обычный объект с видом Kind::Proxy(цель, обработчик); горячий путь свойств
// его не знает: проверка стоит только там, где свойство не нашлось (промах), так что чтение и запись своих полей не замедляются.
use super::*;
use super::object::{same_ref, same_value};

// бит «только для чтения» у ключа в списке hidden (рядом с метками FROZEN и NOEXT)

pub(super) fn is_proxy(v: &V) -> bool { matches!(v, V::O(o) if matches!(o.borrow().kind, Kind::Proxy(_))) }
// цель прокси, пока это прокси (для Array.isArray и подписи типа)
pub(super) fn proxy_target(v: &V) -> V {
    let mut cur = v.clone();
    for _ in 0..64 { let nx = match &cur { V::O(o) => match &o.borrow().kind { Kind::Proxy(p) => Some(p.0.clone()), _ => None }, _ => None }; match nx { Some(x) => cur = x, None => break } }
    cur
}

impl VM {
    pub(super) fn key_v(&self, k: u32) -> V { if self.sym_key(k) { V::Sym(k) } else { V::S(self.keys[k as usize].clone()) } }
    // (цель, обработчик, ловушка); None — брошено исключение (прокси отозван или чтение ловушки упало)
    fn px_trap(&mut self, m: &Rc<RefCell<Obj>>, name: &str) -> Option<(V, V, V)> {
        let (t, h) = match &m.borrow().kind { Kind::Proxy(p) => (p.0.clone(), p.1.clone()), _ => return None };
        if matches!(h, V::N) { self.throw_err(1, &format!("Cannot perform '{}' on a proxy that has been revoked", name)); return None; }
        let kn = self.ks(name); let tr = self.get_prop(&h, kn); if self.exc.is_some() { return None; }
        if !matches!(tr, V::U | V::N) && !callable(&tr) { self.throw_err(1, &format!("{} is not a function", name)); return None; }
        Some((t, h, tr))
    }
    pub(super) fn px_get(&mut self, m: &Rc<RefCell<Obj>>, k: u32, recv: &V) -> V {
        let Some((t, h, tr)) = self.px_trap(m, "get") else { return V::U };
        if matches!(tr, V::U | V::N) { return self.get_prop_recv(&t, k, recv); }
        let kv = self.key_v(k);
        self.call_fn(&tr, h, vec![t, kv, recv.clone()]).unwrap_or(V::U)
    }
    pub(super) fn px_set(&mut self, m: &Rc<RefCell<Obj>>, k: u32, v: V, recv: &V) -> bool {
        let Some((t, h, tr)) = self.px_trap(m, "set") else { return false };
        if matches!(tr, V::U | V::N) { let r = if is_proxy(recv) { None } else { Some(recv) }; return self.reflect_set(&t, k, v, r); }
        let kv = self.key_v(k);
        match self.call_fn(&tr, h, vec![t, kv, v, recv.clone()]) { Some(r) => truthy(&r), None => false }
    }
    pub(super) fn px_has(&mut self, m: &Rc<RefCell<Obj>>, k: u32) -> bool {
        let Some((t, h, tr)) = self.px_trap(m, "has") else { return false };
        if matches!(tr, V::U | V::N) { return self.has_prop(&t, k); }
        let kv = self.key_v(k);
        match self.call_fn(&tr, h, vec![t, kv]) { Some(r) => truthy(&r), None => false }
    }
    pub(super) fn px_delete(&mut self, m: &Rc<RefCell<Obj>>, k: u32) -> bool {
        let Some((t, h, tr)) = self.px_trap(m, "deleteProperty") else { return false };
        if matches!(tr, V::U | V::N) { return self.del_prop(&t, k); }
        let kv = self.key_v(k);
        match self.call_fn(&tr, h, vec![t, kv]) { Some(r) => truthy(&r), None => false }
    }
    // все собственные ключи, которые вернула ловушка (включая символы); без ловушки — ключи цели
    pub(super) fn px_own_keys_all(&mut self, m: &Rc<RefCell<Obj>>) -> Vec<u32> {
        let Some((t, h, tr)) = self.px_trap(m, "ownKeys") else { return vec![] };
        if matches!(tr, V::U | V::N) {
            let mut ks = self.own_keys(&t, false);
            if let V::O(tm) = &t { let syms: Vec<u32> = tm.borrow().props.iter().map(|x| x.0).filter(|k| self.sym_key(*k) && !self.keys[*k as usize].starts_with("\u{1}#")).collect(); ks.extend(syms); }
            return ks;
        }
        let Some(r) = self.call_fn(&tr, h, vec![t]) else { return vec![] };
        let Some(items) = self.arr_like(&r) else { return vec![] };
        let mut out = Vec::new();
        for x in items { match x { V::Sym(k) => out.push(k), V::S(s) => out.push(self.ks(&s)), _ => { self.throw_err(1, "ownKeys trap result must be an array of strings or symbols"); return vec![]; } } }
        out
    }
    pub(super) fn px_own_keys(&mut self, m: &Rc<RefCell<Obj>>, enum_only: bool) -> Vec<u32> {
        let all = self.px_own_keys_all(m);
        if !enum_only || self.exc.is_some() { return all; }
        let mut out = Vec::new();
        for k in all {
            if self.sym_key(k) { continue; }
            let d = self.px_gopd(m, k); if self.exc.is_some() { return out; }
            if matches!(d, V::O(_)) { let ke = self.kk.enumerable; let e = self.get_prop(&d, ke); if truthy(&e) { out.push(k); } }
        }
        out
    }
    pub(super) fn px_gopd(&mut self, m: &Rc<RefCell<Obj>>, k: u32) -> V {
        let Some((t, h, tr)) = self.px_trap(m, "getOwnPropertyDescriptor") else { return V::U };
        if matches!(tr, V::U | V::N) { return self.descriptor(&t, k); }
        let kv = self.key_v(k);
        self.call_fn(&tr, h, vec![t, kv]).unwrap_or(V::U)
    }
    pub(super) fn px_define(&mut self, m: &Rc<RefCell<Obj>>, k: u32, d: &V) -> bool {
        let Some((t, h, tr)) = self.px_trap(m, "defineProperty") else { return false };
        if matches!(tr, V::U | V::N) { self.define_by_desc(&t, k, d); return self.exc.is_none(); }
        let kv = self.key_v(k);
        match self.call_fn(&tr, h, vec![t, kv, d.clone()]) { Some(r) => truthy(&r), None => false }
    }
    pub(super) fn px_get_proto(&mut self, m: &Rc<RefCell<Obj>>) -> V {
        let Some((t, h, tr)) = self.px_trap(m, "getPrototypeOf") else { return V::U };
        if matches!(tr, V::U | V::N) { return self.get_proto(&t); }
        let Some(r) = self.call_fn(&tr, h, vec![t.clone()]) else { return V::U };
        if !matches!(r, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_) | V::N) { return self.throw_err(1, "'getPrototypeOf' on proxy: trap returned neither object nor null"); }
        if !self.is_extensible(&t) { if self.exc.is_some() { return V::U; } let tp = self.get_proto(&t); if !same_value(&tp, &r) { return self.throw_err(1, "'getPrototypeOf' on proxy: proxy target is non-extensible but the trap did not return its actual prototype"); } }
        r
    }
    // прототип с учётом прокси
    pub(super) fn get_proto(&mut self, o: &V) -> V {
        if let V::O(m) = o { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); return self.px_get_proto(&m); } }
        self.proto_of(o)
    }
    // расширяемость с учётом прокси
    pub(super) fn is_extensible(&mut self, o: &V) -> bool {
        match o {
            V::O(m) => { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); return self.px_is_ext(&m); } !m.borrow().no_ext() }
            V::C(c) => c.obj.get().map_or(true, |m| !m.borrow().no_ext()),
            V::Re(r) => r.obj.get().map_or(true, |m| !m.borrow().no_ext()),
            V::Nat(n) => self.nat_objs.get(n).map_or(true, |m| !m.borrow().no_ext()),
            V::A(a) => self.arr_st(a) == 0,
            _ => false,
        }
    }
    // preventExtensions с учётом прокси; результат «получилось»
    pub(super) fn prevent_ext(&mut self, x: &V) -> bool {
        if let V::O(m) = x { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); return self.px_prevent_ext(&m); } }
        let cell = match x { V::O(o) => Some(o.clone()), V::C(c) => Some(self.fobj(c)), V::Re(r) => Some(self.reobj(r)), V::Nat(n) => Some(self.nat_obj(*n)), _ => None };
        if let Some(o) = cell { let mut ob = o.borrow_mut(); if !ob.hidden.contains(&NOEXT) { ob.hidden.push(NOEXT) } }
        if let V::A(arr) = x { self.arr_set_st(arr, 1, true); }
        true
    }
    // setPrototypeOf с учётом прокси; false — нельзя (не расширяем, цикл)
    pub(super) fn set_proto(&mut self, o: &V, p: &V) -> bool {
        if let V::O(m) = o { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); return self.px_set_proto(&m, p); } }
        if self.proto_set_error(o, p).is_some() { return false; }
        if !self.is_extensible(o) && !same_value(&self.proto_of(o), p) { return false; }
        match o { V::O(m) => m.borrow_mut().proto = p.clone(), V::C(c) => self.fobj(c).borrow_mut().proto = p.clone(), V::Re(r) => self.reobj(r).borrow_mut().proto = p.clone(), V::A(x) => self.set_arr_proto(x, p.clone()), _ => {} }
        true
    }
    pub(super) fn px_is_ext(&mut self, m: &Rc<RefCell<Obj>>) -> bool {
        let Some((t, h, tr)) = self.px_trap(m, "isExtensible") else { return false };
        if matches!(tr, V::U | V::N) { return self.is_extensible(&t); }
        let Some(r) = self.call_fn(&tr, h, vec![t.clone()]) else { return false };
        let r = truthy(&r);
        let te = self.is_extensible(&t); if self.exc.is_some() { return false; }
        if r != te { self.throw_err(1, &format!("'isExtensible' on proxy: trap result does not reflect extensibility of proxy target (which is '{}')", te)); return false; }
        r
    }
    pub(super) fn px_prevent_ext(&mut self, m: &Rc<RefCell<Obj>>) -> bool {
        let Some((t, h, tr)) = self.px_trap(m, "preventExtensions") else { return false };
        if matches!(tr, V::U | V::N) { return self.prevent_ext(&t); }
        let Some(r) = self.call_fn(&tr, h, vec![t.clone()]) else { return false };
        if !truthy(&r) { return false; }
        if self.is_extensible(&t) { if self.exc.is_none() { self.throw_err(1, "'preventExtensions' on proxy: trap returned truish but the proxy target is extensible"); } return false; }
        true
    }
    pub(super) fn px_set_proto(&mut self, m: &Rc<RefCell<Obj>>, p: &V) -> bool {
        let Some((t, h, tr)) = self.px_trap(m, "setPrototypeOf") else { return false };
        if matches!(tr, V::U | V::N) { return self.set_proto(&t, p); }
        let Some(r) = self.call_fn(&tr, h, vec![t.clone(), p.clone()]) else { return false };
        if !truthy(&r) { return false; }
        if !self.is_extensible(&t) { if self.exc.is_some() { return false; } let tp = self.get_proto(&t); if !same_value(&tp, p) { self.throw_err(1, "'setPrototypeOf' on proxy: trap returned truish for setting a new prototype on the non-extensible proxy target"); return false; } }
        true
    }
    pub(super) fn px_call(&mut self, m: &Rc<RefCell<Obj>>, this: V, args: Vec<V>) -> V {
        let Some((t, h, tr)) = self.px_trap(m, "apply") else { return V::U };
        if matches!(tr, V::U | V::N) { return self.call_fn(&t, this, args).unwrap_or(V::U); }
        self.call_fn(&tr, h, vec![t, this, arr(args)]).unwrap_or(V::U)
    }
    pub(super) fn px_construct(&mut self, m: &Rc<RefCell<Obj>>, args: Vec<V>, nt: V) -> V {
        let Some((t, h, tr)) = self.px_trap(m, "construct") else { return V::U };
        if matches!(tr, V::U | V::N) { return self.construct_with(t.clone(), args, t); }
        let Some(r) = self.call_fn(&tr, h, vec![t, arr(args), nt]) else { return V::U };
        if !matches!(r, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { return self.throw_err(1, "proxy [[Construct]] must return an object"); }
        r
    }
    // new f(...args) с заданным new.target: общий путь для Reflect.construct и прокси без ловушки construct
    /// IsConstructor: встроенные функции-методы, стрелки, генераторы и async не конструкторы.
    pub(super) fn is_ctor(&mut self, v: &V) -> bool {
        match v {
            V::Nat(_) => false,
            V::C(c) => { if unsafe { (**self.fns.as_ptr().add(c.fid as usize)).lazy } { self.compile_lazy(c.fid); } let f = &self.fns[c.fid as usize]; !f.arrow && f.kind == 0 }
            V::O(o) => match &o.borrow().kind { Kind::Fn(_) | Kind::NatD(..) => true, Kind::Bound(_) => true, Kind::Proxy(p) => { let t = p.0.clone(); drop(o); self.is_ctor(&t) } _ => false },
            _ => false,
        }
    }
    pub(super) fn construct_with(&mut self, f: V, args: Vec<V>, nt: V) -> V {
        let p = self.get_prop(&nt, self.kk.prototype); if self.exc.is_some() { return V::U; }
        let p = if matches!(p, V::O(_) | V::C(_) | V::N) { p } else { self.pr.object.clone() };
        let th = new_o(&p, Kind::Plain);
        self.new_target = true; self.nt_next = nt.clone(); let k = args.len(); self.st.extend(args);
        let r = self.invoke(f, th.clone(), k); self.nt_next = V::U; if self.exc.is_some() { return V::U; }
        if matches!(r, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { r } else { th }
    }
    // чтение с получателем: геттеры вызываются с this = recv (Reflect.get(цель, ключ, получатель))
    pub(super) fn get_prop_recv(&mut self, o: &V, k: u32, recv: &V) -> V {
        if let V::O(m) = o {
            if same_ref(o, recv) { return self.get_prop(o, k); }
            if matches!(m.borrow().kind, Kind::Proxy(_)) { return self.px_get(m, k, recv); }
            let own = m.borrow().props.at(k).map(|(_, v)| v.clone());
            return match own {
                Some(V::Acc(a)) => self.call_getter(a.0.clone(), recv),
                Some(v) => v,
                None => { if matches!(m.borrow().kind, Kind::Typed(_) | Kind::Prim(_)) { return self.get_prop(o, k); } let p = m.borrow().proto.clone(); self.lookup(p, k, recv) }
            };
        }
        self.get_prop(o, k)
    }
    // запись с результатом «получилось»: false для замороженного, нерасширяемого и с отказом ловушки (Reflect.set)
    pub(super) fn reflect_set(&mut self, o: &V, k: u32, v: V, recv: Option<&V>) -> bool {
        if let V::O(m) = o {
            if matches!(m.borrow().kind, Kind::Proxy(_)) { let r = match recv { Some(r) => r.clone(), None => o.clone() }; let m = m.clone(); return self.px_set(&m, k, v, &r); }
            let (own, ro, ne) = { let mb = m.borrow(); (mb.props.at(k).map(|(_, x)| x.clone()), !mb.hidden.is_empty() && mb.hidden.iter().any(|&h| h == FROZEN || h == (k | RO_BIT)), !mb.hidden.is_empty() && mb.hidden.contains(&NOEXT)) };
            let rv = recv.cloned().unwrap_or_else(|| o.clone());
            match own {
                Some(V::Acc(a)) => { if matches!(a.1, V::U) { return false; } self.call_setter(a.1.clone(), &rv, v); return self.exc.is_none(); }
                Some(_) => { if ro { return false; } }
                None => {
                    if let Some(st) = self.find_setter(o, k) { if matches!(st, V::U) { return false; } self.call_setter(st, &rv, v); return self.exc.is_none(); }
                    if ne { return false; }
                }
            }
            if let Some(r) = recv { let r = proxy_target(r); if matches!(r, V::O(_)) && !same_ref(&r, o) {
                // получатель — другой объект: данные кладутся в него, а не в цель (OrdinarySet, шаги 2.c–2.e)
                let d = self.descriptor(&r, k); if self.exc.is_some() { return false; }
                let nd = new_o(&self.pr.object, Kind::Plain); let kv = self.kk.value;
                if matches!(d, V::O(_)) {
                    let (kg, ks_, kw) = (self.ks("get"), self.ks("set"), self.ks("writable"));
                    if self.has_prop(&d, kg) || self.has_prop(&d, ks_) { return false; }
                    let w = self.get_prop(&d, kw); if !truthy(&w) { return false; }
                    self.define_own(&nd, kv, v, true);
                } else {
                    if !self.is_extensible(&r) { return false; }
                    let (kw, ke, kc) = (self.ks("writable"), self.ks("enumerable"), self.ks("configurable"));
                    self.define_own(&nd, kv, v, true); for kk in [kw, ke, kc] { self.define_own(&nd, kk, V::B(true), true); }
                }
                self.define_by_desc(&r, k, &nd); return self.exc.is_none();
            } }
        }
        self.set_prop(o, k, v); self.exc.is_none()
    }
    pub(super) fn del_prop(&mut self, o: &V, k: u32) -> bool {
        match o {
            V::O(m) => {
                if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); return self.px_delete(&m, k); }
                let mut mb = m.borrow_mut();
                if !mb.hidden.is_empty() && mb.hidden.contains(&FROZEN) && mb.props.pos(k).is_some() { return false; }
                mb.props.remove_key(k); true
            }
            V::C(c) => { self.fobj(c).borrow_mut().props.remove_key(k); true }
            V::Re(r) => { if let Some(m) = r.obj.get() { m.borrow_mut().props.remove_key(k) } true }
            V::A(x) => { let s = self.keys[k as usize].clone();
                if is_index(&s) { let i = s.parse::<usize>().unwrap(); if self.arr_flags(x, i) & 4 != 0 { return false; } if let Some(e) = x.borrow_mut().get_mut(i) { *e = V::H; } if self.arr_flags(x, i) != 0 { self.arr_set_flags(x, i, 0); } }
                else if k != self.k_length { let key = Rc::as_ptr(x) as usize;
                    if self.arr_flags(x, usize::MAX - k as usize) & 4 != 0 || (self.arr_st(x) >= 2 && self.arr_extra(x).map_or(false, |ps| ps.iter().any(|p| p.0 == k))) { return false; }
                    if let Some(e) = self.arr_props.get_mut(&key) { e.1.retain(|p| p.0 != k); }
                    self.arr_set_flags(x, usize::MAX - k as usize, 0); }
                true }
            _ => true,
        }
    }
    // push на прокси массива: каждая запись идёт через ловушку set (индексы, затем length)
    pub(super) fn px_push(&mut self, this: &V, args: &[V]) -> V {
        let l = self.get_prop(this, self.k_length); if self.exc.is_some() { return V::U; }
        let len = self.num(&l); let len = if len.is_nan() { 0.0 } else { len };
        for (i, x) in args.iter().enumerate() { self.set_elem(this, &V::F(len + i as f64), x.clone()); if self.exc.is_some() { return V::U; } }
        let n = len + args.len() as f64; self.set_prop(this, self.k_length, V::F(n)); V::F(n)
    }
    pub(super) fn proxy_native(&mut self, n: Nat, args: &[V], nt: bool) -> V {
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        match n {
            Nat::ProxyRevoke => {
                let d = match self.cur_data.take() { Some(d) => d, None => return V::U };
                if let V::O(m) = &d[0] { if let Kind::Proxy(p) = &mut m.borrow_mut().kind { p.1 = V::N; } }
                V::U
            }
            _ => {
                if n == Nat::ProxyCtor && !nt { return self.throw_err(1, "Constructor Proxy requires 'new'"); }
                let (t, h) = (a(0), a(1));
                let isobj = |v: &V| matches!(v, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_));
                if !isobj(&t) || !isobj(&h) { return self.throw_err(1, "Cannot create proxy with a non-object as target or handler"); }
                let proto = self.proto_of(&t);
                let p = new_o(&proto, Kind::Proxy(Box::new((t, h))));
                if n == Nat::ProxyCtor { return p; }
                let rv = self.natd(Nat::ProxyRevoke, vec![p.clone()]);
                let res = new_o(&self.pr.object, Kind::Plain);
                let (kp, kr) = (self.ks("proxy"), self.ks("revoke"));
                if let V::O(m) = &res { let mut mb = m.borrow_mut(); mb.props.push((kp, p)); mb.props.push((kr, rv)); }
                res
            }
        }
    }
}
