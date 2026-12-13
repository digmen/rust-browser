// Генераторы и async-функции: тело работает на своём стеке (сопрограмма corosensei).
use super::*;

use corosensei::{Coroutine, CoroutineResult, Yielder};
use corosensei::stack::DefaultStack;

pub(super) enum GIn { Next(V), Throw(V), Ret(V) }
pub(super) type GCo = Coroutine<GIn, V, Result<V, V>, DefaultStack>;
// state: 0 ещё не запускался, 1 приостановлен на yield, 2 выполняется, 3 закончен
pub(super) struct GenSt { pub(super) co: Option<GCo>, pub(super) stack: Vec<V>, pub(super) yld: *const Yielder<GIn, V>, pub(super) state: u8, pub(super) kind: u8, pub(super) promise: V, pub(super) lo: usize,
    pub(super) start: Option<(Rc<Clo>, V, Vec<V>)>,
    // async-генератор: очередь запросов next/throw/return (режим, значение, обещание) и признак «занят»
    pub(super) queue: std::collections::VecDeque<(u8, V, V)>, pub(super) busy: bool,
    // тело модуля с top-level await: (номер программы-функции, кадр модуля); запускается как async-функция
    pub(super) modrun: Option<(u32, Rc<Frame>)> }
pub(super) enum GStep { Yielded(V), Done(V) }

pub(super) const GEN_STACK: usize = 65536 + 196608;
pub(super) const CO_STACK: usize = 64 << 20;
// особое значение-исключение: так generator.return() разматывает тело через finally
pub(super) const GEN_RET_MARK: u32 = u32::MAX - 7;

pub(super) fn gen_of(v: &V) -> Option<Rc<RefCell<GenSt>>> {
    if let V::O(o) = v { if let Kind::Gen(g) = &o.borrow().kind { return Some(g.clone()); } }
    None
}

impl VM {
    pub(super) fn gen_make(&mut self, clo: Rc<Clo>, this: V, args: Vec<V>, kind: u8) -> V {
        let st = GenSt { co: None, stack: Vec::new(), yld: std::ptr::null(), state: 0, kind, promise: V::U, lo: 0, start: Some((clo, this, args)), queue: Default::default(), busy: false, modrun: None };
        let g = Rc::new(RefCell::new(st));
        if kind == 2 {
            let p = self.new_promise();
            g.borrow_mut().promise = p.clone();
            let gv = new_o(&self.pr.object, Kind::Gen(g));
            self.async_step(&gv, GIn::Next(V::U));
            return p;
        }
        let early = g.borrow().start.as_ref().map_or(false, |s| self.fns[s.0.fid as usize].early);
        let gv = if kind == 3 { let ap = self.agen_proto(); new_o(&ap, Kind::Gen(g)) } else { new_o(&self.pr.genp, Kind::Gen(g)) };
        if early {
            // параметры с образцами/умолчаниями привязываются при вызове, до первого next
            if let Err(e) = self.gen_resume(&gv, GIn::Next(V::U)) { self.exc = Some(e); return V::U; }
        }
        gv
    }

    // тело модуля как async-функция (top-level await): возвращает обещание завершения
    pub(super) fn gen_make_mod(&mut self, pfid: u32, frame: Rc<Frame>) -> V {
        let st = GenSt { co: None, stack: Vec::new(), yld: std::ptr::null(), state: 0, kind: 2, promise: V::U, lo: 0, start: None, queue: Default::default(), busy: false, modrun: Some((pfid, frame)) };
        let g = Rc::new(RefCell::new(st));
        let p = self.new_promise();
        g.borrow_mut().promise = p.clone();
        let gv = new_o(&self.pr.object, Kind::Gen(g));
        self.async_step(&gv, GIn::Next(V::U));
        p
    }

    pub(super) fn gen_resume(&mut self, gv: &V, inp: GIn) -> Result<GStep, V> {
        let Some(g) = gen_of(gv) else { let e = self.make_err(1, "next method called on incompatible receiver"); return Err(e) };
        let state = g.borrow().state;
        if state == 2 { let e = self.make_err(1, "Generator is already running"); return Err(e); }
        if state == 3 || (state == 0 && !matches!(inp, GIn::Next(_))) {
            let mut b = g.borrow_mut(); b.state = 3; b.start = None;
            return match inp { GIn::Next(_) => Ok(GStep::Done(V::U)), GIn::Throw(e) => Err(e), GIn::Ret(v) => Ok(GStep::Done(v)) };
        }
        let (mut co, mut stack, yld, colo) = {
            let mut b = g.borrow_mut(); b.state = 2;
            if b.co.is_none() {
                let vmp: *mut VM = self;
                let stk = match self.costacks.pop() { Some(s) => s, None => DefaultStack::new(CO_STACK).expect("стек сопрограммы") };
                b.lo = { use corosensei::stack::Stack; stk.limit().get() + (4 << 20) };
                if let Some((pfid, frame)) = b.modrun.take() {
                    b.co = Some(Coroutine::with_stack(stk, move |y: &Yielder<GIn, V>, _first: GIn| -> Result<V, V> {
                        let vm = unsafe { &mut *vmp };
                        vm.ylds.push(y as *const _);
                        let sl = unsafe { (*frame.s.get()).as_mut_ptr() };
                        let r = vm.run(pfid, sl, None, &V::U, Some(&frame));
                        match vm.exc.take() { Some(e) => Err(e), None => Ok(r) }
                    }));
                } else {
                let (clo, this, args) = b.start.take().unwrap();
                b.co = Some(Coroutine::with_stack(stk, move |y: &Yielder<GIn, V>, _first: GIn| -> Result<V, V> {
                    let vm = unsafe { &mut *vmp };
                    vm.ylds.push(y as *const _);
                    let n = args.len();
                    vm.st.extend(args);
                    vm.gen_bypass = true;
                    let r = vm.invoke(V::C(clo), this, n);
                    match vm.exc.take() { Some(e) => Err(e), None => Ok(r) }
                }));
                }
                b.stack = self.genstacks.pop().unwrap_or_else(|| Vec::with_capacity(GEN_STACK));
            }
            (b.co.take().unwrap(), std::mem::take(&mut b.stack), b.yld, b.lo)
        };
        std::mem::swap(&mut self.st, &mut stack);
        if !yld.is_null() { self.ylds.push(yld); }
        // свой предел стека у сопрограммы: её стек отдельный и меньше
        let lo = std::mem::replace(&mut self.stk_lo, colo);
        let depth = self.depth;
        let r = co.resume(inp);
        self.depth = depth;
        self.stk_lo = lo;
        let yld = self.ylds.pop().unwrap_or(std::ptr::null());
        std::mem::swap(&mut self.st, &mut stack);
        let mut b = g.borrow_mut();
        match r {
            CoroutineResult::Yield(v) => { b.state = 1; b.co = Some(co); b.stack = stack; b.yld = yld; Ok(GStep::Yielded(v)) }
            CoroutineResult::Return(res) => {
                b.state = 3; b.yld = std::ptr::null(); drop(b);
                if self.costacks.len() < 16 { self.costacks.push(co.into_stack()); }
                stack.clear(); if self.genstacks.len() < 16 { self.genstacks.push(stack); }
                match res {
                    Ok(v) => Ok(GStep::Done(v)),
                    Err(V::Sym(GEN_RET_MARK)) => Ok(GStep::Done(self.gen_ret.take().unwrap_or(V::U))),
                    Err(e) => Err(e),
                }
            }
        }
    }

    // вызывается из тела генератора: отдать значение наружу и ждать продолжения
    pub(super) fn gen_suspend(&mut self, v: V) -> GIn {
        let Some(&y) = self.ylds.last() else { let e = self.make_err(3, "yield/await вне генератора"); return GIn::Throw(e) };
        unsafe { (*y).suspend(v) }
    }

    // yield* — перебор вложенного итератора с передачей next/throw/return
    pub(super) fn yield_star(&mut self, src: V) -> GIn {
        if let Some(g) = gen_of(&src) { if g.borrow().kind == 1 {
                let mut inp = GIn::Next(V::U);
                loop {
                    match self.gen_resume(&src, inp) {
                        Ok(GStep::Yielded(v)) => { inp = self.gen_suspend(v); }
                        Ok(GStep::Done(v)) => return GIn::Next(v),
                        Err(e) => return GIn::Throw(e),
                    }
                }
        } }
        if let V::O(_) = &src {
            let ky = self.ks("\u{1}ay"); let kd = self.ks("\u{1}ad");
            let (a, d) = (self.get_prop(&src, ky), self.get_prop(&src, kd));
            if let Some(e) = self.exc.take() { return GIn::Throw(e); }
            let marked = if let V::O(o) = &src { let ob = o.borrow(); ob.props.pos(ky).is_some() || ob.props.pos(kd).is_some() } else { false };
            if marked {
                return if matches!(d, V::U) { self.ag_yield(a) } else { self.ag_delegate(d) };
            }
        }
        let f = if matches!(src, V::U | V::N) { V::U } else { self.get_prop(&src, self.kk.iter) };
        if let Some(e) = self.exc.take() { return GIn::Throw(e); }
        if !callable(&f) { let e = self.make_err(1, &format!("{} is not iterable", to_s(&src))); return GIn::Throw(e); }
        let it = match self.call_fn(&f, src.clone(), vec![]) { Some(x) => x, None => return GIn::Throw(self.exc.take().unwrap()) };
        // метод next читается один раз при получении итератора
        let kn = self.ks("next"); let next_m = self.get_prop(&it, kn);
        if let Some(e) = self.exc.take() { return GIn::Throw(e); }
        let mut inp = GIn::Next(V::U);
        loop {
            let (name, arg) = match inp { GIn::Next(v) => ("next", v), GIn::Throw(e) => ("throw", e), GIn::Ret(v) => ("return", v) };
            let k = self.ks(name);
            let m = if name == "next" { next_m.clone() } else { self.get_prop(&it, k) };
            if let Some(e) = self.exc.take() { return GIn::Throw(e); }
            if !callable(&m) {
                return match name { "throw" => GIn::Throw(arg), "return" => GIn::Ret(arg), _ => { let e = self.make_err(1, "iterator.next is not a function"); GIn::Throw(e) } };
            }
            let r = match self.call_fn(&m, it.clone(), vec![arg]) { Some(x) => x, None => return GIn::Throw(self.exc.take().unwrap()) };
            let d = self.get_prop(&r, self.kk.done);
            let v = self.get_prop(&r, self.kk.value);
            if let Some(e) = self.exc.take() { return GIn::Throw(e); }
            if truthy(&d) { return if name == "return" { GIn::Ret(v) } else { GIn::Next(v) }; }
            inp = self.gen_suspend(v);
        }
    }

    pub(super) fn async_step(&mut self, gv: &V, inp: GIn) {
        let p = gen_of(gv).map(|g| g.borrow().promise.clone()).unwrap_or(V::U);
        match self.gen_resume(gv, inp) {
            Ok(GStep::Yielded(v)) => {
                let w = self.to_promise(v);
                let ok = self.natd(Nat::AsyncStep(true), vec![gv.clone()]);
                let bad = self.natd(Nat::AsyncStep(false), vec![gv.clone()]);
                self.then_p(&w, ok, bad, V::U);
            }
            Ok(GStep::Done(v)) => self.resolve_p(&p, v),
            Err(e) => self.settle(&p, false, e),
        }
    }

    pub(super) fn gen_native(&mut self, n: Nat, this: V, args: &[V]) -> V {
        let a0 = args.first().cloned().unwrap_or(V::U);
        match n {
            Nat::GenNext(m) => {
                if gen_of(&this).map_or(false, |g| g.borrow().kind == 3) { return self.agen_enqueue(&this, m, a0); }
                let inp = match m { 0 => GIn::Next(a0), 1 => GIn::Ret(a0), _ => GIn::Throw(a0) };
                match self.gen_resume(&this, inp) {
                    Ok(GStep::Yielded(v)) => self.iter_result(v, false),
                    Ok(GStep::Done(v)) => self.iter_result(v, true),
                    Err(e) => { self.exc = Some(e); V::U }
                }
            }
            Nat::AsyncStep(ok) => {
                let gv = self.cur_data.as_ref().and_then(|d| d.first().cloned()).unwrap_or(V::U);
                self.async_step(&gv, if ok { GIn::Next(a0) } else { GIn::Throw(a0) });
                V::U
            }
            Nat::AgStep(ok) => {
                let gv = self.cur_data.as_ref().and_then(|d| d.first().cloned()).unwrap_or(V::U);
                self.agen_run(&gv, if ok { GIn::Next(a0) } else { GIn::Throw(a0) });
                V::U
            }
            Nat::AgRet(ok) => {
                let gv = self.cur_data.as_ref().and_then(|d| d.first().cloned()).unwrap_or(V::U);
                self.agen_finish(&gv, ok, a0);
                V::U
            }
            _ => V::U,
        }
    }

    // ---------- async-генераторы ----------
    fn agen_proto(&mut self) -> V {
        let gp = self.pr.genp.clone();
        let k = self.ks("\u{1}agenp");
        if let Some(o) = gp_get(&gp, k) { return o; }
        let ap = new_o(&self.pr.object, Kind::Plain);
        for (n, m) in [("next", 0u8), ("return", 1), ("throw", 2)] { let kk = self.ks(n); self.define_own(&ap, kk, V::Nat(Nat::GenNext(m)), true); }
        let ai = self.ks("\u{1}Symbol.asyncIterator"); self.define_own(&ap, ai, V::Nat(Nat::RetThis), true);
        let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(&ap, tt, V::S("AsyncGenerator".into()), true);
        self.define_own(&gp, k, ap.clone(), true);
        ap
    }

    // тело: ждать значение (await внутри async-генератора)
    fn ag_await(&mut self, v: V) -> Result<V, V> {
        match self.gen_suspend(v) { GIn::Next(x) => Ok(x), GIn::Throw(e) => Err(e), GIn::Ret(x) => Ok(x) }
    }

    // тело: yield x — ждём x, отдаём наружу, ждём продолжения
    fn ag_yield(&mut self, v: V) -> GIn {
        let x = match self.ag_await(v) { Ok(x) => x, Err(e) => return GIn::Throw(e) };
        let ky = self.ks("\u{1}ay");
        let w = new_o(&self.pr.object, Kind::Plain);
        self.define_own(&w, ky, x, true);
        match self.gen_suspend(w) {
            // return(v) на yield: сначала ждём v, потом завершаем (finally отрабатывает)
            GIn::Ret(r) => match self.ag_await(r) { Ok(r) => GIn::Ret(r), Err(e) => GIn::Throw(e) },
            o => o,
        }
    }

    // тело: yield* над асинхронным (или обычным) итератором
    fn ag_delegate(&mut self, src: V) -> GIn {
        let kai = self.ks("\u{1}Symbol.asyncIterator");
        let mut sync = false;
        let mut f = if matches!(src, V::U | V::N) { V::U } else { self.get_prop(&src, kai) };
        if let Some(e) = self.exc.take() { return GIn::Throw(e); }
        if matches!(f, V::U | V::N) {
            sync = true;
            f = if matches!(src, V::U | V::N) { V::U } else { self.get_prop(&src, self.kk.iter) };
            if let Some(e) = self.exc.take() { return GIn::Throw(e); }
        }
        if !callable(&f) { let e = self.make_err(1, &format!("{} is not async iterable", to_s(&src))); return GIn::Throw(e); }
        let it = match self.call_fn(&f, src.clone(), vec![]) { Some(x) => x, None => return GIn::Throw(self.exc.take().unwrap()) };
        // метод next читается один раз при получении итератора
        let kn = self.ks("next"); let next_m = self.get_prop(&it, kn);
        if let Some(e) = self.exc.take() { return GIn::Throw(e); }
        let mut inp = GIn::Next(V::U);
        loop {
            let (name, arg) = match inp { GIn::Next(v) => ("next", v), GIn::Throw(e) => ("throw", e), GIn::Ret(v) => ("return", v) };
            let k = self.ks(name);
            let m = if name == "next" { next_m.clone() } else { self.get_prop(&it, k) };
            if let Some(e) = self.exc.take() { return GIn::Throw(e); }
            if !callable(&m) {
                return match name {
                    "throw" => GIn::Throw(arg),
                    "return" => match self.ag_await(arg) { Ok(v) => GIn::Ret(v), Err(e) => GIn::Throw(e) },
                    _ => { let e = self.make_err(1, "iterator.next is not a function"); GIn::Throw(e) }
                };
            }
            let mut r = match self.call_fn(&m, it.clone(), vec![arg]) { Some(x) => x, None => return GIn::Throw(self.exc.take().unwrap()) };
            if !sync { r = match self.ag_await(r) { Ok(x) => x, Err(e) => return GIn::Throw(e) }; }
            let d = self.get_prop(&r, self.kk.done);
            let mut v = self.get_prop(&r, self.kk.value);
            if let Some(e) = self.exc.take() { return GIn::Throw(e); }
            if sync { v = match self.ag_await(v) { Ok(x) => x, Err(e) => return GIn::Throw(e) }; }
            if truthy(&d) { return if name == "return" { GIn::Ret(v) } else { GIn::Next(v) }; }
            let ky = self.ks("\u{1}ay");
            let w = new_o(&self.pr.object, Kind::Plain);
            self.define_own(&w, ky, v, true);
            inp = self.gen_suspend(w);
        }
    }

    // запрос next/return/throw снаружи: в очередь, вернуть обещание
    fn agen_enqueue(&mut self, gv: &V, mode: u8, val: V) -> V {
        let p = self.new_promise();
        let Some(g) = gen_of(gv) else {
            let e = self.make_err(1, "next method called on incompatible receiver"); self.settle(&p, false, e); return p;
        };
        g.borrow_mut().queue.push_back((mode, val, p.clone()));
        if !g.borrow().busy { self.agen_drain(gv); }
        p
    }

    // берём следующий запрос, пока генератор не занят
    fn agen_drain(&mut self, gv: &V) {
        let Some(g) = gen_of(gv) else { return };
        loop {
            let (mode, val, state) = {
                let b = g.borrow();
                if b.busy { return; }
                let Some((m, v, _)) = b.queue.front() else { return };
                (*m, v.clone(), b.state)
            };
            if state == 3 || (state == 0 && mode != 0) {
                { let mut b = g.borrow_mut(); b.state = 3; b.start = None; b.busy = true; }
                match mode {
                    0 => { self.agen_finish(gv, true, V::U); }
                    1 => {
                        let w = self.to_promise(val);
                        let ok = self.natd(Nat::AgRet(true), vec![gv.clone()]);
                        let bad = self.natd(Nat::AgRet(false), vec![gv.clone()]);
                        self.then_p(&w, ok, bad, V::U);
                        return;
                    }
                    _ => { self.agen_finish(gv, false, val); }
                }
                continue;
            }
            g.borrow_mut().busy = true;
            let inp = match mode { 0 => GIn::Next(val), 1 => GIn::Ret(val), _ => GIn::Throw(val) };
            self.agen_run(gv, inp);
            return;
        }
    }

    // завершить первый запрос очереди: ok — значение (done:true), иначе отказ
    fn agen_finish(&mut self, gv: &V, ok: bool, v: V) {
        let Some(g) = gen_of(gv) else { return };
        let front = { let mut b = g.borrow_mut(); b.busy = false; b.queue.pop_front() };
        if let Some((_, _, p)) = front {
            if ok { let r = self.iter_result(v, true); self.settle(&p, true, r) } else { self.settle(&p, false, v) }
        }
        self.agen_drain(gv);
    }

    // продолжить тело async-генератора
    fn agen_run(&mut self, gv: &V, inp: GIn) {
        let Some(g) = gen_of(gv) else { return };
        match self.gen_resume(gv, inp) {
            Ok(GStep::Yielded(v)) => {
                let ky = self.ks("\u{1}ay");
                let marked = if let V::O(o) = &v { o.borrow().props.at(ky).map(|(_, x)| x.clone()) } else { None };
                if let Some(x) = marked {
                    let front = { let mut b = g.borrow_mut(); b.busy = false; b.queue.pop_front() };
                    if let Some((_, _, p)) = front { let r = self.iter_result(x, false); self.settle(&p, true, r); }
                    self.agen_drain(gv);
                } else {
                    let w = self.to_promise(v);
                    let ok = self.natd(Nat::AgStep(true), vec![gv.clone()]);
                    let bad = self.natd(Nat::AgStep(false), vec![gv.clone()]);
                    self.then_p(&w, ok, bad, V::U);
                }
            }
            Ok(GStep::Done(v)) => self.agen_finish(gv, true, v),
            Err(e) => self.agen_finish(gv, false, e),
        }
    }
}

fn gp_get(gp: &V, k: u32) -> Option<V> {
    if let V::O(o) = gp { if let Some((_, x)) = o.borrow().props.at(k) { if matches!(x, V::O(_)) { return Some(x.clone()); } } }
    None
}
