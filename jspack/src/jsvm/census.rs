// Перепись памяти движка (PROG_DBG=1): обход живых объектов от корней и подсчёт таблиц по категориям.
// Размеры считаются по запросам к аллокатору (как счётчик LIVE) и по классам mimalloc (что реально занято).
use super::*;
use std::mem::size_of;

// класс mimalloc: до 64 Б кратно 8, дальше четыре класса на удвоение
fn bin(n: usize) -> usize {
    if n == 0 { return 0; }
    if n <= 64 { return (n + 7) & !7; }
    let p = 1usize << (usize::BITS - 1 - (n - 1).leading_zeros());
    let step = p / 4; (n + step - 1) / step * step
}
fn hm<K, T>(cap: usize) -> usize { if cap == 0 { return 0; } let b = if cap < 4 { 4 } else if cap < 8 { 8 } else { (cap * 8 / 7).next_power_of_two() }; b * size_of::<(K, T)>() + b + 16 }

static GEN_RESERVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
#[derive(Default, Clone, Copy)]
struct Cat { n: usize, req: usize, bin: usize }
impl Cat { fn add(&mut self, req: usize) { self.n += 1; self.req += req; self.bin += bin(req); } fn addq(&mut self, req: usize) { self.add(req) } fn addp(&mut self, p: &[usize]) { self.n += 1; let r: usize = p.iter().sum(); self.req += r; self.bin += p.iter().map(|&x| bin(x)).sum::<usize>(); } fn add_n(&mut self, n: usize, req: usize) { self.n += n; self.req += req; self.bin += bin(req); } }

#[derive(Default)]
struct Census {
    seen: FxHashSet<usize>,
    cats: Vec<(&'static str, Cat)>,
    str_content: FxHashMap<Str, u32>,
    arr_kinds: [Cat; 5], arr_elems: [usize; 5],
    obj_props_hist: [usize; 8],
    obj_kinds: [Cat; 16],
    frame_empty: usize, caps: [usize; 32], arr_slack: usize, fr_slack: usize, map_slack: usize, map_h: [usize; 6], map_weak: usize, map_ents: usize, mk_size: usize, props_slots: usize, props_used: usize,
}
impl Census {
    fn cat(&mut self, name: &'static str) -> &mut Cat {
        if let Some(i) = self.cats.iter().position(|c| c.0 == name) { return &mut self.cats[i].1; }
        self.cats.push((name, Cat::default())); &mut self.cats.last_mut().unwrap().1
    }
    fn new_ptr(&mut self, p: usize) -> bool { self.seen.insert(p) }
}
const KIND_NAMES: [&str; 15] = ["Plain", "Fn", "Bound", "NatD", "Promise", "Map", "Set", "Iter", "Date", "Err", "Prim", "Buf", "Typed", "Gen", "Proxy"];
fn kind_idx(k: &Kind) -> usize { match k { Kind::Plain => 0, Kind::Fn(_) => 1, Kind::Bound(_) => 2, Kind::NatD(..) => 3, Kind::Promise(_) => 4, Kind::Map(_) => 5, Kind::Set(_) => 6, Kind::Iter(..) | Kind::MapIter(..) | Kind::IterH(..) => 7, Kind::Date(_) => 8, Kind::Err => 9, Kind::Prim(_) => 10, Kind::Buf(_) => 11, Kind::Typed(_) | Kind::DView(_) => 12, Kind::Gen(_) => 13, Kind::Proxy(_) => 14 } }

enum Item { V(V), F(Rc<Frame>) }

impl VM {
    fn census_walk(&self, roots: Vec<V>, c: &mut Census) {
        let mut work: Vec<Item> = roots.into_iter().map(Item::V).collect();
        while let Some(it) = work.pop() {
            match it {
                Item::F(f) => {
                    if !c.new_ptr(Rc::as_ptr(&f) as *const u8 as usize) { continue; }
                    let s = unsafe { &*f.s.get() };
                    c.cat("Frame (кадр замыканий)").add(16 + size_of::<Frame>());
                    c.cat("Frame: ячейки").add(s.capacity() * size_of::<V>()); c.fr_slack += (s.capacity() - s.len()) * size_of::<V>();
                    if s.is_empty() { c.frame_empty += 1; }
                    for v in s.iter() { if crate::jsvm::value::heap(v) { work.push(Item::V(v.clone())); } }
                    if crate::jsvm::value::heap(&f.this) { work.push(Item::V(f.this.clone())); }
                    if let Some(u) = &f.up { work.push(Item::F(u.clone())); }
                }
                Item::V(v) => match &v {
                    V::S(s) => {
                        if !c.new_ptr(s.as_ptr() as usize) { continue; }
                        let n = s.len();
                        let name = if n <= 16 { "Строки ≤16 Б" } else if n <= 64 { "Строки 17–64 Б" } else if n <= 256 { "Строки 65–256 Б" } else { "Строки >256 Б" };
                        c.cat(name).add(16 + n);
                        *c.str_content.entry(s.clone()).or_insert(0) += 1;
                    }
                    V::A(a) => {
                        if !c.new_ptr(Rc::as_ptr(a) as *const u8 as usize) { continue; }
                        let b = a.borrow();
                        let k = if b.is_empty() { 0 } else if b.iter().all(|x| matches!(x, V::F(_))) { 1 } else if b.iter().all(|x| matches!(x, V::S(_))) { 2 } else if b.iter().all(|x| matches!(x, V::O(_) | V::A(_) | V::C(_))) { 3 } else { 4 };
                        let req = b.capacity() * size_of::<V>(); c.arr_slack += (b.capacity() - b.len()) * size_of::<V>();
                        c.arr_kinds[k].addq(16 + size_of::<RefCell<Vec<V>>>() + req); c.arr_elems[k] += b.len();
                        c.cat("Массивы: заголовок Rc").add(16 + size_of::<RefCell<Vec<V>>>());
                        if req > 0 { c.cat("Массивы: буфер элементов").add(req); }
                        for x in b.iter() { if crate::jsvm::value::heap(x) { work.push(Item::V(x.clone())); } }
                    }
                    V::O(o) => {
                        if !c.new_ptr(Rc::as_ptr(o) as *const u8 as usize) { continue; }
                        let ob = o.borrow();
                        let ki = kind_idx(&ob.kind);
                        c.cat("Obj: заголовок Rc<RefCell<Obj>>").add(16 + size_of::<RefCell<Obj>>());
                        let pc = ob.props.v.capacity() * size_of::<(u32, V)>();
                        if pc > 0 { c.cat("Obj: свойства (Vec<(u32,V)>)").add(pc); }
                        if let Some(ix) = ob.props.idx.map() { c.cat("Obj: хэш-индекс свойств").addp(&[size_of::<FxHashMap<u32, u32>>(), hm::<u32, u32>(ix.capacity())]); }
                        if !ob.hidden.is_empty() { c.cat("Obj: hidden").addp(&[24, ob.hidden.len() * 4]); }
                        c.obj_kinds[ki].addq(16 + size_of::<RefCell<Obj>>() + pc);
                        c.caps[ob.props.v.capacity().min(31)] += 1; c.props_slots += ob.props.v.capacity(); c.props_used += ob.props.v.len();
                        let np = ob.props.v.len(); c.obj_props_hist[match np { 0 => 0, 1 => 1, 2 => 2, 3..=4 => 3, 5..=8 => 4, 9..=16 => 5, 17..=64 => 6, _ => 7 }] += 1;
                        for (_, x) in ob.props.v.iter() { if crate::jsvm::value::heap(x) { work.push(Item::V(x.clone())); } }
                        if crate::jsvm::value::heap(&ob.proto) { work.push(Item::V(ob.proto.clone())); }
                        match &ob.kind {
                            Kind::Bound(b) => { c.cat("Obj: Bound/NatD").addp(&[16 + size_of::<(V, V, Vec<V>)>(), b.2.capacity() * size_of::<V>()]); work.push(Item::V(b.0.clone())); work.push(Item::V(b.1.clone())); for x in b.2.iter() { work.push(Item::V(x.clone())); } }
                            Kind::NatD(b) => { let d = &b.1; c.cat("Obj: Bound/NatD").addp(&[16 + 24 + 24, d.capacity() * size_of::<V>()]); for x in d.iter() { work.push(Item::V(x.clone())); } }
                            Kind::Promise(p) => { if c.new_ptr(Rc::as_ptr(p) as *const u8 as usize) { let p = p.borrow(); c.cat("Obj: Promise").addp(&[16 + size_of::<RefCell<Prom>>(), p.reacts.capacity() * size_of::<(V, V, V)>()]); work.push(Item::V(p.val.clone())); for r in p.reacts.iter() { work.push(Item::V(r.0.clone())); work.push(Item::V(r.1.clone())); work.push(Item::V(r.2.clone())); } } }
                            Kind::Map(m) | Kind::Set(m) => {
                                c.map_slack += (m.ents.capacity() - m.ents.len()) * 48; c.map_h[match m.ents.len() { 0 => 0, 1..=2 => 1, 3..=8 => 2, 9..=32 => 3, 33..=200 => 4, _ => 5 }] += 1; if m.weak.is_some() { c.map_weak += 1; } c.map_ents += m.ents.len(); c.mk_size = size_of::<MK>(); c.cat("Obj: Map/Set").addp(&[size_of::<MapData>(), m.ents.capacity() * size_of::<Option<(V, V)>>(), hm::<MK, usize>(m.idx.as_ref().map_or(0, |x| x.capacity() + 4))]);
                                for e in m.ents.iter().flatten() { work.push(Item::V(e.0.clone())); work.push(Item::V(e.1.clone())); }
                            }
                            Kind::Iter(b) => { c.cat("Obj: Iter").add(b.xs.capacity() * size_of::<V>() + 32); for x in b.xs.iter() { work.push(Item::V(x.clone())); } }
                            Kind::Prim(x) => { work.push(Item::V((**x).clone())); }
                            Kind::MapIter(x) => { work.push(Item::V(x.src.clone())); }
                            Kind::IterH(h) => { if let Ok(hb) = h.try_borrow() { for v in [&hb.under, &hb.next, &hb.f, &hb.inner, &hb.inner_next] { work.push(Item::V(v.clone())); } for (a, b) in hb.items.iter() { work.push(Item::V(a.clone())); work.push(Item::V(b.clone())); } } }
                            Kind::Buf(b) => { if c.new_ptr(Rc::as_ptr(b) as *const u8 as usize) { c.cat("Буферы байтов").addp(&[16 + 32, b.borrow().capacity()]); } }
                            Kind::Typed(t) | Kind::DView(t) => { if c.new_ptr(Rc::as_ptr(&t.buf) as *const u8 as usize) { c.cat("Буферы байтов").addp(&[16 + 32, t.buf.borrow().capacity()]); } }
                            Kind::Gen(g) => {
                                if c.new_ptr(Rc::as_ptr(g) as *const u8 as usize) {
                                    let g = g.borrow();
                                    // стек значений генератора резервируется целиком (4 МиБ виртуально), физически занят только до длины: в LIVE он есть, в RSS нет
                                    c.cat("Obj: Gen/async (состояние)").addp(&[16 + size_of::<RefCell<GenSt>>(), g.stack.len() * size_of::<V>()]);
                                    GEN_RESERVE.fetch_add((g.stack.capacity() - g.stack.len()) * size_of::<V>(), std::sync::atomic::Ordering::Relaxed);
                                    if g.co.is_some() { c.cat("Корутины: живых стеков").add_n(1, 0); }
                                    work.push(Item::V(g.promise.clone()));
                                    for x in g.stack.iter() { work.push(Item::V(x.clone())); }
                                    if let Some((cl, t, a)) = &g.start { work.push(Item::V(V::C(cl.clone()))); work.push(Item::V(t.clone())); for x in a { work.push(Item::V(x.clone())); } }
                                    for q in g.queue.iter() { work.push(Item::V(q.1.clone())); work.push(Item::V(q.2.clone())); }
                                }
                            }
                            _ => {}
                        }
                    }
                    V::C(cl) => {
                        if !c.new_ptr(Rc::as_ptr(cl) as *const u8 as usize) { continue; }
                        c.cat("Замыкания Clo").add(16 + size_of::<Clo>());
                        work.push(Item::F(cl.env.clone()));
                        if let Some(o) = cl.obj.get() { work.push(Item::V(V::O(o.clone()))); }
                    }
                    V::It(i) => { if c.new_ptr(Rc::as_ptr(i) as *const u8 as usize) { let b = i.borrow(); c.cat("Итераторы It").addp(&[16 + 8 + 32, b.0.capacity() * size_of::<V>()]); for x in b.0.iter() { work.push(Item::V(x.clone())); } } }
                    V::Re(r) => { if c.new_ptr(Rc::as_ptr(r) as *const u8 as usize) { c.cat("RegExp объекты").addp(&[16 + size_of::<ReObj>(), r.pat.len() + 16, r.flags.len() + 16]); if let Some(o) = r.obj.get() { work.push(Item::V(V::O(o.clone()))); } } }
                    V::Acc(a) => { if c.new_ptr(Rc::as_ptr(a) as *const u8 as usize) { c.cat("Акцессоры get/set").add(16 + 48); work.push(Item::V(a.0.clone())); work.push(Item::V(a.1.clone())); } }
                    V::Big(b) => { if c.new_ptr(Rc::as_ptr(b) as *const u8 as usize) { c.cat("BigInt").add(16 + 16); } }
                    _ => {}
                },
            }
        }
    }

    // PROG_DBG=1: печатает разложение живой памяти по категориям (строки «CENSUS …»)
    pub(super) fn census(&self) {
        let live0 = LIVE.load(std::sync::atomic::Ordering::Relaxed);
        let mb = |x: usize| x as f64 / 1e6;
        let mut c = Census::default();
        // ---- обход от корней ----
        let mut roots: Vec<V> = vec![self.global.clone(), self.cur_nt.clone()];
        let p = &self.pr;
        roots.extend([&p.object, &p.function, &p.array, &p.string, &p.number, &p.boolean, &p.bigint, &p.regexp, &p.symbol, &p.map, &p.set, &p.iter, &p.date, &p.promise, &p.genp].into_iter().cloned());
        roots.extend(p.errs.iter().cloned()); roots.extend(p.typed.iter().cloned()); roots.extend(self.itp.iter().cloned());
        roots.extend(self.consts.iter().filter(|v| heap(v)).cloned());
        roots.extend(self.st.iter().filter(|v| heap(v)).cloned());
        for p in &self.pool { roots.extend(p.iter().filter(|v| heap(v)).cloned()); }
        roots.extend(self.tpl.values().cloned());
        for (_, (_, ps)) in self.arr_props.iter() { roots.extend(ps.iter().filter(|x| heap(&x.1)).map(|x| x.1.clone())); }
        if let Some(d) = &self.cur_data { roots.extend(d.iter().filter(|v| heap(v)).cloned()); }
        if let Some(d) = &self.gen_ret { roots.push(d.clone()); }
        for o in &self.open_iters { roots.push(o.v.clone()); }
        for (v, _) in &self.host.net_ready { roots.push(v.clone()); }
        for cl in &self.ctors { roots.push(V::C(cl.clone())); }
        if let Some(e) = &self.exc { roots.push(e.clone()); }
        if let Some(e) = &self.last_exc { roots.push(e.clone()); }
        for s in &self.genstacks { roots.extend(s.iter().cloned()); }
        for j in &self.lp.micro { match j { Job::React { h, arg, derived, .. } => roots.extend([h.clone(), arg.clone(), derived.clone()]), Job::Thenable { p, x, then } => roots.extend([p.clone(), x.clone(), then.clone()]), Job::Call { f, args } => { roots.push(f.clone()); roots.extend(args.iter().cloned()); } } }
        for t in &self.lp.timers { roots.push(t.f.clone()); roots.extend(t.args.iter().cloned()); }
        roots.extend(self.lp.unhandled.iter().cloned());
        roots.extend(self.host.net_cbs.values().cloned());
        let mut frames: Vec<Rc<Frame>> = self.scripts.clone();
        // кадры скриптов как корни
        let mut work_roots = Vec::new();
        for f in frames.drain(..) { work_roots.push(f); }
        self.census_walk(roots, &mut c);
        // кадры скриптов: обходим как значения-замыкания нельзя, поэтому добавляем через фиктивное замыкание
        for f in work_roots {
            let fake = V::C(Rc::new(Clo { fid: 0, env: f, obj: Default::default() }));
            self.census_walk(vec![fake], &mut c);
        }
        // ---- таблицы ----
        let mut t: Vec<(&'static str, usize, usize)> = Vec::new();
        let mut seg_seq = Cat::default(); let mut seg_rules = Cat::default(); let mut seg_ins = Cat::default();
        for s in &self.segs { seg_seq.add(s.seq.capacity() * 4); seg_rules.add(s.rules.capacity() * 8); seg_ins.add(s.ins.capacity() * size_of::<Ins>()); }
        t.push(("Код: seq (сжатые потоки команд)", seg_seq.req, seg_seq.n));
        t.push(("Код: правила Re-Pair", seg_rules.req, seg_rules.n));
        t.push(("Код: таблица команд Ins (12 Б)", seg_ins.req, seg_ins.n));
        let fnb: usize = self.fns.iter().map(|f| { size_of::<FnRt>() + f.labels.capacity() * 4 }).sum::<usize>() + self.fns.capacity() * 8;
        t.push(("Функции FnRt (vm.fns)", fnb, self.fns.len()));
        // ключи
        let mut keyb = self.keys.capacity() * 8 + hm::<Str, u32>(self.key_id.capacity());
        for k in &self.keys { keyb += 16 + k.len(); }
       
        t.push(("Ключи vm.keys + key_id (с самими строками)", keyb, self.keys.len()));
       
        t.push(("vm.gcache + re_lit", self.gcache.capacity() * 4 + self.re_lit.capacity() * size_of::<Option<ReCell>>(), self.gcache.len()));
        let mut consb = self.consts.capacity() * 24; let mut cs_seen: FxHashSet<usize> = FxHashSet::default();
        for k in &self.consts { if let V::S(s) = k { if !self.key_id.contains_key(&**s) && cs_seen.insert(s.as_ptr() as usize) { consb += 16 + s.len(); } } }
        t.push(("Константы vm.consts (строки не из ключей)", consb, self.consts.len()));
        // ленивые заглушки
        let mut lz = hm::<u32, LazyInfo>(self.host.lazy.capacity()); let mut srcs: FxHashSet<usize> = FxHashSet::default(); let mut srcb = 0usize; let mut scopes: FxHashSet<usize> = FxHashSet::default(); let mut scb = 0usize;
        for info in self.host.lazy.values() {
            if srcs.insert(info.src.as_ptr() as usize) { srcb += info.src.len() + 16; }
            let mut sc = Some(info.scope.clone());
            while let Some(s) = sc { if !scopes.insert(Rc::as_ptr(&s) as usize) { break; } let (a1, a2) = (hm::<u32, u32>(s.names.borrow().capacity()), hm::<u32, ()>(s.consts.borrow().capacity())); scb += 16 + size_of::<Scope>() + a1 + a2; sc = s.parent.clone(); }
        }
       
        t.push(("Заглушки LazyInfo (таблица)", lz, self.host.lazy.len())); lz = 0; let _ = lz;
        t.push(("Исходный текст скриптов (для ленивого перевода)", srcb, srcs.len()));
        t.push(("Области имён Scope (для ленивых)", scb, scopes.len()));
        // переводчик
        if let Some(cp) = &self.host.comp {
            t.push(("Переводчик: strs + str_id", cp.strs.capacity() * 8 + hm::<Str, u32>(cp.str_id.capacity()), cp.strs.len()));
            let ccb = cp.consts.capacity() * size_of::<KC>() + hm::<Str, u32>(cp.const_s.capacity()) + hm::<(bool, u64, i128), u32>(cp.const_n.capacity());
            t.push(("Переводчик: consts + const_s + const_n", ccb, cp.consts.len()));
            t.push(("Переводчик: прочее (fns, lazies, regexes, tdz…)", cp.fns.capacity() * size_of::<FnOut>() + cp.lazies.capacity() * size_of::<(u32, LazyInfo)>() + cp.regexes.capacity() * 24 + cp.tdz.capacity() * 16 + cp.decls.capacity() * 64, cp.regexes.len()));
        }
        t.push(("Стек значений vm.st (резерв, не занят физически)", self.st.capacity() * size_of::<V>(), self.st.len()));
        t.push(("vm.arr_props + ctors + nat_names + прочее", hm::<usize, (Weak<RefCell<Vec<V>>>, Vec<(u32, V)>)>(self.arr_props.capacity()) + self.ctors.capacity() * 8 + hm::<Nat, u32>(self.nat_names.capacity()), self.arr_props.len()));
        // ---- печать ----
        let mut sum_req = 0usize; let mut sum_bin = 0usize;
        eprintln!("CENSUS ===== разложение живой памяти (МБ запрошено / МБ по классам mimalloc / штук) =====");
        let mut cats: Vec<(&'static str, Cat)> = c.cats.clone(); cats.sort_by(|a, b| b.1.req.cmp(&a.1.req));
        for (n, k) in &cats { if k.req == 0 && k.n == 0 { continue; } eprintln!("CENSUS куча JS | {:<44} {:>8.1} {:>8.1} {:>10}", n, mb(k.req), mb(k.bin), k.n); sum_req += k.req; sum_bin += k.bin; }
        let heap_req = sum_req;
        let gen_res = GEN_RESERVE.swap(0, std::sync::atomic::Ordering::Relaxed);
        eprintln!("CENSUS Gen/async: резерв стеков значений {:.1} МБ (в LIVE, физически не занят: 4 МиБ виртуально на генератор)", mb(gen_res));
        t.sort_by(|a, b| b.1.cmp(&a.1));
        for (n, b, k) in &t { eprintln!("CENSUS таблицы | {:<60} {:>8.1} {:>10}", n, mb(*b), k); if !n.starts_with("Стек значений") { sum_req += b; sum_bin += bin(*b); } }
        eprintln!("CENSUS итого: куча JS {:.1} + таблицы {:.1} = {:.1} МБ (запрошено), по классам {:.1}; LIVE по счётчику {:.1}; стек-резерв {:.1} (в LIVE, физически не занят); не объяснено {:.1}",
            mb(heap_req), mb(sum_req - heap_req), mb(sum_req), mb(sum_bin), mb(live0), mb(self.st.capacity() * size_of::<V>() + gen_res), mb(live0) - mb(sum_req) - mb(self.st.capacity() * size_of::<V>() + gen_res));
        // массивы по содержимому
        for (i, nm) in ["пустые", "только числа", "только строки", "только объекты/массивы/функции", "смешанные"].iter().enumerate() {
            let k = c.arr_kinds[i]; eprintln!("CENSUS массивы {:<32} штук {:>9} элементов {:>10} объём {:>7.1} МБ", nm, k.n, c.arr_elems[i], mb(k.req));
        }
        for (i, nm) in KIND_NAMES.iter().enumerate() { let k = c.obj_kinds[i]; if k.n > 0 { eprintln!("CENSUS объекты вида {:<8} штук {:>9} объём (заголовок+свойства) {:>7.1} МБ", nm, k.n, mb(k.req)); } }
        eprintln!("CENSUS объекты по числу свойств [0,1,2,3-4,5-8,9-16,17-64,65+]: {:?}", c.obj_props_hist);
        eprintln!("CENSUS cap props {:?}", c.caps);
        eprintln!("CENSUS Map/Set по числу записей [0,1-2,3-8,9-32,33-200,201+]: {:?}, из них слабых {}, записей всего {}", c.map_h, c.map_weak, c.map_ents);
        let (mut sl1, mut sl2, mut sl3) = (0usize, 0usize, 0usize); for sg in &self.segs { sl1 += (sg.seq.capacity() - sg.seq.len()) * 4; sl2 += (sg.rules.capacity() - sg.rules.len()) * 8; sl3 += (sg.ins.capacity() - sg.ins.len()) * 12; }
        eprintln!("CENSUS запас (capacity-len), МБ: свойства {:.1} массивы {:.1} кадры {:.1} Map/Set-ents {:.1}; код: seq {:.1} rules {:.1} ins {:.1}; size_of MK {}", mb((c.props_slots - c.props_used) * 32), mb(c.arr_slack), mb(c.fr_slack), mb(c.map_slack), mb(sl1), mb(sl2), mb(sl3), c.mk_size);
        eprintln!("CENSUS свойства: ячеек выделено {} занято {} (запас {:.1} МБ); кадров без ячеек: {}", c.props_slots, c.props_used, mb((c.props_slots - c.props_used) * 32), c.frame_empty);
        // дубли строк
        let (mut dupn, mut dupb, mut uniq) = (0usize, 0usize, 0usize);
        let mut in_keys = (0usize, 0usize);
        for (s, n) in &c.str_content { uniq += 1; if *n > 1 { dupn += (*n as usize) - 1; dupb += ((*n as usize) - 1) * (16 + s.len()); } if self.key_id.contains_key(&**s) { in_keys.0 += *n as usize; in_keys.1 += *n as usize * (16 + s.len()); } }
        eprintln!("CENSUS строки: уникальных по содержимому {}, лишних копий {} ({:.1} МБ), из них совпадают с ключами vm.keys: {} копий ({:.1} МБ)", uniq, dupn, mb(dupb), in_keys.0, mb(in_keys.1));
    }
}
