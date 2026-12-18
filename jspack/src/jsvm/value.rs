// Значения JS и устройство объектов в памяти.
use super::*;

// ---------- значения ----------
#[derive(Clone)]
pub(super) enum V { U, H, N, B(bool), F(f64), S(Str), A(Rc<RefCell<Vec<V>>>), O(Rc<RefCell<Obj>>), C(Rc<Clo>), Nat(Nat), It(Rc<RefCell<(Vec<V>, usize)>>), Re(Rc<ReObj>),
    Sym(u32), Acc(Rc<(V, V)>), Big(Rc<Bi>) }
// объект: свойства в порядке добавления, прототип, особый вид; hidden — неперечисляемые ключи
// свойства объекта: список по порядку добавления; у больших объектов поверх него строится хэш-индекс
// Указатель на хэш-индекс или, пока индекса нет, 63-битный «фильтр» ключей (ничего не стоит по памяти: те же 8 Б).
// Младший бит 1 = фильтр (бит ключа k стоит на месте 1 + k % 63), 0 = указатель на Box<FxHashMap>. Нуля не бывает.
pub(super) struct Idx(usize);
impl Idx {
    pub(super) const EMPTY: Idx = Idx(1);
    #[inline(always)] fn bit(k: u32) -> usize { 1usize << (1 + k as usize % (usize::BITS as usize - 1)) }
    #[inline(always)] pub(super) fn map(&self) -> Option<&FxHashMap<u32, u32>> { if self.0 & 1 == 0 { Some(unsafe { &*(self.0 as *const FxHashMap<u32, u32>) }) } else { None } }
    #[inline(always)] fn map_mut(&mut self) -> Option<&mut FxHashMap<u32, u32>> { if self.0 & 1 == 0 { Some(unsafe { &mut *(self.0 as *mut FxHashMap<u32, u32>) }) } else { None } }
}
impl Default for Idx { fn default() -> Idx { Idx::EMPTY } }
impl Drop for Idx { fn drop(&mut self) { if self.0 & 1 == 0 { drop(unsafe { Box::from_raw(self.0 as *mut FxHashMap<u32, u32>) }); } } }
// свойства объекта: список по порядку добавления; у больших объектов поверх него строится хэш-индекс
#[derive(Default)]
pub(super) struct Props { pub(super) v: Vec<(u32, V)>, pub(super) idx: Idx }
impl std::ops::Deref for Props { type Target = Vec<(u32, V)>; fn deref(&self) -> &Vec<(u32, V)> { &self.v } }
impl Props {
    pub(super) const BIG: usize = 24;
    pub(super) fn from_vec(v: Vec<(u32, V)>) -> Props { let mut p = Props { v, idx: Idx::EMPTY }; p.reindex(); p }
    pub(super) fn reindex(&mut self) {
        self.idx = if self.v.len() >= Self::BIG { Idx(Box::into_raw(Box::new(self.v.iter().enumerate().map(|(i, x)| (x.0, i as u32)).collect::<FxHashMap<u32, u32>>())) as usize) }
        else { Idx(self.v.iter().fold(1usize, |a, x| a | Idx::bit(x.0))) };
    }
    #[inline] pub(super) fn pos(&self, k: u32) -> Option<usize> {
        let w = self.idx.0;
        if w & 1 == 0 { return self.idx.map().and_then(|m| m.get(&k).map(|&i| i as usize)); }
        if w & Idx::bit(k) == 0 { return None; }
        self.v.iter().position(|x| x.0 == k)
    }
    #[inline] pub(super) fn at(&self, k: u32) -> Option<&(u32, V)> { self.pos(k).map(|i| &self.v[i]) }
    #[inline] pub(super) fn at_mut(&mut self, k: u32) -> Option<&mut (u32, V)> { match self.pos(k) { Some(i) => Some(&mut self.v[i]), None => None } }
    // значение по номеру места (ключ менять нельзя)
    #[inline] pub(super) fn val_mut(&mut self, i: usize) -> &mut V { &mut self.v[i].1 }
    pub(super) fn push(&mut self, x: (u32, V)) {
        let n = self.v.len() as u32; let k = x.0; self.v.push(x);
        match self.idx.map_mut() { Some(m) => { m.insert(k, n); } None => { if self.v.len() == Self::BIG { self.reindex(); } else { self.idx.0 |= Idx::bit(k); } } }
    }
    pub(super) fn retain(&mut self, f: impl FnMut(&(u32, V)) -> bool) { self.v.retain(f); self.reindex(); }
    // убрать ключ, порядок остальных не меняется; индекс правим на месте, без пересборки (фильтр только «грязнеет» — это безопасно)
    pub(super) fn remove_key(&mut self, k: u32) {
        let Some(i) = self.pos(k) else { return };
        let last = i + 1 == self.v.len();
        let old = self.v.remove(i);
        if let Some(m) = self.idx.map_mut() { m.remove(&k); if !last { for x in m.values_mut() { if *x as usize > i { *x -= 1; } } } }
        drop(old);
    }
}
// неперечисляемые и служебные ключи: у большинства объектов пусто, поэтому один указатель вместо вектора
#[derive(Default)]
pub(super) struct Hidden(Option<Box<Vec<u32>>>);
impl Hidden {
    pub(super) fn new() -> Hidden { Hidden(None) }
    pub(super) fn push(&mut self, k: u32) { self.0.get_or_insert_with(Default::default).push(k) }
    pub(super) fn retain(&mut self, f: impl FnMut(&u32) -> bool) { if let Some(v) = &mut self.0 { v.retain(f); if v.is_empty() { self.0 = None; } } }
}
impl std::ops::Deref for Hidden { type Target = [u32]; fn deref(&self) -> &[u32] { match &self.0 { Some(v) => &v[..], None => &[] } } }
impl IntoIterator for Hidden { type Item = u32; type IntoIter = std::vec::IntoIter<u32>; fn into_iter(self) -> Self::IntoIter { self.0.map_or_else(Vec::new, |b| *b).into_iter() } }
pub(super) struct Obj { pub(super) props: Props, pub(super) proto: V, pub(super) kind: Kind, pub(super) hidden: Hidden }
// Kind занимает 16 Б: всё, что крупнее 8 Б (кроме Nat на 12 Б), лежит в Box (по мотивам Nova/Boa: редкие большие варианты в куче)
pub(super) enum Kind { Plain, Fn(Nat), Bound(Rc<(V, V, Vec<V>)>), NatD(Box<(Nat, Rc<Vec<V>>)>), Promise(Rc<RefCell<Prom>>), Map(Box<MapData>), Set(Box<MapData>), Iter(Box<IterSt>), MapIter(Box<MapIt>), Date(f64), Err, Prim(Box<V>), Buf(Bytes), Typed(Box<TA>), DView(Box<TA>), Gen(Rc<RefCell<GenSt>>), IterH(Rc<RefCell<HelpSt>>), Proxy(Box<(V, V)>) }
// итератор по готовому списку (i == usize::MAX — служебный режим RegExp String Iterator)
pub(super) struct IterSt { pub(super) xs: Vec<V>, pub(super) i: usize }
// живой итератор Map/Set/Array: источник, общая позиция, режим (0 ключи, 1 значения, 2 пары)
pub(super) struct MapIt { pub(super) src: V, pub(super) pos: Rc<std::cell::Cell<usize>>, pub(super) mode: u8 }
// состояние служебного итератора Iterator helpers (см. iterator_helpers.rs): вид, состояние, источник, колбэк и т.д.
pub(super) struct HelpSt { pub(super) kind: u8, pub(super) st: u8, pub(super) under: V, pub(super) next: V, pub(super) f: V, pub(super) n: f64, pub(super) cnt: f64, pub(super) i: usize, pub(super) inner: V, pub(super) inner_next: V, pub(super) items: Vec<(V, V)> }
impl Kind { #[inline] pub(super) fn prim(&self) -> Option<&V> { if let Kind::Prim(p) = self { Some(&**p) } else { None } } }
const _: () = assert!(std::mem::size_of::<Kind>() == 16);
const _: () = assert!(std::mem::size_of::<V>() == 16);
#[derive(Clone)]
pub(super) struct Protos {
    pub(super) object: V,
    pub(super) function: V,
    pub(super) array: V,
    pub(super) string: V,
    pub(super) number: V,
    pub(super) boolean: V,
    pub(super) bigint: V,
    pub(super) regexp: V,
    pub(super) symbol: V,
    pub(super) map: V,
    pub(super) set: V,
    pub(super) iter: V,
    pub(super) date: V,
    pub(super) promise: V,
    pub(super) genp: V,
    pub(super) fkind: Vec<V>,
    pub(super) errs: Vec<V>,
    pub(super) typed: Vec<V>,
}
#[derive(Default, Clone, Copy)]
pub(super) struct KK { pub(super) message: u32, pub(super) name: u32, pub(super) prototype: u32, pub(super) constructor: u32, pub(super) tostring: u32, pub(super) valueof: u32, pub(super) iter: u32, pub(super) next: u32, pub(super) value: u32, pub(super) done: u32,
    pub(super) get: u32, pub(super) set: u32, pub(super) enumerable: u32, pub(super) configurable: u32, pub(super) writable: u32, pub(super) tojson: u32, pub(super) tostringtag: u32, pub(super) proto: u32 }
pub(super) struct Clo { pub(super) fid: u32, pub(super) env: Rc<Frame>, pub(super) obj: std::cell::OnceCell<Rc<RefCell<Obj>>> }
pub(super) struct Frame { pub(super) s: UnsafeCell<Vec<V>>, pub(super) up: Option<Rc<Frame>>, pub(super) this: V }

#[inline(always)] pub(super) fn heap(v: &V) -> bool { matches!(v, V::S(_) | V::A(_) | V::O(_) | V::C(_) | V::It(_) | V::Re(_) | V::Acc(_) | V::Big(_)) }
#[inline(always)] pub(super) fn drop_v(v: V) { if heap(&v) { drop(v) } else { std::mem::forget(v) } }
#[inline(always)] pub(super) fn set_v(x: &mut V, r: V) { if heap(x) { *x = r } else { unsafe { std::ptr::write(x, r) } } }
pub(super) const FROZEN: u32 = u32::MAX; pub(super) const NOEXT: u32 = u32::MAX - 1; pub(super) const SEALED: u32 = u32::MAX - 2; pub(super) const FMAT: u32 = u32::MAX - 3;
// признаки свойства лежат в hidden вместе с неперечисляемыми: ключ с битом = «только чтение» / «нельзя настраивать и удалять»
pub(super) const RO_BIT: u32 = 1 << 30; pub(super) const NC_BIT: u32 = 1 << 29;
impl Obj {
    #[inline] pub(super) fn is_ro(&self, k: u32) -> bool { !self.hidden.is_empty() && (self.hidden.contains(&FROZEN) || self.hidden.contains(&(k | RO_BIT))) }
    #[inline] pub(super) fn is_nc(&self, k: u32) -> bool { !self.hidden.is_empty() && (self.hidden.contains(&FROZEN) || self.hidden.contains(&SEALED) || self.hidden.contains(&(k | NC_BIT))) }
    #[inline] pub(super) fn no_ext(&self) -> bool { !self.hidden.is_empty() && self.hidden.contains(&NOEXT) }
    pub(super) fn set_flag(&mut self, k: u32, bit: u32, on: bool) { let x = k | bit; if on { if !self.hidden.contains(&x) { self.hidden.push(x) } } else if !self.hidden.is_empty() { self.hidden.retain(|y| *y != x) } }
    // убрать все следы ключа (после delete): неперечисляемость и признаки
    pub(super) fn forget_key(&mut self, k: u32) { if !self.hidden.is_empty() { self.hidden.retain(|y| *y != k && *y != (k | RO_BIT) && *y != (k | NC_BIT)) } }
}
pub(super) fn new_o(proto: &V, kind: Kind) -> V { V::O(Rc::new(RefCell::new(Obj { props: Props::default(), proto: proto.clone(), kind, hidden: Hidden::new() }))) }
pub(super) fn callable(v: &V) -> bool { match v { V::C(_) | V::Nat(_) => true, V::O(o) => match &o.borrow().kind { Kind::Fn(_) | Kind::Bound(_) | Kind::NatD(..) => true, Kind::Proxy(p) => callable(&p.0), _ => false }, _ => false } }
pub(super) fn is_index(s: &str) -> bool { !s.is_empty() && s.len() < 11 && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0')) && s.parse::<u64>().map_or(false, |x| x < u32::MAX as u64) }
// дырка в массиве читается как undefined
#[inline(always)] pub(super) fn unh(v: &V) -> V { if let V::H = v { V::U } else { v.clone() } }
pub(super) fn arr(xs: Vec<V>) -> V { V::A(Rc::new(RefCell::new(xs))) }
// индекс JS: отрицательный считается от конца
// позиция из аргумента: NaN и отрицательные — 0, больше длины — длина (indexOf, includes, startsWith, endsWith)
pub(super) fn clampi(x: Option<&V>, len: usize, def: usize) -> usize {
    match x { None | Some(V::U) => def, Some(v) => { let f = to_n(v); let f = if f.is_nan() { 0.0 } else { f.trunc() }; if f < 0.0 { 0 } else { (f as usize).min(len) } } }
}
pub(super) fn rel(x: Option<&V>, len: usize, def: usize) -> usize {
    match x { None | Some(V::U) => def, Some(v) => { let f = to_n(v); let f = if f.is_nan() { 0.0 } else { f.trunc() };
        if f < 0.0 { (len as f64 + f).max(0.0) as usize } else { (f as usize).min(len) } } }
}
