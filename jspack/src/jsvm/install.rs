// Подключение переведённых функций к исполнителю: сжатие Re-Pair и чтение из сжатого потока.
use super::*;

// ---------- сжатие ----------
// mark[i] != 0: на символе i начинается функция или метка; пары через такую границу не склеиваются
pub(super) fn repair(seq: &mut Vec<u32>, mark: &mut Vec<u32>, nterm: u32) -> Vec<(u32, u32)> {
    let mut rules: Vec<(u32, u32)> = Vec::new();
    for _round in 0..200 {
        let mut cnt: FxHashMap<u64, u32> = FxHashMap::default();
        for i in 0..seq.len().saturating_sub(1) {
            if mark[i + 1] == u32::MAX { *cnt.entry(((seq[i] as u64) << 32) | seq[i + 1] as u64).or_insert(0) += 1; }
        }
        let mut best: Vec<(u64, u32)> = cnt.into_iter().filter(|&(_, c)| c >= 4).collect();
        if best.is_empty() { break; }
        best.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        best.truncate(50_000);
        let mut chosen: FxHashMap<u64, u32> = FxHashMap::default();
        for (k, _) in &best { let id = nterm + rules.len() as u32; rules.push(((k >> 32) as u32, *k as u32)); chosen.insert(*k, id); }
        let (mut ns, mut nm) = (Vec::with_capacity(seq.len()), Vec::with_capacity(seq.len()));
        let mut i = 0;
        while i < seq.len() {
            if i + 1 < seq.len() && mark[i + 1] == u32::MAX {
                if let Some(&id) = chosen.get(&(((seq[i] as u64) << 32) | seq[i + 1] as u64)) { ns.push(id); nm.push(mark[i]); i += 2; continue; }
            }
            ns.push(seq[i]); nm.push(mark[i]); i += 1;
        }
        *seq = ns; *mark = nm;
    }
    rules
}

pub(super) struct Code { pub(super) seq: Vec<u32>, pub(super) rules: Vec<(u32, u32)>, pub(super) base: u32, pub(super) ins: Vec<Ins> }
pub(super) struct Cur { pub(super) pos: u32, pub(super) sp: usize, pub(super) st: [std::mem::MaybeUninit<u32>; 64] }
impl Code {
    #[inline(always)]
    pub(super) fn next(&self, c: &mut Cur) -> u32 {
        // глубина правил проверена при сжатии (< 60), номера правил — по построению внутри списка; читаем только то, что сами записали
        let mut s = if c.sp > 0 { c.sp -= 1; unsafe { c.st.get_unchecked(c.sp).assume_init() } } else { let s = self.seq[c.pos as usize]; c.pos += 1; s };
        while s >= self.base {
            let (a, b) = unsafe { *self.rules.get_unchecked((s - self.base) as usize) };
            unsafe { c.st.get_unchecked_mut(c.sp).write(b); }
            c.sp += 1; s = a;
        }
        s
    }
}
pub(super) fn varint(x: u32) -> usize { match x { 0..=127 => 1, 128..=16383 => 2, 16384..=2097151 => 3, _ => 4 } }
#[derive(Default)]
pub(super) struct Stat {
    pub(super) prog_ins: usize,
    pub(super) all_ins: usize,
    pub(super) kinds: usize,
    pub(super) rules: usize,
    pub(super) depth: usize,
    pub(super) plain_bytes: usize,
    pub(super) comp_bytes: usize,
    pub(super) ins_bytes: usize,
}

// перевести разобранный скрипт в команды, сжать отдельным куском и подключить к исполнителю
pub(super) fn load_script(vm: &mut VM, cp: &mut Comp, tree: &Value, plain: bool, nofuse: bool, st: &mut Stat) -> (u32, Vec<(String, u32)>) {
    for i in cp.strs.len()..vm.keys.len() { let s = vm.keys[i].clone(); cp.str_id.insert(s.clone(), i as u32); cp.strs.push(s); }
    let f0 = cp.fns.len();
    // кэш кода: счётчики имён берутся от ключа скрипта, чтобы имена не зависели от того, что переводилось раньше
    let c0 = (cp.tmp, cp.ncls, cp.npriv);
    let saved = cp.cc_enter();
    let t = Instant::now(); let pfid = cp.func(tree, true); pt_add(3, t);
    cp.cc_leave(saved);
    let top: Vec<(String, u32)> = cp.last_top.iter().map(|&(k, x)| (cp.strs[k as usize].to_string(), x)).collect();
    let want_store = cp.ukey != 0 && cc_store_on();
    let check = cc_check();
    if (want_store || check) && f0 == 0 {
        sync_tables(vm, cp);
        let b = build(cp, f0, plain, nofuse, st);
        let unit = capture(cp, &b, &CapCtx { old: Vec::new(), fbase: cp.fn_base as u32, root: pfid }, &top);
        if let Some(u) = unit {
            if check && cp.ukey != 0 { cc_check_fresh(cp, tree, &u, c0, plain, nofuse); }
            if want_store { if let Some(t) = cp.cur_src.as_deref() { cc_store(cp.ukey, &u, t); } }
            if check {
                // проверка: исполнитель получает программу не из перевода, а из записи, как при чтении кэша
                cp.fns = Vec::new(); cp.class_src.clear(); cp.lazies.clear();
                let ctx = LinkCtx { src: cp.cur_src.clone().unwrap_or_else(|| Rc::from("")), slice: cp.slice, old: Vec::new() };
                return link(vm, cp, &u, &ctx).expect("кэш кода: запись не подключилась");
            }
        } else if cp.ukey != 0 { for (_, l) in cp.lazies.iter_mut() { l.ukey = 0; } }
        commit(vm, cp, b);
    } else {
        if cp.ukey != 0 { for (_, l) in cp.lazies.iter_mut() { l.ukey = 0; } }
        install(vm, cp, f0, plain, nofuse, st);
    }
    (pfid, top)
}

// вектор точной ёмкости: shrink_to_fit у mimalloc не трогает блок, пока тот больше половины прежнего
pub(super) fn exact<T: Copy>(v: Vec<T>) -> Vec<T> { if v.capacity() > v.len() + v.len() / 32 + 1 { let mut n = Vec::with_capacity(v.len()); n.extend_from_slice(&v); n } else { v } }

// общие таблицы исполнителя догоняют таблицы переводчика: ключи, константы
pub(super) fn sync_tables(vm: &mut VM, cp: &Comp) {
    for i in vm.keys.len()..cp.strs.len() { let k = vm.key(cp.strs[i].clone()); debug_assert_eq!(k as usize, i); }
    for k in &cp.consts[vm.consts.len()..] { vm.consts.push(match k { KC::F(f) => V::F(*f), KC::S(s) => V::S(s.clone()), KC::Big(b) => V::Big(Rc::new(Bi::from(*b))) }); }
    vm.re_lit.resize(vm.consts.len(), None);
    vm.gcache.resize(vm.keys.len(), u32::MAX);
}

// результат сборки: всё, что нужно исполнителю от переведённых функций, пока ещё не подключённое
pub(super) struct Built { pub(super) rts: Vec<FnRt>, pub(super) code: Code }

// склейка, общая таблица команд, сжатие; переводчик остаётся нетронутым, кроме списка функций (команды из него уходят)
pub(super) fn build(cp: &mut Comp, f0: usize, plain: bool, nofuse: bool, st: &mut Stat) -> Built {
    if !nofuse { for f in cp.fns[f0..].iter_mut() { fuse(f); fuse(f); fuse(f); } }
    let mut tid: FxHashMap<Ins, u32> = FxHashMap::default(); let mut ins: Vec<Ins> = Vec::new();
    let (mut seq, mut mark) = (Vec::new(), Vec::new());
    let mut starts = Vec::new();
    for f in &cp.fns[f0..] {
        let s0 = seq.len(); starts.push(s0);
        for (i, x) in f.code.iter().enumerate() {
            let t = *tid.entry(*x).or_insert_with(|| { ins.push(*x); (ins.len() - 1) as u32 });
            seq.push(t); mark.push(if i == 0 || f.labels.contains(&(i as u32)) { (s0 + i) as u32 } else { u32::MAX });
        }
    }
    let n_ins = seq.len();
    st.all_ins += n_ins; if st.prog_ins == 0 && st.all_ins == n_ins { st.prog_ins = n_ins; }
    st.plain_bytes += seq.iter().map(|&t| varint(t)).sum::<usize>();
    let nterm = ins.len() as u32;
    let t = Instant::now(); let rules = if plain { Vec::new() } else { repair(&mut seq, &mut mark, nterm) }; pt_add(4, t);
    let mut pos_of: FxHashMap<u32, u32> = FxHashMap::default();
    for (p, &m) in mark.iter().enumerate() { if m != u32::MAX { pos_of.insert(m, p as u32); } }
    let mut rts = Vec::with_capacity(cp.fns.len() - f0);
    for (f, &s0) in cp.fns[f0..].iter().zip(&starts) {
        rts.push(FnRt { arrow: f.arrow, seg: u32::MAX, start: pos_of[&(s0 as u32)], nslots: f.nslots, nparams: f.nparams, leaf: !f.code.iter().any(|x| x.op == Op::Closure || x.op == Op::EvalCall), args_slot: f.args_slot, sloppy: f.sloppy, strict: f.strict, flen: f.flen, rest: f.rest, name: f.name, kind: f.kind, early: f.early, lazy: false,
            labels: f.labels.iter().map(|&l| pos_of[&((s0 + l as usize) as u32)]).collect() });
        // команды уже лежат в сжатом куске; исходный список больше не нужен
    }
    for f in cp.fns[f0..].iter_mut() { f.code = Vec::new(); f.labels = Vec::new(); }
    st.comp_bytes += seq.iter().map(|&t| varint(t)).sum::<usize>() + rules.iter().map(|&(a, b)| varint(a) + varint(b)).sum::<usize>();
    st.ins_bytes += ins.iter().map(|i| 1 + varint(i.a) + if i.b != 0 { varint(i.b) } else { 0 }).sum::<usize>();
    st.kinds += ins.len(); st.rules += rules.len();
    let code = Code { seq: exact(seq), rules: exact(rules), base: nterm, ins: exact(ins) };
    let mut d = vec![0usize; code.rules.len()];
    for (i, &(a, b)) in code.rules.iter().enumerate() {
        let g = |s: u32, d: &Vec<usize>| if s < code.base { 0 } else { d[(s - code.base) as usize] };
        d[i] = 1 + g(a, &d).max(g(b, &d)); st.depth = st.depth.max(d[i]);
    }
    assert!(st.depth < 60, "правила слишком глубокие для курсора");
    Built { rts, code }
}

// подключить собранное к исполнителю
pub(super) fn commit(vm: &mut VM, cp: &mut Comp, b: Built) {
    let seg = vm.segs.len() as u32;
    for mut r in b.rts { r.seg = seg; vm.fns.push(Box::new(r)); }
    vm.segs.push(Box::new(b.code));
    // переведённые функции живут в исполнителе; их описания в переводчике больше не нужны (fid считается от fn_base)
    cp.fn_base += cp.fns.len(); cp.fns = Vec::new();
    for (fid, t) in cp.class_src.drain(..) { vm.host.fn_text.insert(fid, t); }
    for (fid, info) in cp.lazies.drain(..) { vm.fns[fid as usize].lazy = true; vm.host.lazy.insert(fid, info); }
}

// подключить переведённые функции cp.fns[f0..] к исполнителю: общие таблицы, склейка, сжатие отдельным куском
pub(super) fn install(vm: &mut VM, cp: &mut Comp, f0: usize, plain: bool, nofuse: bool, st: &mut Stat) {
    sync_tables(vm, cp);
    let b = build(cp, f0, plain, nofuse, st);
    commit(vm, cp, b);
}
