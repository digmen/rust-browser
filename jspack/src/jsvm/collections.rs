// Map и Set.
use super::*;

// ключ словаря Map/Set: равенство SameValueZero
#[derive(Hash, PartialEq, Eq)]
pub(super) enum MK { U, N, B(bool), F(u64), S(Rc<str>), P(usize), Nat(Nat), Sym(u32), Big(Bi) }
#[derive(Default)]
pub(super) struct MapData { pub(super) ents: Vec<Option<(V, V)>>, pub(super) idx: FxHashMap<MK, usize>, pub(super) live: usize }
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
    pub(super) fn get(&self, k: &V) -> Option<&V> { self.idx.get(&mk(k)).and_then(|&i| self.ents[i].as_ref()).map(|e| &e.1) }
    pub(super) fn set(&mut self, k: V, v: V) {
        let key = mk(&k);
        if let Some(&i) = self.idx.get(&key) { self.ents[i].as_mut().unwrap().1 = v; return; }
        let k = if let V::F(f) = k { if f == 0.0 { V::F(0.0) } else { V::F(f) } } else { k };
        self.idx.insert(key, self.ents.len()); self.ents.push(Some((k, v))); self.live += 1;
    }
    pub(super) fn del(&mut self, k: &V) -> bool {
        match self.idx.remove(&mk(k)) { Some(i) => { self.ents[i] = None; self.live -= 1; if self.ents.len() > 32 && self.live * 2 < self.ents.len() { self.compact() } true } None => false }
    }
    pub(super) fn compact(&mut self) {
        self.ents.retain(|e| e.is_some()); self.idx.clear();
        for (i, e) in self.ents.iter().enumerate() { self.idx.insert(mk(&e.as_ref().unwrap().0), i); }
    }
    pub(super) fn items(&self) -> Vec<(V, V)> { self.ents.iter().flatten().cloned().collect() }
}
