// RegExp по спецификации: геттеры флагов и source, toString, [Symbol.match/matchAll/replace/search/split]
// и шаги String.prototype.match/matchAll/replace/replaceAll/search/split через эти методы.
// Для обычного выражения (без своих свойств, с нетронутым exec) работают быстрые ветки без общих чтений.
use super::*;
use super::object::same_value;

const FLAGS: [(&str, char); 8] = [("hasIndices", 'd'), ("global", 'g'), ("ignoreCase", 'i'), ("multiline", 'm'), ("dotAll", 's'), ("unicode", 'u'), ("unicodeSets", 'v'), ("sticky", 'y')];
const SYM: [&str; 5] = ["match", "matchAll", "replace", "search", "split"];
type R<T> = Option<T>; // None: исключение уже лежит в self.exc

fn isobj(v: &V) -> bool { matches!(v, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) }
fn adv(s: &Txt, i: f64, uni: bool) -> f64 {
    if !uni || i + 1.0 >= s.len() as f64 { return i + 1.0; }
    let u = i as usize;
    if (0xd800..0xdc00).contains(&s.unit(u)) && (0xdc00..0xe000).contains(&s.unit(u + 1)) { i + 2.0 } else { i + 1.0 }
}
// как source: пустой шаблон и экранирование / и переводов строк
pub fn escape_source(p: &str) -> String {
    if p.is_empty() { return "(?:)".into(); }
    let (mut out, mut cls, mut esc) = (String::new(), false, false);
    for c in p.chars() {
        if esc { esc = false; match c { '\n' => out.push('n'), '\r' => out.push('r'), '\u{2028}' => out.push_str("u2028"), '\u{2029}' => out.push_str("u2029"), c => out.push(c) } continue; }
        match c {
            '\\' => { esc = true; out.push(c) }
            '[' => { cls = true; out.push(c) }
            ']' => { cls = false; out.push(c) }
            '/' if !cls => out.push_str("\\/"),
            '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\u{2028}' => out.push_str("\\u2028"), '\u{2029}' => out.push_str("\\u2029"),
            c => out.push(c),
        }
    }
    out
}
fn put(out: &mut Vec<u16>, t: &Txt, a: usize, b: usize) { for i in a..b { out.push(t.unit(i)); } }
fn put_s(out: &mut Vec<u16>, s: &str) { out.extend(s.encode_utf16()); }

impl VM {
    fn gp(&mut self, o: &V, k: u32) -> R<V> { let v = self.get_prop(o, k); if self.exc.is_some() { None } else { Some(v) } }
    pub(super) fn gps(&mut self, o: &V, k: &str) -> R<V> { let k = self.ks(k); self.gp(o, k) }
    fn sp(&mut self, o: &V, k: &str, v: V) -> R<()> {
        let k = self.ks(k); self.set_prop(o, k, v);
        if let Some(m) = self.ro_fail.take() { if self.exc.is_none() { self.throw_err(1, &m); } }
        if self.exc.is_some() { None } else { Some(()) }
    }
    fn tstr(&mut self, v: &V) -> R<Rc<str>> { if matches!(v, V::Sym(_)) { return self.re_fail("Cannot convert a Symbol value to a string"); } let s = self.to_str(v); if self.exc.is_some() { None } else { Some(s) } }
    fn tlen(&mut self, v: &V) -> R<f64> {
        let n = self.num(v); if self.exc.is_some() { return None; }
        Some(if n.is_nan() { 0.0 } else { n.trunc().clamp(0.0, 9007199254740991.0) })
    }
    fn re_fail<T>(&mut self, m: &str) -> R<T> { self.throw_err(1, m); None }
    // GetMethod: Ok(None) — нет метода
    pub(super) fn get_method(&mut self, o: &V, key: &str) -> R<Option<V>> {
        let f = self.gps(o, key)?;
        if matches!(f, V::U | V::N) { return Some(None); }
        if !callable(&f) { return self.re_fail("method is not a function"); }
        Some(Some(f))
    }
    pub(super) fn is_regexp(&mut self, v: &V) -> R<bool> {
        if !isobj(v) { return Some(false); }
        let m = self.gps(v, "\u{1}Symbol.match")?;
        if !matches!(m, V::U) { return Some(truthy(&m)); }
        Some(matches!(v, V::Re(_)))
    }
    // обычное выражение: нет своих свойств и exec не подменён
    pub(super) fn re_fast(&mut self, v: &V) -> Option<Rc<ReObj>> {
        if let V::Re(r) = v {
            if r.obj.get().is_none() {
                let (ke, p) = (self.ks("exec"), self.pr.regexp.clone());
                if matches!(self.get_prop(&p, ke), V::Nat(Nat::ReExec)) { return Some(r.clone()); }
            }
        }
        None
    }
    fn species_ctor(&mut self, o: &V, def: &V) -> R<V> {
        let c = self.gps(o, "constructor")?;
        if matches!(c, V::U) { return Some(def.clone()); }
        if !isobj(&c) { return self.re_fail("object.constructor is not an object"); }
        let s = self.gps(&c, "\u{1}Symbol.species")?;
        if matches!(s, V::U | V::N) { return Some(def.clone()); }
        if self.is_ctor(&s) { Some(s) } else { self.re_fail("object.constructor[Symbol.species] is not a constructor") }
    }
    pub(super) fn re_create(&mut self, pat: &V, flags: Option<&str>) -> R<V> {
        let p: Rc<str> = if matches!(pat, V::U) { "".into() } else { self.tstr(pat)? };
        let r = self.new_re(p, flags.unwrap_or("").into());
        if self.compiled(&r).is_none() { return None; }
        Some(V::Re(r))
    }
    // RegExpExec: Some(V::N) — нет совпадения
    pub(super) fn re_exec_gen(&mut self, rx: &V, s: &V) -> R<V> {
        let ex = self.gps(rx, "exec")?;
        if callable(&ex) {
            let r = self.call_fn(&ex, rx.clone(), vec![s.clone()])?;
            if !isobj(&r) && !matches!(r, V::N) { return self.re_fail("object null is not a function"); }
            return Some(r);
        }
        if !matches!(rx, V::Re(_)) { return self.re_fail("RegExp exec method called on incompatible receiver"); }
        let r = self.re_native(Nat::ReExec, rx.clone(), &[s.clone()], false); if self.exc.is_some() { None } else { Some(r) }
    }
    pub(super) fn re_proto_native(&mut self, n: Nat, this: V, args: &[V]) -> V {
        if n == Nat::ReEscape {
            // RegExp.escape: первый знак-цифра/буква становится \xHH; синтаксические знаки и «/» — с обратной чертой; пробелы и знаки препинания — \xHH или \uHHHH
            let V::S(s) = args.first().cloned().unwrap_or(V::U) else { return self.throw_err(1, "RegExp.escape requires a string") };
            let mut out = String::new();
            for (i, c) in s.chars().enumerate() {
                if i == 0 && c.is_ascii_alphanumeric() { out.push_str(&format!("\\x{:02x}", c as u32)); continue; }
                match c {
                    '^' | '$' | '\\' | '.' | '*' | '+' | '?' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '/' => { out.push('\\'); out.push(c); }
                    '\t' => out.push_str("\\t"), '\n' => out.push_str("\\n"), '\u{b}' => out.push_str("\\v"), '\u{c}' => out.push_str("\\f"), '\r' => out.push_str("\\r"),
                    ',' | '-' | '=' | '<' | '>' | '#' | '&' | '!' | '%' | ':' | ';' | '@' | '~' | '\'' | '`' | '"' => out.push_str(&format!("\\x{:02x}", c as u32)),
                    c if c.is_whitespace() || c == '\u{feff}' || c == '\u{2028}' || c == '\u{2029}' => { let k = c as u32; if k <= 0xff { out.push_str(&format!("\\x{:02x}", k)); } else { let mut b = [0u16; 2]; for u in c.encode_utf16(&mut b) { out.push_str(&format!("\\u{:04x}", u)); } } }
                    c => out.push(c),
                }
            }
            return V::S(out.into());
        }
        let r = match n {
            Nat::ReToString => self.re_to_string(&this),
            Nat::ReFlagGet(i) => self.re_flag_get(i, &this),
            Nat::ReFlagsGet => self.re_flags_get(&this),
            Nat::ReSourceGet => self.re_source_get(&this),
            Nat::ReSym(i) => self.re_sym(i, &this, args),
            Nat::ReStrNext => self.re_str_next(&this),
            _ => None,
        };
        r.unwrap_or(V::U)
    }
    fn re_to_string(&mut self, this: &V) -> R<V> {
        if !isobj(this) { return self.re_fail("RegExp.prototype.toString requires that 'this' be an Object"); }
        let s = self.gps(this, "source")?; let s = self.tstr(&s)?;
        let f = self.gps(this, "flags")?; let f = self.tstr(&f)?;
        Some(V::S(format!("/{}/{}", s, f).into()))
    }
    fn is_re_proto(&self, v: &V) -> bool { matches!((v, &self.pr.regexp), (V::O(a), V::O(b)) if Rc::ptr_eq(a, b)) }
    fn re_flag_get(&mut self, i: u8, this: &V) -> R<V> {
        let (name, ch) = FLAGS[i as usize];
        match this {
            V::Re(r) => Some(V::B(r.flags.contains(ch))),
            v if self.is_re_proto(v) => Some(V::U),
            _ => self.re_fail(&format!("RegExp.prototype.{} getter called on non-RegExp object", name)),
        }
    }
    fn re_source_get(&mut self, this: &V) -> R<V> {
        match this {
            V::Re(r) => Some(V::S(escape_source(&r.pat).into())),
            v if self.is_re_proto(v) => Some(V::S("(?:)".into())),
            _ => self.re_fail("RegExp.prototype.source getter called on non-RegExp object"),
        }
    }
    fn re_flags_get(&mut self, this: &V) -> R<V> {
        if !isobj(this) { return self.re_fail("RegExp.prototype.flags getter called on non-object"); }
        let mut out = String::new();
        for (name, ch) in FLAGS { let v = self.gps(this, name)?; if truthy(&v) { out.push(ch); } }
        Some(V::S(out.into()))
    }
    fn re_sym(&mut self, i: u8, this: &V, args: &[V]) -> R<V> {
        let a = |k: usize| args.get(k).cloned().unwrap_or(V::U);
        if !isobj(this) { return self.re_fail(&format!("RegExp.prototype[Symbol.{}] called on incompatible receiver", SYM[i as usize])); }
        let sv = V::S(self.tstr(&a(0))?);
        let s = Txt::of(&sv);
        if i != 1 { if let Some(r) = self.re_fast(this) { return self.re_fast_op(i, &r, &s, &a(1)); } }
        match i {
            0 => self.re_slow_match(this, &sv, &s),
            1 => self.re_slow_match_all(this, &sv, &s),
            2 => self.re_slow_replace(this, &sv, &s, a(1)),
            3 => self.re_slow_search(this, &sv),
            _ => self.re_slow_split(this, &sv, &s, a(1)),
        }
    }
    fn re_fast_op(&mut self, i: u8, r: &Rc<ReObj>, s: &Txt, arg: &V) -> R<V> {
        let re = self.compiled(r)?; let (g, sticky) = (re.global, re.sticky);
        let v = match i {
            0 => {
                if !g { let nm = self.re_names(r); match self.re_exec(r, s) { Some(m) => self.exec_result(r, s, &m, &nm), None => V::N } }
                else { let ms = self.all_matches(r, s)?; if ms.is_empty() { V::N } else { arr(ms.iter().map(|m| { let (x, y) = m[0].unwrap(); s.sub(x, y) }).collect()) } }
            }
            2 => {
                let names = re.names.clone();
                let ms = if g { self.all_matches(r, s)? } else { self.re_exec(r, s).into_iter().collect() };
                self.replace_with(s, ms, arg, &names)
            }
            3 => { let m = if sticky { self.re_exec_sticky0(r, s) } else { s.exec(self.compiled(r)?, 0) }; V::F(m.map_or(-1.0, |m| m[0].unwrap().0 as f64)) }
            _ => self.re_fast_split(r, s, arg),
        };
        if self.exc.is_some() { None } else { Some(v) }
    }
    // поиск для sticky без изменения lastIndex
    fn re_exec_sticky0(&mut self, r: &ReObj, s: &Txt) -> Option<Caps> { let re = self.compiled(r)?; s.exec(re, 0) }
    fn re_fast_split(&mut self, r: &ReObj, s: &Txt, limit: &V) -> V {
        let lim = match limit { V::U => u32::MAX as usize, v => { let x = self.num(v); if self.exc.is_some() { return V::U; } (x as i64 as u64 & 0xffff_ffff) as usize } };
        let mut out: Vec<V> = Vec::new();
        if lim == 0 { return arr(out); }
        let Some(re) = self.compiled(r) else { return V::U };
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
        arr(out)
    }
    fn re_slow_match(&mut self, rx: &V, sv: &V, s: &Txt) -> R<V> {
        let f = self.gps(rx, "flags")?; let f = self.tstr(&f)?;
        if !f.contains('g') { return self.re_exec_gen(rx, sv); }
        let uni = f.contains('u') || f.contains('v');
        self.sp(rx, "lastIndex", V::F(0.0))?;
        let mut out = Vec::new();
        loop {
            let r = self.re_exec_gen(rx, sv)?;
            if matches!(r, V::N) { return Some(if out.is_empty() { V::N } else { arr(out) }); }
            let m0 = self.get_elem(&r, &V::F(0.0)); if self.exc.is_some() { return None; }
            let ms = self.tstr(&m0)?;
            if ms.is_empty() {
                let li = self.gps(rx, "lastIndex")?; let li = self.tlen(&li)?;
                self.sp(rx, "lastIndex", V::F(adv(s, li, uni)))?;
            }
            out.push(V::S(ms));
        }
    }
    fn re_slow_search(&mut self, rx: &V, sv: &V) -> R<V> {
        let prev = self.gps(rx, "lastIndex")?;
        if !same_value(&prev, &V::F(0.0)) { self.sp(rx, "lastIndex", V::F(0.0))?; }
        let r = self.re_exec_gen(rx, sv)?;
        let cur = self.gps(rx, "lastIndex")?;
        if !same_value(&cur, &prev) { self.sp(rx, "lastIndex", prev)?; }
        if matches!(r, V::N) { return Some(V::F(-1.0)); }
        self.gps(&r, "index")
    }
    fn re_slow_match_all(&mut self, rx: &V, sv: &V, _s: &Txt) -> R<V> {
        let rc = self.re_ctor.clone();
        let c = self.species_ctor(rx, &rc)?;
        let f = self.gps(rx, "flags")?; let f = self.tstr(&f)?;
        let m = self.construct_with(c.clone(), vec![rx.clone(), V::S(f.clone())], c); if self.exc.is_some() { return None; }
        let li = self.gps(rx, "lastIndex")?; let li = self.tlen(&li)?;
        self.sp(&m, "lastIndex", V::F(li))?;
        let st = vec![m, sv.clone(), V::B(f.contains('g')), V::B(f.contains('u') || f.contains('v')), V::B(false)];
        Some(new_o(&self.itp[4], Kind::Iter(Box::new(IterSt { xs: st, i: usize::MAX }))))
    }
    fn re_str_next(&mut self, this: &V) -> R<V> {
        let st = match this { V::O(o) => match &o.borrow().kind { Kind::Iter(b) if b.i == usize::MAX => Some(b.xs.clone()), _ => None }, _ => None };
        let Some(st) = st else { return self.re_fail("next method called on incompatible receiver") };
        let set_done = |this: &V| if let V::O(o) = this { if let Kind::Iter(b) = &mut o.borrow_mut().kind { b.xs[4] = V::B(true); } };
        if truthy(&st[4]) { return Some(self.iter_result(V::U, true)); }
        let (global, uni) = (truthy(&st[2]), truthy(&st[3]));
        let r = self.re_exec_gen(&st[0], &st[1])?;
        if matches!(r, V::N) { set_done(this); return Some(self.iter_result(V::U, true)); }
        if !global { set_done(this); return Some(self.iter_result(r, false)); }
        let m0 = self.get_elem(&r, &V::F(0.0)); if self.exc.is_some() { return None; }
        let ms = self.tstr(&m0)?;
        if ms.is_empty() {
            let li = self.gps(&st[0], "lastIndex")?; let li = self.tlen(&li)?;
            let s = Txt::of(&st[1]);
            self.sp(&st[0], "lastIndex", V::F(adv(&s, li, uni)))?;
        }
        Some(self.iter_result(r, false))
    }
    fn re_slow_split(&mut self, rx: &V, sv: &V, s: &Txt, limit: V) -> R<V> {
        let rc = self.re_ctor.clone();
        let c = self.species_ctor(rx, &rc)?;
        let f = self.gps(rx, "flags")?; let f = self.tstr(&f)?;
        let uni = f.contains('u') || f.contains('v');
        let nf: Rc<str> = if f.contains('y') { f.clone() } else { format!("{}y", f).into() };
        let sp = self.construct_with(c.clone(), vec![rx.clone(), V::S(nf)], c); if self.exc.is_some() { return None; }
        let mut out: Vec<V> = Vec::new();
        let lim = if matches!(limit, V::U) { u32::MAX as f64 } else { let n = self.num(&limit); if self.exc.is_some() { return None; } if n.is_finite() { (n.trunc() as i64 as u64 & 0xffff_ffff) as f64 } else { 0.0 } };
        if lim == 0.0 { return Some(arr(out)); }
        if s.len() == 0 {
            let z = self.re_exec_gen(&sp, sv)?;
            if matches!(z, V::N) { out.push(sv.clone()); }
            return Some(arr(out));
        }
        let size = s.len() as f64;
        let (mut p, mut q) = (0.0f64, 0.0f64);
        while q < size {
            self.sp(&sp, "lastIndex", V::F(q))?;
            let z = self.re_exec_gen(&sp, sv)?;
            if matches!(z, V::N) { q = adv(s, q, uni); continue; }
            let e = self.gps(&sp, "lastIndex")?; let e = self.tlen(&e)?.min(size);
            if e == p { q = adv(s, q, uni); continue; }
            out.push(s.sub(p as usize, q as usize)); if out.len() as f64 == lim { return Some(arr(out)); }
            p = e;
            let zl = self.gps(&z, "length")?; let zl = self.tlen(&zl)?;
            let nc = (zl - 1.0).max(0.0) as usize;
            for k in 1..=nc {
                let v = self.get_elem(&z, &V::F(k as f64)); if self.exc.is_some() { return None; }
                out.push(v); if out.len() as f64 == lim { return Some(arr(out)); }
            }
            q = p;
        }
        out.push(s.sub(p as usize, s.len()));
        Some(arr(out))
    }
    fn re_slow_replace(&mut self, rx: &V, sv: &V, s: &Txt, rep: V) -> R<V> {
        let functional = callable(&rep);
        let rep = if functional { rep } else { V::S(self.tstr(&rep)?) };
        let f = self.gps(rx, "flags")?; let f = self.tstr(&f)?;
        let global = f.contains('g');
        let uni = f.contains('u') || f.contains('v');
        if global { self.sp(rx, "lastIndex", V::F(0.0))?; }
        let mut results = Vec::new();
        loop {
            let r = self.re_exec_gen(rx, sv)?;
            if matches!(r, V::N) { break; }
            results.push(r.clone());
            if !global { break; }
            let m0 = self.get_elem(&r, &V::F(0.0)); if self.exc.is_some() { return None; }
            let ms = self.tstr(&m0)?;
            if ms.is_empty() {
                let li = self.gps(rx, "lastIndex")?; let li = self.tlen(&li)?;
                self.sp(rx, "lastIndex", V::F(adv(s, li, uni)))?;
            }
        }
        let mut acc: Vec<u16> = Vec::new(); let mut next = 0usize;
        let len = s.len();
        for r in results {
            let rl = self.gps(&r, "length")?; let rl = self.tlen(&rl)?;
            let nc = (rl - 1.0).max(0.0) as usize;
            let m0 = self.get_elem(&r, &V::F(0.0)); if self.exc.is_some() { return None; }
            let matched = self.tstr(&m0)?; let mt = Txt::of(&V::S(matched.clone()));
            let ix = self.gps(&r, "index")?; let ix = self.num(&ix); if self.exc.is_some() { return None; }
            let pos = if ix.is_nan() { 0.0 } else { ix.trunc() }.clamp(0.0, len as f64) as usize;
            let mut caps: Vec<V> = Vec::new();
            for k in 1..=nc {
                let c = self.get_elem(&r, &V::F(k as f64)); if self.exc.is_some() { return None; }
                caps.push(if matches!(c, V::U) { c } else { V::S(self.tstr(&c)?) });
            }
            let named = self.gps(&r, "groups")?;
            let repl: Vec<u16> = if functional {
                let mut xs = vec![V::S(matched.clone())]; xs.extend(caps.iter().cloned()); xs.push(V::F(pos as f64)); xs.push(sv.clone());
                if !matches!(named, V::U) { xs.push(named.clone()); }
                let v = self.call_fn(&rep, V::U, xs)?; let t = self.tstr(&v)?; t.encode_utf16().collect()
            } else {
                let named = if matches!(named, V::U) { named } else { if matches!(named, V::N) { return self.re_fail("Cannot convert undefined or null to object"); } named };
                self.get_substitution(&mt, s, pos, &caps, &named, &Txt::of(&rep))?
            };
            if pos >= next { put(&mut acc, s, next, pos); acc.extend(repl); next = pos + mt.len(); }
        }
        if next < len { put(&mut acc, s, next, len); }
        Some(mkstr(&acc))
    }
    // GetSubstitution
    pub(super) fn get_substitution(&mut self, matched: &Txt, s: &Txt, pos: usize, caps: &[V], named: &V, tpl: &Txt) -> R<Vec<u16>> {
        let mut out: Vec<u16> = Vec::new();
        let m = caps.len(); let tl = tpl.len(); let mut i = 0;
        let dig = |u: u16| (48..58).contains(&u);
        while i < tl {
            let c = tpl.unit(i);
            if c != 36 || i + 1 >= tl { out.push(c); i += 1; continue; }
            let n = tpl.unit(i + 1);
            if n == 36 { out.push(36); i += 2; }
            else if n == 38 { put(&mut out, matched, 0, matched.len()); i += 2; }
            else if n == 96 { put(&mut out, s, 0, pos); i += 2; }
            else if n == 39 { let e = (pos + matched.len()).min(s.len()); put(&mut out, s, e, s.len()); i += 2; }
            else if dig(n) {
                let d1 = (n - 48) as usize;
                let two = if i + 2 < tl && dig(tpl.unit(i + 2)) { Some(d1 * 10 + (tpl.unit(i + 2) - 48) as usize) } else { None };
                let (idx, used) = match two { Some(t) if t >= 1 && t <= m => (t, 3), _ => (d1, 2) };
                if idx >= 1 && idx <= m {
                    if let V::S(cs) = &caps[idx - 1] { put_s(&mut out, cs); }
                    i += used;
                } else { out.push(36); i += 1; }
            }
            else if n == 60 {
                if matches!(named, V::U) { out.push(36); i += 1; continue; }
                let Some(close) = (i + 2..tl).find(|&p| tpl.unit(p) == 62) else { out.push(36); i += 1; continue };
                let name = mkstr(&(i + 2..close).map(|p| tpl.unit(p)).collect::<Vec<_>>());
                let key = to_s(&name);
                let cv = self.gps(named, &key)?;
                if !matches!(cv, V::U) { let t = self.tstr(&cv)?; put_s(&mut out, &t); }
                i = close + 1;
            }
            else { out.push(36); i += 1; }
        }
        Some(out)
    }
    // шаги String.prototype.match/matchAll/search (kind 0/1/3), replace/replaceAll (2), split (4): Some(None) — обычный путь по строке
    pub(super) fn str_re_dispatch(&mut self, kind: u8, all: bool, this: &V, args: &[V]) -> R<Option<V>> {
        let a = |k: usize| args.get(k).cloned().unwrap_or(V::U);
        let arg = a(0);
        if matches!(this, V::U | V::N) { return self.re_fail("String.prototype method called on null or undefined"); }
        if isobj(&arg) {
            if kind == 1 || (kind == 2 && all) {
                if self.is_regexp(&arg)? {
                    let f = self.gps(&arg, "flags")?;
                    if matches!(f, V::U | V::N) { return self.re_fail("String.prototype.matchAll flags is null or undefined"); }
                    let f = self.tstr(&f)?;
                    if !f.contains('g') { return self.re_fail(if kind == 1 { "String.prototype.matchAll called with a non-global RegExp argument" } else { "replaceAll must be called with a global RegExp" }); }
                }
            }
            if let Some(m) = self.get_method(&arg, &format!("\u{1}Symbol.{}", SYM[kind as usize]))? {
                let xs = if kind == 2 || kind == 4 { vec![this.clone(), a(1)] } else { vec![this.clone()] };
                return Some(Some(self.call_fn(&m, arg, xs)?));
            }
        }
        if matches!(kind, 0 | 1 | 3) {
            let sv = V::S(self.tstr(this)?);
            let rx = self.re_create(&arg, if kind == 1 { Some("g") } else { None })?;
            let m = self.gps(&rx, &format!("\u{1}Symbol.{}", SYM[kind as usize]))?;
            return Some(Some(self.call_fn(&m, rx, vec![sv])?));
        }
        Some(None)
    }
    // добавить результат match_val индексы для флага d
    pub(super) fn exec_result(&mut self, r: &ReObj, s: &Txt, m: &Caps, names: &[(String, usize)]) -> V {
        let v = self.match_val(s, m, names);
        if r.flags.contains('d') {
            if let V::A(a) = &v {
                let pairs: Vec<V> = m.iter().map(|x| x.map_or(V::U, |(p, q)| arr(vec![V::F(p as f64), V::F(q as f64)]))).collect();
                let ia = Rc::new(RefCell::new(pairs));
                let kg = self.ks("groups");
                let g = if names.is_empty() { V::U } else {
                    let o = new_o(&V::N, Kind::Plain);
                    let mut seen: Vec<&str> = Vec::new();
                    for (nm, gi) in names { if seen.contains(&nm.as_str()) { if m[*gi].is_none() { continue; } } else { seen.push(nm); } let k = self.ks(nm); let pv = m[*gi].map_or(V::U, |(p, q)| arr(vec![V::F(p as f64), V::F(q as f64)])); self.define_own(&o, k, pv, false); }
                    o
                };
                self.arr_set_extra(&ia, kg, g);
                let ki = self.ks("indices"); self.arr_set_extra(a, ki, V::A(ia));
            }
        }
        v
    }
}
