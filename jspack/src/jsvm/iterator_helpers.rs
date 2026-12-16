// Iterator helpers: глобальный Iterator, Iterator.from, Iterator.concat, методы прототипа
// (map, filter, take, drop, flatMap, reduce, toArray, forEach, some, every, find).
// Состояние ленивых помощников — Kind::IterH (HelpSt в value.rs). Всё на Rust, без JS-прелюдии.
use super::*;

fn same_obj(a: &V, b: &V) -> bool { match (a, b) { (V::O(x), V::O(y)) => Rc::ptr_eq(x, y), _ => false } }
fn is_obj(v: &V) -> bool { matches!(v, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) }
// счётчик для колбэков: возвращает (функция, текущее значение счётчика) и увеличивает счётчик
fn ctr_next(hh: &Rc<RefCell<HelpSt>>) -> (V, V) { let mut h = hh.borrow_mut(); let c = h.cnt; h.cnt += 1.0; (h.f.clone(), V::F(c)) }

// вид помощника: 0 map, 1 filter, 2 take, 3 drop, 4 flatMap, 5 concat, 6 обёртка Iterator.from
// состояние: 0 не начат, 1 приостановлен на yield, 2 выполняется, 3 завершён
impl VM {
    fn ih_take_exc(&mut self) -> V { self.exc.take().unwrap_or(V::U) }
    fn ih_get(&mut self, o: &V, k: u32) -> Result<V, V> {
        let v = self.get_prop(o, k);
        match self.exc.take() { Some(e) => Err(e), None => Ok(v) }
    }
    fn ih_call(&mut self, f: &V, this: V, args: Vec<V>) -> Result<V, V> {
        match self.call_fn(f, this, args) { Some(v) => Ok(v), None => Err(self.ih_take_exc()) }
    }
    // IteratorClose: err = Some(e) — исходная ошибка важнее ошибок return(); None — штатное закрытие
    fn ih_close(&mut self, it: &V, err: Option<V>) -> Result<(), V> {
        let kr = self.ks("return");
        let f = self.get_prop(it, kr);
        let mut bad: Option<V> = self.exc.take();
        if bad.is_none() && !matches!(f, V::U | V::N) {
            if !callable(&f) { bad = Some(self.make_err(1, "return is not a function")); }
            else {
                match self.call_fn(&f, it.clone(), vec![]) {
                    None => bad = Some(self.ih_take_exc()),
                    Some(r) => if err.is_none() && !is_obj(&r) { bad = Some(self.make_err(1, "Iterator result is not an object")); },
                }
            }
        }
        match err { Some(e) => Err(e), None => match bad { Some(e) => Err(e), None => Ok(()) } }
    }
    // закрыть итератор исходной ошибкой и вернуть её
    fn ih_bail<T>(&mut self, it: &V, e: V) -> Result<T, V> { let _ = self.ih_close(it, Some(e.clone())); Err(e) }
    // то же для нативной функции: закрыть и поставить исключение
    fn ih_fail_with(&mut self, it: &V, e: V) -> V { let _ = self.ih_close(it, Some(e.clone())); self.exc = Some(e); V::U }
    // GetIteratorDirect: next читается один раз
    fn ih_direct(&mut self, o: &V) -> Result<V, V> { let k = self.kk.next; self.ih_get(o, k) }
    // IteratorStepValue: Some(значение) или None при done
    fn ih_step(&mut self, it: &V, nx: &V) -> Result<Option<V>, V> {
        let r = self.ih_call(nx, it.clone(), vec![])?;
        if !is_obj(&r) { return Err(self.make_err(1, "Iterator result is not an object")); }
        let d = self.ih_get(&r, self.kk.done)?;
        if truthy(&d) { return Ok(None); }
        Ok(Some(self.ih_get(&r, self.kk.value)?))
    }
    // GetIteratorFlattenable: (итератор, next). strings — строки разрешены (Iterator.from)
    fn ih_flatten(&mut self, v: &V, strings: bool) -> Result<(V, V), V> {
        let is_str = matches!(v, V::S(_));
        if !is_obj(v) && !(strings && is_str) { return Err(self.make_err(1, "value is not an object")); }
        let ki = self.kk.iter;
        let m = self.ih_get(v, ki)?;
        let it = if matches!(m, V::U | V::N) { v.clone() } else {
            if !callable(&m) { return Err(self.make_err(1, "Symbol.iterator is not a function")); }
            let it = self.ih_call(&m, v.clone(), vec![])?;
            if !is_obj(&it) { return Err(self.make_err(1, "Result of the Symbol.iterator method is not an object")); }
            it
        };
        let nx = self.ih_direct(&it)?;
        Ok((it, nx))
    }
    fn ih_new(&self, pi: usize, kind: u8, under: V, next: V, f: V, n: f64, items: Vec<(V, V)>) -> V {
        let h = HelpSt { kind, st: 0, under, next, f, n, cnt: 0.0, i: 0, inner: V::U, inner_next: V::U, items };
        new_o(&self.itp[pi], Kind::IterH(Rc::new(RefCell::new(h))))
    }
    fn ih_state(&self, this: &V) -> Option<Rc<RefCell<HelpSt>>> {
        let V::O(o) = this else { return None };
        let ob = o.borrow();
        let r = match &ob.kind { Kind::IterH(h) => Some(h.clone()), _ => None };
        r
    }
    // один шаг помощника: Some(значение) или None (конец)
    fn ih_run(&mut self, hh: &Rc<RefCell<HelpSt>>) -> Result<Option<V>, V> {
        let (kind, under, nx) = { let h = hh.borrow(); (h.kind, h.under.clone(), h.next.clone()) };
        match kind {
            0 => {
                let Some(v) = self.ih_step(&under, &nx)? else { return Ok(None) };
                let (f, c) = ctr_next(hh);
                match self.ih_call(&f, V::U, vec![v, c]) { Ok(x) => Ok(Some(x)), Err(e) => self.ih_bail(&under, e) }
            }
            1 => loop {
                let Some(v) = self.ih_step(&under, &nx)? else { return Ok(None) };
                let (f, c) = ctr_next(hh);
                match self.ih_call(&f, V::U, vec![v.clone(), c]) {
                    Ok(r) => if truthy(&r) { return Ok(Some(v)) },
                    Err(e) => return self.ih_bail(&under, e),
                }
            },
            2 => {
                let n = hh.borrow().n;
                if n == 0.0 { self.ih_close(&under, None)?; return Ok(None); }
                if n.is_finite() { hh.borrow_mut().n = n - 1.0; }
                self.ih_step(&under, &nx)
            }
            3 => {
                loop {
                    let n = hh.borrow().n;
                    if n <= 0.0 { break; }
                    if n.is_finite() { hh.borrow_mut().n = n - 1.0; }
                    if self.ih_step(&under, &nx)?.is_none() { return Ok(None); }
                }
                self.ih_step(&under, &nx)
            }
            4 => loop {
                let inner = hh.borrow().inner.clone();
                if !matches!(inner, V::U) {
                    let inx = hh.borrow().inner_next.clone();
                    match self.ih_step(&inner, &inx) {
                        Ok(Some(v)) => return Ok(Some(v)),
                        Ok(None) => { hh.borrow_mut().inner = V::U; }
                        Err(e) => return self.ih_bail(&under, e),
                    }
                }
                let Some(v) = self.ih_step(&under, &nx)? else { return Ok(None) };
                let (f, c) = ctr_next(hh);
                let mapped = match self.ih_call(&f, V::U, vec![v, c]) { Ok(x) => x, Err(e) => return self.ih_bail(&under, e) };
                match self.ih_flatten(&mapped, false) {
                    Ok((it, nxt)) => { let mut h = hh.borrow_mut(); h.inner = it; h.inner_next = nxt; }
                    Err(e) => return self.ih_bail(&under, e),
                }
            },
            5 => loop {
                let inner = hh.borrow().inner.clone();
                if !matches!(inner, V::U) {
                    let inx = hh.borrow().inner_next.clone();
                    if let Some(v) = self.ih_step(&inner, &inx)? { return Ok(Some(v)); }
                    hh.borrow_mut().inner = V::U;
                }
                let idx = hh.borrow().i;
                let (item, meth) = { let h = hh.borrow(); match h.items.get(idx) { Some(x) => x.clone(), None => return Ok(None) } };
                hh.borrow_mut().i = idx + 1;
                let it = self.ih_call(&meth, item, vec![])?;
                if !is_obj(&it) { return Err(self.make_err(1, "Result of the Symbol.iterator method is not an object")); }
                let inx = self.ih_direct(&it)?;
                let mut h = hh.borrow_mut(); h.inner = it; h.inner_next = inx;
            },
            _ => Ok(None),
        }
    }
    // next() помощника
    pub(super) fn ih_next(&mut self, this: &V) -> V {
        let Some(hh) = self.ih_state(this) else { return self.throw_err(1, "next method called on incompatible receiver") };
        let st = hh.borrow().st;
        if hh.borrow().kind == 6 { return self.throw_err(1, "next method called on incompatible receiver"); }
        if st == 2 { return self.throw_err(1, "Generator is already running"); }
        if st == 3 { return self.iter_result(V::U, true); }
        hh.borrow_mut().st = 2;
        match self.ih_run(&hh) {
            Ok(Some(v)) => { hh.borrow_mut().st = 1; self.iter_result(v, false) }
            Ok(None) => { hh.borrow_mut().st = 3; self.iter_result(V::U, true) }
            Err(e) => { hh.borrow_mut().st = 3; self.exc = Some(e); V::U }
        }
    }
    // return() помощника
    pub(super) fn ih_return(&mut self, this: &V) -> V {
        let Some(hh) = self.ih_state(this) else { return self.throw_err(1, "return method called on incompatible receiver") };
        let (st, kind, under, inner) = { let h = hh.borrow(); (h.st, h.kind, h.under.clone(), h.inner.clone()) };
        if kind == 6 { return self.throw_err(1, "return method called on incompatible receiver"); }
        if st == 2 { return self.throw_err(1, "Generator is already running"); }
        if st == 3 { return self.iter_result(V::U, true); }
        hh.borrow_mut().st = 3;
        let r: Result<(), V> = if st == 0 {
            // до первого next() внутренние итераторы не открыты; у concat не открыто ничего
            if kind == 5 { Ok(()) } else { self.ih_close(&under, None) }
        } else if kind == 5 {
            if matches!(inner, V::U) { Ok(()) } else { self.ih_close(&inner, None) }
        } else if kind == 4 && !matches!(inner, V::U) {
            match self.ih_close(&inner, None) { Ok(()) => self.ih_close(&under, None), Err(e) => self.ih_bail(&under, e) }
        } else {
            self.ih_close(&under, None)
        };
        match r { Ok(()) => self.iter_result(V::U, true), Err(e) => { self.exc = Some(e); V::U } }
    }
    // next() / return() обёртки Iterator.from
    pub(super) fn ih_wrap(&mut self, this: &V, ret: bool) -> V {
        let Some(hh) = self.ih_state(this) else { return self.throw_err(1, "incompatible receiver") };
        let (kind, under, nx) = { let h = hh.borrow(); (h.kind, h.under.clone(), h.next.clone()) };
        if kind != 6 { return self.throw_err(1, "incompatible receiver"); }
        if !ret {
            return match self.ih_call(&nx, under, vec![]) { Ok(v) => v, Err(e) => { self.exc = Some(e); V::U } };
        }
        let kr = self.ks("return");
        let f = self.get_prop(&under, kr);
        if self.exc.is_some() { return V::U; }
        if matches!(f, V::U | V::N) { return self.iter_result(V::U, true); }
        if !callable(&f) { return self.throw_err(1, "return is not a function"); }
        match self.ih_call(&f, under, vec![]) { Ok(v) => v, Err(e) => { self.exc = Some(e); V::U } }
    }
    // Iterator.from
    fn ih_from(&mut self, v: &V) -> Result<V, V> {
        let (it, nx) = self.ih_flatten(v, true)?;
        let pi = self.pr.iter.clone();
        let mut p = self.proto_of(&it);
        for _ in 0..100_000 {
            if same_obj(&p, &pi) { return Ok(it); }
            if !matches!(p, V::O(_)) { break; }
            p = self.proto_of(&p);
        }
        Ok(self.ih_new(6, 6, it, nx, V::U, 0.0, Vec::new()))
    }
    // Iterator.concat: аргументы проверяются сразу, @@iterator читается один раз на аргумент
    fn ih_concat(&mut self, args: &[V]) -> V {
        let mut items = Vec::new();
        for a in args {
            if !is_obj(a) { return self.throw_err(1, "Iterator.concat: argument is not an object"); }
            let ki = self.kk.iter;
            let m = self.get_prop(a, ki);
            if self.exc.is_some() { return V::U; }
            if !callable(&m) { return self.throw_err(1, "Iterator.concat: argument is not iterable"); }
            items.push((a.clone(), m));
        }
        self.ih_new(5, 5, V::U, V::U, V::U, 0.0, items)
    }
    // ошибка проверки аргументов Iterator.prototype.take/drop и prototype-методов с функцией
    // eager-методы: reduce (5), toArray (6), forEach (7), some (8), every (9), find (10)
    fn ih_eager(&mut self, k: u8, it: &V, nx: &V, f: &V, init: Option<V>) -> Result<V, V> {
        let mut acc = V::U;
        let mut cnt = 0.0;
        if k == 5 {
            match init {
                Some(x) => acc = x,
                None => match self.ih_step(it, nx)? {
                    Some(x) => { acc = x; cnt = 1.0; }
                    None => return Err(self.make_err(1, "Reduce of empty iterator with no initial value")),
                },
            }
        }
        let mut out = Vec::new();
        loop {
            let Some(v) = self.ih_step(it, nx)? else { break };
            match k {
                5 => {
                    match self.ih_call(f, V::U, vec![acc.clone(), v, V::F(cnt)]) { Ok(x) => acc = x, Err(e) => return self.ih_bail(it, e) }
                    cnt += 1.0;
                }
                6 => out.push(v),
                7 => {
                    if let Err(e) = self.ih_call(f, V::U, vec![v, V::F(cnt)]) { return self.ih_bail(it, e); }
                    cnt += 1.0;
                }
                _ => {
                    let r = match self.ih_call(f, V::U, vec![v.clone(), V::F(cnt)]) { Ok(x) => x, Err(e) => return self.ih_bail(it, e) };
                    cnt += 1.0;
                    let t = truthy(&r);
                    match k {
                        8 => if t { self.ih_close(it, None)?; return Ok(V::B(true)); },
                        9 => if !t { self.ih_close(it, None)?; return Ok(V::B(false)); },
                        _ => if t { self.ih_close(it, None)?; return Ok(v); },
                    }
                }
            }
        }
        Ok(match k { 5 => acc, 6 => arr(out), 8 => V::B(false), 9 => V::B(true), _ => V::U })
    }
    // методы прототипа Iterator.prototype: 0 map, 1 filter, 2 take, 3 drop, 4 flatMap, 5 reduce, 6 toArray, 7 forEach, 8 some, 9 every, 10 find
    fn ih_method(&mut self, k: u8, this: V, args: &[V]) -> V {
        if !is_obj(&this) { return self.throw_err(1, "Iterator.prototype method called on non-object"); }
        let a0 = args.first().cloned().unwrap_or(V::U);
        let mut lim = 0.0;
        if k == 2 || k == 3 {
            lim = self.num(&a0);
            if self.exc.is_some() { let e = self.ih_take_exc(); return self.ih_fail_with(&this, e); }
            if lim.is_nan() || lim < 0.0 || (lim.is_finite() && lim > 9007199254740991.0) {
                let e = self.make_err(2, "limit must be a non-negative integer");
                return self.ih_fail_with(&this, e);
            }
            lim = lim.trunc();
        }
        if matches!(k, 0 | 1 | 4 | 5 | 7 | 8 | 9 | 10) && !callable(&a0) {
            let e = self.make_err(1, "Iterator helper argument is not a function");
            return self.ih_fail_with(&this, e);
        }
        let nx = match self.ih_direct(&this) { Ok(x) => x, Err(e) => { self.exc = Some(e); return V::U; } };
        match k {
            0 | 1 | 4 => self.ih_new(5, k, this.clone(), nx, a0, 0.0, Vec::new()),
            2 => self.ih_new(5, 2, this.clone(), nx, V::U, lim, Vec::new()),
            3 => self.ih_new(5, 3, this.clone(), nx, V::U, lim, Vec::new()),
            _ => {
                let init = if args.len() >= 2 { Some(args[1].clone()) } else { None };
                match self.ih_eager(k, &this, &nx, &a0, init) { Ok(v) => v, Err(e) => { self.exc = Some(e); V::U } }
            }
        }
    }
    // Iterator.prototype[@@toStringTag] и constructor: установка без подмены на самом Iterator.prototype
    fn ih_set_ignore(&mut self, this: &V, key: &str, v: V) -> V {
        if !is_obj(this) { return self.throw_err(1, "Iterator setter called on non-object"); }
        if same_obj(this, &self.pr.iter) { return self.throw_err(1, "Cannot assign to read only property of Iterator.prototype"); }
        let k = self.ks(key);
        if self.own_has(this, k) { self.set_prop(this, k, v); } else { self.define_own(this, k, v, false); }
        V::U
    }

    // диспетчер нативных функций модуля
    pub(super) fn iter_native(&mut self, n: Nat, this: V, args: &[V], nt: bool) -> V {
        use Nat::*;
        match n {
            IterCtor => {
                if !nt { return self.throw_err(1, "Constructor Iterator requires 'new'"); }
                let p = self.proto_of(&this);
                if same_obj(&p, &self.pr.iter) { return self.throw_err(1, "Abstract class Iterator not directly constructable"); }
                this
            }
            IterM(k) => self.ih_method(k, this, args),
            IterF(0) => {
                let a = args.first().cloned().unwrap_or(V::U);
                match self.ih_from(&a) { Ok(v) => v, Err(e) => { self.exc = Some(e); V::U } }
            }
            IterF(_) => self.ih_concat(args),
            IterAcc(0) => V::S("Iterator".into()),
            IterAcc(1) => self.ih_set_ignore(&this, "\u{1}Symbol.toStringTag", args.first().cloned().unwrap_or(V::U)),
            IterAcc(2) => { let g = self.global.clone(); let k = self.ks("Iterator"); self.get_prop(&g, k) }
            IterAcc(_) => self.ih_set_ignore(&this, "constructor", args.first().cloned().unwrap_or(V::U)),
            HelpNext(0) => self.ih_next(&this),
            HelpNext(1) => self.ih_return(&this),
            HelpNext(2) => self.ih_wrap(&this, false),
            HelpNext(_) => self.ih_wrap(&this, true),
            _ => V::U,
        }
    }
    // регистрация глобального Iterator и его методов (вызывается из setup)
    pub(super) fn setup_iter_helpers(&mut self, g: &mut Vec<(String, V)>) {
        let pi = self.pr.iter.clone();
        let fp = self.pr.function.clone();
        let c = new_o(&fp, Kind::Fn(Nat::IterCtor));
        let (kp, kc) = (self.kk.prototype, self.kk.constructor);
        self.define_own(&c, kp, pi.clone(), true);
        if let V::O(m) = &c { let mut mb = m.borrow_mut(); mb.set_flag(kp, RO_BIT, true); mb.set_flag(kp, NC_BIT, true); }
        let names = ["map", "filter", "take", "drop", "flatMap", "reduce", "toArray", "forEach", "some", "every", "find"];
        let lens: [u32; 11] = [1, 1, 1, 1, 1, 1, 0, 1, 1, 1, 1];
        for (i, nm) in names.iter().enumerate() {
            let n = Nat::IterM(i as u8);
            let kid = self.ks(*nm);
            self.nat_names.entry(n).or_insert(kid);
            self.nat_len.insert(n, lens[i]);
            self.define_own(&pi, kid, V::Nat(n), true);
        }
        for (nm, n, l) in [("from", Nat::IterF(0), 1u32), ("concat", Nat::IterF(1), 0u32)] {
            let kid = self.ks(nm);
            self.nat_names.entry(n).or_insert(kid);
            self.nat_len.insert(n, l);
            self.define_own(&c, kid, V::Nat(n), true);
        }
        let tt = self.ks("\u{1}Symbol.toStringTag");
        self.define_own(&pi, tt, V::Acc(Rc::new((V::Nat(Nat::IterAcc(0)), V::Nat(Nat::IterAcc(1))))), true);
        self.define_own(&pi, kc, V::Acc(Rc::new((V::Nat(Nat::IterAcc(2)), V::Nat(Nat::IterAcc(3))))), true);
        g.push(("Iterator".into(), c));
    }
    // методы служебных прототипов (itp[5] — помощники, itp[6] — обёртка); вызывается из new_vm после создания itp
    pub(super) fn iter_helper_protos(&mut self) {
        let hp = self.itp[5].clone();
        let wp = self.itp[6].clone();
        for (nm, n) in [("next", Nat::HelpNext(0)), ("return", Nat::HelpNext(1))] {
            let kid = self.ks(nm); self.nat_names.entry(n).or_insert(kid); self.define_own(&hp, kid, V::Nat(n), true);
        }
        // %ArrayIteratorPrototype%.next — собственное свойство (прототип Array Iterator теперь отдельный)
        let ap = self.itp[0].clone();
        let kn = self.kk.next;
        self.define_own(&ap, kn, V::Nat(Nat::ItNext), true);
        for (nm, n) in [("next", Nat::HelpNext(2)), ("return", Nat::HelpNext(3))] {
            let kid = self.ks(nm); self.nat_names.entry(n).or_insert(kid); self.define_own(&wp, kid, V::Nat(n), true);
        }
    }
}
