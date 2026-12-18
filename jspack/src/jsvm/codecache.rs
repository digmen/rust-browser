// Кэш подготовленного кода: переведённый скрипт (или отложенная функция) записывается в переносимом виде и при повторном
// открытии страницы подключается без разбора и перевода.
//
// Переносимость: в записи нет номеров из общих таблиц (ключи свойств, константы, функции) — только местные номера
// и сами значения. При подключении имена и константы ищутся в таблицах переводчика заново, номера функций сдвигаются на fn_base.
// Запись — чистая функция текста скрипта и настроек (ключ = хэш текста + порог ленивости + версия формата + сборка бинаря).
// Кэш лежит только на диске пользователя, вне репозитория: это переведённый чужой код сайтов.
//
// JSVM_CODE_CACHE=<папка> | off — где хранить или выключить; JSVM_CC_CHECK=1 — проверка: перевод дважды (заново в чистом переводчике),
// сравнение записей, и исполнитель получает код только через подключение записи (так весь test262 идёт через тот же путь).
use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering as AO};

pub(super) const CC_VER: u64 = 1;
// короче этого текст не кэшируем: выигрыш меньше расходов на файл
pub(super) const CC_MIN: usize = 2048;

// ---------- настройки ----------
pub(super) fn cc_check() -> bool { static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *ON.get_or_init(|| std::env::var("JSVM_CC_CHECK").map_or(false, |v| v == "1")) }
fn cc_dir() -> Option<&'static std::path::PathBuf> {
    static D: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        match std::env::var("JSVM_CODE_CACHE") {
            Ok(v) if v == "off" || v == "0" => return None,
            Ok(v) if !v.is_empty() => return Some(std::path::PathBuf::from(v)),
            _ => {}
        }
        if cc_check() { return None; }
        let home = std::env::var("HOME").ok().filter(|h| !h.is_empty())?;
        let p = if cfg!(target_os = "macos") { format!("{}/Library/Caches/rust-browser/code", home) } else { format!("{}/.cache/rust-browser/code", home) };
        Some(std::path::PathBuf::from(p))
    }).as_ref()
}
// кэш на диске включён (проверочный режим диск не трогает)
pub(super) fn cc_store_on() -> bool { cc_dir().is_some() }
// ключи нужны, если кэш что-то делает: пишет на диск или проверяет
pub(super) fn cc_any() -> bool { cc_check() || cc_store_on() }

static HITS: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);
static STORED: AtomicU64 = AtomicU64::new(0);
static BYTES_RD: AtomicU64 = AtomicU64::new(0);
static INELIG: AtomicU64 = AtomicU64::new(0);
pub(super) fn cc_stat_line() -> String {
    format!("кэш кода: взято {} · перевод заново {} · записано {} · не годится для записи {} · прочитано {} КБ", HITS.load(AO::Relaxed), MISSES.load(AO::Relaxed), STORED.load(AO::Relaxed), INELIG.load(AO::Relaxed), BYTES_RD.load(AO::Relaxed) / 1024)
}
pub(super) fn cc_stat_on() -> bool { std::env::var("JSVM_CC_STAT").map_or(false, |v| v == "1") }

// ---------- хэши ----------
const HK: u64 = 0x517c_c1b7_2722_0a95;
pub(super) fn hash64(b: &[u8], seed: u64) -> u64 {
    let mut h = seed ^ (b.len() as u64).wrapping_mul(HK);
    let mut c = b.chunks_exact(8);
    for w in &mut c { h = (h.rotate_left(5) ^ u64::from_le_bytes(w.try_into().unwrap())).wrapping_mul(HK); }
    let mut t = 0u64;
    for (i, &x) in c.remainder().iter().enumerate() { t |= (x as u64) << (8 * i); }
    h = (h.rotate_left(5) ^ t).wrapping_mul(HK);
    h ^= h >> 32; h = h.wrapping_mul(0x9E37_79B9_7F4A_7C15); h ^ (h >> 29)
}
pub(super) fn cc_mix(a: u64, b: u64, c: u64) -> u64 {
    let mut h = a ^ 0x9E37_79B9_7F4A_7C15;
    h = (h.rotate_left(5) ^ b).wrapping_mul(HK);
    h = (h.rotate_left(5) ^ c).wrapping_mul(HK);
    h ^= h >> 32; h = h.wrapping_mul(0x9E37_79B9_7F4A_7C15); h ^= h >> 29;
    if h == 0 { 1 } else { h }
}
// отпечаток собранного бинаря: другой бинарь — другой перевод, старые записи не подходят
fn build_id() -> u64 {
    static B: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *B.get_or_init(|| {
        let m = std::env::current_exe().ok().and_then(|p| std::fs::metadata(p).ok());
        match m {
            Some(m) => { let t = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64); cc_mix(m.len(), t, 77) }
            None => 1,
        }
    })
}
// ключ записи скрипта
pub(super) fn cc_key(src: &str, thr: u32) -> u64 {
    cc_mix(hash64(src.as_bytes(), 0x1234_5678_9abc_def1), cc_mix(src.len() as u64, thr as u64, CC_VER), build_id())
}

// ---------- запись ----------
#[derive(Clone, Debug, PartialEq)]
pub(super) enum UC { F(u64), S(String), Big(i128) }
#[derive(Clone, Debug, PartialEq)]
pub(super) struct UFn { pub arrow: bool, pub start: u32, pub nslots: u32, pub nparams: u32, pub labels: Vec<u32>, pub leaf: bool, pub args_slot: u32, pub sloppy: bool, pub strict: bool, pub flen: u32, pub rest: bool, pub name: u32, pub kind: u8, pub early: bool }
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SRef { None, Old(u32), New(u32) }
#[derive(Clone, Debug, PartialEq)]
pub(super) struct UScope { pub names: Vec<(u32, u32)>, pub consts: Vec<u32>, pub lexs: Vec<u32>, pub strict: bool, pub arrow: bool, pub params: bool, pub fk: u8, pub parent: SRef }
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ULazy { pub fid: u32, pub ofs: u32, pub len: u32, pub async_: bool, pub gen_: bool, pub arrow: bool, pub strict: bool, pub scope: SRef, pub ukey: u64 }
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Unit {
    pub strs: Vec<String>, pub consts: Vec<UC>, pub ins: Vec<Ins>, pub seq: Vec<u32>, pub rules: Vec<(u32, u32)>, pub base: u32,
    pub fns: Vec<UFn>, pub root: u32, pub top: Vec<(String, u32)>, pub class_src: Vec<(u32, String)>, pub lazies: Vec<ULazy>, pub scopes: Vec<UScope>,
}
impl std::fmt::Debug for Ins { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "{:?}({},{})", self.op, self.a, self.b) } }

// роли операндов команды: что означает число — ничего особенного, ключ свойства, константу, функцию
#[derive(Clone, Copy, PartialEq)]
enum R { N, Key, Const, Fn, Upd, CallK }
fn roles(op: Op) -> (R, R) {
    use Op::*;
    match op {
        GetProp | SetProp | SetPropP | MethodGet | SGetP | SSetP | PrivChk | DelProp | GGet | GSet | InitProp | InitAcc | InitMeth => (R::Key, R::N),
        Const | Regex | TplObj => (R::Const, R::N),
        Closure => (R::Fn, R::N),
        UpdProp => (R::Upd, R::N),
        Call | CallM | New => (R::N, R::CallK),
        LGetProp | UGetProp => (R::N, R::Key),
        _ => (R::N, R::N),
    }
}
// записать операнд по роли; None — номер вне таблицы (запись негодна)
fn map_op(r: R, x: u32, f: &mut dyn FnMut(R, u32) -> Option<u32>) -> Option<u32> {
    match r {
        R::N => Some(x),
        R::Key | R::Const | R::Fn => f(r, x),
        R::Upd => Some((f(R::Key, x >> 2)? << 2) | (x & 3)),
        R::CallK => { let k = x >> 2; if k == 0 { Some(x) } else { Some(((f(R::Key, k - 1)? + 1) << 2) | (x & 3)) } }
    }
}
fn map_ins(i: Ins, f: &mut dyn FnMut(R, u32) -> Option<u32>) -> Option<Ins> {
    let (ra, rb) = roles(i.op);
    Some(Ins { op: i.op, a: map_op(ra, i.a, f)?, b: map_op(rb, i.b, f)? })
}

pub(super) struct CapCtx {
    // области имён вокруг переводимой функции: от ближайшей к самой внешней (для отложенных функций)
    pub old: Vec<Rc<Scope>>,
    // номер первой функции записи в общей нумерации (cp.fn_base + f0) и номер корневой функции там же
    pub fbase: u32,
    pub root: u32,
}
pub(super) struct LinkCtx { pub src: Rc<str>, pub slice: bool, pub old: Vec<Rc<Scope>> }

struct Loc { map: FxHashMap<u32, u32>, out: Vec<u32> }
impl Loc {
    fn new() -> Loc { Loc { map: FxHashMap::default(), out: Vec::new() } }
    fn id(&mut self, g: u32) -> u32 { if let Some(&l) = self.map.get(&g) { return l; } let l = self.out.len() as u32; self.out.push(g); self.map.insert(g, l); l }
}

pub(super) fn capture(cp: &Comp, b: &Built, ctx: &CapCtx, top: &[(String, u32)]) -> Option<Unit> {
    let nf = b.rts.len() as u32;
    if ctx.root < ctx.fbase || ctx.root - ctx.fbase >= nf { return None; }
    let (mut ks, mut cs) = (Loc::new(), Loc::new());
    let nstr = cp.strs.len() as u32; let ncon = cp.consts.len() as u32;
    // команды: местные номера в порядке встречи
    let mut ins = Vec::with_capacity(b.code.ins.len());
    for &i in b.code.ins.iter() {
        if matches!(i.op, Op::Unsup | Op::EvalCall | Op::ImpGet) { INELIG.fetch_add(1, AO::Relaxed); return None; }
        let m = map_ins(i, &mut |r, x| match r {
            R::Key => if x < nstr { Some(ks.id(x)) } else { None },
            R::Const => if x < ncon { Some(cs.id(x)) } else { None },
            R::Fn => if x >= ctx.fbase && x - ctx.fbase < nf { Some(x - ctx.fbase) } else { None },
            _ => None,
        });
        ins.push(m?);
    }
    let mut fns = Vec::with_capacity(b.rts.len());
    for r in &b.rts {
        let name = if r.name == u32::MAX { u32::MAX } else if r.name < nstr { ks.id(r.name) } else { return None };
        fns.push(UFn { arrow: r.arrow, start: r.start, nslots: r.nslots, nparams: r.nparams, labels: r.labels.clone(), leaf: r.leaf, args_slot: r.args_slot, sloppy: r.sloppy, strict: r.strict, flen: r.flen, rest: r.rest, name, kind: r.kind, early: r.early });
    }
    // области имён отложенных функций
    let mut scopes: Vec<UScope> = Vec::new();
    let mut seen: FxHashMap<*const Scope, SRef> = FxHashMap::default();
    for (d, s) in ctx.old.iter().enumerate() { seen.insert(Rc::as_ptr(s), SRef::Old(d as u32)); }
    fn sref(sc: &Rc<Scope>, cp: &Comp, ks: &mut Loc, seen: &mut FxHashMap<*const Scope, SRef>, scopes: &mut Vec<UScope>) -> Option<SRef> {
        if let Some(&r) = seen.get(&Rc::as_ptr(sc)) { return Some(r); }
        let parent = match &sc.parent { Some(p) => sref(p, cp, ks, seen, scopes)?, None => SRef::None };
        let nstr = cp.strs.len() as u32;
        // записи в порядке имён: порядок хэш-таблицы от номеров не зависит
        let mut names: Vec<(u32, u32)> = sc.names.borrow().iter().map(|(&k, &v)| (k, v)).collect();
        if names.iter().any(|&(k, _)| k >= nstr) { return None; }
        names.sort_by(|a, b| cp.strs[a.0 as usize].as_str().cmp(cp.strs[b.0 as usize].as_str()));
        let flag = |x: u32| x & (SELF_BIT | IMP_BIT);
        let mut consts: Vec<u32> = sc.consts.borrow().iter().copied().collect();
        if consts.iter().any(|&k| (k & !(SELF_BIT | IMP_BIT)) >= nstr) { return None; }
        consts.sort_by(|a, b| cp.strs[(a & !(SELF_BIT | IMP_BIT)) as usize].as_str().cmp(cp.strs[(b & !(SELF_BIT | IMP_BIT)) as usize].as_str()).then(flag(*a).cmp(&flag(*b))));
        let mut lexs: Vec<u32> = sc.lexs.borrow().iter().copied().collect();
        if lexs.iter().any(|&k| (k & !(SELF_BIT | IMP_BIT)) >= nstr) { return None; }
        lexs.sort_by(|a, b| cp.strs[(a & !(SELF_BIT | IMP_BIT)) as usize].as_str().cmp(cp.strs[(b & !(SELF_BIT | IMP_BIT)) as usize].as_str()).then(flag(*a).cmp(&flag(*b))));
        let names = names.into_iter().map(|(k, v)| (ks.id(k), v)).collect();
        let consts = consts.into_iter().map(|k| ks.id(k & !(SELF_BIT | IMP_BIT)) | flag(k)).collect();
        let lexs = lexs.into_iter().map(|k| ks.id(k & !(SELF_BIT | IMP_BIT)) | flag(k)).collect();
        scopes.push(UScope { names, consts, lexs, strict: sc.strict, arrow: sc.arrow, params: sc.params.get(), fk: sc.fk, parent });
        let r = SRef::New((scopes.len() - 1) as u32);
        seen.insert(Rc::as_ptr(sc), r);
        Some(r)
    }
    let mut lazies = Vec::with_capacity(cp.lazies.len());
    for (fid, l) in cp.lazies.iter() {
        if *fid < ctx.fbase || *fid - ctx.fbase >= nf { return None; }
        let scope = sref(&l.scope, cp, &mut ks, &mut seen, &mut scopes)?;
        lazies.push(ULazy { fid: *fid - ctx.fbase, ofs: l.ofs, len: l.end - l.start, async_: l.async_, gen_: l.gen_, arrow: l.arrow, strict: l.strict, scope, ukey: l.ukey });
    }
    let mut class_src = Vec::with_capacity(cp.class_src.len());
    for (fid, t) in cp.class_src.iter() {
        if *fid < ctx.fbase || *fid - ctx.fbase >= nf { return None; }
        class_src.push((*fid - ctx.fbase, t.to_string()));
    }
    let strs: Vec<String> = ks.out.iter().map(|&g| cp.strs[g as usize].to_string()).collect();
    let consts: Vec<UC> = cs.out.iter().map(|&g| match &cp.consts[g as usize] { KC::F(f) => UC::F(f.to_bits()), KC::S(s) => UC::S(s.to_string()), KC::Big(b) => UC::Big(*b) }).collect();
    let mut top: Vec<(String, u32)> = top.to_vec();
    top.sort();
    Some(Unit { strs, consts, ins, seq: b.code.seq.clone(), rules: b.code.rules.clone(), base: b.code.base, fns, root: ctx.root - ctx.fbase, top, class_src, lazies, scopes })
}

// проверка записи до подключения: всё, что читает исполнитель без проверок, должно лежать в границах
fn valid(u: &Unit) -> bool {
    let n = u.fns.len();
    if (u.root as usize) >= n { return false; }
    let nt = u.ins.len() as u32;
    if u.base != nt { return false; }
    let nr = u.rules.len() as u32;
    let mut depth = vec![0usize; u.rules.len()];
    for (i, &(a, b)) in u.rules.iter().enumerate() {
        if a >= u.base + i as u32 || b >= u.base + i as u32 { return false; }
        let g = |s: u32| if s < u.base { 0 } else { depth[(s - u.base) as usize] };
        depth[i] = 1 + g(a).max(g(b));
        if depth[i] >= 60 { return false; }
    }
    if u.seq.iter().any(|&s| s >= u.base + nr) { return false; }
    let ls = u.seq.len() as u32;
    for f in &u.fns {
        if f.start >= ls || f.labels.iter().any(|&l| l >= ls) { return false; }
        if f.name != u32::MAX && f.name as usize >= u.strs.len() { return false; }
    }
    let (ns, nc) = (u.strs.len() as u32, u.consts.len() as u32);
    for &i in &u.ins {
        if matches!(i.op, Op::Unsup | Op::EvalCall | Op::ImpGet) { return false; }
        let ok = map_ins(i, &mut |r, x| match r { R::Key => if x < ns { Some(x) } else { None }, R::Const => if x < nc { Some(x) } else { None }, R::Fn => if (x as usize) < n { Some(x) } else { None }, _ => None });
        if ok.is_none() { return false; }
    }
    for (i, s) in u.scopes.iter().enumerate() {
        match s.parent { SRef::New(p) if p as usize >= i => return false, _ => {} }
        if s.names.iter().any(|&(k, _)| k >= ns) || s.consts.iter().any(|&k| (k & !(SELF_BIT | IMP_BIT)) >= ns) || s.lexs.iter().any(|&k| (k & !(SELF_BIT | IMP_BIT)) >= ns) { return false; }
    }
    for l in &u.lazies {
        if l.fid as usize >= n { return false; }
        match l.scope { SRef::New(p) if p as usize >= u.scopes.len() => return false, _ => {} }
    }
    if u.class_src.iter().any(|&(f, _)| f as usize >= n) { return false; }
    true
}

// подключить запись к исполнителю: отдаёт номер корневой функции и список имён верхнего уровня
pub(super) fn link(vm: &mut VM, cp: &mut Comp, u: &Unit, ctx: &LinkCtx) -> Option<(u32, Vec<(String, u32)>)> {
    if !valid(u) { return None; }
    for i in cp.strs.len()..vm.keys.len() { let s = vm.keys[i].clone(); cp.str_id.insert(s.clone(), i as u32); cp.strs.push(s); }
    if vm.fns.len() != cp.fn_base || !cp.fns.is_empty() { return None; }
    // отложенные функции: тексты берём заранее, чтобы при неудаче ничего не менять
    let mut texts: Vec<Rc<str>> = Vec::with_capacity(u.lazies.len());
    for l in &u.lazies {
        let (a, e) = (l.ofs as usize, l.ofs as usize + l.len as usize);
        if ctx.slice { texts.push(Rc::from(ctx.src.get(a..e)?)); } else { if ctx.src.get(a..e).is_none() { return None; } texts.push(ctx.src.clone()); }
    }
    for s in &u.scopes {
        for r in [s.parent] { if let SRef::Old(d) = r { if d as usize >= ctx.old.len() { return None; } } }
    }
    for l in &u.lazies { if let SRef::Old(d) = l.scope { if d as usize >= ctx.old.len() { return None; } } }
    let kmap: Vec<u32> = u.strs.iter().map(|s| cp.name(s)).collect();
    let cmap: Vec<u32> = u.consts.iter().map(|c| match c { UC::F(b) => cp.konst(K::F(f64::from_bits(*b))), UC::S(s) => cp.konst(K::S(s.clone())), UC::Big(b) => cp.konst(K::Big(*b)) }).collect();
    sync_tables(vm, cp);
    let fb = cp.fn_base as u32;
    let mut ins = Vec::with_capacity(u.ins.len());
    for &i in &u.ins {
        ins.push(map_ins(i, &mut |r, x| match r { R::Key => Some(kmap[x as usize]), R::Const => Some(cmap[x as usize]), R::Fn => Some(fb + x), _ => None })?);
    }
    let seg = vm.segs.len() as u32;
    for f in &u.fns {
        let name = if f.name == u32::MAX { u32::MAX } else { kmap[f.name as usize] };
        vm.fns.push(Box::new(FnRt { arrow: f.arrow, seg, start: f.start, nslots: f.nslots, nparams: f.nparams, labels: f.labels.clone(), leaf: f.leaf, args_slot: f.args_slot, sloppy: f.sloppy, strict: f.strict, flen: f.flen, rest: f.rest, name, kind: f.kind, early: f.early, lazy: false }));
    }
    vm.segs.push(Box::new(Code { seq: exact(u.seq.clone()), rules: exact(u.rules.clone()), base: u.base, ins: exact(ins) }));
    cp.fn_base += u.fns.len();
    for (f, t) in &u.class_src { vm.host.fn_text.insert(fb + f, Rc::from(t.as_str())); }
    // области имён
    let mut built: Vec<Rc<Scope>> = Vec::with_capacity(u.scopes.len());
    let get = |r: SRef, built: &Vec<Rc<Scope>>| -> Option<Rc<Scope>> { match r { SRef::None => None, SRef::Old(d) => Some(ctx.old[d as usize].clone()), SRef::New(i) => Some(built[i as usize].clone()) } };
    for s in &u.scopes {
        let unflag = |k: u32| kmap[(k & !(SELF_BIT | IMP_BIT)) as usize] | (k & (SELF_BIT | IMP_BIT));
        let names: FxHashMap<u32, u32> = s.names.iter().map(|&(k, v)| (kmap[k as usize], v)).collect();
        let consts: FxHashSet<u32> = s.consts.iter().map(|&k| unflag(k)).collect();
        let lexs: FxHashSet<u32> = s.lexs.iter().map(|&k| unflag(k)).collect();
        let parent = get(s.parent, &built);
        built.push(Rc::new(Scope { names: RefCell::new(names), consts: RefCell::new(consts), lexs: RefCell::new(lexs), strict: s.strict, arrow: s.arrow, params: std::cell::Cell::new(s.params), fk: s.fk, parent }));
    }
    for (l, t) in u.lazies.iter().zip(texts) {
        let scope = get(l.scope, &built)?;
        let fid = fb + l.fid;
        let (src, start, end) = if ctx.slice { (t, 0, l.len) } else { (t, l.ofs, l.ofs + l.len) };
        vm.fns[fid as usize].lazy = true;
        vm.host.lazy.insert(fid, LazyInfo { src, start, end, async_: l.async_, gen_: l.gen_, arrow: l.arrow, scope, strict: l.strict, ukey: l.ukey, ofs: l.ofs });
    }
    Some((fb + u.root, u.top.clone()))
}

// ---------- счётчики имён ----------
impl Comp {
    // имена временных ячеек и классов берут номера от ключа записи, а не от общего счёта: перевод один и тот же и при чтении, и при записи
    pub(super) fn cc_enter(&mut self) -> (u32, u32, u32) {
        let old = (self.tmp, self.ncls, self.npriv);
        if self.ukey != 0 { let b = ((self.ukey >> 2) as u32) & 0x0FFF_FFFF; self.tmp = b; self.ncls = b; self.npriv = b; }
        old
    }
    pub(super) fn cc_leave(&mut self, old: (u32, u32, u32)) { if self.ukey != 0 { self.tmp = old.0; self.ncls = old.1; self.npriv = old.2; } }
}

// ---------- двойной перевод для проверки ----------
// тот же скрипт в чистом переводчике: запись должна получиться той же, номера в таблицах там совсем другие
pub(super) fn cc_check_fresh(cp: &Comp, tree: &Value, a: &Unit, c0: (u32, u32, u32), plain: bool, nofuse: bool) {
    let mut b = Comp::default();
    b.cur_src = cp.cur_src.clone(); b.cur_shift = cp.cur_shift; b.slice = cp.slice; b.force_strict = cp.force_strict; b.ukey = cp.ukey;
    b.tmp = c0.0; b.ncls = c0.1; b.npriv = c0.2;
    let sv = b.cc_enter();
    let pf = b.func(tree, true);
    b.cc_leave(sv);
    let top: Vec<(String, u32)> = b.last_top.iter().map(|&(k, x)| (b.strs[k as usize].to_string(), x)).collect();
    let mut st = Stat::default();
    let bt = build(&mut b, 0, plain, nofuse, &mut st);
    let ub = capture(&b, &bt, &CapCtx { old: Vec::new(), fbase: 0, root: pf }, &top);
    let Some(ub) = ub else { panic!("кэш кода: чистый перевод не годится для записи, а основной годится"); };
    if *a != ub {
        let mut why = String::new();
        macro_rules! d { ($f:ident) => { if a.$f != ub.$f { why += &format!(" {}", stringify!($f)); } } }
        d!(strs); d!(consts); d!(ins); d!(seq); d!(rules); d!(base); d!(fns); d!(root); d!(top); d!(class_src); d!(lazies); d!(scopes);
        let first = |x: &Vec<Ins>, y: &Vec<Ins>| x.iter().zip(y.iter()).position(|(p, q)| p != q);
        eprintln!("кэш кода: перевод не совпал; поля:{}; команд {} и {}; первое расхождение команд {:?}; строк {} и {}", why, a.ins.len(), ub.ins.len(), first(&a.ins, &ub.ins), a.strs.len(), ub.strs.len());
        if let Some(p) = first(&a.ins, &ub.ins) { eprintln!("  {:?} против {:?}", a.ins[p], ub.ins[p]); }
        if a.strs != ub.strs { let p = a.strs.iter().zip(ub.strs.iter()).position(|(p, q)| p != q); eprintln!("  первое расхождение строк {:?}: {:?}", p, p.map(|p| (&a.strs[p], &ub.strs[p]))); }
        panic!("кэш кода: проверка не прошла");
    }
}

// ---------- двоичный вид ----------
struct Wr(Vec<u8>);
impl Wr {
    fn u(&mut self, mut x: u64) { loop { let b = (x & 0x7f) as u8; x >>= 7; if x == 0 { self.0.push(b); break; } self.0.push(b | 0x80); } }
    fn s(&mut self, s: &str) { self.u(s.len() as u64); self.0.extend_from_slice(s.as_bytes()); }
    fn sr(&mut self, r: SRef) { match r { SRef::None => self.u(0), SRef::Old(d) => self.u(1 + 2 * d as u64), SRef::New(i) => self.u(2 + 2 * i as u64) } }
}
struct Rd<'a> { b: &'a [u8], p: usize }
impl<'a> Rd<'a> {
    fn u(&mut self) -> Option<u64> {
        let mut x = 0u64; let mut sh = 0;
        loop { let c = *self.b.get(self.p)?; self.p += 1; x |= ((c & 0x7f) as u64) << sh; if c & 0x80 == 0 { return Some(x); } sh += 7; if sh > 63 { return None; } }
    }
    fn u32(&mut self) -> Option<u32> { u32::try_from(self.u()?).ok() }
    fn s(&mut self) -> Option<String> { let n = self.u()? as usize; let e = self.p.checked_add(n)?; let r = std::str::from_utf8(self.b.get(self.p..e)?).ok()?.to_string(); self.p = e; Some(r) }
    // длина списка не больше числа оставшихся байт: порча не вызовет огромного выделения
    fn n(&mut self) -> Option<usize> { let n = self.u()? as usize; if n > self.b.len() - self.p.min(self.b.len()) { None } else { Some(n) } }
    fn sr(&mut self) -> Option<SRef> { let x = self.u()?; Some(if x == 0 { SRef::None } else if x & 1 == 1 { SRef::Old(((x - 1) / 2) as u32) } else { SRef::New(((x - 2) / 2) as u32) }) }
}

fn ser(u: &Unit) -> Vec<u8> {
    let mut w = Wr(Vec::with_capacity(u.seq.len() * 2 + u.ins.len() * 4 + 4096));
    w.u(u.strs.len() as u64); for s in &u.strs { w.s(s); }
    w.u(u.consts.len() as u64);
    for c in &u.consts { match c { UC::F(b) => { w.u(0); w.u(*b); } UC::S(s) => { w.u(1); w.s(s); } UC::Big(b) => { w.u(2); w.s(&b.to_string()); } } }
    w.u(u.ins.len() as u64);
    for i in &u.ins { w.u(i.op as u8 as u64); w.u(i.a as u64); w.u(i.b as u64); }
    w.u(u.seq.len() as u64); for &s in &u.seq { w.u(s as u64); }
    w.u(u.rules.len() as u64); for &(a, b) in &u.rules { w.u(a as u64); w.u(b as u64); }
    w.u(u.base as u64);
    w.u(u.fns.len() as u64);
    for f in &u.fns {
        w.u((f.arrow as u64) | (f.leaf as u64) << 1 | (f.sloppy as u64) << 2 | (f.strict as u64) << 3 | (f.rest as u64) << 4 | (f.early as u64) << 5);
        for x in [f.start, f.nslots, f.nparams, f.args_slot, f.flen, f.name] { w.u(x as u64); }
        w.u(f.kind as u64);
        w.u(f.labels.len() as u64); for &l in &f.labels { w.u(l as u64); }
    }
    w.u(u.root as u64);
    w.u(u.top.len() as u64); for (k, v) in &u.top { w.s(k); w.u(*v as u64); }
    w.u(u.class_src.len() as u64); for (f, t) in &u.class_src { w.u(*f as u64); w.s(t); }
    w.u(u.scopes.len() as u64);
    for s in &u.scopes {
        w.u((s.strict as u64) | (s.arrow as u64) << 1 | (s.params as u64) << 2); w.u(s.fk as u64); w.sr(s.parent);
        w.u(s.names.len() as u64); for &(k, v) in &s.names { w.u(k as u64); w.u(v as u64); }
        w.u(s.consts.len() as u64); for &k in &s.consts { w.u(k as u64); }
        w.u(s.lexs.len() as u64); for &k in &s.lexs { w.u(k as u64); }
    }
    w.u(u.lazies.len() as u64);
    for l in &u.lazies {
        w.u((l.async_ as u64) | (l.gen_ as u64) << 1 | (l.arrow as u64) << 2 | (l.strict as u64) << 3);
        w.u(l.fid as u64); w.u(l.ofs as u64); w.u(l.len as u64); w.sr(l.scope); w.u(l.ukey);
    }
    w.0
}

fn de(b: &[u8]) -> Option<Unit> {
    let mut r = Rd { b, p: 0 };
    let n = r.n()?; let mut strs = Vec::with_capacity(n); for _ in 0..n { strs.push(r.s()?); }
    let n = r.n()?; let mut consts = Vec::with_capacity(n);
    for _ in 0..n { consts.push(match r.u()? { 0 => UC::F(r.u()?), 1 => UC::S(r.s()?), 2 => UC::Big(r.s()?.parse().ok()?), _ => return None }); }
    let n = r.n()?; let mut ins = Vec::with_capacity(n);
    for _ in 0..n { let op = op_from(u8::try_from(r.u()?).ok()?)?; ins.push(Ins { op, a: r.u32()?, b: r.u32()? }); }
    let n = r.n()?; let mut seq = Vec::with_capacity(n); for _ in 0..n { seq.push(r.u32()?); }
    let n = r.n()?; let mut rules = Vec::with_capacity(n); for _ in 0..n { rules.push((r.u32()?, r.u32()?)); }
    let base = r.u32()?;
    let n = r.n()?; let mut fns = Vec::with_capacity(n);
    for _ in 0..n {
        let fl = r.u()?;
        let (start, nslots, nparams, args_slot, flen, name) = (r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?, r.u32()?);
        let kind = u8::try_from(r.u()?).ok()?;
        let m = r.n()?; let mut labels = Vec::with_capacity(m); for _ in 0..m { labels.push(r.u32()?); }
        fns.push(UFn { arrow: fl & 1 != 0, leaf: fl & 2 != 0, sloppy: fl & 4 != 0, strict: fl & 8 != 0, rest: fl & 16 != 0, early: fl & 32 != 0, start, nslots, nparams, args_slot, flen, name, kind, labels });
    }
    let root = r.u32()?;
    let n = r.n()?; let mut top = Vec::with_capacity(n); for _ in 0..n { top.push((r.s()?, r.u32()?)); }
    let n = r.n()?; let mut class_src = Vec::with_capacity(n); for _ in 0..n { class_src.push((r.u32()?, r.s()?)); }
    let n = r.n()?; let mut scopes = Vec::with_capacity(n);
    for _ in 0..n {
        let fl = r.u()?; let fk = u8::try_from(r.u()?).ok()?; let parent = r.sr()?;
        let m = r.n()?; let mut names = Vec::with_capacity(m); for _ in 0..m { names.push((r.u32()?, r.u32()?)); }
        let m = r.n()?; let mut cs = Vec::with_capacity(m); for _ in 0..m { cs.push(r.u32()?); }
        let m = r.n()?; let mut lexs = Vec::with_capacity(m); for _ in 0..m { lexs.push(r.u32()?); }
        scopes.push(UScope { names, consts: cs, lexs, strict: fl & 1 != 0, arrow: fl & 2 != 0, params: fl & 4 != 0, fk, parent });
    }
    let n = r.n()?; let mut lazies = Vec::with_capacity(n);
    for _ in 0..n {
        let fl = r.u()?; let (fid, ofs, len) = (r.u32()?, r.u32()?, r.u32()?); let scope = r.sr()?; let ukey = r.u()?;
        lazies.push(ULazy { fid, ofs, len, async_: fl & 1 != 0, gen_: fl & 2 != 0, arrow: fl & 4 != 0, strict: fl & 8 != 0, scope, ukey });
    }
    if r.p != b.len() { return None; }
    Some(Unit { strs, consts, ins, seq, rules, base, fns, root, top, class_src, lazies, scopes })
}

// ---------- диск ----------
const MAGIC: &[u8; 4] = b"JSCC";
fn path_of(dir: &std::path::Path, ukey: u64) -> std::path::PathBuf { dir.join(format!("{:016x}.cc", ukey)) }

// запись по ключу; text — исходный текст, из которого она получена (сверка при чтении)
pub(super) fn cc_load(ukey: u64, text: &str) -> Option<Unit> {
    let dir = cc_dir()?;
    let b = match std::fs::read(path_of(dir, ukey)) { Ok(b) => b, Err(_) => { MISSES.fetch_add(1, AO::Relaxed); return None; } };
    BYTES_RD.fetch_add(b.len() as u64, AO::Relaxed);
    let u = (|| {
        if b.len() < 36 || &b[0..4] != MAGIC { return None; }
        let rd = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
        let (tl, th, pl, ph) = (rd(4), rd(12), rd(20), rd(28));
        if tl != text.len() as u64 || th != hash64(text.as_bytes(), 0x0fed_cba9_8765_4321) { return None; }
        let p = &b[36..];
        if p.len() as u64 != pl || hash64(p, 99) != ph { return None; }
        de(p)
    })();
    if u.is_some() { HITS.fetch_add(1, AO::Relaxed); } else { MISSES.fetch_add(1, AO::Relaxed); }
    u
}

// запись на диск идёт в отдельном потоке: основной поток только копирует запись в очередь
type Job = (u64, Unit, u64, u64);
static WQ: std::sync::Mutex<Option<(std::sync::mpsc::Sender<Job>, std::thread::JoinHandle<()>)>> = std::sync::Mutex::new(None);
fn write_job(dir: &std::path::Path, (ukey, u, tl, th): Job) {
    let p = ser(&u);
    let mut out = Vec::with_capacity(p.len() + 36);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&tl.to_le_bytes());
    out.extend_from_slice(&th.to_le_bytes());
    out.extend_from_slice(&(p.len() as u64).to_le_bytes());
    out.extend_from_slice(&hash64(&p, 99).to_le_bytes());
    out.extend_from_slice(&p);
    let fin = path_of(dir, ukey);
    let tmp = dir.join(format!("{:016x}.{}.tmp", ukey, std::process::id()));
    if std::fs::write(&tmp, &out).is_ok() { if std::fs::rename(&tmp, &fin).is_ok() { STORED.fetch_add(1, AO::Relaxed); } else { let _ = std::fs::remove_file(&tmp); } }
}
pub(super) fn cc_store(ukey: u64, u: &Unit, text: &str) {
    let Some(dir) = cc_dir() else { return };
    let job: Job = (ukey, u.clone(), text.len() as u64, hash64(text.as_bytes(), 0x0fed_cba9_8765_4321));
    let mut g = WQ.lock().unwrap();
    if g.is_none() {
        let (tx, rx) = std::sync::mpsc::channel::<Job>();
        let d = dir.clone();
        let h = std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&d); cc_sweep(&d);
            for j in rx { write_job(&d, j); }
        });
        *g = Some((tx, h));
    }
    if let Some((tx, _)) = g.as_ref() { let _ = tx.send(job); }
}
// дождаться записи всего, что в очереди (в конце работы страницы)
pub(super) fn cc_flush() {
    let w = WQ.lock().unwrap().take();
    if let Some((tx, h)) = w { drop(tx); let _ = h.join(); }
}

// место под кэш ограничено: раз в час, если больше предела (JSVM_CODE_CACHE_MB, по умолчанию 768), удаляются самые старые записи
fn cc_sweep(dir: &std::path::Path) {
    let mark = dir.join(".sweep");
    let fresh = std::fs::metadata(&mark).ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).map_or(false, |e| e.as_secs() < 3600);
    if fresh { return; }
    let _ = std::fs::write(&mark, b"");
    let cap: u64 = std::env::var("JSVM_CODE_CACHE_MB").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(768) * 1024 * 1024;
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, std::path::PathBuf)> = Vec::new();
    let mut total = 0u64;
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().map_or(true, |x| x != "cc" && x != "tmp") { continue; }
        let Ok(m) = e.metadata() else { continue };
        total += m.len();
        files.push((m.modified().unwrap_or(std::time::UNIX_EPOCH), m.len(), p));
    }
    if total <= cap { return; }
    files.sort();
    for (_, len, p) in files { if total <= cap / 10 * 8 { break; } if std::fs::remove_file(&p).is_ok() { total -= len; } }
}
