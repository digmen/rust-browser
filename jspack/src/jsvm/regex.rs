// Регулярные выражения: объект RegExp, поиск и замена.
use super::*;

// выражение: исходник хранится всегда, разобранный вид строится при первом использовании и общий у всех копий одного литерала
pub(super) type ReCell = Rc<std::cell::OnceCell<Result<jsre::Regex, String>>>;
pub(super) struct ReObj {
    pub(super) pat: Rc<str>,
    pub(super) flags: Rc<str>,
    pub(super) comp: ReCell,
    pub(super) last: std::cell::Cell<usize>,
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
    pub(super) fn new_re(&mut self, pat: Rc<str>, flags: Rc<str>) -> Rc<ReObj> { Rc::new(ReObj { pat, flags, comp: Rc::new(std::cell::OnceCell::new()), last: std::cell::Cell::new(0), obj: Default::default() }) }
    // exec с учётом lastIndex (для g и y)
    pub(super) fn re_exec(&mut self, r: &ReObj, s: &Txt) -> Option<Caps> {
        let re = self.compiled(r)?;
        let gy = re.global || re.sticky;
        let st = if gy { r.last.get() } else { 0 };
        if st > s.len() { r.last.set(0); return None; }
        let m = s.exec(re, st);
        if gy { r.last.set(m.as_ref().map_or(0, |m| m[0].unwrap().1)); }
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
        let o = new_o(&self.pr.object, Kind::Plain);
        for (nm, g) in names { let k = self.ks(nm); let v = m[*g].map_or(V::U, |(a, b)| s.sub(a, b)); self.define_own(&o, k, v, false); }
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
        r.last.set(0);
        Some(out)
    }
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
                    (names.iter().find(|x| x.0 == nm).and_then(|&(_, g)| m[g]), p + 1 - i)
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
        if ms.is_empty() { return s.whole(); }
        let mut out = String::with_capacity(s.len()); let mut last = 0;
        let rs = if callable(rep) { None } else { Some(Txt::of(rep)) };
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
    pub(super) fn re_native(&mut self, n: Nat, this: V, args: &[V]) -> V {
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        match n {
            Nat::RegExpCtor => {
                let (p, f) = match (a(0), a(1)) { (V::Re(r), V::U) => (r.pat.clone(), r.flags.clone()), (V::Re(r), f) => (r.pat.clone(), to_s(&f)), (V::U, f) => ("(?:)".into(), if matches!(f, V::U) { "".into() } else { to_s(&f) }), (p, V::U) => (to_s(&p), "".into()), (p, f) => (to_s(&p), to_s(&f)) };
                let r = self.new_re(p, f); if self.compiled(&r).is_none() { return V::U; } V::Re(r)
            }
            Nat::ReTest | Nat::ReExec => {
                let V::Re(r) = &this else { return self.throw_err(1, "RegExp.prototype.exec called on incompatible receiver") };
                let s = Txt::of(&a(0));
                match self.re_exec(r, &s) { Some(m) => if n == Nat::ReTest { V::B(true) } else { let nm = self.re_names(r); self.match_val(&s, &m, &nm) }, None => if n == Nat::ReTest { V::B(false) } else { V::N } }
            }
            Nat::Match | Nat::MatchAll | Nat::Search => {
                let s = Txt::of(&this); let r = self.to_re(&a(0));
                let Some(re) = self.compiled(&r) else { return V::U }; let (g, sticky) = (re.global, re.sticky);
                if n == Nat::Search { let m = if sticky { None } else { s.exec(self.compiled(&r).unwrap(), 0) }; return V::F(m.map_or(-1.0, |m| m[0].unwrap().0 as f64)); }
                if n == Nat::MatchAll {
                    if !g { return self.throw_err(1, "String.prototype.matchAll called with a non-global RegExp argument"); }
                    let Some(ms) = self.all_matches(&r, &s) else { return V::U };
                    let nm = self.re_names(&r); let xs: Vec<V> = ms.iter().map(|m| self.match_val(&s, m, &nm)).collect(); return self.mk_iter_t(xs, 4);
                }
                if !g { r.last.set(0); let nm = self.re_names(&r); return match self.re_exec(&r, &s) { Some(m) => self.match_val(&s, &m, &nm), None => V::N }; }
                let Some(ms) = self.all_matches(&r, &s) else { return V::U };
                if ms.is_empty() { V::N } else { arr(ms.iter().map(|m| { let (x, y) = m[0].unwrap(); s.sub(x, y) }).collect()) }
            }
            Nat::Replace | Nat::ReplaceAll => {
                let s = Txt::of(&this);
                match a(0) {
                    V::Re(r) => {
                        let Some(re) = self.compiled(&r) else { return V::U }; let g = re.global; let names = re.names.clone();
                        if n == Nat::ReplaceAll && !g { return self.throw_err(1, "replaceAll must be called with a global RegExp"); }
                        let ms = if g { let Some(ms) = self.all_matches(&r, &s) else { return V::U }; ms } else { self.re_exec(&r, &s).into_iter().collect() };
                        self.replace_with(&s, ms, &a(1), &names)
                    }
                    p => {
                        let p = Txt::of(&p); let mut ms = Vec::new(); let mut at = 0;
                        while let Some(i) = s.find(&p, at) { ms.push(vec![Some((i, i + p.len()))]); if n == Nat::Replace { break; } at = i + p.len().max(1); if at > s.len() { break; } }
                        self.replace_with(&s, ms, &a(1), &[])
                    }
                }
            }
            Nat::Split => {
                let s = Txt::of(&this);
                let lim = match a(1) { V::U => u32::MAX as usize, v => (to_n(&v) as i64 as u64 & 0xffff_ffff) as usize };
                let mut out: Vec<V> = Vec::new();
                if lim == 0 { return arr(out); }
                match a(0) {
                    V::U => out.push(s.whole()),
                    V::Re(r) => {
                        let Some(re) = self.compiled(&r) else { return V::U };
                        if s.len() == 0 { if s.exec(re, 0).is_none() { out.push(s.whole()); } return arr(out); }
                        let (mut p, mut q) = (0usize, 0usize);
                        while q < s.len() {
                            let Some(m) = s.exec(re, q) else { break };
                            let (ms, e) = m[0].unwrap();
                            if ms >= s.len() { break; }
                            if e == p { q = ms + 1; continue; }
                            out.push(s.sub(p, ms)); if out.len() == lim { return arr(out); }
                            for g in &m[1..] { out.push(g.map_or(V::U, |(a, b)| s.sub(a, b))); if out.len() == lim { return arr(out); } }
                            p = e; q = if e == ms { e + 1 } else { e };
                        }
                        out.push(s.sub(p, s.len()));
                    }
                    sep => {
                        let sep = Txt::of(&sep);
                        if sep.len() == 0 { for i in 0..s.len() { out.push(s.sub(i, i + 1)); if out.len() == lim { break; } } return arr(out); }
                        let mut at = 0;
                        while let Some(i) = s.find(&sep, at) { out.push(s.sub(at, i)); if out.len() == lim { return arr(out); } at = i + sep.len(); }
                        out.push(s.sub(at, s.len()));
                    }
                }
                out.truncate(lim); arr(out)
            }
            _ => unreachable!(),
        }
    }
}
