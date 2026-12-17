// Promise, очередь микрозадач, таймеры и цикл событий.
use super::*;

pub(super) struct Prom { pub(super) state: u8, pub(super) val: V, pub(super) reacts: Vec<(V, V, V)>, pub(super) handled: bool }
pub(super) enum Job { React { h: V, arg: V, ok: bool, derived: V }, Thenable { p: V, x: V, then: V }, Call { f: V, args: Vec<V> } }
pub(super) struct Timer {
    pub(super) id: u32,
    pub(super) at: f64,
    pub(super) seq: u64,
    pub(super) f: V,
    pub(super) args: Vec<V>,
    pub(super) every: Option<f64>,
    pub(super) kind: u8,
    pub(super) nest: u32,
}
#[derive(Default)]
pub(super) struct Loop {
    pub(super) micro: std::collections::VecDeque<Job>,
    pub(super) timers: Vec<Timer>,
    pub(super) seq: u64,
    pub(super) next_id: u32,
    pub(super) clock: f64,
    pub(super) unhandled: Vec<V>,
    pub(super) errors: Vec<String>,
    pub(super) limit: f64,
    pub(super) net_wait: f64,
    pub(super) nest: u32,
    pub(super) notified: Vec<V>,
}

// при одном и том же моменте: сначала обычные задачи и кадровые обратные вызовы, потом «конец кадра» (размеры, видимость), потом простой
fn prio(kind: u8) -> u8 { match kind { 5 => 1, 3 => 2, _ => 0 } }

pub(super) fn prom_of(v: &V) -> Option<Rc<RefCell<Prom>>> {
    if let V::O(o) = v { if let Kind::Promise(p) = &o.borrow().kind { return Some(p.clone()); } }
    None
}

impl VM {
    // ---------- глобальные имена ----------
    pub(super) fn slot_get(&self, s: u32, i: u32) -> V { unsafe { (&mut *self.scripts[s as usize].s.get())[i as usize].clone() } }
    pub(super) fn gget(&mut self, k: u32, soft: bool) -> V {
        let V::O(g) = &self.global else { return V::U };
        let found = {
            let gb = g.borrow(); let ci = self.gcache.get(k as usize).copied().unwrap_or(u32::MAX) as usize;
            match gb.props.get(ci) {
                Some((x, v)) if *x == k => Some(v.clone()),
                _ => match gb.props.pos(k) {
                    Some(i) => { if (k as usize) < self.gcache.len() { self.gcache[k as usize] = i as u32; } Some(gb.props[i].1.clone()) }
                    None => None,
                },
            }
        };
        match found {
            Some(V::Acc(a)) => match a.0 { V::Nat(Nat::GSlot(s, i)) => self.slot_get(s, i), _ => { let g = self.global.clone(); self.call_getter(a.0.clone(), &g) } },
            Some(v) => v,
            None => {
                let g = self.global.clone();
                if self.has_prop(&g, k) { return self.get_prop(&g, k); }
                if self.miss.is_some() { self.miss_hit(k); }
                if soft { V::U } else { let mut m = format!("{} is not defined", self.keys[k as usize]); if self.dbg_on { m += &self.dbg_ctx(self.dbg_key); } self.throw_err(4, &m) }
            }
        }
    }
    pub(super) fn gs_exists(&mut self, k: u32) -> bool {
        let g = self.global.clone();
        if let V::O(o) = &g { if o.borrow().props.at(k).is_some() { return true; } }
        self.has_prop(&g, k)
    }
    pub(super) fn gset(&mut self, k: u32, v: V) {
        let g = self.global.clone();
        if let V::O(o) = &g {
            let hit = { let ob = o.borrow(); ob.props.at(k).map(|(_, x)| if let V::Acc(a) = x { Some(a.1.clone()) } else { None }) };
            if let Some(Some(V::Nat(Nat::GSlotSet(s, i)))) = hit { unsafe { (&mut *self.scripts[s as usize].s.get())[i as usize] = v; } return; }
        }
        self.set_prop(&g, k, v)
    }

    // ---------- Promise ----------
    pub(super) fn new_promise(&self) -> V { new_o(&self.pr.promise, Kind::Promise(Rc::new(RefCell::new(Prom { state: 0, val: V::U, reacts: Vec::new(), handled: false })))) }
    pub(super) fn natd(&self, n: Nat, d: Vec<V>) -> V { new_o(&self.pr.function, Kind::NatD(Box::new((n, Rc::new(d))))) }
    pub(super) fn resolvers(&self, p: &V) -> (V, V) {
        if let V::A(c) = p { let c = c.borrow(); return (c[0].clone(), c[1].clone()); }
        let flag = arr(vec![V::B(false)]);
        (self.natd(Nat::PFn(0), vec![p.clone(), flag.clone()]), self.natd(Nat::PFn(1), vec![p.clone(), flag]))
    }
    pub(super) fn settle(&mut self, p: &V, ok: bool, v: V) {
        // «возможность» стороннего конструктора: пара [resolve, reject], пойманная исполнителем
        if let V::A(c) = p { let f = c.borrow()[if ok { 0 } else { 1 }].clone(); let _ = self.call_fn(&f, V::U, vec![v]); return; }
        let Some(pr) = prom_of(p) else { return };
        let reacts = {
            let mut b = pr.borrow_mut(); if b.state != 0 { return; }
            b.state = if ok { 1 } else { 2 }; b.val = v.clone(); std::mem::take(&mut b.reacts)
        };
        if !ok && reacts.is_empty() && !pr.borrow().handled { self.lp.unhandled.push(p.clone()); }
        for (f, r, d) in reacts { self.lp.micro.push_back(Job::React { h: if ok { f } else { r }, arg: v.clone(), ok, derived: d }); }
    }
    pub(super) fn resolve_p(&mut self, p: &V, x: V) {
        if let V::A(c) = p { let f = c.borrow()[0].clone(); let _ = self.call_fn(&f, V::U, vec![x]); return; }
        if let (V::O(a), V::O(b)) = (p, &x) { if Rc::ptr_eq(a, b) { let e = self.make_err(1, "Chaining cycle detected for promise"); return self.settle(p, false, e); } }
        if matches!(x, V::O(_) | V::C(_) | V::A(_)) {
            let kt = self.ks("then");
            let then = self.get_prop(&x, kt);
            if let Some(e) = self.exc.take() { return self.settle(p, false, e); }
            if callable(&then) { self.lp.micro.push_back(Job::Thenable { p: p.clone(), x, then }); return; }
        }
        self.settle(p, true, x)
    }
    pub(super) fn then_p(&mut self, p: &V, f: V, r: V, derived: V) {
        let Some(pr) = prom_of(p) else { return };
        let mut b = pr.borrow_mut(); let was = b.handled; b.handled = true;
        if !was && b.state == 2 && !self.lp.notified.is_empty() {
            if let Some(i) = self.lp.notified.iter().position(|u| seq_eq(u, p)) {
                self.lp.notified.remove(i);
                let hk = self.ks("__rej"); let g = self.global.clone(); let hf = self.get_prop(&g, hk);
                if callable(&hf) { self.lp.micro.push_back(Job::Call { f: hf, args: vec![V::S("rejectionhandled".into()), p.clone(), b.val.clone()] }); }
            }
        }
        match b.state {
            0 => b.reacts.push((f, r, derived)),
            st => { let v = b.val.clone(); drop(b); self.lp.unhandled.retain(|u| !seq_eq(u, p)); self.lp.micro.push_back(Job::React { h: if st == 1 { f } else { r }, arg: v, ok: st == 1, derived }) }
        }
    }
    // значение → обещание (как Promise.resolve)
    pub(super) fn to_promise(&mut self, x: V) -> V {
        if prom_of(&x).is_some() { return x; }
        let p = self.new_promise(); self.resolve_p(&p, x); p
    }
    pub(super) fn run_job(&mut self, j: Job) {
        match j {
            Job::React { h, arg, ok, derived } => {
                if callable(&h) {
                    match self.call_fn(&h, V::U, vec![arg]) {
                        Some(r) => if !matches!(derived, V::U) { self.resolve_p(&derived, r) },
                        None => { let e = self.exc.take().unwrap(); if matches!(derived, V::U) { self.report(&e, "в обработчике обещания") } else { self.settle(&derived, false, e) } }
                    }
                } else if !matches!(derived, V::U) { if ok { self.resolve_p(&derived, arg) } else { self.settle(&derived, false, arg) } }
            }
            Job::Thenable { p, x, then } => {
                let (res, rej) = self.resolvers(&p);
                if self.call_fn(&then, x, vec![res, rej.clone()]).is_none() { let e = self.exc.take().unwrap(); let _ = self.call_fn(&rej, V::U, vec![e]); self.exc = None; }
            }
            Job::Call { f, args } => { if self.call_fn(&f, V::U, args).is_none() { let e = self.exc.take().unwrap(); self.report(&e, "в микрозадаче") } }
        }
    }
    pub(super) fn report(&mut self, e: &V, wh: &str) {
        let m = self.to_str(e); self.exc = None;
        if self.lp.errors.len() < 50 { self.lp.errors.push(format!("{}: {}", wh, m)); }
    }
    // событие unhandledrejection для отказов, у которых после задачи так и нет обработчика
    pub(super) fn notify_rejections(&mut self) -> usize {
        if self.lp.unhandled.is_empty() { return 0; }
        let hk = self.ks("__rej"); let g = self.global.clone(); let hf = self.get_prop(&g, hk);
        if !callable(&hf) { return 0; }
        let mut n = 0;
        for p in std::mem::take(&mut self.lp.unhandled) {
            let Some(pr) = prom_of(&p) else { continue };
            let (h, v) = { let b = pr.borrow(); (b.handled, b.val.clone()) };
            if h { continue; }
            let ok = self.call_fn(&hf, V::U, vec![V::S("unhandledrejection".into()), p.clone(), v.clone()]);
            let prevented = match ok { Some(r) => !truthy(&r), None => { let e = self.exc.take().unwrap(); self.report(&e, "в unhandledrejection"); false } };
            if !prevented { self.report(&v, "необработанный отказ обещания"); }
            if self.lp.notified.len() >= 1000 { self.lp.notified.remove(0); }
            self.lp.notified.push(p);
            n += 1 + self.drain_micro();
        }
        n
    }
    pub(super) fn drain_micro(&mut self) -> usize {
        let mut n = 0;
        while let Some(j) = self.lp.micro.pop_front() { self.run_job(j); n += 1; if n > 5_000_000 { break; } }
        n
    }
    // цикл событий: микрозадачи, затем таймеры по виртуальному времени (без реального ожидания)
    pub(super) fn event_loop(&mut self) -> usize {
        let limit_ms: f64 = if self.lp.limit > 0.0 { self.lp.limit } else { std::env::var("JSVM_VTIME").ok().and_then(|x| x.parse().ok()).unwrap_or(10000.0) };
        let mut n = self.drain_micro(); n += self.notify_rejections();
        let mut tasks = 0usize;
        // ответы сети ждём настоящим временем, но не дольше net_wait от начала цикла
        // ждём, пока ответы идут один за другим: пауза больше GAP — кадр показывается, остальное подтянут следующие кадры
        const GAP: std::time::Duration = std::time::Duration::from_millis(400);
        let cap = Instant::now() + std::time::Duration::from_millis(self.lp.net_wait as u64);
        let mut deadline = cap.min(Instant::now() + GAP);
        loop {
            if self.net_pending() { n += self.net_poll(None); }
            let next = (0..self.lp.timers.len()).min_by(|&a, &b| { let (x, y) = (&self.lp.timers[a], &self.lp.timers[b]); x.at.partial_cmp(&y.at).unwrap().then(prio(x.kind).cmp(&prio(y.kind))).then(x.seq.cmp(&y.seq)) });
            let Some(i) = next.filter(|&i| self.lp.timers[i].at <= limit_ms && tasks <= 200_000) else {
                let now = Instant::now();
                if self.net_pending() && now < deadline && tasks <= 200_000 { if self.net_poll(Some(deadline - now)) > 0 { n += 1; deadline = cap.min(Instant::now() + GAP); continue; } }
                break;
            };
            tasks += 1;
            n += 1 + self.timer_run(i);
        }
        for p in std::mem::take(&mut self.lp.unhandled) {
            if let Some(pr) = prom_of(&p) { let (h, v) = { let b = pr.borrow(); (b.handled, b.val.clone()) }; if !h { self.report(&v, "необработанный отказ обещания"); } }
        }
        for e in &self.lp.errors { eprintln!("ошибка {}", e); }
        self.lp.errors.clear();
        self.gc_cycles(true);
        n
    }
    // Через сколько мс (виртуального времени) странице нужен следующий такт; -1, если ничего не запланировано.
    // Таймеры и кадры (rAF) — по времени срабатывания; ожидание сети — не реже NET_WAKE, дальние таймеры — не реже MAX_WAKE.
    pub(super) fn wake_ms(&self) -> i64 {
        const NET_WAKE: f64 = 200.0;
        const MAX_WAKE: f64 = 1000.0;
        let now = self.lp.clock;
        let mut next: Option<f64> = None;
        for t in &self.lp.timers {
            let d = (t.at - now).max(0.0).min(MAX_WAKE);
            next = Some(next.map_or(d, |x| x.min(d)));
        }
        if self.net_pending() {
            next = Some(next.map_or(NET_WAKE, |x| x.min(NET_WAKE)));
        }
        match next {
            Some(d) => d.ceil() as i64,
            None => -1,
        }
    }
    // ближайший по времени таймер, который укладывается в предел виртуального времени
    pub(super) fn timer_pick(&self, limit_ms: f64) -> Option<usize> {
        let next = (0..self.lp.timers.len()).min_by(|&a, &b| { let (x, y) = (&self.lp.timers[a], &self.lp.timers[b]); x.at.partial_cmp(&y.at).unwrap().then(prio(x.kind).cmp(&prio(y.kind))).then(x.seq.cmp(&y.seq)) });
        next.filter(|&i| self.lp.timers[i].at <= limit_ms)
    }
    // выполнить таймер i и микрозадачи после него; возвращает число выполненных микрозадач и уведомлений
    pub(super) fn timer_run(&mut self, i: usize) -> usize {
        let t = self.lp.timers.swap_remove(i);
        self.lp.clock = self.lp.clock.max(t.at);
        let args = match t.kind { 2 => vec![V::F(self.lp.clock)], 3 => vec![self.idle_deadline()], _ => t.args.clone() };
        if let Some(ev) = t.every { self.lp.seq += 1; let nest = t.nest + 1; let step = if nest > 5 { ev.max(4.0) } else { ev.max(1.0) }; self.lp.timers.push(Timer { id: t.id, at: t.at + step, seq: self.lp.seq, f: t.f.clone(), args: t.args.clone(), every: t.every, kind: t.kind, nest }); }
        self.lp.nest = if t.kind < 2 { t.nest } else { 0 };
        if callable(&t.f) { if self.call_fn(&t.f, V::U, args).is_none() { let e = self.exc.take().unwrap(); self.report(&e, "в таймере"); } }
        let dm = self.drain_micro(); self.lp.nest = 0;
        let r = dm + self.notify_rejections();
        self.gc_cycles(false);
        r
    }
    pub(super) fn idle_deadline(&mut self) -> V {
        let o = new_o(&self.pr.object, Kind::Plain);
        let k = self.ks("timeRemaining"); self.define_own(&o, k, V::Nat(Nat::IdleLeft), false);
        let k = self.ks("didTimeout"); self.define_own(&o, k, V::B(false), false);
        o
    }

    // NewPromiseCapability: (результат для пользователя, внутреннее обещание для расчёта). Встроенный Promise и не-классы дают обычное;
    // конструктор подкласса вызывается с исполнителем, а если он вернул не обещание, расчёт пересылается пойманным resolve/reject
    pub(super) fn promise_cap(&mut self, c: &V) -> Option<(V, V)> {
        if let V::C(_) = c {
            let bx = arr(vec![V::U, V::U]);
            let ex = self.natd(Nat::PFn(10), vec![bx.clone()]);
            let r = self.construct_with(c.clone(), vec![ex], c.clone());
            if self.exc.is_some() { return None; }
            let (res, rej) = match &bx { V::A(b) => { let b = b.borrow(); (b[0].clone(), b[1].clone()) } _ => (V::U, V::U) };
            if !callable(&res) || !callable(&rej) { self.throw_err(1, "Promise resolve or reject function is not callable"); return None; }
            return Some((r, arr(vec![res, rej])));
        }
        let ok = match c { V::O(o) => matches!(o.borrow().kind, Kind::Fn(Nat::PromiseCtor)), _ => false };
        if !ok { let m = format!("{} is not a constructor", to_s(c)); self.throw_err(1, &m); return None; }
        let p = self.new_promise(); Some((p.clone(), p))
    }
    fn comb_finish(&mut self, any: bool, res: &Rc<RefCell<Vec<V>>>, d: &V) {
        let all = V::A(res.clone());
        if any { let e = self.make_err(7, "All promises were rejected"); let ke = self.ks("errors"); self.define_own(&e, ke, all, true); self.settle(d, false, e) }
        else { self.resolve_p(d, all) }
    }
    fn rec_next(&mut self, r: &V) -> Result<Option<V>, V> {
        match r {
            V::It(c) => { let mut c = c.borrow_mut(); let i = c.1; if i < c.0.len() { c.1 += 1; Ok(Some(c.0[i].clone())) } else { Ok(None) } }
            V::A(rec) => self.iter_step(rec),
            g => match self.gen_resume(g, GIn::Next(V::U)) { Ok(GStep::Yielded(v)) => Ok(Some(v)), Ok(GStep::Done(_)) => Ok(None), Err(e) => Err(e) },
        }
    }
    // Promise.all/allSettled/race/any: kind 0..3; обход ленивый, при ошибке в теле итератор закрывается, итог — отказ обещания
    fn comb_run(&mut self, kind: u8, c: &V, iterable: &V, d: &V) -> Result<(), V> {
        let kres = self.ks("resolve");
        let pr = self.get_prop(c, kres); if let Some(e) = self.exc.take() { return Err(e); }
        if !callable(&pr) { return Err(self.make_err(1, "Promise resolve or reject function is not callable")); }
        let it = match self.iter_open(iterable) {
            None => return Err(self.exc.take().unwrap_or(V::U)),
            Some(None) => { self.throw_err(1, &format!("{} is not iterable", to_s(iterable))); return Err(self.exc.take().unwrap_or(V::U)); }
            Some(Some(r)) => r,
        };
        let results = Rc::new(RefCell::new(Vec::new())); let rem = arr(vec![V::F(1.0)]);
        let (res, rej) = self.resolvers(d);
        let kt = self.ks("then");
        let mut idx = 0usize;
        loop {
            let x = match self.rec_next(&it) { Ok(Some(x)) => x, Ok(None) => break, Err(e) => return Err(e) };
            if kind != 2 { results.borrow_mut().push(V::U); if let V::A(r) = &rem { let n = to_n(&r.borrow()[0]) + 1.0; r.borrow_mut()[0] = V::F(n); } }
            let np = match self.call_fn(&pr, c.clone(), vec![x]) { Some(v) => v, None => { let e = self.exc.take().unwrap_or(V::U); let _ = self.iter_close_one(&it); return Err(e); } };
            let (iv, flag) = (V::F(idx as f64), arr(vec![V::B(false)])); idx += 1;
            let rv = V::A(results.clone());
            let mk = |vm: &VM, k: u8| vm.natd(Nat::PFn(k), vec![rv.clone(), rem.clone(), d.clone(), iv.clone(), flag.clone()]);
            let (f, r) = match kind { 0 => (mk(self, 2), rej.clone()), 1 => (mk(self, 3), mk(self, 4)), 2 => (res.clone(), rej.clone()), _ => (res.clone(), mk(self, 5)) };
            let th = self.get_prop(&np, kt);
            if let Some(e) = self.exc.take() { let _ = self.iter_close_one(&it); return Err(e); }
            if self.call_fn(&th, np, vec![f, r]).is_none() { let e = self.exc.take().unwrap_or(V::U); let _ = self.iter_close_one(&it); return Err(e); }
        }
        if kind != 2 {
            if let V::A(r) = &rem { let left = to_n(&r.borrow()[0]) - 1.0; r.borrow_mut()[0] = V::F(left); if left == 0.0 { self.comb_finish(kind == 3, &results, d); } }
        }
        if let Some(e) = self.exc.take() { return Err(e); }
        Ok(())
    }
    // Promise.allKeyed / allSettledKeyed (kind 0/1): по собственным перечислимым ключам объекта, итог — объект без прототипа
    fn keyed_run(&mut self, kind: u8, c: &V, obj: &V, d: &V) -> Result<(), V> {
        let kres = self.ks("resolve");
        let pr = self.get_prop(c, kres); if let Some(e) = self.exc.take() { return Err(e); }
        if !callable(&pr) { return Err(self.make_err(1, "Promise resolve or reject function is not callable")); }
        if !matches!(obj, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) { return Err(self.make_err(1, &format!("{} is not an object", to_s(obj)))); }
        let keys = self.native(Nat::ROwnKeys, V::U, &[obj.clone()], false); if let Some(e) = self.exc.take() { return Err(e); }
        let keys: Vec<V> = match &keys { V::A(a) => a.borrow().clone(), _ => vec![] };
        let (_, rej) = self.resolvers(d);
        let kt = self.ks("then"); let ken = self.ks("enumerable");
        let results = Rc::new(RefCell::new(Vec::new())); let rem = arr(vec![V::F(1.0)]);
        let kept = Rc::new(RefCell::new(Vec::new())); let kv = V::A(kept.clone());
        let mut idx = 0usize;
        for key in keys {
            let k = self.prop_key(&key);
            let desc = self.native(Nat::RGetDesc, V::U, &[obj.clone(), key.clone()], false); if let Some(e) = self.exc.take() { return Err(e); }
            if matches!(desc, V::U) { continue; }
            let en = self.get_prop(&desc, ken); if !truthy(&en) { continue; }
            let val = self.get_prop(obj, k); if let Some(e) = self.exc.take() { return Err(e); }
            kept.borrow_mut().push(key); results.borrow_mut().push(V::U);
            let np = match self.call_fn(&pr, c.clone(), vec![val]) { Some(v) => v, None => return Err(self.exc.take().unwrap_or(V::U)) };
            if let V::A(r) = &rem { let n = to_n(&r.borrow()[0]) + 1.0; r.borrow_mut()[0] = V::F(n); }
            let (iv, flag) = (V::F(idx as f64), arr(vec![V::B(false)])); idx += 1;
            let rv = V::A(results.clone());
            let mk = |vm: &VM, k: u8| vm.natd(Nat::PFn(k), vec![rv.clone(), rem.clone(), d.clone(), iv.clone(), flag.clone(), kv.clone()]);
            let (f, r) = if kind == 0 { (mk(self, 2), rej.clone()) } else { (mk(self, 3), mk(self, 4)) };
            let th = self.get_prop(&np, kt); if let Some(e) = self.exc.take() { return Err(e); }
            if self.call_fn(&th, np, vec![f, r]).is_none() { return Err(self.exc.take().unwrap_or(V::U)); }
        }
        if let V::A(r) = &rem { let left = to_n(&r.borrow()[0]) - 1.0; r.borrow_mut()[0] = V::F(left); if left == 0.0 { self.keyed_finish(&kept, &results, d); } }
        if let Some(e) = self.exc.take() { return Err(e); }
        Ok(())
    }
    fn keyed_finish(&mut self, keys: &Rc<RefCell<Vec<V>>>, res: &Rc<RefCell<Vec<V>>>, d: &V) {
        let o = new_o(&V::N, Kind::Plain);
        let (ks, vs) = (keys.borrow().clone(), res.borrow().clone());
        for (k, v) in ks.iter().zip(vs) { let k = self.prop_key(k); self.define_own(&o, k, v, false); }
        self.resolve_p(d, o);
    }
    // SpeciesConstructor(promise, %Promise%): V::U — обычный Promise; Err — ошибка уже выставлена
    fn promise_species(&mut self, this: &V) -> Result<V, ()> {
        let kc = self.kk.constructor; let cc = self.get_prop(this, kc); if self.exc.is_some() { return Err(()); }
        if matches!(cc, V::U) { return Ok(V::U); }
        if !matches!(cc, V::O(_) | V::C(_) | V::Nat(_) | V::A(_) | V::Re(_)) { self.throw_err(1, "The .constructor property is not an object"); return Err(()); }
        let ksp = self.ks("\u{1}Symbol.species"); let sp = self.get_prop(&cc, ksp); if self.exc.is_some() { return Err(()); }
        if matches!(sp, V::U | V::N) { return Ok(V::U); }
        if self.is_ctor(&sp) { Ok(sp) } else { self.throw_err(1, "object.constructor[Symbol.species] is not a constructor"); Err(()) }
    }
    pub(super) fn async_native(&mut self, n: Nat, this: V, args: &[V], nt: bool) -> V {
        use Nat::*;
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        match n {
            PromiseCtor => {
                if !nt { return self.throw_err(1, "Promise constructor cannot be invoked without 'new'"); }
                let f = a(0); if !callable(&f) { return self.throw_err(1, "Promise resolver is not a function"); }
                let p = match &this { V::O(o) => { o.borrow_mut().kind = Kind::Promise(Rc::new(RefCell::new(Prom { state: 0, val: V::U, reacts: Vec::new(), handled: false }))); this.clone() } _ => self.new_promise() };
                let (res, rej) = self.resolvers(&p);
                if self.call_fn(&f, V::U, vec![res, rej.clone()]).is_none() { let e = self.exc.take().unwrap(); let _ = self.call_fn(&rej, V::U, vec![e]); }
                p
            }
            PCatch | PFinally => {
                if matches!(this, V::U | V::N) || (n == PFinally && !matches!(this, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_))) { return self.throw_err(1, &format!("Promise.prototype.{} called on a non-object", if n == PCatch { "catch" } else { "finally" })); }
                let args2 = if n == PCatch { vec![V::U, a(0)] } else {
                    let f = a(0);
                    if callable(&f) { let Ok(sp) = self.promise_species(&this) else { return V::U }; vec![self.natd(PFn(6), vec![f.clone(), sp.clone()]), self.natd(PFn(7), vec![f, sp])] } else { vec![f.clone(), f] }
                };
                let kt = self.ks("then"); let th = self.get_prop(&this, kt); if self.exc.is_some() { return V::U; }
                if !callable(&th) { return self.throw_err(1, "then is not a function"); }
                self.call_fn(&th, this, args2).unwrap_or(V::U)
            }
            PThen => {
                if prom_of(&this).is_none() { return self.throw_err(1, "Promise.prototype.then called on incompatible receiver"); }
                let Ok(sp) = self.promise_species(&this) else { return V::U };
                let cap = match sp { V::U => { let p = self.new_promise(); Some((p.clone(), p)) } c => self.promise_cap(&c) };
                let Some((out, d)) = cap else { return V::U };
                match n {
                    PThen => self.then_p(&this, a(0), a(1), d.clone()),
                    PCatch => self.then_p(&this, V::U, a(0), d.clone()),
                    _ => { let f = a(0); if callable(&f) { let (x, y) = (self.natd(PFn(6), vec![f.clone()]), self.natd(PFn(7), vec![f])); self.then_p(&this, x, y, d.clone()) } else { self.then_p(&this, f.clone(), f, d.clone()) } }
                }
                out
            }
            PResolveS => {
                if !matches!(this, V::O(_) | V::C(_) | V::Nat(_)) { return self.throw_err(1, "PromiseResolve called on non-object"); }
                if let V::O(o) = &this { if matches!(o.borrow().kind, Kind::Fn(Nat::PromiseCtor)) && prom_of(&a(0)).is_some() {
                    let x = a(0); let kc = self.kk.constructor; let xc = self.get_prop(&x, kc); if self.exc.is_some() { return V::U; }
                    if super::object::same_ref(&xc, &this) { return x; }
                    let p = self.new_promise(); self.resolve_p(&p, x); return p;
                } }
                if let V::C(_) = this {
                    let x = a(0);
                    if prom_of(&x).is_some() { let kc = self.kk.constructor; let xc = self.get_prop(&x, kc); if self.exc.is_some() { return V::U; } if super::object::same_ref(&xc, &this) { return x; } }
                    let Some((out, p)) = self.promise_cap(&this) else { return V::U };
                    self.resolve_p(&p, x); return out;
                }
                self.to_promise(a(0))
            }
            PRejectS => { let Some((out, p)) = self.promise_cap(&this) else { return V::U }; self.settle(&p, false, a(0)); out }
            PTry => {
                if !matches!(this, V::O(_) | V::C(_) | V::Nat(_)) { return self.throw_err(1, "Promise.try called on non-object"); }
                let Some((out, p)) = self.promise_cap(&this) else { return V::U };
                let f = a(0); let rest: Vec<V> = args.iter().skip(1).cloned().collect();
                match self.call_fn(&f, V::U, rest) {
                    Some(r) => self.resolve_p(&p, r),
                    None => { let e = self.exc.take().unwrap_or(V::U); self.settle(&p, false, e); }
                }
                out
            }
            PWithResolvers => {
                let Some((out, p)) = self.promise_cap(&this) else { return V::U }; let (res, rej) = self.resolvers(&p);
                let o = new_o(&self.pr.object, Kind::Plain);
                for (k, v) in [("promise", out), ("resolve", res), ("reject", rej)] { let k = self.ks(k); self.define_own(&o, k, v, false); }
                o
            }
            PAll(kind) => {
                let Some((out, d)) = self.promise_cap(&this) else { return V::U };
                if kind >= 4 { if let Err(e) = self.keyed_run(kind - 4, &this, &a(0), &d) { self.settle(&d, false, e); } return out; }
                if let Err(e) = self.comb_run(kind, &this, &a(0), &d) { self.settle(&d, false, e); }
                out
            }
            PFn(k) => {
                let d = match self.cur_data.take() { Some(d) => d, None => return V::U };
                let x = a(0);
                match k {
                    0 | 1 => {
                        let V::A(flag) = &d[1] else { return V::U };
                        if truthy(&flag.borrow()[0]) { return V::U; } flag.borrow_mut()[0] = V::B(true);
                        if k == 0 { self.resolve_p(&d[0], x) } else { self.settle(&d[0], false, x) }
                        V::U
                    }
                    2..=5 => {
                        let (V::A(res), V::A(rem)) = (&d[0], &d[1]) else { return V::U };
                        let i = to_n(&d[3]) as usize;
                        let v = match k {
                            3 | 4 => { let o = new_o(&self.pr.object, Kind::Plain); let ks = self.ks("status"); self.define_own(&o, ks, V::S(if k == 3 { "fulfilled" } else { "rejected" }.into()), false);
                                let kv = self.ks(if k == 3 { "value" } else { "reason" }); self.define_own(&o, kv, x, false); o }
                            _ => x,
                        };
                        let V::A(fl) = &d[4] else { return V::U };
                        if truthy(&fl.borrow()[0]) { return V::U; } fl.borrow_mut()[0] = V::B(true);
                        res.borrow_mut()[i] = v;
                        let left = to_n(&rem.borrow()[0]) - 1.0; rem.borrow_mut()[0] = V::F(left);
                        if left == 0.0 { if let Some(V::A(ks)) = d.get(5) { self.keyed_finish(ks, res, &d[2]); } else { self.comb_finish(k == 5, res, &d[2]); } }
                        V::U
                    }
                    6 | 7 => {
                        let r = match self.call_fn(&d[0], V::U, vec![]) { Some(r) => r, None => return V::U };
                        let th = self.natd(PFn(if k == 6 { 8 } else { 9 }), vec![x]);
                        if matches!(d.get(1), Some(V::U) | None) { let p = self.to_promise(r); let nd = self.new_promise(); self.then_p(&p, th, V::U, nd.clone()); return nd; }
                        let c = d[1].clone();
                        let p = self.async_native(PResolveS, c, &[r], false); if self.exc.is_some() { return V::U; }
                        let kt = self.ks("then"); let tf = self.get_prop(&p, kt); if self.exc.is_some() { return V::U; }
                        if !callable(&tf) { return self.throw_err(1, "then is not a function"); }
                        self.call_fn(&tf, p, vec![th]).unwrap_or(V::U)
                    }
                    8 => d[0].clone(),
                    10 => {
                        let V::A(b) = &d[0] else { return V::U };
                        if !matches!(b.borrow()[0], V::U) || !matches!(b.borrow()[1], V::U) { return self.throw_err(1, "Promise executor has already been invoked with non-undefined arguments"); }
                        b.borrow_mut()[0] = x; b.borrow_mut()[1] = a(1); V::U
                    }
                    9 => { self.exc = Some(d[0].clone()); V::U }
                    _ => V::U,
                }
            }
            QueueMicro => { self.lp.micro.push_back(Job::Call { f: a(0), args: vec![] }); V::U }
            SetTimer(kind) => {
                let ms = if kind >= 2 { if kind == 2 || kind == 5 || kind == 3 { 16.0 } else if kind == 4 { 0.0 } else { 1.0 } } else { let m = to_n(&a(1)); let m = if m.is_nan() || m < 1.0 || m > 2147483647.0 { 1.0 } else { m }; if self.lp.nest + 1 > 5 { m.max(4.0) } else { m } };
                self.lp.next_id += 1; self.lp.seq += 1;
                let id = self.lp.next_id;
                let at = self.lp.clock + if kind == 2 || kind == 5 || kind == 3 { (16.0 - self.lp.clock % 16.0).max(1.0) } else { ms };
                let extra = if kind < 2 && args.len() > 2 { args[2..].to_vec() } else if kind == 4 && args.len() > 1 { args[1..].to_vec() } else { vec![] };
                self.lp.timers.push(Timer { id, at, seq: self.lp.seq, f: a(0), args: extra, every: if kind == 1 { Some(ms) } else { None }, kind, nest: if kind < 2 { self.lp.nest + 1 } else { 0 } });
                V::F(id as f64)
            }
            ClearTimer => { let id = to_n(&a(0)); self.lp.timers.retain(|t| t.id as f64 != id); V::U }
            PerfNow => V::F(self.lp.clock),
            IdleLeft => V::F(50.0),
            _ => V::U,
        }
    }
}
