// Явное управление ресурсами (proposal-explicit-resource-management): DisposableStack, AsyncDisposableStack,
// SuppressedError и Error.isError.
// Внутреннее состояние стека — в скрытом ключе с префиксом "\u{1}#" (такие ключи не попадают в own_keys и
// в Reflect): массив, [0] — флаг disposed, дальше записи [метод, значение, режим, запасной вызов].
// Режимы записи: 0 — use (this = значение), 1 — defer (метод без аргументов), 2 — adopt (метод(значение)).
use super::*;

pub(super) const DS_NEW: u8 = 0;
pub(super) const DS_DISPOSED: u8 = 1;
pub(super) const DS_USE: u8 = 2;
pub(super) const DS_DISPOSE: u8 = 3;
pub(super) const DS_DEFER: u8 = 4;
pub(super) const DS_ADOPT: u8 = 5;
pub(super) const DS_MOVE: u8 = 6;
pub(super) const ADS_NEW: u8 = 10;
pub(super) const ADS_DISPOSED: u8 = 11;
pub(super) const ADS_USE: u8 = 12;
pub(super) const ADS_DISPOSE: u8 = 13;
pub(super) const ADS_DEFER: u8 = 14;
pub(super) const ADS_ADOPT: u8 = 15;
pub(super) const ADS_MOVE: u8 = 16;
// внутренние шаги disposeAsync: продолжение после await результата метода (ок / ошибка)
pub(super) const ADS_OK: u8 = 17;
pub(super) const ADS_ERR: u8 = 18;
pub(super) const SUPP_NEW: u8 = 20;
pub(super) const ERR_IS_ERROR: u8 = 21;

const SYNC_SLOT: &str = "\u{1}#dsk";
const ASYNC_SLOT: &str = "\u{1}#adsk";
// внутренние прототипы (intrinsics) лежат на глобальном объекте под скрытыми ключами
const SYNC_PROTO: &str = "\u{1}#dsproto";
const ASYNC_PROTO: &str = "\u{1}#adsproto";
const SUPP_PROTO: &str = "\u{1}#suppproto";

fn slot_for(c: u8) -> &'static str { if c >= 10 && c < 20 { ASYNC_SLOT } else { SYNC_SLOT } }

fn ds_is_disposed(st: &Rc<RefCell<Vec<V>>>) -> bool {
    let b = st.borrow();
    let r = matches!(b[0], V::B(true));
    r
}

// снимает все записи, помечает стек disposed
fn ds_take(st: &Rc<RefCell<Vec<V>>>) -> Vec<V> {
    let mut b = st.borrow_mut();
    b[0] = V::B(true);
    let r = b.split_off(1);
    r
}

fn ds_push(st: &Rc<RefCell<Vec<V>>>, m: V, v: V, mode: u8, fb: bool) {
    let rec = arr(vec![m, v, V::F(mode as f64), V::F(if fb { 1.0 } else { 0.0 })]);
    st.borrow_mut().push(rec);
}

// запись → (метод, значение, режим, запасной вызов)
fn ds_rec(r: &V) -> Option<(V, V, u8, bool)> {
    let V::A(a) = r else { return None };
    let b = a.borrow();
    let mode = match b[2] { V::F(x) => x as u8, _ => 0 };
    let fb = matches!(b[3], V::F(x) if x != 0.0);
    Some((b[0].clone(), b[1].clone(), mode, fb))
}

fn ds_call_shape(v: &V, mode: u8) -> (V, Vec<V>) {
    match mode { 0 => (v.clone(), vec![]), 2 => (V::U, vec![v.clone()]), _ => (V::U, vec![]) }
}

impl VM {
    // регистрация: вызывается из setup() после Error; g — список глобалов
    pub(super) fn setup_dispose(&mut self, g: &mut Vec<(String, V)>) {
        let obj = self.pr.object.clone();
        let (dsc, dsp) = self.disp_ctor(DS_NEW, "DisposableStack", obj.clone(), SYNC_PROTO, 0, true);
        self.disp_fn(&dsp, "use", DS_USE, 1);
        self.disp_fn(&dsp, "dispose", DS_DISPOSE, 0);
        self.disp_fn(&dsp, "defer", DS_DEFER, 1);
        self.disp_fn(&dsp, "adopt", DS_ADOPT, 2);
        self.disp_fn(&dsp, "move", DS_MOVE, 0);
        self.disp_getter(&dsp, "disposed", DS_DISPOSED);
        let sd = self.ks("\u{1}Symbol.dispose"); self.define_own(&dsp, sd, V::Nat(Nat::Disp(DS_DISPOSE)), true);

        let (adc, adp) = self.disp_ctor(ADS_NEW, "AsyncDisposableStack", obj, ASYNC_PROTO, 0, true);
        self.disp_fn(&adp, "use", ADS_USE, 1);
        self.disp_fn(&adp, "disposeAsync", ADS_DISPOSE, 0);
        self.disp_fn(&adp, "defer", ADS_DEFER, 1);
        self.disp_fn(&adp, "adopt", ADS_ADOPT, 2);
        self.disp_fn(&adp, "move", ADS_MOVE, 0);
        self.disp_getter(&adp, "disposed", ADS_DISPOSED);
        let sad = self.ks("\u{1}Symbol.asyncDispose"); self.define_own(&adp, sad, V::Nat(Nat::Disp(ADS_DISPOSE)), true);

        let errp = self.pr.errs[0].clone();
        let (suc, sup) = self.disp_ctor(SUPP_NEW, "SuppressedError", errp, SUPP_PROTO, 3, false);
        { let kn = self.ks("name"); self.define_own(&sup, kn, V::S("SuppressedError".into()), true); }
        { let km = self.kk.message; self.define_own(&sup, km, V::S("".into()), true); }

        // Error.isError: Error уже есть в списке глобалов (setup кладёт его туда до setup_typed)
        let ec = g.iter().find(|(k, _)| k.as_str() == "Error").map(|(_, v)| v.clone());
        if let Some(ec) = ec { self.disp_fn(&ec, "isError", ERR_IS_ERROR, 1); }

        g.push(("DisposableStack".into(), dsc));
        g.push(("AsyncDisposableStack".into(), adc));
        g.push(("SuppressedError".into(), suc));
    }

    // конструктор и его прототип; прототип кладётся на глобальный объект под скрытым ключом (для move и подстановки)
    fn disp_ctor(&mut self, code: u8, name: &str, parent: V, key: &str, len: u32, tag: bool) -> (V, V) {
        let proto = new_o(&parent, Kind::Plain);
        let c = new_o(&self.pr.function, Kind::Fn(Nat::Disp(code)));
        self.nat_len.insert(Nat::Disp(code), len);
        let (kp, kc) = (self.kk.prototype, self.kk.constructor);
        self.define_own(&c, kp, proto.clone(), true);
        self.define_own(&proto, kc, c.clone(), true);
        if let V::O(m) = &c { let mut mb = m.borrow_mut(); mb.set_flag(kp, RO_BIT, true); mb.set_flag(kp, NC_BIT, true); }
        if tag {
            let tt = self.ks("\u{1}Symbol.toStringTag");
            self.define_own(&proto, tt, V::S(name.into()), true);
            if let V::O(m) = &proto { m.borrow_mut().set_flag(tt, RO_BIT, true); }
        }
        let gk = self.ks(key); let gl = self.global.clone();
        self.define_own(&gl, gk, proto.clone(), true);
        (c, proto)
    }

    fn disp_fn(&mut self, o: &V, name: &str, code: u8, len: u32) {
        let n = Nat::Disp(code); let k = self.ks(name);
        self.nat_names.entry(n).or_insert(k);
        self.nat_len.insert(n, len);
        self.define_own(o, k, V::Nat(n), true);
    }

    fn disp_getter(&mut self, o: &V, name: &str, code: u8) {
        let n = Nat::Disp(code);
        let nm = self.ks(&format!("get {}", name));
        self.nat_names.entry(n).or_insert(nm);
        self.nat_len.insert(n, 0);
        let k = self.ks(name);
        self.define_own(o, k, V::Acc(Rc::new((V::Nat(n), V::U))), true);
    }

    // слот стека у this (брэнд-проверка: собственный скрытый ключ с массивом)
    fn ds_slot(&mut self, this: &V, key: &str) -> Option<Rc<RefCell<Vec<V>>>> {
        let V::O(m) = this else { return None };
        let k = self.ks(key);
        let mb = m.borrow();
        let r = match mb.props.at(k) { Some((_, V::A(a))) => Some(a.clone()), _ => None };
        r
    }

    fn disp_proto_of(&mut self, key: &str) -> V {
        let gl = self.global.clone(); let k = self.ks(key);
        self.get_prop(&gl, k)
    }

    // запись ресурса по правилам AddDisposableResource
    fn ds_add(&mut self, st: &Rc<RefCell<Vec<V>>>, v: V, is_async: bool) {
        if matches!(v, V::U | V::N) {
            if is_async { ds_push(st, V::U, V::U, 0, false); }
            return;
        }
        if !matches!(v, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) {
            self.throw_err(1, "Resource is not an object");
            return;
        }
        let mut fb = false;
        let mut m;
        if is_async {
            let k = self.ks("\u{1}Symbol.asyncDispose"); m = self.get_prop(&v, k);
            if self.exc.is_some() { return; }
            if matches!(m, V::U | V::N) {
                let k2 = self.ks("\u{1}Symbol.dispose"); m = self.get_prop(&v, k2);
                if self.exc.is_some() { return; }
                fb = true;
            }
        } else {
            let k = self.ks("\u{1}Symbol.dispose"); m = self.get_prop(&v, k);
            if self.exc.is_some() { return; }
        }
        if !callable(&m) { self.throw_err(1, "Resource is not disposable"); return; }
        ds_push(st, m, v, 0, fb);
    }

    // SuppressedError(error, suppressed) для объединения ошибок при dispose
    fn disp_suppressed(&mut self, error: V, suppressed: V) -> V {
        let p = self.disp_proto_of(SUPP_PROTO);
        let o = new_o(&p, Kind::Err);
        let ke = self.ks("error"); self.define_own(&o, ke, error, true);
        let ks = self.ks("suppressed"); self.define_own(&o, ks, suppressed, true);
        o
    }

    fn disp_fold(&mut self, prev: Option<V>, e: V) -> V {
        match prev { None => e, Some(p) => self.disp_suppressed(e, p) }
    }

    // шаг асинхронного dispose: вызвать следующий метод (с конца), дождаться результата, продолжить
    fn ads_step(&mut self, ctl: &V, p: &V) {
        let V::A(cv) = ctl else { return };
        loop {
            let list = match cv.borrow().first() { Some(V::A(l)) => l.clone(), _ => break };
            let next = list.borrow_mut().pop();
            let Some(r) = next else { break };
            let Some((m, v, mode, fb)) = ds_rec(&r) else { continue };
            let res: Option<V> = if matches!(m, V::U) { Some(V::U) } else {
                let (tv, ca) = ds_call_shape(&v, mode);
                self.call_fn(&m, tv, ca)
            };
            match res {
                None => { let e = self.exc.take().unwrap_or(V::U); self.ads_fail(ctl, e); }
                Some(x) => {
                    let val = if fb { V::U } else { x };
                    let w = self.to_promise(val);
                    let ok = self.natd(Nat::Disp(ADS_OK), vec![ctl.clone(), p.clone()]);
                    let bad = self.natd(Nat::Disp(ADS_ERR), vec![ctl.clone(), p.clone()]);
                    self.then_p(&w, ok, bad, V::U);
                    return;
                }
            }
        }
        let (has, e) = { let b = cv.borrow(); (matches!(b[2], V::B(true)), b[1].clone()) };
        if has { self.settle(p, false, e); } else { self.resolve_p(p, V::U); }
    }

    // ошибка шага: объединяем с уже накопленной (как SuppressedError в DisposeResources)
    fn ads_fail(&mut self, ctl: &V, e: V) {
        let V::A(cv) = ctl else { return };
        let prev = { let b = cv.borrow(); if matches!(b[2], V::B(true)) { Some(b[1].clone()) } else { None } };
        let ne = match prev { Some(pv) => self.disp_suppressed(e, pv), None => e };
        let mut b = cv.borrow_mut();
        b[1] = ne;
        b[2] = V::B(true);
    }

    pub(super) fn disp_native(&mut self, c: u8, this: V, args: &[V], nt: bool) -> V {
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        match c {
            DS_NEW | ADS_NEW => {
                if !nt { return self.throw_err(1, "Constructor requires 'new'"); }
                let o = if let V::O(_) = this { this } else { let p = self.disp_proto_of(if c == ADS_NEW { ASYNC_PROTO } else { SYNC_PROTO }); new_o(&p, Kind::Plain) };
                let k = self.ks(slot_for(c));
                self.define_own(&o, k, arr(vec![V::B(false)]), true);
                o
            }
            DS_DISPOSED | ADS_DISPOSED => {
                let Some(st) = self.ds_slot(&this, slot_for(c)) else { return self.throw_err(1, "disposed getter called on incompatible receiver") };
                V::B(ds_is_disposed(&st))
            }
            DS_USE | ADS_USE => {
                let Some(st) = self.ds_slot(&this, slot_for(c)) else { return self.throw_err(1, "use called on incompatible receiver") };
                if ds_is_disposed(&st) { return self.throw_err(4, "Stack is already disposed"); }
                let v = a(0);
                self.ds_add(&st, v.clone(), c == ADS_USE);
                if self.exc.is_some() { return V::U; }
                v
            }
            DS_DISPOSE => {
                let Some(st) = self.ds_slot(&this, SYNC_SLOT) else { return self.throw_err(1, "dispose called on incompatible receiver") };
                if ds_is_disposed(&st) { return V::U; }
                let recs = ds_take(&st);
                let mut err: Option<V> = None;
                for r in recs.into_iter().rev() {
                    let Some((m, v, mode, _)) = ds_rec(&r) else { continue };
                    if matches!(m, V::U) { continue; }
                    let (tv, ca) = ds_call_shape(&v, mode);
                    if self.call_fn(&m, tv, ca).is_none() {
                        let e = self.exc.take().unwrap_or(V::U);
                        err = Some(self.disp_fold(err, e));
                    }
                }
                if let Some(e) = err { self.exc = Some(e); }
                V::U
            }
            DS_DEFER | ADS_DEFER => {
                let Some(st) = self.ds_slot(&this, slot_for(c)) else { return self.throw_err(1, "defer called on incompatible receiver") };
                if ds_is_disposed(&st) { return self.throw_err(4, "Stack is already disposed"); }
                let f = a(0);
                if !callable(&f) { return self.throw_err(1, "defer requires a callable"); }
                ds_push(&st, f, V::U, 1, false);
                V::U
            }
            DS_ADOPT | ADS_ADOPT => {
                let Some(st) = self.ds_slot(&this, slot_for(c)) else { return self.throw_err(1, "adopt called on incompatible receiver") };
                if ds_is_disposed(&st) { return self.throw_err(4, "Stack is already disposed"); }
                let v = a(0);
                let f = a(1);
                if !callable(&f) { return self.throw_err(1, "adopt requires a callable"); }
                ds_push(&st, f, v.clone(), 2, false);
                v
            }
            DS_MOVE | ADS_MOVE => {
                let Some(st) = self.ds_slot(&this, slot_for(c)) else { return self.throw_err(1, "move called on incompatible receiver") };
                if ds_is_disposed(&st) { return self.throw_err(4, "Stack is already disposed"); }
                let recs = ds_take(&st);
                let p = self.disp_proto_of(if c == ADS_MOVE { ASYNC_PROTO } else { SYNC_PROTO });
                let o = new_o(&p, Kind::Plain);
                let mut items = vec![V::B(false)];
                items.extend(recs);
                let k = self.ks(slot_for(c));
                self.define_own(&o, k, arr(items), true);
                o
            }
            ADS_DISPOSE => {
                let p = self.new_promise();
                let Some(st) = self.ds_slot(&this, ASYNC_SLOT) else {
                    let e = self.make_err(1, "disposeAsync called on incompatible receiver");
                    self.settle(&p, false, e);
                    return p;
                };
                if ds_is_disposed(&st) { self.resolve_p(&p, V::U); return p; }
                let recs = ds_take(&st);
                let ctl = arr(vec![arr(recs), V::U, V::B(false)]);
                self.ads_step(&ctl, &p);
                p
            }
            ADS_OK | ADS_ERR => {
                let d: Vec<V> = self.cur_data.as_ref().map(|x| x.to_vec()).unwrap_or_default();
                if d.len() < 2 { return V::U; }
                if c == ADS_ERR { self.ads_fail(&d[0], a(0)); }
                self.ads_step(&d[0], &d[1]);
                V::U
            }
            SUPP_NEW => {
                let o = if nt && matches!(this, V::O(_)) { this } else { let p = self.disp_proto_of(SUPP_PROTO); new_o(&p, Kind::Err) };
                if let V::O(m) = &o { m.borrow_mut().kind = Kind::Err; }
                if !matches!(a(2), V::U) {
                    let Some(s) = self.to_str_t(&a(2)) else { return V::U };
                    let km = self.kk.message; self.define_own(&o, km, V::S(s), true);
                }
                let ke = self.ks("error"); self.define_own(&o, ke, a(0), true);
                let ks = self.ks("suppressed"); self.define_own(&o, ks, a(1), true);
                o
            }
            ERR_IS_ERROR => V::B(match a(0) { V::O(m) => matches!(m.borrow().kind, Kind::Err), _ => false }),
            _ => V::U,
        }
    }
}
