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
// Малый словарь (до SMALL записей, включая могилы) хэш-таблицы не имеет: ключи ищутся перебором ents (по мотивам Boa/Nova: малые коллекции без таблицы).
// Слабые словари всегда с таблицей: настоящие ключи-объекты в ents не лежат.
const SMALL: usize = 8;
pub(super) struct MapData { pub(super) ents: Vec<Option<(V, V)>>, pub(super) idx: Option<Box<FxHashMap<MK, usize>>>, pub(super) live: u32, pub(super) lock: u32, pub(super) weak: Option<Box<WeakInfo>>, pub(super) iters: Vec<Weak<std::cell::Cell<usize>>> }
impl Default for MapData { fn default() -> MapData { MapData { ents: Vec::new(), idx: None, live: 0, lock: 0, weak: None, iters: Vec::new() } } }
// SameValueZero без построения ключа MK
fn same_key(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::U | V::H, V::U | V::H) | (V::N, V::N) => true,
        (V::B(x), V::B(y)) => x == y,
        (V::F(x), V::F(y)) => x == y || (x.is_nan() && y.is_nan()),
        (V::S(x), V::S(y)) => x == y,
        (V::Nat(x), V::Nat(y)) => x == y, (V::Sym(x), V::Sym(y)) => x == y, (V::Big(x), V::Big(y)) => **x == **y,
        (V::A(x), V::A(y)) => Rc::ptr_eq(x, y), (V::O(x), V::O(y)) => Rc::ptr_eq(x, y), (V::C(x), V::C(y)) => Rc::ptr_eq(x, y),
        (V::Re(x), V::Re(y)) => Rc::ptr_eq(x, y), (V::It(x), V::It(y)) => Rc::ptr_eq(x, y), (V::Acc(x), V::Acc(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}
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
    pub(super) fn new_weak() -> MapData { MapData { weak: Some(Box::new(WeakInfo { wk: Vec::new(), gc: 64 })), idx: Some(Box::default()), ..Default::default() } }
    pub(super) fn live(&self) -> usize { self.live as usize }
    // место записи с таким ключом
    fn find(&self, k: &V) -> Option<usize> {
        match &self.idx { Some(m) => m.get(&mk(k)).copied(), None => self.ents.iter().position(|e| matches!(e, Some((ek, _)) if same_key(ek, k))) }
    }
    // положить запись в конец; таблицу строим, когда список перерос SMALL
    fn put(&mut self, key: Option<MK>, e: (V, V)) {
        let i = self.ents.len();
        match &mut self.idx {
            Some(m) => { m.insert(key.unwrap_or_else(|| mk(&e.0)), i); }
            None if i >= SMALL => {
                let mut m: FxHashMap<MK, usize> = FxHashMap::default();
                for (j, x) in self.ents.iter().enumerate() { if let Some(x) = x { m.insert(mk(&x.0), j); } }
                m.insert(key.unwrap_or_else(|| mk(&e.0)), i); self.idx = Some(Box::new(m));
            }
            None => {}
        }
        self.ents.push(Some(e)); self.live += 1;
    }
    pub(super) fn get(&self, k: &V) -> Option<&V> { self.find(k).and_then(|i| self.ents[i].as_ref()).map(|e| &e.1) }
    pub(super) fn set(&mut self, k: V, v: V) {
        if let Some(i) = self.find(&k) { self.ents[i].as_mut().unwrap().1 = v; return; }
        if self.weak.is_some() {
            let key = mk(&k);
            if self.ents.len() >= self.weak.as_ref().unwrap().gc { self.sweep(); }
            let w = WKey::of(&k);
            let wi = self.weak.as_mut().unwrap();
            let kv = if w.is_some() { V::U } else { k };
            wi.wk.push(w);
            self.put(Some(key), (kv, v));
            return;
        }
        let k = if let V::F(f) = k { if f == 0.0 { V::F(0.0) } else { V::F(f) } } else { k };
        self.put(None, (k, v));
    }
    pub(super) fn del(&mut self, k: &V) -> bool {
        match self.find(k) {
            Some(i) => {
                if let Some(m) = &mut self.idx { m.remove(&mk(k)); }
                self.ents[i] = None; self.live -= 1; if let Some(w) = &mut self.weak { w.wk[i] = None; }
                if self.lock == 0 && self.ents.len() > 32 && (self.live as usize) * 2 < self.ents.len() { self.compact() } true
            }
            None => false,
        }
    }
    // живой итератор запоминает позицию в ents; запись о нём хранится слабо
    pub(super) fn track(&mut self, p: &Rc<std::cell::Cell<usize>>) {
        self.iters.retain(|w| w.strong_count() > 0); self.iters.push(Rc::downgrade(p));
    }
    // clear(): записи пустеют, список сохраняется — итераторы видят только то, что добавят после
    pub(super) fn clear(&mut self) {
        self.iters.retain(|w| w.strong_count() > 0);
        self.live = 0;
        if self.lock > 0 { for e in self.ents.iter_mut() { *e = None; } if let Some(m) = &mut self.idx { m.clear(); } if let Some(w) = &mut self.weak { for k in w.wk.iter_mut() { *k = None; } } return; }
        self.ents.clear(); if self.weak.is_some() { if let Some(m) = &mut self.idx { m.clear(); } } else { self.idx = None; } if let Some(w) = &mut self.weak { w.wk.clear(); }
        for w in &self.iters { if let Some(c) = w.upgrade() { if c.get() != usize::MAX { c.set(0); } } }
    }
    pub(super) fn compact(&mut self) {
        let old_w = self.weak.as_mut().map(|w| std::mem::take(&mut w.wk));
        let old = std::mem::take(&mut self.ents); if let Some(m) = &mut self.idx { m.clear(); } self.live = 0;
        let mut nw = Vec::new();
        // позиции живых итераторов сдвигаются на число выброшенных записей перед ними
        self.iters.retain(|w| w.strong_count() > 0);
        if !self.iters.is_empty() {
            let mut before = Vec::with_capacity(old.len() + 1); let mut n = 0usize;
            for e in old.iter() { before.push(n); if e.is_some() { n += 1; } } before.push(n);
            for w in &self.iters { if let Some(c) = w.upgrade() { let p = c.get(); if p != usize::MAX { c.set(before[p.min(old.len())]); } } }
        }
        for (i, e) in old.into_iter().enumerate() {
            let Some(e) = e else { continue };
            let wk = old_w.as_ref().and_then(|w| w[i].as_ref()).map(|w| (w.ptr(), WKey::clone_ref(w)));
            let key = match &wk { Some((p, _)) => MK::P(*p), None => mk(&e.0) };
            if let Some(m) = &mut self.idx { m.insert(key, self.ents.len()); } self.ents.push(Some(e)); self.live += 1;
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
        self.live = self.ents.iter().filter(|e| e.is_some()).count() as u32;
        // индекс чистим по ключам: мёртвые записи убираются компактированием
        let dead: Vec<usize> = self.ents.iter().enumerate().filter(|(_, e)| e.is_none()).map(|(i, _)| i).collect();
        if !dead.is_empty() {
            if let Some(m) = &mut self.idx { m.retain(|_, i| self.ents[*i].is_some()); }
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
                    Kind::Err => K::Err, Kind::Prim(p) => K::Prim((**p).clone()), _ => K::Bad,
                };
                let out = match k {
                    K::Date(t) => { let d = new_o(&self.pr.date, Kind::Date(t)); seen.insert(id, d.clone()); return Some(d); }
                    K::Prim(p) => return Some(new_o(&o.borrow().proto.clone(), Kind::Prim(Box::new(p)))),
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

// Set.prototype.union/intersection/difference/symmetricDifference/isSubsetOf/isSupersetOf/isDisjointFrom
fn set_unlock(m: &Rc<RefCell<Obj>>) { if let Kind::Set(s) = &mut m.borrow_mut().kind { s.lock = s.lock.saturating_sub(1); } }
fn set_ent(m: &Rc<RefCell<Obj>>, i: usize) -> Option<Option<V>> {
    match &m.borrow().kind { Kind::Set(s) => s.ents.get(i).map(|e| e.as_ref().map(|x| x.0.clone())), _ => None }
}
fn set_in(m: &Rc<RefCell<Obj>>, v: &V) -> bool { matches!(&m.borrow().kind, Kind::Set(s) if s.get(v).is_some()) }
fn set_size(m: &Rc<RefCell<Obj>>) -> usize { match &m.borrow().kind { Kind::Set(s) => s.live(), _ => 0 } }
fn canon0(v: V) -> V { if let V::F(f) = v { if f == 0.0 { return V::F(0.0); } } v }
fn new_o_set(d: MapData) -> V { V::O(Rc::new(RefCell::new(Obj { props: Props::default(), proto: V::U, kind: Kind::Set(Box::new(d)), hidden: Hidden::new() }))) }
impl VM {
    fn set_this(&mut self, this: &V) -> Option<Rc<RefCell<Obj>>> {
        if let V::O(m) = this { if matches!(&m.borrow().kind, Kind::Set(s) if s.weak.is_none()) { return Some(m.clone()); } }
        self.throw_err(1, "Method Set.prototype method called on incompatible receiver"); None
    }
    // GetSetRecord: (size, has, keys)
    fn set_rec(&mut self, o: &V) -> Option<(f64, V, V)> {
        if !matches!(o, V::O(_) | V::A(_) | V::C(_) | V::Re(_)) { self.throw_err(1, "The \"other\" argument must be an object"); return None; }
        let (ksz, kh, kk) = (self.ks("size"), self.ks("has"), self.ks("keys"));
        let raw = self.get_prop(o, ksz); if self.exc.is_some() { return None; }
        if matches!(raw, V::Big(_)) { self.throw_err(1, "Cannot convert a BigInt value to a number"); return None; }
        let n = self.num(&raw); if self.exc.is_some() { return None; }
        if n.is_nan() { self.throw_err(1, "The 'size' property must be a number"); return None; }
        let n = n.trunc();
        if n < 0.0 { self.throw_err(2, "'size' must be non-negative"); return None; }
        let has = self.get_prop(o, kh); if self.exc.is_some() { return None; }
        if !callable(&has) { self.throw_err(1, "The 'has' property must be a function"); return None; }
        let keys = self.get_prop(o, kk); if self.exc.is_some() { return None; }
        if !callable(&keys) { self.throw_err(1, "The 'keys' property must be a function"); return None; }
        Some((n, has, keys))
    }
    fn set_keys(&mut self, other: &V, keys: &V) -> Option<(V, V)> {
        let it = self.call_fn(keys, other.clone(), vec![])?;
        if !matches!(it, V::O(_) | V::A(_) | V::C(_)) { self.throw_err(1, "keys() result is not an object"); return None; }
        let kn = self.ks("next"); let nx = self.get_prop(&it, kn); if self.exc.is_some() { return None; }
        Some((it, nx))
    }
    // Ok(Some(v)) — значение, Ok(None) — конец, Err — исключение
    fn set_keys_step(&mut self, it: &V, nx: &V) -> Result<Option<V>, ()> {
        let Some(r) = self.call_fn(nx, it.clone(), vec![]) else { return Err(()) };
        if !matches!(r, V::O(_) | V::A(_) | V::C(_)) { self.throw_err(1, "Iterator result is not an object"); return Err(()); }
        let d = self.get_prop(&r, self.kk.done); if self.exc.is_some() { return Err(()); }
        if truthy(&d) { return Ok(None); }
        let v = self.get_prop(&r, self.kk.value); if self.exc.is_some() { return Err(()); }
        Ok(Some(v))
    }
    // IteratorClose при обычном завершении; false — return() бросил
    fn set_keys_close(&mut self, it: &V) -> bool {
        let kr = self.ks("return"); let f = self.get_prop(it, kr);
        if self.exc.is_some() { return false; }
        if matches!(f, V::U | V::N) { return true; }
        let Some(r) = self.call_fn(&f, it.clone(), vec![]) else { return false };
        if !matches!(r, V::O(_) | V::A(_) | V::C(_)) { self.throw_err(1, "Iterator return() result is not an object"); return false; }
        true
    }
    fn set_has_call(&mut self, has: &V, other: &V, v: &V) -> Option<bool> { self.call_fn(has, other.clone(), vec![v.clone()]).map(|r| truthy(&r)) }
    // обход элементов this по индексу (живой): f(e) -> Some(true) остановить
    fn set_walk(&mut self, m: &Rc<RefCell<Obj>>, other: &V, has: &V, mut f: impl FnMut(&V, bool)) -> Result<(), ()> {
        if let Kind::Set(s) = &mut m.borrow_mut().kind { s.lock += 1; }
        let mut i = 0; let mut r = Ok(());
        loop {
            let Some(e) = set_ent(m, i) else { break }; i += 1;
            let Some(e) = e else { continue };
            match self.set_has_call(has, other, &e) { None => { r = Err(()); break } Some(b) => f(&e, b) }
        }
        set_unlock(m); r
    }
    pub(super) fn set_op(&mut self, n: Nat, this: &V, args: &[V]) -> V {
        let Some(m) = self.set_this(this) else { return V::U };
        let other = args.first().cloned().unwrap_or(V::U);
        let Some((size, has, keys)) = self.set_rec(&other) else { return V::U };
        let small = set_size(&m) as f64 <= size;
        let copy = |m: &Rc<RefCell<Obj>>| { let mut r = MapData::default(); if let Kind::Set(s) = &m.borrow().kind { for (k, _) in s.items() { r.set(k, V::U); } } r };
        let res = |d: MapData, vm: &VM| { let v = new_o_set(d); if let V::O(o) = &v { o.borrow_mut().proto = vm.pr.set.clone(); } v };
        use Nat::*;
        match n {
            SUnion | SDiff | SSymDiff | SInter if !(matches!(n, SDiff | SInter) && small) => {
                let Some((it, nx)) = self.set_keys(&other, &keys) else { return V::U };
                let mut r = if n == SInter { MapData::default() } else { copy(&m) };
                loop {
                    match self.set_keys_step(&it, &nx) {
                        Err(()) => return V::U, Ok(None) => break,
                        Ok(Some(v)) => { let v = canon0(v); match n {
                            SUnion => r.set(v, V::U),
                            SInter => { if set_in(&m, &v) { r.set(v, V::U) } }
                            SDiff => { r.del(&v); }
                            _ => { if set_in(&m, &v) { r.del(&v); } else { r.set(v, V::U) } }
                        } }
                    }
                }
                res(r, self)
            }
            SInter | SDiff => {
                let mut r = if n == SInter { MapData::default() } else { copy(&m) };
                if self.set_walk(&m, &other, &has, |e, b| if b { if n == SInter { r.set(e.clone(), V::U) } else { r.del(e); } }).is_err() { return V::U; }
                res(r, self)
            }
            SSubset => {
                if !small { return V::B(false); }
                let mut ok = true;
                // порядок и ранний выход: после первого «нет» остальные has не вызываются
                if let Kind::Set(s) = &mut m.borrow_mut().kind { s.lock += 1; }
                let mut i = 0;
                loop {
                    let Some(e) = set_ent(&m, i) else { break }; i += 1;
                    let Some(e) = e else { continue };
                    match self.set_has_call(&has, &other, &e) { None => { set_unlock(&m); return V::U } Some(false) => { ok = false; break } _ => {} }
                }
                set_unlock(&m); V::B(ok)
            }
            SDisjoint if small => {
                let mut ok = true;
                if let Kind::Set(s) = &mut m.borrow_mut().kind { s.lock += 1; }
                let mut i = 0;
                loop {
                    let Some(e) = set_ent(&m, i) else { break }; i += 1;
                    let Some(e) = e else { continue };
                    match self.set_has_call(&has, &other, &e) { None => { set_unlock(&m); return V::U } Some(true) => { ok = false; break } _ => {} }
                }
                set_unlock(&m); V::B(ok)
            }
            _ => {
                // isSupersetOf, isDisjointFrom (большое this)
                if n == SSuperset && (set_size(&m) as f64) < size { return V::B(false); }
                let Some((it, nx)) = self.set_keys(&other, &keys) else { return V::U };
                loop {
                    match self.set_keys_step(&it, &nx) {
                        Err(()) => return V::U, Ok(None) => return V::B(true),
                        Ok(Some(v)) => {
                            let inn = set_in(&m, &canon0(v));
                            if inn == (n == SDisjoint) { if !self.set_keys_close(&it) { return V::U; } return V::B(false); }
                        }
                    }
                }
            }
        }
    }
}
