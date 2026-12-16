// Состояние машины и общие мелочи: ключи свойств, ошибки, вызов функции.
use super::*;
use corosensei::{Yielder, stack::DefaultStack};

pub(super) struct FnRt {
    pub(super) arrow: bool,
    pub(super) seg: u32,
    pub(super) start: u32,
    pub(super) nslots: u32,
    pub(super) nparams: u32,
    pub(super) labels: Vec<u32>,
    pub(super) leaf: bool,
    pub(super) args_slot: u32,
    pub(super) sloppy: bool,
    pub(super) strict: bool,
    pub(super) flen: u32,
    pub(super) rest: bool,
    pub(super) name: u32,
    pub(super) kind: u8,
    pub(super) early: bool,
    pub(super) lazy: bool,
}

pub(super) struct VM {
    pub(super) segs: Vec<Box<Code>>,
    pub(super) fns: Vec<Box<FnRt>>,
    pub(super) consts: Vec<V>,
    pub(super) gcache: Vec<u32>,
    pub(super) scripts: Vec<Rc<Frame>>,
    pub(super) keys: Vec<Str>,
    pub(super) key_id: FxHashMap<Str, u32>,
    pub(super) k_length: u32,
    pub(super) st: Vec<V>,
    pub(super) out: String,
    pub(super) exc: Option<V>,
    pub(super) pool: Vec<Vec<V>>,
    pub(super) re_lit: Vec<Option<ReCell>>,
    pub(super) pr: Protos,
    pub(super) kk: KK,
    pub(super) global: V,
    pub(super) arr_props: FxHashMap<usize, (Weak<RefCell<Vec<V>>>, Vec<(u32, V)>)>,
    pub(super) arr_props_gc: usize,
    // отказ записи (только чтение, нет setter-а, объект не расширяется): в строгом коде операция бросит TypeError
    pub(super) ro_fail: Option<Box<String>>,
    // состояние массивов: 1 — запрещено расширять, 2 — запечатан, 3 — заморожен
    pub(super) guard_arrs: usize,
    pub(super) pidx: (usize, usize, bool),
    pub(super) arr_protos: FxHashMap<usize, (Weak<RefCell<Vec<V>>>, V)>,
    pub(super) arr_state: FxHashMap<usize, (Weak<RefCell<Vec<V>>>, u8)>,
    pub(super) arr_guard_attr: bool,
    pub(super) arr_attr: FxHashMap<usize, (Weak<RefCell<Vec<V>>>, Vec<(usize, u8)>)>,
    pub(super) ctors: Vec<Rc<Clo>>,
    pub(super) ctors_gc: usize,
    pub(super) clos: Vec<Weak<Clo>>,
    pub(super) clos_gc: usize,
    pub(super) clo_made: usize,
    pub(super) gc_next: usize,
    pub(super) gc_runs: usize,
    pub(super) gc_freed: usize,
    pub(super) n_setters: usize,
    pub(super) n_proxy: usize,
    pub(super) new_target: bool,
    pub(super) rng: u64,
    pub(super) sym_n: u32,
    pub(super) lp: Loop,
    pub(super) cur_data: Option<Rc<Vec<V>>>,
    pub(super) host: Host,
    pub(super) last_exc: Option<V>,
    pub(super) dbg_key: u32,
    pub(super) dbg_fn: Vec<u32>,
    pub(super) dbg_on: bool,
    // JSVM_MISS=1: счётчик обращений к несуществующим глобальным именам и методам (см. exec.rs); без переменной None
    pub(super) miss: Option<Box<std::collections::BTreeMap<String, u64>>>,
    pub(super) nat_names: std::collections::HashMap<Nat, u32>,
    pub(super) nat_len: std::collections::HashMap<Nat, u32>,
    pub(super) nat_objs: std::collections::HashMap<Nat, Rc<RefCell<Obj>>>,
    pub(super) ylds: Vec<*const Yielder<GIn, V>>,
    pub(super) gen_bypass: bool,
    pub(super) gen_ret: Option<V>,
    pub(super) costacks: Vec<DefaultStack>,
    pub(super) genstacks: Vec<Vec<V>>,
    pub(super) tpl: FxHashMap<u32, V>,
    pub(super) cur_nt: V,
    pub(super) nt_next: V,
    pub(super) stk_lo: usize,
    pub(super) depth: i32,
    pub(super) open_iters: Vec<OpenIt>,
    pub(super) tok: u64,
    pub(super) json_mark: usize,
    pub(super) itp: Vec<V>,
    pub(super) re_ctor: V,

    pub(super) scache: Option<(Str, Option<Rc<[u16]>>)>,
}
pub(super) const MAX_DEPTH: i32 = 10000;
impl VM {
    pub(super) fn ks(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.key_id.get(s) { return i; }
        self.key(s.into())
    }
    pub(super) fn sym_key(&self, k: u32) -> bool { self.keys[k as usize].starts_with('\u{1}') }
    pub(super) fn throw_err(&mut self, kind: u8, msg: &str) -> V {
        let e = self.make_err(kind, msg); self.exc = Some(e); V::U
    }
    // кадры для error.stack: при JSVM_TRACE=1 имена выполняющихся функций (самая внутренняя первой), иначе заглушка
    pub(super) fn stack_frames(&self) -> String {
        if !self.dbg_on { return String::from("\n    at <jsvm>"); }
        self.dbg_fn.iter().rev().take(40).map(|&i| { let n = self.fns[i as usize].name; format!("\n    at {}#{} {}", if (n as usize) < self.keys.len() { &*self.keys[n as usize] } else { "?" }, i, FN_SRC.lock().unwrap().get(&i).cloned().unwrap_or_default()) }).collect::<String>()
    }
    pub(super) fn make_err(&mut self, kind: u8, msg: &str) -> V {
        let p = self.pr.errs[kind as usize].clone();
        let e = new_o(&p, Kind::Err);
        let km = self.kk.message; let kst = self.ks("stack");
        let name = to_s(&self.get_prop(&p, self.kk.name)); let fr = self.stack_frames();
        if let V::O(o) = &e { let mut o = o.borrow_mut(); o.props.push((km, V::S(msg.into()))); o.props.push((kst, V::S(format!("{}: {}{}", name, msg, fr).into()))); o.hidden.push(km); o.hidden.push(kst); }
        e
    }
    pub(super) fn call_fn(&mut self, f: &V, this: V, args: Vec<V>) -> Option<V> {
        let n = args.len(); self.st.extend(args);
        let r = self.invoke(f.clone(), this, n);
        if self.exc.is_some() { None } else { Some(r) }
    }
    pub(super) fn sym_desc(&self, k: u32) -> String { let s = &self.keys[k as usize][1..]; match s.find(':') { Some(i) if !s.starts_with("Symbol.") => s[i + 1..].to_string(), _ => s.to_string() } }
    pub(super) fn key(&mut self, s: Str) -> u32 {
        if let Some(&i) = self.key_id.get(&s) { return i; }
        let i = self.keys.len() as u32; self.keys.push(s.clone()); self.key_id.insert(s, i); i
    }
    pub(super) fn dbg_ctx(&self, prev: u32) -> String {
        let names: Vec<String> = self.dbg_fn.iter().rev().take(8).map(|&i| { let n = self.fns[i as usize].name; format!("{}#{}", if (n as usize) < self.keys.len() { &*self.keys[n as usize] } else { "?" }, i) }).collect();
        format!(" [до этого читали {:?}; стек {}]", &*self.keys[prev as usize], names.join(" < "))
    }
    pub(super) fn key_disp(&self, k: u32) -> String { if self.sym_key(k) { format!("Symbol({})", self.sym_desc(k)) } else { self.keys[k as usize].to_string() } }
}
pub(super) fn new_vm() -> VM {
    let objp = new_o(&V::N, Kind::Plain);
    let mk = |k: Kind| new_o(&objp, k);
    let errs0 = mk(Kind::Plain);
    let pr = Protos { object: objp.clone(), function: mk(Kind::Fn(Nat::Noop)), array: mk(Kind::Plain), string: mk(Kind::Prim(Box::new(V::S("".into())))), number: mk(Kind::Prim(Box::new(V::F(0.0)))),
        boolean: mk(Kind::Prim(Box::new(V::B(false)))), bigint: mk(Kind::Plain), regexp: mk(Kind::Plain), symbol: mk(Kind::Plain), map: mk(Kind::Plain), set: mk(Kind::Plain), iter: mk(Kind::Plain), date: mk(Kind::Plain), promise: mk(Kind::Plain), genp: mk(Kind::Plain), fkind: Vec::new(),
        errs: { let mut v = vec![errs0.clone()]; for _ in 1..8 { v.push(new_o(&errs0, Kind::Plain)); } v }, typed: Vec::new() };
    let global = mk(Kind::Plain);
    let mut vm = VM { segs: Vec::new(), fns: Vec::new(), consts: Vec::new(), gcache: Vec::new(), scripts: Vec::new(), keys: Vec::new(), key_id: FxHashMap::default(), k_length: 0,
        st: Vec::with_capacity(1 << 21), out: String::new(), exc: None, pool: Vec::new(), re_lit: Vec::new(),
        pr, n_proxy: 0, kk: KK::default(), global, arr_props: FxHashMap::default(), arr_props_gc: 1024, ro_fail: None, guard_arrs: 0, pidx: (usize::MAX, 0, false), arr_state: FxHashMap::default(), arr_protos: FxHashMap::default(), arr_attr: FxHashMap::default(), arr_guard_attr: false, ctors: Vec::new(), ctors_gc: 4096, clos: Vec::new(), clos_gc: 8192, clo_made: 0, gc_next: 100_000, gc_runs: 0, gc_freed: 0, n_setters: 0, new_target: false, nt_next: V::U, rng: 0x2545F4914F6CDD1D, sym_n: 0, lp: Loop::default(), cur_data: None, host: Host::default(), last_exc: None, dbg_key: 0, dbg_fn: Vec::new(), dbg_on: std::env::var("JSVM_TRACE").is_ok(), miss: std::env::var_os("JSVM_MISS").map(|_| Box::default()), nat_names: Default::default(), nat_len: Default::default(), nat_objs: Default::default(), ylds: Vec::new(), gen_bypass: false, gen_ret: None, costacks: Vec::new(), genstacks: Vec::new(), tpl: FxHashMap::default(), cur_nt: V::U, depth: 0, open_iters: Vec::new(), tok: 0, json_mark: 0, itp: Vec::new(), re_ctor: V::U, stk_lo: { let p = 0u8; (&p as *const u8 as usize).saturating_sub(STACK_MAIN - (32 << 20)) }, scache: None };
    vm.k_length = vm.ks("length");
    vm.kk = KK { message: vm.ks("message"), name: vm.ks("name"), prototype: vm.ks("prototype"), constructor: vm.ks("constructor"), tostring: vm.ks("toString"), valueof: vm.ks("valueOf"),
        iter: vm.ks("\u{1}Symbol.iterator"), next: vm.ks("next"), value: vm.ks("value"), done: vm.ks("done"), get: vm.ks("get"), set: vm.ks("set"), enumerable: vm.ks("enumerable"),
        configurable: vm.ks("configurable"), writable: vm.ks("writable"), tojson: vm.ks("toJSON"), tostringtag: vm.ks("\u{1}Symbol.toStringTag"), proto: vm.ks("__proto__") };
    vm.setup(); vm.apply_arity();
    // прототипы встроенных итераторов с разными toStringTag: Array/String/Map/Set/RegExp String
    let tt = vm.ks("\u{1}Symbol.toStringTag");
    let base = vm.pr.iter.clone();
    // у Iterator.prototype toStringTag — аксессор (iterator_helpers.rs), поэтому у каждого итератора свой прототип
    for tag in ["Array Iterator", "String Iterator", "Map Iterator", "Set Iterator", "RegExp String Iterator", "Iterator Helper"] {
        let p = new_o(&base, Kind::Plain);
        vm.define_own(&p, tt, V::S(tag.into()), true); if let V::O(m) = &p { m.borrow_mut().set_flag(tt, RO_BIT, true); } vm.itp.push(p);
    }
    // itp[6]: %WrapForValidIteratorPrototype% (Iterator.from), без своего toStringTag
    let wp = new_o(&base, Kind::Plain); vm.itp.push(wp);
    vm.iter_helper_protos();
    { let nk = vm.kk.next; let p = vm.itp[4].clone(); vm.nat_names.entry(Nat::ReStrNext).or_insert(nk); vm.define_own(&p, nk, V::Nat(Nat::ReStrNext), true); }
    vm
}
