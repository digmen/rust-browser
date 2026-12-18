// Исполнение: вызов функций, ленивый перевод тел и главный цикл интерпретатора.
use super::*;

impl VM {
    // перевести тело отложенной функции (первый вызов): текст разбирается заново, переводится в своих областях имён
    #[cold]
    pub(super) fn compile_lazy(&mut self, fid: u32) {
        let Some(info) = self.host.lazy.remove(&fid) else { return };
        let Some(mut cp) = self.host.comp.take() else { return };
        let text = &info.src[info.start as usize..info.end as usize];
        let head = if info.arrow { "(" } else if text.starts_with('(') {
            match (info.async_, info.gen_) { (false, false) => "(function", (false, true) => "(function*", (true, false) => "(async function", (true, true) => "(async function*" }
        } else { "(" };
        let w: Rc<str> = format!("{}{})", head, text).into();
        let thr = self.host.lazy_thr;
        // области имён вокруг функции: от ближайшей к самой внешней
        let mut chain_old: Vec<Rc<Scope>> = Vec::new(); let mut sc0 = Some(info.scope.clone());
        while let Some(x) = sc0 { sc0 = x.parent.clone(); chain_old.push(x); }
        let mut nfid_hit: Option<u32> = None;
        if info.ukey != 0 && !cc_check() {
            if let Some(u) = cc_load(info.ukey, &w) {
                let lc = LinkCtx { src: w.clone(), slice: false, old: chain_old.clone() };
                nfid_hit = link(self, &mut cp, &u, &lc).map(|r| r.0);
            }
        }
        let nfid = if let Some(n) = nfid_hit { n } else {
            let tree = parse_tree_opt(&w, thr, true);
            let mut node: Option<&Value> = tree.as_ref().and_then(|t| t["body"].get(0)).map(|s| &s["expression"]);
            while let Some(n) = node { if ty(n) == "ParenthesizedExpression" { node = Some(&n["expression"]) } else { break } }
            let Some(node) = node.filter(|n| is_fn(ty(n))) else { self.host.comp = Some(cp); return };
            // вложенные отложенные функции берут срезы того же текста w, он живёт, пока живы они
            cp.cur_src = Some(w.clone()); cp.cur_shift = 0; cp.slice = false;
            // стек областей имён: от самой внешней к ближайшей
            let saved = std::mem::take(&mut cp.fs);
            for x in chain_old.iter().cloned().rev() {
                cp.fs.push(FnC { strict: x.strict, arrow: x.arrow, sc: x, nslots: 0, nparams: 0, code: Vec::new(), labels: Vec::new(), loops: Vec::new(), tries: Vec::new(), pending: Vec::new(), args_slot: u32::MAX, rest: false, kind: 0 });
            }
            if info.strict { if let Some(f) = cp.fs.last_mut() { f.strict = true; } }
            for i in cp.strs.len()..self.keys.len() { let s = self.keys[i].clone(); cp.str_id.insert(s.clone(), i as u32); cp.strs.push(s); }
            let f0 = cp.fns.len();
            let uk = info.ukey;
            cp.ukey = uk;
            let sv = cp.cc_enter();
            let nfid = cp.func(node, false);
            cp.cc_leave(sv);
            cp.ukey = 0;
            cp.fs = saved; cp.cur_src = None;
            let mut stat = std::mem::take(&mut self.host.stat);
            let (want, check) = (uk != 0 && cc_store_on(), uk != 0 && cc_check());
            let mut nfid = nfid;
            if (want || check) && f0 == 0 {
                sync_tables(self, &mut cp);
                let b = build(&mut cp, f0, false, false, &mut stat);
                let unit = capture(&cp, &b, &CapCtx { old: chain_old.clone(), fbase: cp.fn_base as u32, root: nfid }, &[]);
                match unit {
                    Some(u) => {
                        if want { cc_store(uk, &u, &w); }
                        if check {
                            cp.fns = Vec::new(); cp.class_src.clear(); cp.lazies.clear();
                            let lc = LinkCtx { src: w.clone(), slice: false, old: chain_old.clone() };
                            nfid = link(self, &mut cp, &u, &lc).expect("кэш кода: запись отложенной функции не подключилась").0;
                        } else { commit(self, &mut cp, b); }
                    }
                    None => { for (_, l) in cp.lazies.iter_mut() { l.ukey = 0; } commit(self, &mut cp, b); }
                }
            } else {
                if uk != 0 { for (_, l) in cp.lazies.iter_mut() { l.ukey = 0; } }
                install(self, &mut cp, f0, false, false, &mut stat);
            }
            self.host.stat = stat;
            nfid
        };
        let nf = &self.fns[nfid as usize];
        let (seg, start, nslots, nparams, leaf, args_slot, sloppy, rest, kind) = (nf.seg, nf.start, nf.nslots, nf.nparams, nf.leaf, nf.args_slot, nf.sloppy, nf.rest, nf.kind); let (strict, flen, arrow, early) = (nf.strict, nf.flen, nf.arrow, nf.early);
        let labels = nf.labels.clone();
        let old = &mut self.fns[fid as usize];
        *old = Box::new(FnRt { arrow, seg, start, nslots, nparams, labels, leaf, args_slot, sloppy, strict, flen, rest, name: old.name, kind: kind | (old.kind & 4), early, lazy: false });
        self.host.comp = Some(cp);
    }
    // быстрая проверка перед вызовом: закрытие и встроенная функция идут сразу, остальное — в call_bad
    #[inline(always)]
    pub(super) fn nf(f: &V) -> bool { !matches!(f, V::C(_) | V::Nat(_)) }
    // вызываемое не функция: TypeError с именем из места вызова («x.foo is not a function» / «X is not a constructor»), как в Chrome.
    // b — операнд команды: бит 0 распыление, бит 1 «имя без объекта», остальное — номер строки имени плюс 1 (0 — имени нет, остаётся прежнее сообщение)
    #[cold]
    pub(super) fn call_bad(&mut self, f: &V, n: usize, b: u32, new: bool) -> bool {
        if self.dbg_on || b >> 2 == 0 { return false; }
        if let V::O(o) = f { if matches!(o.borrow().kind, Kind::Fn(_) | Kind::Bound(_) | Kind::NatD(..) | Kind::Proxy(_)) { return false; } }
        let nm = self.keys[(b >> 2) as usize - 1].to_string();
        let nm = if b & 2 != 0 { format!("(intermediate value).{}", nm) } else { nm };
        if self.miss.is_some() && matches!(f, V::U) { if let Some(i) = nm.rfind('.') { let t = nm[i..].to_string(); self.miss_add(t); } }
        let base = self.st.len() - n; self.st.truncate(base);
        let m = format!("{} is not a {}", nm, if new { "constructor" } else { "function" });
        self.throw_err(1, &m); true
    }
    // JSVM_MISS=1: счётчик промахов
    #[cold]
    pub(super) fn miss_hit(&mut self, k: u32) { let s = self.keys[k as usize].to_string(); self.miss_add(s); }
    pub(super) fn miss_add(&mut self, s: String) { if let Some(m) = self.miss.as_mut() { *m.entry(s).or_insert(0) += 1; } }
    // в отчёт страницы (--report): поле MISS с теми же числами
    pub(super) fn miss_attach(&mut self, rep: &V) {
        let Some(m) = self.miss.as_ref() else { return }; if !matches!(rep, V::O(_)) { return; }
        let items: Vec<(String, u64)> = m.iter().map(|(k, n)| (k.clone(), *n)).collect();
        let o = new_o(&self.pr.object, Kind::Plain);
        for (k, n) in items { let kk = self.ks(&k); self.set_prop(&o, kk, V::F(n as f64)); }
        let km = self.ks("MISS"); self.set_prop(rep, km, o);
    }
    // строка «MISS {"имя": число}» (по убыванию числа); None, если счётчик выключен или пуст
    pub(super) fn miss_line(&self) -> Option<String> {
        let m = self.miss.as_ref()?; if m.is_empty() { return None; }
        let mut v: Vec<(&String, &u64)> = m.iter().collect(); v.sort_by(|x, y| y.1.cmp(x.1).then(x.0.cmp(y.0)));
        let esc = |s: &str| { let mut o = String::new(); for c in s.chars() { match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), c if (c as u32) < 32 => o.push_str(&format!("\\u{:04x}", c as u32)), c => o.push(c) } } o };
        Some(format!("MISS {{{}}}", v.iter().map(|(k, n)| format!("\"{}\": {}", esc(k), n)).collect::<Vec<_>>().join(", ")))
    }
    pub(super) fn invoke(&mut self, f: V, this: V, n: usize) -> V {
        let base = self.st.len() - n;
        let nt = std::mem::replace(&mut self.new_target, false);
        match f {
            V::C(clo) => {
                if unsafe { (**self.fns.as_ptr().add(clo.fid as usize)).lazy } { self.compile_lazy(clo.fid); }
                let fr: &FnRt = unsafe { &**self.fns.as_ptr().add(clo.fid as usize) };
                let np = fr.nparams as usize; let ns = fr.nslots as usize; let asl = fr.args_slot;
                let this = if fr.sloppy { match this { V::U | V::N => self.global.clone(), V::F(_) | V::S(_) | V::B(_) | V::Big(_) => { let p = self.proto_of(&this); new_o(&p, Kind::Prim(Box::new(this))) } t => t } } else { this };
                if nt { self.cur_nt = match std::mem::replace(&mut self.nt_next, V::U) { V::U => V::C(clo.clone()), v => v }; } else if !matches!(self.cur_nt, V::U) { self.cur_nt = V::U; }
                if fr.kind & 3 != 0 {
                    if self.gen_bypass { self.gen_bypass = false; }
                    else { let args: Vec<V> = self.st.drain(base..).collect(); return self.gen_make(clo.clone(), this, args, fr.kind & 3); }
                }
                if self.st.len() + ns + 65536 > self.st.capacity() { self.st.truncate(base); return self.throw_err(2, "Maximum call stack size exceeded"); }
                let argsv = if asl != u32::MAX { Some(arr(self.st[base..].to_vec())) } else { None };
                let restv = if fr.rest { Some(arr(if n > np { self.st[base + np..].to_vec() } else { Vec::new() })) } else { None };
                if fr.leaf {
                    // функция без вложенных функций: её ячейки живут прямо на общем стеке, без выделения памяти
                    if n > np { self.st.truncate(base + np) }
                    // место на стеке проверено выше (len + ns + 65536 <= capacity): дописываем V::U без клонирования и проверок роста
                    let len = self.st.len();
                    if base + ns > len { unsafe { let p = self.st.as_mut_ptr(); for i in len..base + ns { p.add(i).write(V::U); } self.st.set_len(base + ns); } }
                    else { self.st.truncate(base + ns); }
                    if let Some(av) = argsv { self.st[base + asl as usize] = av; }
                    if let Some(rv) = restv { self.st[base + np] = rv; }
                    let slots = unsafe { self.st.as_mut_ptr().add(base) };
                    let r = self.run(clo.fid, slots, Some(&clo.env), &this, None);
                    self.st.truncate(base);
                    return r;
                }
                let mut s: Vec<V> = self.pool.pop().unwrap_or_default();
                if n <= np { s.extend(self.st.drain(base..)); } else { s.extend(self.st.drain(base..).take(np)); self.st.truncate(base); }
                s.resize(ns, V::U);
                if let Some(av) = argsv { s[asl as usize] = av; }
                if let Some(rv) = restv { s[np] = rv; }
                let frame = Rc::new(Frame { s: UnsafeCell::new(s), up: Some(clo.env.clone()), this });
                let slots = unsafe { (*frame.s.get()).as_mut_ptr() };
                let r = self.run(clo.fid, slots, frame.up.as_ref(), &frame.this, Some(&frame));
                if self.st.len() > base { self.st.truncate(base) }
                match Rc::try_unwrap(frame) {
                    Ok(x) => { let mut v = x.s.into_inner(); v.clear(); if self.pool.len() < 256 { self.pool.push(v) } }
                    Err(fr) => { if let Some(v) = break_frame_cycle(fr) { if self.pool.len() < 256 { self.pool.push(v) } } }
                }
                r
            }
            V::Nat(nat) => { let args: Vec<V> = self.st.drain(base..).collect(); self.native(nat, this, &args, nt) }
            V::O(ref o) if nt && matches!(o.borrow().kind, Kind::NatD(..)) => { self.st.truncate(base); self.throw_err(1, "function is not a constructor") }
            V::O(ref o) => {
                let k = match &o.borrow().kind { Kind::Fn(n) => Some(Ok(*n)), Kind::Bound(b) => Some(Err(b.clone())), Kind::NatD(b) => { self.cur_data = Some(b.1.clone()); Some(Ok(b.0)) } _ => None };
                match k {
                    Some(Ok(nat)) => { let args: Vec<V> = self.st.drain(base..).collect(); self.native(nat, this, &args, nt) }
                    Some(Err(b)) => {
                        let extra: Vec<V> = b.2.clone(); let cnt = extra.len();
                        self.st.splice(base..base, extra);
                        let th = if nt { this } else { b.1.clone() };
                        self.new_target = nt;
                        self.invoke(b.0.clone(), th, n + cnt)
                    }
                    None if matches!(o.borrow().kind, Kind::Proxy(_)) => { let m = o.clone(); let args: Vec<V> = self.st.drain(base..).collect(); if nt { let ntv = match std::mem::replace(&mut self.nt_next, V::U) { V::U => f.clone(), v => v }; self.px_construct(&m, args, ntv) } else { self.px_call(&m, this, args) } }
                    None => { self.st.truncate(base); let mut m = String::from("object is not a function"); if self.dbg_on { let pk = self.dbg_key; m += &self.dbg_ctx(pk); let kd = { let ob = o.borrow(); ob.props.iter().take(6).map(|(k, _)| self.keys[*k as usize].to_string()).collect::<Vec<_>>().join(",") }; m += &format!(" ключи объекта: {}", kd); } self.throw_err(1, &m) }
                }
            }
            _ => { self.st.truncate(base); let mut m = format!("{} is not a function", to_s(&f));
                if self.dbg_on { let names: Vec<String> = self.dbg_fn.iter().rev().take(8).map(|&i| { let n = self.fns[i as usize].name; format!("{}#{}", if (n as usize) < self.keys.len() { &*self.keys[n as usize] } else { "?" }, i) }).collect();
                    m = format!("{} [свойство {:?}; стек {}]", m, &*self.keys[self.dbg_key as usize], names.join(" < ")); }
                self.throw_err(1, &m) }
        }
    }
    #[inline(always)]
    pub(super) fn up(env: Option<&Rc<Frame>>, a: u32) -> (*mut V, ) {
        let mut p = unsafe { env.unwrap_unchecked() }; for _ in 1..(a >> 16) { p = p.up.as_ref().unwrap(); }
        (unsafe { (*p.s.get()).as_mut_ptr().add((a & 0xffff) as usize) },)
    }

    pub(super) fn run(&mut self, fid: u32, slots: *mut V, env: Option<&Rc<Frame>>, this: &V, me: Option<&Rc<Frame>>) -> V {
        // глубокая рекурсия: как в Chrome — RangeError вместо падения всего процесса
        // предел по числу вложенных вызовов (как в Chrome, около 10 тысяч): без него до границы Rust-стека рекурсия съедала ~1 ГБ
        if self.depth >= MAX_DEPTH { return self.throw_err(2, "Maximum call stack size exceeded"); }
        self.depth += 1; let r = self.run_chk(fid, slots, env, this, me); self.depth -= 1; r
    }
    #[inline(always)]
    pub(super) fn run_chk(&mut self, fid: u32, slots: *mut V, env: Option<&Rc<Frame>>, this: &V, me: Option<&Rc<Frame>>) -> V {
        let probe = 0u8; if (&probe as *const u8 as usize) < self.stk_lo {
            if self.dbg_on { let names: Vec<String> = self.dbg_fn.iter().rev().take(40).map(|&i| { let n = self.fns[i as usize].name; format!("{}#{}", if (n as usize) < self.keys.len() { &*self.keys[n as usize] } else { "?" }, i) }).collect(); eprintln!("переполнение стека, глубина {}: {}", self.dbg_fn.len(), names.join(" < ")); }
            return self.throw_err(2, "Maximum call stack size exceeded"); }
        if self.dbg_on { self.dbg_fn.push(fid); let r = self.run_in(fid, slots, env, this, me); self.dbg_fn.pop(); return r; }
        self.run_in(fid, slots, env, this, me)
    }
    pub(super) fn run_in(&mut self, fid: u32, slots: *mut V, env: Option<&Rc<Frame>>, this: &V, me: Option<&Rc<Frame>>) -> V {
        let f: &FnRt = unsafe { &**self.fns.as_ptr().add(fid as usize) }; let code: &Code = unsafe { &*(&*self.segs[f.seg as usize] as *const Code) }; let ins = &code.ins[..];
        let mut c = Cur { pos: f.start, sp: 0, st: [std::mem::MaybeUninit::uninit(); 64] };
        let tok = self.tok; self.tok += 1;
        let mut handlers: Vec<(u32, usize)> = Vec::new();
        // родительский конструктор вернул свой объект: дальше this — он (так делает Polymer для <template>)
        let mut this_r: Option<V> = None;
        if self.st.len() + 65536 > self.st.capacity() { return self.throw_err(2, "Maximum call stack size exceeded"); }
        // вершина стека держится в регистре; длина в self.st сверяется перед вызовами
        let mut top: *mut V = unsafe { self.st.as_mut_ptr().add(self.st.len()) };
        macro_rules! sync { () => { unsafe { self.st.set_len(top.offset_from(self.st.as_ptr()) as usize) } } }
        macro_rules! reload { () => { top = unsafe { self.st.as_mut_ptr().add(self.st.len()) } } }
        macro_rules! push { ($v:expr) => {{ let v = $v; unsafe { top.write(v); top = top.add(1); } }} }
        macro_rules! pop { () => { unsafe { top = top.sub(1); top.read() } } }
        macro_rules! last { () => { unsafe { &mut *top.sub(1) } } }
        macro_rules! throw { ($v:expr) => {{ let mut v = $v;
            if !self.open_iters.is_empty() { let hl = handlers.len(); let gr = matches!(v, V::Sym(x) if x == GEN_RET_MARK); sync!(); let r = self.close_frame(tok, if hl > 0 { Some(hl - 1) } else { None }, gr); reload!(); if gr { if let Some(e) = r { v = e; self.gen_ret = None; } } }
            match handlers.pop() {
            Some((l, sl)) => { sync!(); self.st.truncate(sl); reload!(); push!(v); c.pos = f.labels[l as usize]; c.sp = 0; continue; }
            None => { sync!(); self.exc = Some(v); return V::U; } } }} }
        macro_rules! check { () => { if self.exc.is_some() { let v = self.exc.take().unwrap(); throw!(v) } } }
        // после записи свойства: отказ (только чтение и т.п.) в строгом коде — TypeError, в нестрогом молчим
        macro_rules! check_set { () => {{ if self.ro_fail.is_some() { let m = self.ro_fail.take().unwrap(); if f.strict { self.throw_err(1, &m); } } check!() }} }
        macro_rules! jump { ($l:expr) => {{ c.pos = unsafe { *f.labels.get_unchecked($l as usize) }; c.sp = 0; }} }
        macro_rules! bin { ($op:expr, $x:expr, $y:expr) => {{ let (op, x, y): (u32, &V, &V) = ($op, $x, $y);
            if let (V::F(_), V::F(_)) = (x, y) { binop(op, x, y) }
            else if op != 39 && op != 40 && !matches!(x, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Sym(_) | V::Big(_)) && !matches!(y, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Sym(_) | V::Big(_)) && !(op == 0 && cat_over(x, y)) { binop_slow(op, x, y) }
            else { sync!(); let r = self.bin_slow(op, x, y); check!(); r } }} }
        loop {
            let t = code.next(&mut c);
            let Ins { op, a, b } = unsafe { *ins.get_unchecked(t as usize) };
            match op {
                Op::Int => push!(V::F(a as f64)),
                Op::Load => { let v = unsafe { (*slots.add(a as usize)).clone() }; push!(v) }
                Op::Store => { let v = pop!(); unsafe { set_v(&mut *slots.add(a as usize), v) } }
                Op::Tee => { let v = last!().clone(); unsafe { set_v(&mut *slots.add(a as usize), v) } }
                Op::LoadUp => { let (p,) = Self::up(env, a); let v = unsafe { (*p).clone() }; push!(v) }
                Op::StoreUp => { let v = pop!(); let (p,) = Self::up(env, a); unsafe { set_v(&mut *p, v) } }
                Op::TeeUp => { let v = last!().clone(); let (p,) = Self::up(env, a); unsafe { set_v(&mut *p, v) } }
                Op::LL => { let (x, y) = unsafe { ((*slots.add((a >> 16) as usize)).clone(), (*slots.add((a & 0xffff) as usize)).clone()) }; push!(x); push!(y) }
                Op::LBin => { let x = last!(); if a & 0xff == 0 && matches!(x, V::S(_)) && self.str_append(code, &c, x, unsafe { &*slots.add((a >> 8) as usize) }, slots, env) { continue; } let r = bin!(a & 0xff, &*x, unsafe { &*slots.add((a >> 8) as usize) }); set_v(x, r) }
                Op::IBin => { let x = last!(); let yv = V::F((a >> 8) as f64); let r = bin!(a & 0xff, &*x, &yv); set_v(x, r) }
                Op::BinJF => { let b = pop!(); let x = pop!(); let r = bin!(a & 0xff, &x, &b); let t = truthy(&r); drop_v(r); drop_v(x); drop_v(b); if !t { jump!(a >> 8) } }
                Op::IncL => { let x = unsafe { &mut *slots.add(a as usize) }; let r = if let V::Big(b) = x { V::Big(Rc::new(&**b + 1)) } else { V::F(to_n(x) + 1.0) }; set_v(x, r) }
                Op::DecL => { let x = unsafe { &mut *slots.add(a as usize) }; let r = if let V::Big(b) = x { V::Big(Rc::new(&**b - 1)) } else { V::F(to_n(x) - 1.0) }; set_v(x, r) }
                Op::LBinJF => { let x = pop!(); let r = bin!(b & 0xff, &x, unsafe { &*slots.add((b >> 8) as usize) }); let t = truthy(&r); drop_v(r); drop_v(x); if !t { jump!(a) } }
                Op::IBinJF => { let x = pop!(); let yv = V::F((b >> 8) as f64); let r = bin!(b & 0xff, &x, &yv); let t = truthy(&r); drop_v(r); drop_v(x); if !t { jump!(a) } }
                Op::SetElemP => { let v = pop!(); let k = pop!(); let o = pop!(); sync!(); self.set_elem_fast(&o, &k, v); drop_v(k); check_set!() }
                Op::LLSetElemP => { let o = pop!(); let (k, v) = unsafe { (&*slots.add(a as usize), &*slots.add(b as usize)) }; let v = v.clone(); sync!(); self.set_elem_fast(&o, k, v); check_set!() }
                Op::SetPropP => { let v = pop!(); let o = pop!(); sync!(); self.set_prop(&o, a, v); check_set!() }
                Op::LLGetElem => { let (o, k) = unsafe { (&*slots.add(a as usize), &*slots.add(b as usize)) }; sync!(); let v = self.get_elem_fast(o, k); check!(); push!(v) }
                Op::UGetProp => {
                    let (p,) = Self::up(env, a); let o = unsafe { &*p };
                    if let V::O(m) = o { if let Ok(mb) = unsafe { m.try_borrow_unguarded() } { if let Some((_, v)) = mb.props.at(b) { if !matches!(v, V::Acc(_) | V::U) { let r = v.clone(); push!(r); continue; } } } }
                    // общий путь как у GetProp: объект копируем, потому что геттер может изменить ячейку
                    let o = o.clone(); sync!(); let v = self.get_prop(&o, b); check!(); if matches!(v, V::U) { self.priv_brand(&o, b); check!(); } push!(v)
                }
                Op::LGetProp => { let o = unsafe { &*slots.add(a as usize) };
                    // быстрый путь: собственное свойство-данные обычного объекта
                    if let V::O(m) = o { if let Ok(mb) = unsafe { m.try_borrow_unguarded() } { if let Some((_, v)) = mb.props.at(b) { if !matches!(v, V::Acc(_) | V::U) { let r = v.clone(); push!(r); continue; } } } }
                    sync!(); let v = self.get_prop(o, b); check!(); if matches!(v, V::U) { let o = o.clone(); self.priv_brand(&o, b); check!(); } push!(v) }
                Op::Bin => { let b = pop!(); let x = last!(); if a == 0 && matches!(x, V::S(_)) && self.str_append(code, &c, x, &b, slots, env) { drop_v(b); continue; } let r = bin!(a, &*x, &b); set_v(x, r); drop_v(b) }
                Op::Un => {
                    let x = pop!();
                    if a == 0 && matches!(x, V::Big(_)) { sync!(); self.throw_err(1, "Cannot convert a BigInt value to a number"); check!(); }
                    let xn = if (a == 0 || a == 1 || a == 37) && matches!(x, V::O(_) | V::A(_) | V::Sym(_)) { sync!(); let r = self.num(&x); check!(); V::F(r) } else { x };
                    let x = xn;
                    push!(match a {
                        1 if matches!(x, V::Big(_)) => if let V::Big(b) = &x { V::Big(Rc::new(-&**b)) } else { V::U }, 37 if matches!(x, V::Big(_)) => if let V::Big(b) = &x { V::Big(Rc::new(-&**b - 1)) } else { V::U },
                        35 => V::B(!truthy(&x)), 1 => V::F(-to_n(&x)), 0 => V::F(to_n(&x)), 37 => V::F(!i32_(&x) as f64), 38 => V::U,
                        36 => V::S(match &x { V::U | V::H => "undefined", V::B(_) => "boolean", V::F(_) => "number", V::S(_) => "string", V::Sym(_) => "symbol", V::Big(_) => "bigint", V::C(_) | V::Nat(_) => "function",
                            V::O(_) if callable(&x) => "function", _ => "object" }.into()),
                        _ => panic!("унарный {} не поддержан", OPS[a as usize]),
                    })
                }
                Op::ToNum => { let x = last!(); if matches!(x, V::Sym(_)) { sync!(); self.throw_err(1, "Cannot convert a Symbol value to a number"); check!() } if !matches!(x, V::F(_) | V::Big(_)) { *x = V::F(to_n(x)); } }
                Op::Inc => { let x = last!(); let r = if let V::Big(b) = x { V::Big(Rc::new(&**b + 1)) } else { V::F(to_n(x) + 1.0) }; set_v(x, r) }
                Op::Dec => { let x = last!(); let r = if let V::Big(b) = x { V::Big(Rc::new(&**b - 1)) } else { V::F(to_n(x) - 1.0) }; set_v(x, r) }
                Op::Undef => push!(if a == 1 { V::H } else { V::U }), Op::Null => push!(V::N),
                Op::True => push!(V::B(true)), Op::False => push!(V::B(false)),
                Op::Const => push!(self.consts[a as usize].clone()),
                Op::Jmp => jump!(a),
                Op::JF => { let v = pop!(); let t = truthy(&v); drop_v(v); if !t { jump!(a) } }
                Op::JT => { let v = pop!(); let t = truthy(&v); drop_v(v); if t { jump!(a) } }
                Op::JFK => { if !truthy(last!()) { jump!(a) } else { drop_v(pop!()) } }
                Op::JTK => { if truthy(last!()) { jump!(a) } else { drop_v(pop!()) } }
                Op::JNK => { if !matches!(last!(), V::U | V::N) { jump!(a) } else { drop_v(pop!()) } }
                Op::GetProp => {
                    { let x = last!(); let r = if let V::O(m) = &*x { match unsafe { m.try_borrow_unguarded() } { Ok(mb) => match mb.props.at(a) { Some((_, v)) if !matches!(v, V::Acc(_) | V::U) => Some(v.clone()), _ => None }, Err(_) => None } } else { None }; if let Some(r) = r { set_v(x, r); continue; } }
                    let o = pop!(); sync!(); let v = self.get_prop(&o, a); check!(); if matches!(v, V::U) { self.priv_brand(&o, a); check!(); } push!(v) }
                Op::SetProp => { let v = pop!(); let o = pop!(); sync!(); self.set_prop(&o, a, v.clone()); check_set!(); push!(v) }
                Op::GetElem => {
                    let k = pop!(); let o = pop!();
                    sync!(); let v = self.get_elem_fast(&o, &k); check!();
                    drop_v(k); push!(v)
                }
                Op::SetElem => {
                    let v = pop!(); let k = pop!(); let o = pop!();
                    sync!(); self.set_elem_fast(&o, &k, v.clone()); check_set!();
                    drop_v(k); push!(v)
                }
                Op::UpdProp => {
                    let o = pop!(); sync!(); let ov = self.get_prop(&o, a >> 2); check!(); let old = self.num(&ov); let new = old + if a & 2 != 0 { 1.0 } else { -1.0 };
                    self.set_prop(&o, a >> 2, V::F(new)); check_set!(); push!(V::F(if a & 1 != 0 { old } else { new }))
                }
                Op::UpdElem => {
                    let k = pop!(); let o = pop!(); sync!(); let ov = self.get_elem(&o, &k); check!(); let old = self.num(&ov); let new = old + if a & 2 != 0 { 1.0 } else { -1.0 };
                    self.set_elem(&o, &k, V::F(new)); check_set!(); push!(V::F(if a & 1 != 0 { old } else { new }))
                }
                Op::Dup => { let v = last!().clone(); push!(v) }
                Op::Dup2 => { let (x, y) = unsafe { ((*top.sub(2)).clone(), (*top.sub(1)).clone()) }; push!(x); push!(y) }
                Op::Pop => { drop_v(pop!()) }
                Op::ToKey => { let bs = unsafe { &*top.sub(2) }; if matches!(bs, V::U | V::N) { let m = format!("Cannot read properties of {}", if matches!(bs, V::U) { "undefined" } else { "null" }); sync!(); self.throw_err(1, &m); check!(); } let x = last!(); if matches!(x, V::C(_)) { let xv = x.clone(); sync!(); let s = self.to_str(&xv); check!(); *last!() = V::S(s.into()); } else if matches!(x, V::O(_) | V::A(_) | V::Re(_)) { let xv = x.clone(); sync!(); let pv = self.to_prim(&xv, true); check!(); let kv = if let V::Sym(_) = pv { pv } else { let s = self.to_str(&pv); check!(); V::S(s.into()) }; *last!() = kv; } }
                Op::PrivChk => { let o = last!().clone(); sync!(); if !self.own_has(&o, a) { self.throw_err(1, "Receiver must be an instance of the class that declares this private member"); check!(); } }
                Op::Nip => { let v = pop!(); drop_v(pop!()); push!(v) }
                // чтение привязки импорта модуля: ячейка хранит ссылку на ячейку экспортёра (живая привязка), до её инициализации — ReferenceError
                Op::ImpGet => {
                    let g = match last!() { V::Acc(acc) => match acc.0 { V::Nat(Nat::GSlot(s, i)) => Some((s, i)), _ => None }, _ => None };
                    if let Some((s, i)) = g {
                        let v = self.slot_get(s, i);
                        if matches!(&v, V::S(t) if &**t == TDZ_MARK) { let m = format!("Cannot access '{}' before initialization", self.keys[a as usize]); sync!(); self.throw_err(4, &m); check!(); }
                        else { set_v(last!(), v) }
                    }
                }
                Op::MethodGet => { let o = last!().clone(); sync!(); let v = self.get_prop(&o, a); check!(); if matches!(v, V::U) { self.priv_brand(&o, a); check!(); } push!(v) }
                Op::ProtoOf => { let h = pop!(); sync!(); let p = self.get_proto(&h); check!(); push!(p) }
                Op::SGetP => { let o = pop!(); let t = pop!(); sync!(); let v = self.super_get(&o, a, &t); check!(); push!(v) }
                Op::SGetE => { let o = pop!(); let k = pop!(); let t = pop!(); sync!(); let kid = self.prop_key(&k); check!(); let v = self.super_get(&o, kid, &t); check!(); push!(v) }
                Op::SSetP => { let v = pop!(); let o = pop!(); let t = pop!(); sync!(); self.super_put(&o, a, v.clone(), &t, f.strict); check!(); push!(v) }
                Op::SSetE => { let v = pop!(); let o = pop!(); let k = pop!(); let t = pop!(); sync!(); let kid = self.prop_key(&k); check!(); self.super_put(&o, kid, v.clone(), &t, f.strict); check!(); push!(v) }
                Op::MethodGetE => { let k = pop!(); let o = last!().clone(); sync!(); let v = self.get_elem(&o, &k); check!(); push!(v) }
                Op::Call => {
                    let n = if b & 1 != 0 { let av = pop!(); sync!(); let xs = match self.iterate(&av) { Some(x) => x, None => { if self.exc.is_none() { self.throw_err(1, "Spread syntax requires an iterable"); } Vec::new() } }; check!(); if self.st.len() + xs.len() + 65536 > self.st.capacity() { self.throw_err(2, "Maximum call stack size exceeded"); check!(); } let k = xs.len(); self.st.extend(xs); reload!(); k } else { a as usize }; let fp = unsafe { top.sub(n + 1) }; let fv = unsafe { std::ptr::replace(fp, V::U) };
                    sync!(); let r = if Self::nf(&fv) && self.call_bad(&fv, n, b, false) { V::U } else { self.invoke(fv, V::U, n) }; top = fp; check!(); push!(r)
                }
                Op::EvalCall => {
                    let n = a as usize; let fp = unsafe { top.sub(n + 1) }; let fv = unsafe { std::ptr::replace(fp, V::U) };
                    sync!();
                    let r = if matches!(fv, V::Nat(Nat::Eval)) { let base = self.st.len() - n; let xs: Vec<V> = self.st.drain(base..).collect(); self.direct_eval(xs, b, unsafe { me.unwrap_unchecked() }) } else { self.invoke(fv, V::U, n) };
                    top = fp; check!(); push!(r)
                }
                Op::CallM => {
                    let n = if b & 1 != 0 { let av = pop!(); sync!(); let xs = match self.iterate(&av) { Some(x) => x, None => { if self.exc.is_none() { self.throw_err(1, "Spread syntax requires an iterable"); } Vec::new() } }; check!(); if self.st.len() + xs.len() + 65536 > self.st.capacity() { self.throw_err(2, "Maximum call stack size exceeded"); check!(); } let k = xs.len(); self.st.extend(xs); reload!(); k } else { a as usize }; let fp = unsafe { top.sub(n + 1) };
                    let fv = unsafe { std::ptr::replace(fp, V::U) }; let this = unsafe { std::ptr::replace(fp.sub(1), V::U) };
                    sync!(); let r = if Self::nf(&fv) && self.call_bad(&fv, n, b, false) { V::U } else { self.invoke(fv, this, n) }; top = unsafe { fp.sub(1) }; check!(); push!(r)
                }
                Op::New => {
                    let n = if b & 1 != 0 { let av = pop!(); sync!(); let xs = match self.iterate(&av) { Some(x) => x, None => { if self.exc.is_none() { self.throw_err(1, "Spread syntax requires an iterable"); } Vec::new() } }; check!(); if self.st.len() + xs.len() + 65536 > self.st.capacity() { self.throw_err(2, "Maximum call stack size exceeded"); check!(); } let k = xs.len(); self.st.extend(xs); reload!(); k } else { a as usize }; let fp = unsafe { top.sub(n + 1) }; let fv = unsafe { std::ptr::replace(fp, V::U) };
                    sync!();
                    if Self::nf(&fv) && self.call_bad(&fv, n, b, true) { top = fp; check!(); }
                    let mut tg = fv.clone();
                    for _ in 0..64 { let nx = match &tg { V::O(o) => match &o.borrow().kind { Kind::Bound(bd) => Some(bd.0.clone()), _ => None }, _ => None }; match nx { Some(x) => tg = x, None => break } }
                    if matches!(tg, V::C(_) | V::Nat(_)) && !self.is_ctor(&tg) { let m = format!("{} is not a constructor", self.to_str(&tg)); self.throw_err(1, &m); check!(); }
                    let proto = match &tg { V::C(cl) => self.fn_prototype(cl), V::O(_) if is_proxy(&tg) => V::U, V::O(_) => { let k = self.kk.prototype; self.get_prop(&tg, k) } _ => V::U };
                    check!();
                    let proto = if matches!(proto, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { proto } else { self.pr.object.clone() };
                    let this = new_o(&proto, Kind::Plain);
                    self.new_target = true;
                    let r = self.invoke(fv, this.clone(), n); top = fp; check!();
                    push!(if matches!(r, V::O(_) | V::A(_) | V::C(_) | V::Re(_)) { r } else { this })
                }
                Op::Ret => { let v = pop!(); sync!(); if !self.open_iters.is_empty() { let r = self.close_frame(tok, None, true); reload!(); if let Some(e) = r { drop_v(v); throw!(e) } } if let Some(t) = this_r { if !matches!(v, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) { drop_v(v); return t } } return v }
                Op::RetU => { sync!(); if !self.open_iters.is_empty() { let r = self.close_frame(tok, None, true); reload!(); if let Some(e) = r { throw!(e) } } return this_r.unwrap_or(V::U) }
                Op::Closure => { let c = Rc::new(Clo { fid: a, env: unsafe { me.unwrap_unchecked() }.clone(), obj: std::cell::OnceCell::new() }); self.reg_clo(&c); push!(V::C(c)) }
                Op::InitMeth | Op::InitMethE => {
                    let fv = pop!(); let k = if op == Op::InitMethE { let kv = pop!(); sync!(); let k = self.prop_key(&kv); check!(); if op == Op::InitMethE { self.set_fn_name(&fv, k, ["", "get ", "set "][b as usize]) } k } else { a };
                    let o = last!().clone();
                    if k == self.kk.prototype && matches!(o, V::C(_)) { sync!(); self.throw_err(1, "Cannot redefine property: prototype"); check!(); }
                    if b == 0 { self.define_own(&o, k, fv, true); if self.keys[k as usize].starts_with("\u{1}#") { let om = match &o { V::O(m) => Some(m.clone()), V::C(c) => Some(self.fobj(c)), _ => None }; if let Some(m) = om { m.borrow_mut().set_flag(k, RO_BIT, true); } } } else { self.init_acc(&o, k, b - 1, fv); let o = if let V::C(c) = &o { V::O(self.fobj(c)) } else { o }; if let V::O(m) = &o { let mut mb = m.borrow_mut(); if !mb.hidden.contains(&k) { mb.hidden.push(k) } } }
                }
                Op::ClsExt if a == 1 => {
                    // обычный класс: prototype не записываемый и не настраиваемый
                    let cv = pop!();
                    if let V::C(cl) = &cv { let kp = self.kk.prototype; self.fn_prototype(cl); let m = self.fobj(cl); let mut mb = m.borrow_mut(); mb.set_flag(kp, RO_BIT, true); mb.set_flag(kp, NC_BIT, true); }
                }
                Op::ClsExt => {
                    let sv = pop!(); let cv = pop!(); sync!();
                    if !matches!(sv, V::N) && !self.is_ctor(&sv) { let d = self.to_str(&sv); self.throw_err(1, &format!("Class extends value {} is not a constructor or null", d)); check!(); }
                    let pp = if matches!(sv, V::N) { V::N } else { let kp = self.kk.prototype; self.get_prop(&sv, kp) }; check!(); if !matches!(pp, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_) | V::N) { let d = self.to_str(&pp); self.throw_err(1, &format!("Class extends value does not have valid prototype property {}", d)); check!(); }
                    if let V::C(cl) = &cv { let p = self.fn_prototype(cl); if let V::O(pm) = &p { pm.borrow_mut().proto = pp; } if !matches!(sv, V::N) { self.fobj(cl).borrow_mut().proto = sv; } { let kp = self.kk.prototype; let m = self.fobj(cl); let mut mb = m.borrow_mut(); mb.set_flag(kp, RO_BIT, true); mb.set_flag(kp, NC_BIT, true); } }
                }
                Op::SuperCall => {
                    let n = if b == 1 { let av = pop!(); sync!(); let xs = match self.iterate(&av) { Some(x) => x, None => { if self.exc.is_none() { self.throw_err(1, "Spread syntax requires an iterable"); } Vec::new() } }; check!(); let k = xs.len(); self.st.extend(xs); reload!(); k } else { a as usize };
                    let fp = unsafe { top.sub(n + 1) };
                    let fv = unsafe { std::ptr::replace(fp, V::U) }; let this = unsafe { std::ptr::replace(fp.sub(1), V::U) };
                    let user = matches!(fv, V::C(_));
                    sync!(); self.new_target = true; let r = self.invoke(fv, this.clone(), n); self.nt_next = V::U; top = unsafe { fp.sub(1) }; check!();
                    let repl = user && match (&r, &this) { (V::O(rm), V::O(tm)) => !Rc::ptr_eq(rm, tm), (V::A(_) | V::Re(_) | V::C(_), V::O(_)) => true, _ => false };
                    if !user && matches!(r, V::A(_) | V::Re(_) | V::C(_)) && matches!(this, V::O(_)) {
                        // родитель встроенный и вернул массив/регулярку/функцию: у них нет общего с this объекта, поэтому this заменяется ими, а прототип берётся от this
                        let tp = self.proto_of(&this);
                        match &r { V::A(x) => self.set_arr_proto(x, tp), V::Re(x) => { self.reobj(x).borrow_mut().proto = tp; } V::C(c) => { self.fobj(c).borrow_mut().proto = tp; } _ => {} }
                        this_r = Some(r.clone()); push!(r)
                    } else if repl { this_r = Some(r.clone()); push!(r) } else {
                    // родитель встроенный (Error, Map…): он вернул свой объект — переносим его содержимое в this
                    if let (V::O(rm), V::O(tm)) = (&r, &this) { if !Rc::ptr_eq(rm, tm) {
                        let mut rb = rm.borrow_mut(); let mut tb = tm.borrow_mut();
                        tb.kind = std::mem::replace(&mut rb.kind, Kind::Plain);
                        let props = std::mem::take(&mut rb.props); let hid = std::mem::take(&mut rb.hidden);
                        for (k, v) in props.v { if let Some(x) = tb.props.at_mut(k) { x.1 = v } else { tb.props.push((k, v)) } }
                        for h in hid { if !tb.hidden.contains(&h) { tb.hidden.push(h) } }
                    } }
                    push!(this) }
                }
                Op::ArrPush => { let v = pop!(); if let V::A(xs) = last!() { xs.borrow_mut().push(v) } }
                Op::ArrSpread => { let v = pop!(); sync!(); let it = self.iterate(&v); if it.is_none() && self.exc.is_none() { self.throw_err(1, "Spread syntax requires an iterable"); } check!(); if let V::A(xs) = last!() { xs.borrow_mut().extend(it.unwrap()) } }
                Op::ObjSpread => { let v = pop!(); let o = last!().clone(); sync!(); if !matches!(v, V::U | V::N) { let mut ks = self.own_keys(&v, true); ks.extend(self.own_sym_keys(&v, true)); for k in ks { let x = self.get_prop(&v, k); check!(); self.define_own(&o, k, x, false); } } check!() }
                Op::MkArr => { sync!(); let n = self.st.len() - a as usize; let xs: Vec<V> = self.st.drain(n..).collect(); reload!(); push!(V::A(Rc::new(RefCell::new(xs)))) }
                Op::Regex => {
                    let cell = self.re_lit[a as usize].get_or_insert_with(|| Rc::new(std::cell::OnceCell::new())).clone();
                    let V::S(raw) = &self.consts[a as usize] else { unreachable!() };
                    let li = raw.rfind('/').unwrap();
                    push!(V::Re(Rc::new(ReObj { pat: raw[1..li].into(), flags: raw[li + 1..].into(), comp: cell, last: std::cell::Cell::new(0), lraw: Default::default(), lro: Default::default(), obj: Default::default() })))
                }
                Op::NewObj => push!(V::O(Rc::new(RefCell::new(Obj { props: Props { v: Vec::with_capacity(a as usize), idx: Idx::EMPTY }, proto: self.pr.object.clone(), kind: Kind::Plain, hidden: Hidden::new() })))),
                Op::InitProp if b == 1 => {
                    // приватное поле или метка приватных методов: повторное добавление и нерасширяемый объект — TypeError
                    let v = pop!(); let o = last!().clone(); sync!();
                    let dup = match &o { V::O(m) => m.borrow().props.at(a).is_some(), V::C(c) => c.obj.get().map_or(false, |m| m.borrow().props.at(a).is_some()), _ => false };
                    if dup { let n = pdisp(&self.keys[a as usize].clone()); self.throw_err(1, &format!("Cannot initialize {} twice on the same object", n)); }
                    else if !self.is_extensible(&o) { let n = pdisp(&self.keys[a as usize].clone()); self.throw_err(1, &format!("Cannot define private field {} on a non-extensible object", n)); }
                    check!(); self.define_own(&o, a, v, false);
                }
                Op::InitProp => { let v = pop!(); let o = last!().clone(); if a == self.kk.proto && b != 2 { if let V::O(m) = &o { if matches!(v, V::O(_) | V::N | V::C(_)) { m.borrow_mut().proto = v; } } } else if a == self.kk.prototype && matches!(o, V::C(_)) { sync!(); self.throw_err(1, "Cannot redefine property: prototype"); check!(); } else { self.define_own(&o, a, v, false) } }
                Op::InitElem => { let v = pop!(); let k = pop!(); let o = last!().clone(); sync!(); let kid = self.prop_key(&k); check!(); if kid == self.kk.prototype && matches!(o, V::C(_)) { self.throw_err(1, "Cannot redefine property: prototype"); check!(); } if a == 1 { self.set_fn_name(&v, kid, "") } self.define_own(&o, kid, v, false) }
                Op::InitAcc => { let fv = pop!(); let o = last!().clone(); self.init_acc(&o, a, b, fv) }
                Op::InitAccE => { let fv = pop!(); let k = pop!(); let o = last!().clone(); sync!(); let kid = self.prop_key(&k); check!(); self.set_fn_name(&fv, kid, ["get ", "set "][a as usize & 1]); self.init_acc(&o, kid, a, fv) }
                Op::This => push!(match &this_r { Some(t) => t.clone(), None => this.clone() }),
                Op::GGet => { sync!(); let v = self.gget(a, b != 0); check!(); push!(v) }
                Op::GSet => { let v = if b & 1 != 0 { last!().clone() } else { pop!() }; sync!(); if b & 2 != 0 && !self.gs_exists(a) { if self.miss.is_some() { self.miss_hit(a); } let m = format!("{} is not defined", self.keys[a as usize]); self.throw_err(4, &m); } else { self.gset(a, v); if let Some(m) = self.ro_fail.take() { if b & 2 != 0 { self.throw_err(1, &m); } } } check!() }
                Op::Unsup => { let m = format!("не поддержано: {}", self.keys[a as usize]); sync!(); self.throw_err(3, &m); check!() }
                Op::OptJ => { if matches!(last!(), V::U | V::N) { if b != 0 { drop_v(pop!()); } *last!() = V::U; jump!(a) } }
                Op::DefJ => { if !matches!(last!(), V::U) { jump!(a) } else { drop_v(pop!()) } }
                Op::IterKeys | Op::IterVals => {
                    let o = pop!();
                    sync!();
                    if op == Op::IterVals && gen_of(&o).map_or(false, |g| g.borrow().kind == 1) { self.open_add(&o, tok, handlers.len()); push!(o); continue; }
                    if op == Op::IterVals {
                        // массив перебирается «вживую» (дописанное в цикле видно), прочие объекты — лениво, чтобы break вызывал return()
                        let slow_arr = matches!(&o, V::A(_)) && !self.arr_iter_ok();
                        if let V::A(_) = &o { if !slow_arr { push!(arr(vec![o, V::F(0.0)])); continue; } }
                        if slow_arr || Self::iter_lazy_kind(&o) {
                            match self.iter_open(&o) {
                                None => { reload!(); check!(); }
                                Some(Some(r)) => { self.open_add(&r, tok, handlers.len()); reload!(); push!(r); continue; }
                                Some(None) => {}
                            }
                        }
                    }
                    let xs: Vec<V> = if op == Op::IterKeys { self.for_in_keys(&o) } else { let r = self.iterate(&o); check!(); r.unwrap_or_default() };
                    push!(V::It(Rc::new(RefCell::new((xs, 0)))))
                }
                Op::IterNext => {
                    let it = pop!();
                    let it = match it { V::It(it) => it,
                    V::A(ref rec) => {
                        if self.open_iters.last().map_or(false, |e| e.tok == tok && !matches!(&e.v, V::A(x) if Rc::ptr_eq(x, rec))) { sync!(); let e = self.iter_close_above(&V::A(rec.clone()), tok); reload!(); if let Some(e) = e { throw!(e) } }
                        let live = rec.borrow().len() == 2;
                        if live {
                            let mut rb = rec.borrow_mut(); let i = match rb[1] { V::F(f) => f as usize, _ => 0 };
                            let v = if let V::A(src) = &rb[0] { src.borrow().get(i).map(unh) } else { None };
                            match v { Some(v) => { rb[1] = V::F((i + 1) as f64); drop(rb); push!(v) } None => { drop(rb); jump!(a) } }
                        } else {
                            sync!(); let r = self.iter_step(rec); reload!();
                            match r { Ok(Some(v)) => push!(v), Ok(None) => jump!(a), Err(e) => throw!(e) }
                        }
                        continue;
                    }
                    g => {
                        sync!(); let r = self.gen_resume(&g, GIn::Next(V::U)); reload!();
                        match r { Ok(GStep::Yielded(v)) => push!(v), Ok(GStep::Done(_)) => { self.open_remove(&g); jump!(a) } Err(e) => { self.open_remove(&g); throw!(e) } }
                        continue;
                    } };
                    let mut itb = it.borrow_mut();
                    if itb.1 < itb.0.len() { let v = itb.0[itb.1].clone(); itb.1 += 1; push!(v) } else { drop(itb); jump!(a) }
                }
                Op::IterEnd => {
                    let rec = pop!();
                    if !self.open_iters.is_empty() { sync!(); let e = self.iter_end(&rec, tok); reload!(); if let Some(e) = e { throw!(e) } }
                }
                Op::NewTarget => { let v = std::mem::replace(&mut self.cur_nt, V::U); push!(v) }
                Op::SetNT => { self.nt_next = pop!(); }
                Op::ObjRest => {
                    let ex = pop!(); let src = pop!(); sync!();
                    if matches!(src, V::U | V::N) { let m = format!("Cannot destructure '{}' as it is {}.", if matches!(src, V::U) { "undefined" } else { "null" }, if matches!(src, V::U) { "undefined" } else { "null" }); self.throw_err(1, &m); check!(); }
                    let exk: Vec<u32> = match &ex { V::A(x) => { let xs = x.borrow().clone(); xs.iter().map(|k| match k { V::Sym(s) => *s, k => { let s = to_s(k); self.key(s) } }).collect() } _ => Vec::new() };
                    let o = new_o(&self.pr.object, Kind::Plain);
                    if !matches!(src, V::U | V::N) { for k in self.own_keys(&src, true) { if exk.contains(&k) { continue; } let x = self.get_prop(&src, k); check!(); self.define_own(&o, k, x, false); } for k in self.own_sym_keys(&src, true) { if exk.contains(&k) { continue; } let x = self.get_prop(&src, k); check!(); self.define_own(&o, k, x, false); } }
                    reload!(); push!(o)
                }
                Op::ArrRest => {
                    let src = pop!();
                    let take = a >= 0xFFFF_0000 && a != u32::MAX;
                    if (a == u32::MAX || take) && matches!(src, V::A(_)) { sync!(); let ok = self.arr_iter_ok(); reload!(); if ok { push!(src); continue; } }
                    sync!();
                    if take { match self.destructure_take(&src, (a & 0xffff) as usize) { Some(Ok(xs)) => { reload!(); push!(arr(xs)); continue; } Some(Err(e)) => { reload!(); throw!(e) } None => {} } }
                    let xs = self.iterate(&src); check!(); reload!();
                    let xs = xs.unwrap_or_default(); push!(arr(xs.into_iter().skip(if a == u32::MAX || take { 0 } else { a as usize }).collect()))
                }
                Op::IterRest => {
                    let rec = pop!(); sync!();
                    let r = self.iter_rest(&rec); reload!();
                    match r { Ok(xs) => push!(arr(xs)), Err(e) => throw!(e) }
                }
                Op::TplObj => {
                    let raw = pop!(); let cooked = pop!();
                    let v = match self.tpl.get(&a) { Some(v) => v.clone(), None => {
                        sync!(); let kr = self.ks("raw"); if let V::A(ra) = &raw { self.arr_set_st(ra, 3, false); } self.set_prop(&cooked, kr, raw); if let V::A(ca) = &cooked { self.arr_set_st(ca, 3, false); } reload!();
                        self.tpl.insert(a, cooked.clone()); cooked } };
                    push!(v)
                }
                Op::Yield | Op::YieldStar => {
                    let v = pop!(); sync!();
                    let r = if op == Op::Yield { self.gen_suspend(v) } else { self.yield_star(v) };
                    reload!();
                    match r {
                        GIn::Next(x) => push!(x),
                        GIn::Throw(e) => throw!(e),
                        GIn::Ret(x) => { self.gen_ret = Some(x); throw!(V::Sym(GEN_RET_MARK)) }
                    }
                }
                Op::ChkRet => { let v = pop!(); if matches!(v, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) { push!(v); jump!(a) } else if !matches!(v, V::U) { sync!(); if !self.open_iters.is_empty() { let r = self.close_frame(tok, None, true); reload!(); if let Some(e) = r { throw!(e) } } self.throw_err(1, "Derived constructors may only return object or undefined"); check!() } }
                Op::GenStart => { sync!(); let r = self.gen_suspend(V::H); reload!(); match r { GIn::Next(_) => {} GIn::Throw(e) => throw!(e), GIn::Ret(x) => { self.gen_ret = Some(x); throw!(V::Sym(GEN_RET_MARK)) } } }
                Op::TryPush => { sync!(); handlers.push((a, self.st.len())) }
                Op::TryPop => { handlers.pop(); }
                Op::Throw => { let v = pop!(); throw!(v) }
                Op::DelProp => { let o = pop!(); if is_proxy(&o) { sync!(); let r = self.del_prop(&o, a); check!(); if !r && f.strict { let m = format!("'deleteProperty' on proxy: trap returned falsish for property '{}'", self.key_disp(a)); self.throw_err(1, &m); check!() } push!(V::B(r)); continue; } sync!(); let ok = self.delete_key(&o, a); if !ok && f.strict { let m = format!("Cannot delete property '{}' of #<Object>", self.key_disp(a)); self.throw_err(1, &m); check!() } push!(V::B(ok)) }
                Op::DelElem => {
                    let k = pop!(); let o = pop!(); sync!(); let mut ok = true;
                    match (&o, self.elem_key(&k)) {
                        (V::A(x), Ok(i)) => { if self.guard_arrs != 0 && self.arr_flags(x, i) & 4 != 0 { ok = false; } else if self.arr_st(x) >= 2 { ok = x.borrow().get(i).map_or(true, |e| matches!(e, V::H)); } else if let Some(e) = x.borrow_mut().get_mut(i) { *e = V::H; } }
                        (V::O(m), r) if matches!(m.borrow().kind, Kind::Proxy(_)) => { let kid = match r { Ok(i) => self.key(i.to_string().into()), Err(k) => k }; let m = m.clone(); sync!(); let r = self.px_delete(&m, kid); check!(); push!(V::B(r)); continue; }
                        (V::A(_), Err(kid)) => { ok = self.delete_key(&o, kid); }
                        (V::O(_), r) | (V::C(_), r) | (V::Re(_), r) | (V::Nat(_), r) => { let kid = match r { Ok(i) => self.key(i.to_string().into()), Err(k) => k }; ok = self.delete_key(&o, kid); }
                        _ => {}
                    }
                    if !ok && f.strict { self.throw_err(1, "Cannot delete property of frozen or sealed object"); check!() }
                    push!(V::B(ok))
                }
            }
        }
    }
}

// кадр пережил выход из функции только потому, что в его ячейках лежат замыкания на него самого (вложенные функции),
// и больше на эти замыкания никто не ссылается: цикл Rc недостижим, его нужно разорвать, иначе память течёт на каждом вызове
#[inline(never)]
fn break_frame_cycle(fr: Rc<Frame>) -> Option<Vec<V>> {
    let sc = Rc::strong_count(&fr);
    let slots = unsafe { &mut *fr.s.get() };
    let mut k = 0usize;
    for v in slots.iter() { if let V::C(c) = v { if Rc::strong_count(c) == 1 && Rc::ptr_eq(&c.env, &fr) { k += 1; } } }
    if k > 0 && sc == 1 + k { let mut old = std::mem::take(slots); old.clear(); return Some(old); }
    // кадр пережил вызов (его держат замыкания): ячейки в блок точного размера, большой блок возвращается в пул
    // (вызов уже закончился, указателей на ячейки этого кадра у работающего кода нет)
    if slots.capacity() > slots.len() + 1 {
        let mut nv: Vec<V> = Vec::with_capacity(slots.len()); nv.extend(slots.drain(..));
        return Some(std::mem::replace(slots, nv));
    }
    None
}

// в конце работы (VM освобождается при нормальном выходе) — строка MISS в stderr
impl Drop for VM { fn drop(&mut self) { if let Some(l) = self.miss_line() { eprintln!("{}", l); } } }
