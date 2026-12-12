// Map и Set.
use super::*;

// ключ словаря Map/Set: равенство SameValueZero
#[derive(Hash, PartialEq, Eq)]
pub(super) enum MK { U, N, B(bool), F(u64), S(Rc<str>), P(usize), Nat(Nat), Sym(u32), Big(Bi) }
// ключ слабого словаря: не держит объект
pub(super) enum WKey { O(Weak<RefCell<Obj>>), A(Weak<RefCell<Vec<V>>>), C(Weak<Clo>), Re(Weak<ReObj>) }
impl WKey {
    fn of(v: &V) -> Option<WKey> {
        match v { V::O(o) => Some(WKey::O(Rc::downgrade(o))), V::A(a) => Some(WKey::A(Rc::downgrade(a))), V::C(c) => Some(WKey::C(Rc::downgrade(c))), V::Re(r) => Some(WKey::Re(Rc::downgrade(r))), _ => None }
    }
    fn clone_ref(&self) -> WKey { match self { WKey::O(w) => WKey::O(w.clone()), WKey::A(w) => WKey::A(w.clone()), WKey::C(w) => WKey::C(w.clone()), WKey::Re(w) => WKey::Re(w.clone()) } }
    fn alive(&self) -> bool {
        match self { WKey::O(w) => w.strong_count() > 0, WKey::A(w) => w.strong_count() > 0, WKey::C(w) => w.strong_count() > 0, WKey::Re(w) => w.strong_count() > 0 }
    }
    fn get(&self) -> Option<V> {
        match self { WKey::O(w) => w.upgrade().map(V::O), WKey::A(w) => w.upgrade().map(V::A), WKey::C(w) => w.upgrade().map(V::C), WKey::Re(w) => w.upgrade().map(V::Re) }
    }
    // адрес выделения живёт, пока жива слабая ссылка, поэтому устаревший ключ не спутается с новым объектом
    fn ptr(&self) -> usize {
        match self { WKey::O(w) => w.as_ptr() as *const u8 as usize, WKey::A(w) => w.as_ptr() as *const u8 as usize, WKey::C(w) => w.as_ptr() as *const u8 as usize, WKey::Re(w) => w.as_ptr() as *const u8 as usize }
    }
}
// для WeakMap/WeakSet: ключи-объекты лежат слабыми ссылками (параллельно ents), мёртвые записи вычищаются при росте
pub(super) struct WeakInfo { wk: Vec<Option<WKey>>, gc: usize }
#[derive(Default)]
pub(super) struct MapData { pub(super) ents: Vec<Option<(V, V)>>, pub(super) idx: FxHashMap<MK, usize>, pub(super) lock: u32, pub(super) weak: Option<Box<WeakInfo>> }
pub(super) fn mk(v: &V) -> MK {
    match v {
        V::U | V::H => MK::U, V::N => MK::N, V::B(b) => MK::B(*b),
        V::F(f) => MK::F(if *f == 0.0 { 0 } else if f.is_nan() { f64::NAN.to_bits() } else { f.to_bits() }),
        V::S(s) => MK::S(s.clone()), V::Nat(n) => MK::Nat(*n), V::Sym(k) => MK::Sym(*k), V::Big(b) => MK::Big((**b).clone()),
        V::A(a) => MK::P(Rc::as_ptr(a) as *const u8 as usize), V::O(o) => MK::P(Rc::as_ptr(o) as *const u8 as usize),
        V::C(c) => MK::P(Rc::as_ptr(c) as *const u8 as usize), V::Re(r) => MK::P(Rc::as_ptr(r) as *const u8 as usize),
        V::It(i) => MK::P(Rc::as_ptr(i) as *const u8 as usize), V::Acc(a) => MK::P(Rc::as_ptr(a) as *const u8 as usize),
    }
}
impl MapData {
    pub(super) fn new_weak() -> MapData { MapData { weak: Some(Box::new(WeakInfo { wk: Vec::new(), gc: 64 })), ..Default::default() } }
    pub(super) fn live(&self) -> usize { self.idx.len() }
    pub(super) fn get(&self, k: &V) -> Option<&V> { self.idx.get(&mk(k)).and_then(|&i| self.ents[i].as_ref()).map(|e| &e.1) }
    pub(super) fn set(&mut self, k: V, v: V) {
        let key = mk(&k);
        if let Some(&i) = self.idx.get(&key) { self.ents[i].as_mut().unwrap().1 = v; return; }
        if self.weak.is_some() {
            if self.ents.len() >= self.weak.as_ref().unwrap().gc { self.sweep(); }
            let w = WKey::of(&k);
            let wi = self.weak.as_mut().unwrap();
            let kv = if w.is_some() { V::U } else { k };
            wi.wk.push(w);
            self.idx.insert(key, self.ents.len()); self.ents.push(Some((kv, v)));
            return;
        }
        let k = if let V::F(f) = k { if f == 0.0 { V::F(0.0) } else { V::F(f) } } else { k };
        self.idx.insert(key, self.ents.len()); self.ents.push(Some((k, v)));
    }
    pub(super) fn del(&mut self, k: &V) -> bool {
        match self.idx.remove(&mk(k)) {
            Some(i) => {
                self.ents[i] = None; if let Some(w) = &mut self.weak { w.wk[i] = None; }
                if self.lock == 0 && self.ents.len() > 32 && self.idx.len() * 2 < self.ents.len() { self.compact() } true
            }
            None => false,
        }
    }
    pub(super) fn compact(&mut self) {
        let old_w = self.weak.as_mut().map(|w| std::mem::take(&mut w.wk));
        let old = std::mem::take(&mut self.ents); self.idx.clear();
        let mut nw = Vec::new();
        for (i, e) in old.into_iter().enumerate() {
            let Some(e) = e else { continue };
            let wk = old_w.as_ref().and_then(|w| w[i].as_ref()).map(|w| (w.ptr(), WKey::clone_ref(w)));
            let key = match &wk { Some((p, _)) => MK::P(*p), None => mk(&e.0) };
            self.idx.insert(key, self.ents.len()); self.ents.push(Some(e));
            if self.weak.is_some() { nw.push(wk.map(|x| x.1)); }
        }
        if let Some(w) = &mut self.weak { w.wk = nw; }
    }
    // выбросить записи, чьи ключи уже умерли, и отложить следующую чистку
    fn sweep(&mut self) {
        let Some(w) = &mut self.weak else { return };
        for (i, k) in w.wk.iter_mut().enumerate() {
            if let Some(x) = k { if !x.alive() { self.ents[i] = None; *k = None; } }
        }
        // индекс чистим по ключам: мёртвые записи убираются компактированием
        let dead: Vec<usize> = self.ents.iter().enumerate().filter(|(_, e)| e.is_none()).map(|(i, _)| i).collect();
        if !dead.is_empty() {
            self.idx.retain(|_, i| self.ents[*i].is_some());
            self.compact();
        }
        let n = self.ents.len(); if let Some(w) = &mut self.weak { w.gc = n * 2 + 64; }
    }
    pub(super) fn items(&self) -> Vec<(V, V)> {
        match &self.weak {
            None => self.ents.iter().flatten().cloned().collect(),
            Some(w) => self.ents.iter().enumerate().filter_map(|(i, e)| e.as_ref().and_then(|(k, v)| match &w.wk[i] { Some(x) => x.get().map(|kk| (kk, v.clone())), None => Some((k.clone(), v.clone())) })).collect(),
        }
    }
}

impl VM {
    // structuredClone: глубокая копия данных (объекты, массивы, Date, Map, Set, ошибки), с общими ссылками и циклами
    pub(super) fn sclone(&mut self, v: &V, seen: &mut FxHashMap<usize, V>) -> Option<V> {
        match v {
            V::C(_) | V::Sym(_) | V::Nat(_) => {
                let what = if matches!(v, V::Sym(_)) { "Symbol()".to_string() } else { "function".to_string() };
                let e = self.make_err(0, &format!("{} could not be cloned.", what));
                let kn = self.kk.name; self.set_prop(&e, kn, V::S("DataCloneError".into()));
                self.exc = Some(e); None
            }
            V::A(a) => {
                let id = Rc::as_ptr(a) as *const u8 as usize;
                if let Some(x) = seen.get(&id) { return Some(x.clone()); }
                let out = arr(Vec::new()); seen.insert(id, out.clone());
                let items: Vec<V> = a.borrow().clone();
                let mut res = Vec::with_capacity(items.len());
                for x in items { if matches!(x, V::H) { res.push(V::H); } else { res.push(self.sclone(&x, seen)?); } }
                if let V::A(o) = &out { *o.borrow_mut() = res; }
                Some(out)
            }
            V::O(o) => {
                let id = Rc::as_ptr(o) as *const u8 as usize;
                if let Some(x) = seen.get(&id) { return Some(x.clone()); }
                enum K { Plain, Date(f64), Map(Vec<(V, V)>), Set(Vec<(V, V)>), Err, Prim(V), Bad }
                let k = match &o.borrow().kind {
                    Kind::Plain => K::Plain, Kind::Date(t) => K::Date(*t), Kind::Map(m) => K::Map(m.items()), Kind::Set(m) => K::Set(m.items()),
                    Kind::Err => K::Err, Kind::Prim(p) => K::Prim(p.clone()), _ => K::Bad,
                };
                let out = match k {
                    K::Date(t) => { let d = new_o(&self.pr.date, Kind::Date(t)); seen.insert(id, d.clone()); return Some(d); }
                    K::Prim(p) => return Some(new_o(&o.borrow().proto.clone(), Kind::Prim(p))),
                    K::Map(items) => {
                        let m = new_o(&self.pr.map, Kind::Map(Box::new(MapData::default()))); seen.insert(id, m.clone());
                        for (k, v) in items { let (k, v) = (self.sclone(&k, seen)?, self.sclone(&v, seen)?); if let V::O(mo) = &m { if let Kind::Map(d) = &mut mo.borrow_mut().kind { d.set(k, v) } } }
                        return Some(m);
                    }
                    K::Set(items) => {
                        let m = new_o(&self.pr.set, Kind::Set(Box::new(MapData::default()))); seen.insert(id, m.clone());
                        for (k, _) in items { let k = self.sclone(&k, seen)?; if let V::O(mo) = &m { if let Kind::Set(d) = &mut mo.borrow_mut().kind { d.set(k, V::U) } } }
                        return Some(m);
                    }
                    K::Bad => { let e = self.make_err(0, "#<Object> could not be cloned."); let kn = self.kk.name; self.set_prop(&e, kn, V::S("DataCloneError".into())); self.exc = Some(e); return None; }
                    K::Err => new_o(&o.borrow().proto.clone(), Kind::Err),
                    K::Plain => new_o(&self.pr.object, Kind::Plain),
                };
                seen.insert(id, out.clone());
                let keys = self.own_keys(v, if matches!(out, V::O(_)) { true } else { false });
                for k in keys {
                    if self.sym_key(k) { continue; }
                    let x = self.get_prop(v, k);
                    if let Some(e) = self.exc.take() { self.exc = Some(e); return None; }
                    let c = self.sclone(&x, seen)?;
                    self.set_prop(&out, k, c);
                }
                Some(out)
            }
            _ => Some(v.clone()),
        }
    }
}
