// Страховочный сборщик циклов (без обхода от корней): пробное удаление, как в CPython.
// Кандидаты — все ещё живые замыкания (слабый список vm.clos) и всё, что от них достижимо по сильным ссылкам
// (объекты, кадры, замыкания; массивы и акцессоры с единственным владельцем считаются частью владельца).
// У каждого узла из strong_count вычитаются ссылки из других узлов набора; у кого остаток > 0 — на того держит
// кто-то снаружи (локальная переменная Rust, стек корутины, поле VM), и он жив вместе с достижимым от него.
// Остальное — замкнутые циклы мусора: у них очищаются свойства и ячейки, и счётчики сами доводят их до нуля.
// Пропущенная при обходе ссылка делает сборщик осторожнее (узел считается живым), но не опаснее.
use super::*;

// размер блока по классам mimalloc: до 64 Б кратно 8, дальше четыре класса на удвоение
fn bin_sz(n: usize) -> usize { if n <= 64 { return (n + 7) & !7; } let p = 1usize << (usize::BITS - 1 - (n - 1).leading_zeros()); let st = p / 4; (n + st - 1) / st * st }
// запас ёмкости в точный блок: shrink_to_fit у mimalloc блок до половины не уменьшает, поэтому перекладываем сами
fn tighten<T>(v: &mut Vec<T>, sz: usize) -> bool {
    let (l, c) = (v.len(), v.capacity());
    if c == l || bin_sz(l * sz) >= bin_sz(c * sz) { return false; }
    if l == 0 { *v = Vec::new(); return true; }
    let mut nv: Vec<T> = Vec::with_capacity(l); nv.extend(v.drain(..)); *v = nv; true
}
static NOGC: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
enum N { O(Rc<RefCell<Obj>>), C(Rc<Clo>), F(Rc<Frame>) }
enum E<'a> { O(&'a Rc<RefCell<Obj>>), C(&'a Rc<Clo>), F(&'a Rc<Frame>) }
fn eptr(e: &E) -> usize { match e { E::O(o) => Rc::as_ptr(*o) as *const u8 as usize, E::C(c) => Rc::as_ptr(*c) as *const u8 as usize, E::F(f) => Rc::as_ptr(*f) as *const u8 as usize } }
// узел набора хранится одним числом: адрес значения в Rc плюс метка вида в младших битах (адреса кратны 8);
// число владеет одной сильной ссылкой (Rc::into_raw), отпускается в конце
const TAG: usize = 7;
fn tagged(e: &E) -> usize { eptr(e) | match e { E::O(_) => 0, E::C(_) => 1, E::F(_) => 2 } }
fn view(t: usize) -> std::mem::ManuallyDrop<N> { let p = t & !TAG; unsafe { std::mem::ManuallyDrop::new(match t & TAG { 0 => N::O(Rc::from_raw(p as *const RefCell<Obj>)), 1 => N::C(Rc::from_raw(p as *const Clo)), _ => N::F(Rc::from_raw(p as *const Frame)) }) } }
fn release(t: usize) { drop(std::mem::ManuallyDrop::into_inner(view(t))); }
fn nstrong(n: &N) -> usize { match n { N::O(o) => Rc::strong_count(o), N::C(c) => Rc::strong_count(c), N::F(f) => Rc::strong_count(f) } }
// хэш-таблица адрес → номер узла (номера в u32, адреса лежат в ptrs)
struct Tab { t: Vec<u32>, mask: usize }
impl Tab {
    fn new(n: usize) -> Tab { let c = (n * 2).next_power_of_two().max(1024); Tab { t: vec![u32::MAX; c], mask: c - 1 } }
    #[inline] fn h(&self, p: usize) -> usize { ((p >> 3).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 20) & self.mask }
    fn find(&self, ptrs: &[usize], p: usize) -> Option<u32> { let mut i = self.h(p); loop { let x = self.t[i]; if x == u32::MAX { return None; } if ptrs[x as usize] & !TAG == p { return Some(x); } i = (i + 1) & self.mask; } }
    fn put(&mut self, ptrs: &[usize], p: usize, id: u32) { let mut i = self.h(p); while self.t[i] != u32::MAX { i = (i + 1) & self.mask; } self.t[i] = id; let _ = ptrs; }
    fn grow(&mut self, ptrs: &[usize]) { let c = self.t.len() * 2; self.t = vec![u32::MAX; c]; self.mask = c - 1; for (id, &q) in ptrs.iter().enumerate() { let mut i = self.h(q & !TAG); while self.t[i] != u32::MAX { i = (i + 1) & self.mask; } self.t[i] = id as u32; } }
}

fn val_edges(v: &V, depth: u32, f: &mut dyn FnMut(E)) {
    match v {
        V::O(o) => f(E::O(o)),
        V::C(c) => f(E::C(c)),
        V::A(a) if Rc::strong_count(a) == 1 && depth < 6 => { if let Ok(b) = a.try_borrow() { for x in b.iter() { val_edges(x, depth + 1, f); } } }
        V::Acc(a) if Rc::strong_count(a) == 1 && depth < 6 => { val_edges(&a.0, depth + 1, f); val_edges(&a.1, depth + 1, f); }
        _ => {}
    }
}
// все сильные ссылки узла на другие узлы; Err — узел занят (заимствован), тогда он считается живым
fn edges(n: &N, f: &mut dyn FnMut(E)) -> bool {
    match n {
        N::C(c) => { f(E::F(&c.env)); if let Some(o) = c.obj.get() { f(E::O(o)); } true }
        N::F(fr) => {
            let s = unsafe { &*fr.s.get() };
            for v in s.iter() { val_edges(v, 0, f); }
            val_edges(&fr.this, 0, f);
            if let Some(u) = &fr.up { f(E::F(u)); }
            true
        }
        N::O(o) => {
            let Ok(b) = o.try_borrow() else { return false };
            for (_, v) in b.props.v.iter() { val_edges(v, 0, f); }
            val_edges(&b.proto, 0, f);
            match &b.kind {
                Kind::Prim(x) => val_edges(x, 0, f),
                Kind::MapIter(x) => val_edges(&x.src, 0, f),
                Kind::IterH(h) => { if let Ok(hb) = h.try_borrow() { for v in [&hb.under, &hb.next, &hb.f, &hb.inner, &hb.inner_next] { val_edges(v, 0, f); } for (a, b) in hb.items.iter() { val_edges(a, 0, f); val_edges(b, 0, f); } } }
                Kind::Map(m) | Kind::Set(m) => { for e in m.ents.iter().flatten() { val_edges(&e.0, 0, f); val_edges(&e.1, 0, f); } }
                Kind::Bound(x) if Rc::strong_count(x) == 1 => { val_edges(&x.0, 0, f); val_edges(&x.1, 0, f); for a in x.2.iter() { val_edges(a, 0, f); } }
                _ => {}
            }
            true
        }
    }
}

impl VM {
    // зарегистрировать новое замыкание для страховочного сборщика
    #[inline] pub(super) fn reg_clo(&mut self, c: &Rc<Clo>) {
        if self.clos.len() >= self.clos_gc { self.prune_clos(); }
        self.clos.push(Rc::downgrade(c)); self.clo_made += 1;
    }
    #[cold] fn prune_clos(&mut self) {
        self.clos.retain(|w| w.strong_count() > 0);
        self.clos_gc = self.clos.len() + self.clos.len() / 8 + 8192;
    }
    // вызывать только между задачами цикла событий (JS не выполняется)
    pub(super) fn gc_cycles(&mut self, force: bool) {
        if self.depth != 0 || self.clo_made < self.gc_next { if !(force && self.clo_made >= 20000) { return; } }
        self.clo_made = 0;
        if *NOGC.get_or_init(|| std::env::var("JSVM_NOGC").is_ok()) { return; }
        let dbg = *PROG_DBG.get_or_init(|| std::env::var("PROG_DBG").is_ok());
        let t0 = Instant::now(); let live0 = LIVE.load(std::sync::atomic::Ordering::Relaxed);
        // список запомненных конструкторов (сильные ссылки) тоже отпускаем: их ловит этот же сборщик
        drop(std::mem::take(&mut self.ctors));
        self.prune_clos();
        let mut ptrs: Vec<usize> = Vec::with_capacity(self.clos.len() * 2);
        let mut tab = Tab::new(self.clos.len() * 2);
        // rc[i] — число сильных ссылок на узел снаружи набора; свою ссылку (одну на узел) не считаем, ссылки внутри набора вычитаем прямо при обходе
        let mut rc: Vec<i32> = Vec::with_capacity(self.clos.len() * 2);
        for w in &self.clos { if let Some(c) = w.upgrade() { let p = Rc::as_ptr(&c) as *const u8 as usize; if tab.find(&ptrs, p).is_none() { tab.put(&ptrs, p, ptrs.len() as u32); rc.push(Rc::strong_count(&c) as i32 - 1); ptrs.push(Rc::into_raw(c) as usize | 1); } } }
        // обход вширь: кандидаты — всё достижимое
        let mut i = 0usize; let mut busy: Vec<u8> = Vec::new();
        let mut tmp: Vec<(usize, usize)> = Vec::new();
        while i < ptrs.len() {
            tmp.clear();
            let n = view(ptrs[i]);
            let ok = edges(&n, &mut |e| tmp.push((eptr(&e), tagged(&e))));
            if !ok { if busy.len() <= i { busy.resize(i + 1, 0); } busy[i] = 1; }
            for &(p, t) in tmp.iter() {
                let j = match tab.find(&ptrs, p) {
                    Some(j) => j,
                    None => {
                        let id = ptrs.len() as u32;
                        if (ptrs.len() + 1) * 2 > tab.t.len() { tab.grow(&ptrs); }
                        tab.put(&ptrs, p, id);
                        // владение: сильная ссылка на узел
                        unsafe { match t & TAG { 0 => Rc::increment_strong_count(p as *const RefCell<Obj>), 1 => Rc::increment_strong_count(p as *const Clo), _ => Rc::increment_strong_count(p as *const Frame) } }
                        ptrs.push(t);
                        rc.push(nstrong(&view(t)) as i32 - 1);
                        id
                    }
                };
                rc[j as usize] -= 1;
            }
            i += 1;
        }
        let total = ptrs.len(); busy.resize(total, 0);
        let mut live = vec![false; total]; let mut stack: Vec<u32> = Vec::new();
        for i in 0..total { if rc[i] > 0 || busy[i] != 0 { live[i] = true; stack.push(i as u32); } }
        while let Some(i) = stack.pop() {
            let n = view(ptrs[i as usize]);
            edges(&n, &mut |e| { if let Some(j) = tab.find(&ptrs, eptr(&e)) { if !live[j as usize] { live[j as usize] = true; stack.push(j); } } });
        }
        drop(tab); drop(stack); drop(rc); drop(busy);
        // разрыв: очищаем изменяемые места мусорных узлов; сами узлы освободятся, когда отпустим ptrs
        let (mut go, mut gc, mut gf, mut shrunk, mut shrunk_a, mut shrunk_m) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        let mut trash: Vec<(Vec<(u32, V)>, V, Kind)> = Vec::new(); let mut trash_s: Vec<Vec<V>> = Vec::new();
        for (i, &t) in ptrs.iter().enumerate() {
            if live[i] {
                // живой объект: свойства с большим запасом перекладываем в точный по размеру блок (shrink_to_fit у mimalloc блок до половины не уменьшает)
                if t & TAG == 0 {
                    let n = view(t);
                    if let N::O(o) = &*n { if let Ok(mut b) = o.try_borrow_mut() {
                        if tighten(&mut b.props.v, 32) { shrunk += 1; }
                        for (_, x) in b.props.v.iter() { if let V::A(a) = x { if let Ok(mut av) = a.try_borrow_mut() { if tighten(&mut av, 24) { shrunk_a += 1; } } } }
                        if let Kind::Map(m) | Kind::Set(m) = &mut b.kind { if m.weak.is_none() && tighten(&mut m.ents, 48) { shrunk_m += 1; } }
                    } }
                }
                continue;
            }
            let n = view(t);
            match &*n {
                N::O(o) => { if let Ok(mut b) = o.try_borrow_mut() { go += 1; let props = std::mem::take(&mut b.props.v); b.props.idx = Idx::EMPTY; let pr = std::mem::replace(&mut b.proto, V::N); let k = std::mem::replace(&mut b.kind, Kind::Plain); trash.push((props, pr, k)); } }
                N::F(f) => { gf += 1; trash_s.push(std::mem::take(unsafe { &mut *f.s.get() })); }
                N::C(_) => { gc += 1; }
            }
        }
        drop(trash); drop(trash_s); drop(live);
        for t in ptrs.drain(..) { release(t); }
        drop(ptrs);
        super::alloc::trim_memory();
        let live1 = LIVE.load(std::sync::atomic::Ordering::Relaxed);
        self.gc_next = (total / 2).max(100_000);
        self.gc_runs += 1; self.gc_freed += live0.saturating_sub(live1);
        if dbg { eprintln!("GC циклов: узлов {} (мусор: объектов {} замыканий {} кадров {}; ужато: свойств у {}, массивов {}, записей Map/Set {}); освобождено {:.1} МБ, {:.0} мс", total, go, gc, gf, shrunk, shrunk_a, shrunk_m, live0.saturating_sub(live1) as f64 / 1e6, t0.elapsed().as_secs_f64() * 1000.0); }
    }
}
