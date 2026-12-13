// Регулярные выражения: объект RegExp, поиск и замена.
use super::*;

// выражение: исходник хранится всегда, разобранный вид строится при первом использовании и общий у всех копий одного литерала
pub(super) type ReCell = Rc<std::cell::OnceCell<Result<jsre::Regex, String>>>;
pub(super) struct ReObj {
    pub(super) pat: Rc<str>,
    pub(super) flags: Rc<str>,
    pub(super) comp: ReCell,
    pub(super) last: std::cell::Cell<usize>,
    // lastIndex, если там не целое неотрицательное число (объект с valueOf, строка и т.п.), и признак «нельзя записывать»
    pub(super) lraw: RefCell<Option<V>>,
    pub(super) lro: std::cell::Cell<bool>,
    pub(super) obj: std::cell::OnceCell<Rc<RefCell<Obj>>>,
}
pub(super) enum Txt { A(Rc<str>), W(Vec<u16>) }
pub(super) type Caps = Vec<Option<(usize, usize)>>;
impl Txt {
    pub(super) fn of(v: &V) -> Txt { let s = match v { V::S(s) => s.clone(), v => to_s(v) }; if s.is_ascii() { Txt::A(s) } else { Txt::W(s.encode_utf16().collect()) } }
    pub(super) fn len(&self) -> usize { match self { Txt::A(s) => s.len(), Txt::W(w) => w.len() } }
    pub(super) fn unit(&self, i: usize) -> u16 { match self { Txt::A(s) => s.as_bytes()[i] as u16, Txt::W(w) => w[i] } }
    pub(super) fn sub(&self, a: usize, b: usize) -> V {
        match self { Txt::A(s) => if a == 0 && b == s.len() { V::S(s.clone()) } else { V::S(s[a..b].into()) }, Txt::W(w) => mkstr(&w[a..b]) }
    }
    pub(super) fn push(&self, a: usize, b: usize, out: &mut String) { if a < b { match self { Txt::A(s) => out.push_str(&s[a..b]), Txt::W(w) => out.push_str(&String::from_utf16_lossy(&w[a..b])) } } }
    pub(super) fn exec(&self, re: &jsre::Regex, at: usize) -> Option<Caps> { match self { Txt::A(s) => re.exec(s.as_bytes(), at), Txt::W(w) => re.exec(&w[..], at) } }
    pub(super) fn find(&self, n: &Txt, from: usize) -> Option<usize> {
        match (self, n) {
            (Txt::A(h), Txt::A(n)) => { if from > h.len() { return None; } if n.is_empty() { return Some(from); } h[from..].find(&**n).map(|i| i + from) }
            _ => { let h: Vec<u16> = (0..self.len()).map(|i| self.unit(i)).collect(); let n: Vec<u16> = (0..n.len()).map(|i| n.unit(i)).collect(); find16(&h, &n, from) }
        }
    }
    pub(super) fn whole(&self) -> V { self.sub(0, self.len()) }
}
impl VM {
    pub(super) fn compiled<'r>(&mut self, r: &'r ReObj) -> Option<&'r jsre::Regex> {
        match r.comp.get_or_init(|| jsre::Regex::new(&r.pat, &r.flags)) {
            Ok(x) => Some(x),
            Err(e) => { let m = format!("Invalid regular expression: /{}/: {}", r.pat, e); self.throw_err(3, &m); None }
        }
    }
    pub(super) fn new_re(&mut self, pat: Rc<str>, flags: Rc<str>) -> Rc<ReObj> { Rc::new(ReObj { pat, flags, comp: Rc::new(std::cell::OnceCell::new()), last: std::cell::Cell::new(0), lraw: Default::default(), lro: Default::default(), obj: Default::default() }) }
    pub(super) fn re_last_get(r: &ReObj) -> V { match &*r.lraw.borrow() { Some(v) => v.clone(), None => V::F(r.last.get() as f64) } }
    pub(super) fn re_last_ro(r: &ReObj) -> bool { r.lro.get() || r.obj.get().map_or(false, |m| m.borrow().hidden.contains(&FROZEN)) }
    pub(super) fn re_last_store(r: &ReObj, v: V) {
        match v { V::F(f) if f >= 0.0 && f.fract() == 0.0 && f < 9.0e15 => { r.last.set(f as usize); *r.lraw.borrow_mut() = None; } v => { r.last.set(0); *r.lraw.borrow_mut() = Some(v); } }
    }
    // Set(lastIndex, n, true): у нельзя-записываемого свойства TypeError
    pub(super) fn re_last_put(&mut self, r: &ReObj, n: usize) -> bool {
        if Self::re_last_ro(r) { self.throw_err(1, "Cannot assign to read only property 'lastIndex' of object '[object RegExp]'"); return false; }
        Self::re_last_store(r, V::F(n as f64)); true
    }
    // ToLength(lastIndex): valueOf и toString вызываются, их ошибки видны
    pub(super) fn re_last_len(&mut self, r: &ReObj) -> Option<usize> {
        let raw = r.lraw.borrow().clone();
        let Some(v) = raw else { return Some(r.last.get()) };
        let n = self.num(&v); if self.exc.is_some() { return None; }
        Some(if n.is_nan() || n <= 0.0 { 0 } else { n.trunc().min(9007199254740991.0) as usize })
    }
    // exec с учётом lastIndex (для g и y)
    pub(super) fn re_exec(&mut self, r: &ReObj, s: &Txt) -> Option<Caps> {
        let re = self.compiled(r)?;
        let gy = re.global || re.sticky;
        let li = self.re_last_len(r)?;
        let st = if gy { li } else { 0 };
        if st > s.len() { if gy { self.re_last_put(r, 0); } return None; }
        let m = s.exec(re, st);
        if gy && !self.re_last_put(r, m.as_ref().map_or(0, |m| m[0].unwrap().1)) { return None; }
        m
    }
    pub(super) fn match_val(&mut self, s: &Txt, m: &Caps, names: &[(String, usize)]) -> V {
        let a = Rc::new(RefCell::new(m.iter().map(|x| x.map_or(V::U, |(a, b)| s.sub(a, b))).collect::<Vec<V>>()));
        let (ki, kin, kg) = (self.ks("index"), self.ks("input"), self.ks("groups"));
        self.arr_set_extra(&a, ki, V::F(m[0].unwrap().0 as f64)); self.arr_set_extra(&a, kin, s.whole());
        let g = self.groups_obj(s, m, names); self.arr_set_extra(&a, kg, g);
        V::A(a)
    }
    pub(super) fn groups_obj(&mut self, s: &Txt, m: &Caps, names: &[(String, usize)]) -> V {
        if names.is_empty() { return V::U; }
        let o = new_o(&V::N, Kind::Plain);
        let mut seen: Vec<&str> = Vec::new();
        for (nm, g) in names { if seen.contains(&nm.as_str()) { if m[*g].is_none() { continue; } } else { seen.push(nm); } let k = self.ks(nm); let v = m[*g].map_or(V::U, |(a, b)| s.sub(a, b)); self.define_own(&o, k, v, false); }
        o
    }
    pub(super) fn re_names(&mut self, r: &ReObj) -> Vec<(String, usize)> { self.compiled(r).map_or(Vec::new(), |x| x.names.clone()) }
    // все совпадения (для g): пустое совпадение сдвигает поиск на один знак
    pub(super) fn all_matches(&mut self, r: &ReObj, s: &Txt) -> Option<Vec<Caps>> {
        let re = self.compiled(r)?; let mut out = Vec::new(); let mut at = 0;
        while at <= s.len() {
            let Some(m) = s.exec(re, at) else { break };
            let (a, b) = m[0].unwrap();
            at = if a == b { b + if re.unicode && b + 1 < s.len() && (0xd800..0xdc00).contains(&s.unit(b)) { 2 } else { 1 } } else { b };
            out.push(m);
            if re.sticky && at != b { break; }
        }
        if !self.re_last_put(r, 0) { return None; }
        Some(out)
    }
    // ToString с TypeError на Symbol; при ошибке пустая строка (исключение уже записано)
    pub(super) fn to_str_x(&mut self, v: &V) -> Rc<str> { self.to_str_t(v).unwrap_or_else(|| "".into()) }
    pub(super) fn to_re(&mut self, v: &V) -> Rc<ReObj> {
        match v { V::Re(r) => r.clone(), V::U => self.new_re("(?:)".into(), "".into()), v => { let p = to_s(v); self.new_re(p, "".into()) } }
    }
    // подстановка в строку замены: $$ $& $` $' $1..$99 $<имя>
    pub(super) fn expand(&self, rep: &Txt, s: &Txt, m: &Caps, names: &[(String, usize)], out: &mut String) {
        let (ms, me) = m[0].unwrap(); let d = |c: u16| (c as u32).wrapping_sub(48) < 10;
        let (mut i, mut lit) = (0, 0);
        while i < rep.len() {
            if rep.unit(i) != 36 || i + 1 >= rep.len() { i += 1; continue; }
            let n = rep.unit(i + 1);
            let piece: Option<(Option<(usize, usize)>, usize)> = match n {
                36 => { rep.push(lit, i + 1, out); i += 2; lit = i; continue; }
                38 => Some((Some((ms, me)), 2)),
                96 => Some((Some((0, ms)), 2)),
                39 => Some((Some((me, s.len())), 2)),
                60 if !names.is_empty() => (i + 2..rep.len()).find(|&p| rep.unit(p) == 62).map(|p| {
                    let nm: String = String::from_utf16_lossy(&(i + 2..p).map(|t| rep.unit(t)).collect::<Vec<_>>());
                    (names.iter().filter(|x| x.0 == nm).find_map(|&(_, g)| m[g]), p + 1 - i)
                }),
                _ if d(n) => {
                    let one = (n - 48) as usize;
                    let two = if i + 2 < rep.len() && d(rep.unit(i + 2)) { Some(one * 10 + (rep.unit(i + 2) - 48) as usize) } else { None };
                    let (g, len) = match two { Some(t) if t >= 1 && t < m.len() => (t, 3), _ => (one, 2) };
                    if g >= 1 && g < m.len() { Some((m[g], len)) } else { None }
                }
                _ => None,
            };
            match piece {
                Some((r, len)) => { rep.push(lit, i, out); if let Some((a, b)) = r { s.push(a, b, out); } i += len; lit = i; }
                None => i += 1,
            }
        }
        rep.push(lit, rep.len(), out);
    }
    pub(super) fn replace_with(&mut self, s: &Txt, ms: Vec<Caps>, rep: &V, names: &[(String, usize)]) -> V {
        let rs = if callable(rep) { None } else { let Some(t) = self.to_str_t(rep) else { return V::U }; Some(Txt::of(&V::S(t))) };
        if ms.is_empty() { return s.whole(); }
        let mut out = String::with_capacity(s.len()); let mut last = 0;
        for m in &ms {
            let (a, b) = m[0].unwrap();
            s.push(last, a, &mut out);
            match &rs {
                Some(r) => self.expand(r, s, m, names, &mut out),
                None => {
                    let mut xs: Vec<V> = m.iter().map(|x| x.map_or(V::U, |(a, b)| s.sub(a, b))).collect();
                    xs.push(V::F(a as f64)); xs.push(s.whole());
                    if !names.is_empty() {
                        let o = self.groups_obj(s, m, names); xs.push(o);
                    }
                    let Some(r) = self.call_fn(rep, V::U, xs) else { return V::U };
                    push_s(&mut out, &r);
                }
            }
            last = b;
        }
        s.push(last, s.len(), &mut out);
        V::S(out.into())
    }
    pub(super) fn re_native(&mut self, n: Nat, this: V, args: &[V], nt: bool) -> V {
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        match n {
            Nat::RegExpCtor => {
                // RegExp(pattern, flags) по спецификации: IsRegExp, исходник и флаги из объекта, ToString с вызовами
                let (pat, fl) = (a(0), a(1));
                let Some(is_re) = self.is_regexp(&pat) else { return V::U };
                if !nt && is_re && matches!(fl, V::U) {
                    let Some(c) = self.gps(&pat, "constructor") else { return V::U };
                    if super::object::same_value(&c, &self.re_ctor) { return pat; }
                }
                let (p, f) = match &pat {
                    V::Re(r) => (V::S(r.pat.clone()), if matches!(fl, V::U) { V::S(r.flags.clone()) } else { fl }),
                    _ if is_re => {
                        let Some(src) = self.gps(&pat, "source") else { return V::U };
                        let f = if matches!(fl, V::U) { let Some(f) = self.gps(&pat, "flags") else { return V::U }; f } else { fl };
                        (src, f)
                    }
                    _ => (pat, fl),
                };
                let p: Rc<str> = if matches!(p, V::U) { "".into() } else { let s = self.to_str(&p); if self.exc.is_some() { return V::U; } s };
                let f: Rc<str> = if matches!(f, V::U) { "".into() } else { let s = self.to_str(&f); if self.exc.is_some() { return V::U; } s };
                let r = self.new_re(p, f); if self.compiled(&r).is_none() { return V::U; } V::Re(r)
            }
            Nat::ReTest => {
                if let Some(r) = self.re_fast(&this) { let sv = self.to_str(&a(0)); if self.exc.is_some() { return V::U; } let s = Txt::of(&V::S(sv)); return V::B(self.re_exec(&r, &s).is_some()); }
                if !matches!(this, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) { return self.throw_err(1, "RegExp.prototype.test called on incompatible receiver"); }
                let sv = self.to_str(&a(0)); if self.exc.is_some() { return V::U; }
                match self.re_exec_gen(&this, &V::S(sv)) { Some(r) => V::B(!matches!(r, V::N)), None => V::U }
            }
            Nat::ReExec => {
                let V::Re(r) = &this else { return self.throw_err(1, "RegExp.prototype.exec called on incompatible receiver") };
                let sv = self.to_str(&a(0)); if self.exc.is_some() { return V::U; }
                let s = Txt::of(&V::S(sv));
                match self.re_exec(r, &s) { Some(m) => { let nm = self.re_names(r); self.exec_result(r, &s, &m, &nm) } None => V::N }
            }
            Nat::Match | Nat::MatchAll | Nat::Search | Nat::Replace | Nat::ReplaceAll | Nat::Split => {
                let kind = match n { Nat::Match => 0, Nat::MatchAll => 1, Nat::Replace | Nat::ReplaceAll => 2, Nat::Search => 3, _ => 4 };
                match self.str_re_dispatch(kind, n == Nat::ReplaceAll, &this, args) { None => return V::U, Some(Some(v)) => return v, Some(None) => {} }
                let this = if matches!(this, V::S(_)) { this } else { let st = self.to_str_x(&this); if self.exc.is_some() { return V::U; } V::S(st) };
                let s = Txt::of(&this);
                if n == Nat::Split {
                    let lim = match a(1) { V::U => u32::MAX as usize, v => { let x = self.num(&v); if self.exc.is_some() { return V::U; } (x as i64 as u64 & 0xffff_ffff) as usize } };
                    let mut out: Vec<V> = Vec::new();
                    let sepv = match a(0) { V::U => V::U, V::S(x) => V::S(x), sep => { let st = self.to_str_x(&sep); if self.exc.is_some() { return V::U; } V::S(st) } };
                    if lim == 0 { return arr(out); }
                    match sepv {
                        V::U => out.push(s.whole()),
                        sep => {
                            let sep = Txt::of(&sep);
                            if sep.len() == 0 { for i in 0..s.len() { out.push(s.sub(i, i + 1)); if out.len() == lim { break; } } return arr(out); }
                            let mut at = 0;
                            while let Some(i) = s.find(&sep, at) { out.push(s.sub(at, i)); if out.len() == lim { return arr(out); } at = i + sep.len(); }
                            out.push(s.sub(at, s.len()));
                        }
                    }
                    out.truncate(lim); return arr(out);
                }
                // replace / replaceAll со строкой-образцом
                let p0 = if matches!(a(0), V::S(_)) { a(0) } else { let st = self.to_str_x(&a(0)); if self.exc.is_some() { return V::U; } V::S(st) }; let p = Txt::of(&p0); let mut ms = Vec::new(); let mut at = 0;
                while let Some(i) = s.find(&p, at) { ms.push(vec![Some((i, i + p.len()))]); if n == Nat::Replace { break; } at = i + p.len().max(1); if at > s.len() { break; } }
                self.replace_with(&s, ms, &a(1), &[])
            }
            _ => unreachable!(),
        }
    }
}
