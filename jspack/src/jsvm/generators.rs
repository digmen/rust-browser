// Генераторы и async-функции: тело работает на своём стеке (сопрограмма corosensei).
use super::*;

use corosensei::{Coroutine, CoroutineResult, Yielder};
use corosensei::stack::DefaultStack;

pub(super) enum GIn { Next(V), Throw(V), Ret(V) }
pub(super) type GCo = Coroutine<GIn, V, Result<V, V>, DefaultStack>;
// state: 0 ещё не запускался, 1 приостановлен на yield, 2 выполняется, 3 закончен
pub(super) struct GenSt { pub(super) co: Option<GCo>, pub(super) stack: Vec<V>, pub(super) yld: *const Yielder<GIn, V>, pub(super) state: u8, pub(super) kind: u8, pub(super) promise: V, pub(super) lo: usize,
    pub(super) start: Option<(Rc<Clo>, V, Vec<V>)> }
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
        let st = GenSt { co: None, stack: Vec::new(), yld: std::ptr::null(), state: 0, kind, promise: V::U, lo: 0, start: Some((clo, this, args)) };
        let g = Rc::new(RefCell::new(st));
        if kind == 2 {
            let p = self.new_promise();
            g.borrow_mut().promise = p.clone();
            let gv = new_o(&self.pr.object, Kind::Gen(g));
            self.async_step(&gv, GIn::Next(V::U));
            return p;
        }
        new_o(&self.pr.genp, Kind::Gen(g))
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
                let (clo, this, args) = b.start.take().unwrap();
                let vmp: *mut VM = self;
                let stk = match self.costacks.pop() { Some(s) => s, None => DefaultStack::new(CO_STACK).expect("стек сопрограммы") };
                b.lo = { use corosensei::stack::Stack; stk.limit().get() + (4 << 20) };
                b.co = Some(Coroutine::with_stack(stk, move |y: &Yielder<GIn, V>, _first: GIn| -> Result<V, V> {
                    let vm = unsafe { &mut *vmp };
                    vm.ylds.push(y as *const _);
                    let n = args.len();
                    vm.st.extend(args);
                    vm.gen_bypass = true;
                    let r = vm.invoke(V::C(clo), this, n);
                    match vm.exc.take() { Some(e) => Err(e), None => Ok(r) }
                }));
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
        let f = if matches!(src, V::U | V::N) { V::U } else { self.get_prop(&src, self.kk.iter) };
        if let Some(e) = self.exc.take() { return GIn::Throw(e); }
        if !callable(&f) { let e = self.make_err(1, &format!("{} is not iterable", to_s(&src))); return GIn::Throw(e); }
        let it = match self.call_fn(&f, src.clone(), vec![]) { Some(x) => x, None => return GIn::Throw(self.exc.take().unwrap()) };
        let mut inp = GIn::Next(V::U);
        loop {
            let (name, arg) = match inp { GIn::Next(v) => ("next", v), GIn::Throw(e) => ("throw", e), GIn::Ret(v) => ("return", v) };
            let k = self.ks(name);
            let m = self.get_prop(&it, k);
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
            _ => V::U,
        }
    }
}
