// Встроенные объекты JS для jsvm: прототипы, Object/Array/String/Number/JSON/Map/Set/Symbol/Error/Date.
// Подключается в jsvm.rs через include!, поэтому видит его типы напрямую.

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(dead_code)]
enum Nat {
    Log, M1(u8), Max, Min, Pow, Random, Imul, Atan2, Hypot,
    CharCodeAt, IndexOf, LastIndexOf, Slice, Substring, Substr, ToLower, ToUpper, Trim, TrimStart, TrimEnd, CharAt, StartsWith, EndsWith, Includes,
    PadStart, PadEnd, Repeat, CodePointAt, At, LocaleCompare, Concat, Normalize, StrValue, StrIter, FromCharCode, FromCodePoint,
    Match, MatchAll, Replace, ReplaceAll, Split, Search,
    ReTest, ReExec, ReToString,
    Push, Pop, Shift, Unshift, Splice, Join, Reverse, Sort, ForEach, Map, Filter, Reduce, ReduceRight, ASome, Every, Find, FindIndex, FindLast, FindLastIndex,
    Fill, Keys, Values, Entries, Flat, FlatMap, ArrToString, IsArray, ArrFrom, ArrOf,
    OKeys, OValues, OEntries, OAssign, OCreate, ODefProp, ODefProps, OGetDesc, OGetDescs, OGetNames, OGetSyms, OGetProto, OSetProto, ProtoGet, ProtoSet, RApply, RConstruct, RGet, RSet, RHas, RDelete, ROwnKeys, RDefProp, RTrue, OIdent, OFalse, OTrue, OIs, OFreeze(u8), OIsFrozen(u8), OFromEntries,
    HasOwn, OToString, ValueOf, IsProtoOf, PropIsEnum,
    FCall, FApply, FBind, FToString, RetGlobal, Noop,
    NToString, ToFixed, NIsFinite, NIsNaN, NIsInt, ParseInt, ParseFloat, GIsNaN, GIsFinite, BoolToString,
    ObjectCtor, ArrayCtor, StringCtor, NumberCtor, BooleanCtor, FunctionCtor, RegExpCtor, ErrCtor(u8), SymbolCtor, MapCtor(bool), DateCtor,
    SymFor, SymToString, SymDesc, ErrToString,
    MGet, MSet, MHas, MDelete, MClear, MForEach, MKeys, MValues, MEntries, MSize, SAdd,
    ItNext, RetThis, JParse, JStringify, DateNow, DGetTime, DToISO, DateM(u8), EncURI(bool), DecURI, LogErr, Escape, Unescape,
    GSlot(u32, u32), GSlotSet(u32, u32),
    PromiseCtor, PThen, PCatch, PFinally, PResolveS, PRejectS, PAll(u8), PWithResolvers, PFn(u8), QueueMicro, SetTimer(u8), ClearTimer, PerfNow, IdleLeft,
    ABufCtor, ABufLen, ABufSlice, ABufIsView, TACtor(u8), TAFrom(u8), TAOf(u8), TALen, TAByteLen, TAByteOff, TABuf, TASet, TASub, DVCtor, DVGet(u8), DVSet(u8),
    TEncCtor, TDecCtor, TEncode, TDecode, Btoa, Atob, CopyWithin,
    HostParse, HostExec, HostFetch, HostFetchAsync, HostConstruct, HostSetProto, Eval,
    BigCtor, BigToString, BigAsN(bool),
    GenNext(u8), AsyncStep(bool), StrRaw,
}

// ключ словаря Map/Set: равенство SameValueZero
#[derive(Hash, PartialEq, Eq)]
enum MK { U, N, B(bool), F(u64), S(Rc<str>), P(usize), Nat(Nat), Sym(u32), Big(i128) }
#[derive(Default)]
struct MapData { ents: Vec<Option<(V, V)>>, idx: FxHashMap<MK, usize>, live: usize }
fn mk(v: &V) -> MK {
    match v {
        V::U | V::H => MK::U, V::N => MK::N, V::B(b) => MK::B(*b),
        V::F(f) => MK::F(if *f == 0.0 { 0 } else if f.is_nan() { f64::NAN.to_bits() } else { f.to_bits() }),
        V::S(s) => MK::S(s.clone()), V::Nat(n) => MK::Nat(*n), V::Sym(k) => MK::Sym(*k), V::Big(b) => MK::Big(**b),
        V::A(a) => MK::P(Rc::as_ptr(a) as *const u8 as usize), V::O(o) => MK::P(Rc::as_ptr(o) as *const u8 as usize),
        V::C(c) => MK::P(Rc::as_ptr(c) as *const u8 as usize), V::Re(r) => MK::P(Rc::as_ptr(r) as *const u8 as usize),
        V::It(i) => MK::P(Rc::as_ptr(i) as *const u8 as usize), V::Acc(a) => MK::P(Rc::as_ptr(a) as *const u8 as usize),
    }
}
impl MapData {
    fn get(&self, k: &V) -> Option<&V> { self.idx.get(&mk(k)).and_then(|&i| self.ents[i].as_ref()).map(|e| &e.1) }
    fn set(&mut self, k: V, v: V) {
        let key = mk(&k);
        if let Some(&i) = self.idx.get(&key) { self.ents[i].as_mut().unwrap().1 = v; return; }
        let k = if let V::F(f) = k { if f == 0.0 { V::F(0.0) } else { V::F(f) } } else { k };
        self.idx.insert(key, self.ents.len()); self.ents.push(Some((k, v))); self.live += 1;
    }
    fn del(&mut self, k: &V) -> bool {
        match self.idx.remove(&mk(k)) { Some(i) => { self.ents[i] = None; self.live -= 1; if self.ents.len() > 32 && self.live * 2 < self.ents.len() { self.compact() } true } None => false }
    }
    fn compact(&mut self) {
        self.ents.retain(|e| e.is_some()); self.idx.clear();
        for (i, e) in self.ents.iter().enumerate() { self.idx.insert(mk(&e.as_ref().unwrap().0), i); }
    }
    fn items(&self) -> Vec<(V, V)> { self.ents.iter().flatten().cloned().collect() }
}

const FROZEN: u32 = u32::MAX; const NOEXT: u32 = u32::MAX - 1;
fn new_o(proto: &V, kind: Kind) -> V { V::O(Rc::new(RefCell::new(Obj { props: Vec::new(), proto: proto.clone(), kind, hidden: Vec::new() }))) }
fn callable(v: &V) -> bool { match v { V::C(_) | V::Nat(_) => true, V::O(o) => matches!(o.borrow().kind, Kind::Fn(_) | Kind::Bound(_) | Kind::NatD(..)), _ => false } }
fn is_index(s: &str) -> bool { !s.is_empty() && s.len() < 11 && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0')) && s.parse::<u64>().map_or(false, |x| x < u32::MAX as u64) }
fn str_to_num(s: &str) -> f64 {
    let t = s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    if t.is_empty() { return 0.0; }
    let b = t.as_bytes();
    if b.len() > 2 && b[0] == b'0' {
        let r = match b[1] | 0x20 { b'x' => 16, b'o' => 8, b'b' => 2, _ => 0 };
        if r > 0 { return t[2..].chars().try_fold(0f64, |acc, c| c.to_digit(r).map(|d| acc * r as f64 + d as f64)).unwrap_or(f64::NAN); }
    }
    match t { "Infinity" | "+Infinity" => return f64::INFINITY, "-Infinity" => return f64::NEG_INFINITY, _ => {} }
    if t.bytes().any(|c| !matches!(c, b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')) { return f64::NAN; }
    t.parse().unwrap_or(f64::NAN)
}
fn radix_str(f: f64, r: u32) -> String {
    if r == 10 || !f.is_finite() { return num_str(f); }
    let neg = f < 0.0; let x = f.abs(); let mut ip = x.trunc(); let mut fp = x - ip;
    let dig = |d: u32| std::char::from_digit(d, r).unwrap();
    let mut s = Vec::new();
    if ip == 0.0 { s.push('0'); }
    while ip >= 1.0 { let d = (ip % r as f64) as u32; s.push(dig(d)); ip = (ip / r as f64).trunc(); }
    s.reverse();
    let mut out: String = s.into_iter().collect();
    if fp > 0.0 { out.push('.'); let mut n = 0; while fp > 0.0 && n < 52 { fp *= r as f64; let d = fp.trunc(); out.push(dig(d as u32)); fp -= d; n += 1; } }
    if neg { format!("-{}", out) } else { out }
}
fn to_fixed(x: f64, d: usize) -> String {
    if !x.is_finite() || x.abs() >= 1e21 { return num_str(x); }
    if x < 0.0 { return format!("-{}", to_fixed(-x, d)); }
    let y = x * 10f64.powi(d as i32);
    if y.fract() == 0.5 && y < 4.0e15 { let n = (y.trunc() + 1.0) as u64; let s = format!("{:0w$}", n, w = d + 1); return if d == 0 { s } else { format!("{}.{}", &s[..s.len() - d], &s[s.len() - d..]) }; }
    format!("{:.*}", d, x)
}
fn days_to_civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468; let era = if z >= 0 { z } else { z - 146096 } / 146097; let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365; let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
fn json_quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"), '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
trait Unit: Copy + Ord + Into<u32> { fn pat(v: &V) -> Vec<Self>; fn mk(s: &[Self]) -> V; fn sp() -> Self; }
impl Unit for u16 { fn pat(v: &V) -> Vec<u16> { u16s(v) } fn mk(s: &[u16]) -> V { mkstr(s) } fn sp() -> u16 { 32 } }
// u8 — только для строк латиницей (вызывающий проверил, что и строка, и аргументы ASCII)
impl Unit for u8 { fn pat(v: &V) -> Vec<u8> { match v { V::S(s) => s.as_bytes().to_vec(), v => to_s(v).as_bytes().to_vec() } } fn mk(s: &[u8]) -> V { V::S(std::str::from_utf8(s).unwrap_or("").into()) } fn sp() -> u8 { 32 } }
fn find_u<T: PartialEq>(h: &[T], n: &[T], from: usize) -> Option<usize> {
    if n.is_empty() { return if from <= h.len() { Some(from) } else { None }; }
    if n.len() > h.len() { return None; }
    (from..=h.len() - n.len()).find(|&i| &h[i..i + n.len()] == n)
}
fn str_native<T: Unit>(n: Nat, s: &[T], st: &str, args: &[V]) -> V {
    use Nat::*;
    let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
    let len = s.len();
    match n {
        IndexOf => { let from = rel(args.get(1), len, 0); V::F(find_u(s, &T::pat(&a(0)), from).map_or(-1.0, |i| i as f64)) }
        LastIndexOf => {
            let p = T::pat(&a(0)); let from = match args.get(1).map(to_n) { Some(f) if !f.is_nan() => (f.max(0.0) as usize).min(len), _ => len };
            if p.len() > len { return V::F(-1.0); }
            V::F((0..=from.min(len - p.len())).rev().find(|&i| s[i..i + p.len()] == p[..]).map_or(-1.0, |i| i as f64))
        }
        Includes => V::B(find_u(s, &T::pat(&a(0)), rel(args.get(1), len, 0)).is_some()),
        Slice => { let (b, e) = (rel(args.first(), len, 0), rel(args.get(1), len, len)); if b < e { T::mk(&s[b..e]) } else { V::S("".into()) } }
        Substring => {
            let c = |x: Option<&V>, d: usize| match x { None | Some(V::U) => d, Some(v) => { let f = to_n(v); if f.is_nan() || f < 0.0 { 0 } else { (f as usize).min(len) } } };
            let (x, y) = (c(args.first(), 0), c(args.get(1), len)); T::mk(&s[x.min(y)..x.max(y)])
        }
        Substr => {
            let b = rel(args.first(), len, 0);
            let l = match args.get(1) { None | Some(V::U) => len - b, Some(v) => { let f = to_n(v); if f.is_nan() || f <= 0.0 { 0 } else { (f as usize).min(len - b) } } };
            T::mk(&s[b..b + l])
        }
        ToLower => V::S(st.to_lowercase().into()), ToUpper => V::S(st.to_uppercase().into()),
        Trim => V::S(st.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}').into()),
        TrimStart => V::S(st.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}').into()),
        TrimEnd => V::S(st.trim_end_matches(|c: char| c.is_whitespace() || c == '\u{feff}').into()),
        CharAt => { let i = args.first().map_or(0.0, to_n); let i = if i.is_nan() { 0.0 } else { i.trunc() }; if i >= 0.0 && (i as usize) < len { T::mk(&s[i as usize..i as usize + 1]) } else { V::S("".into()) } }
        CharCodeAt => { let i = args.first().map_or(0.0, to_n); let i = if i.is_nan() { 0.0 } else { i.trunc() }; if i >= 0.0 && (i as usize) < len { V::F(s[i as usize].into() as f64) } else { V::F(f64::NAN) } }
        CodePointAt => {
            let i = args.first().map_or(0.0, to_n); let i = if i.is_nan() { 0.0 } else { i.trunc() };
            if i < 0.0 || i as usize >= len { return V::U; }
            let i = i as usize; let c: u32 = s[i].into();
            if (0xd800..0xdc00).contains(&c) && i + 1 < len && (0xdc00..0xe000).contains(&(s[i + 1].into())) { V::F((((c - 0xd800) << 10) + (Into::<u32>::into(s[i + 1]) - 0xdc00) + 0x10000) as f64) } else { V::F(c as f64) }
        }
        At => { let i = to_n(&a(0)); let i = if i.is_nan() { 0.0 } else { i.trunc() }; let i = if i < 0.0 { i + len as f64 } else { i }; if i >= 0.0 && (i as usize) < len { T::mk(&s[i as usize..i as usize + 1]) } else { V::U } }
        StartsWith => { let p = T::pat(&a(0)); let at = rel(args.get(1), len, 0); V::B(s[at..].starts_with(&p)) }
        EndsWith => { let p = T::pat(&a(0)); let e = rel(args.get(1), len, len); V::B(s[..e].ends_with(&p)) }
        PadStart | PadEnd => {
            let want = to_n(&a(0)); let want = if want.is_nan() { 0 } else { want as usize };
            let fill = match a(1) { V::U => vec![T::sp()], v => T::pat(&v) };
            if want <= len || fill.is_empty() { return T::mk(s); }
            let pad: Vec<T> = fill.iter().cycle().take(want - len).copied().collect();
            let mut out = Vec::with_capacity(want);
            if n == PadStart { out.extend(&pad); out.extend(s); } else { out.extend(s); out.extend(&pad); }
            T::mk(&out)
        }
        Repeat => { let k = to_n(&a(0)); if k < 0.0 || k.is_infinite() { return V::U; } V::S(st.repeat(if k.is_nan() { 0 } else { k as usize }).into()) }
        LocaleCompare => { let o = T::pat(&a(0)); V::F(match s.cmp(&o[..]) { std::cmp::Ordering::Less => -1.0, std::cmp::Ordering::Equal => 0.0, _ => 1.0 }) }
        Concat => { let mut out = st.to_string(); for x in args { push_s(&mut out, x); } V::S(out.into()) }
        Normalize | StrValue => V::S(st.into()),
        _ => V::U,
    }
}

impl VM {
    fn ks(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.key_id.get(s) { return i; }
        self.key(s.into())
    }
    fn sym_key(&self, k: u32) -> bool { self.keys[k as usize].starts_with('\u{1}') }
    fn throw_err(&mut self, kind: u8, msg: &str) -> V {
        let e = self.make_err(kind, msg); self.exc = Some(e); V::U
    }
    fn make_err(&mut self, kind: u8, msg: &str) -> V {
        let p = self.pr.errs[kind as usize].clone();
        let e = new_o(&p, Kind::Err);
        let km = self.kk.message; let kst = self.ks("stack");
        let name = to_s(&self.get_prop(&p, self.kk.name));
        if let V::O(o) = &e { let mut o = o.borrow_mut(); o.props.push((km, V::S(msg.into()))); o.props.push((kst, V::S(format!("{}: {}\n    at <jsvm>", name, msg).into()))); o.hidden.push(km); o.hidden.push(kst); }
        e
    }
    fn call_fn(&mut self, f: &V, this: V, args: Vec<V>) -> Option<V> {
        let n = args.len(); self.st.extend(args);
        let r = self.invoke(f.clone(), this, n);
        if self.exc.is_some() { None } else { Some(r) }
    }
    fn to_prim(&mut self, v: &V, string: bool) -> V {
        match v {
            V::O(o) => {
                match &o.borrow().kind { Kind::Date(t) if !string => return V::F(*t), Kind::Prim(p) => return p.clone(), _ => {} }
                let order = if string { [self.kk.tostring, self.kk.valueof] } else { [self.kk.valueof, self.kk.tostring] };
                for k in order {
                    let f = self.get_prop(v, k);
                    if self.exc.is_some() { return V::U; }
                    if callable(&f) {
                        match self.call_fn(&f, v.clone(), vec![]) { None => return V::U, Some(r) if !matches!(r, V::O(_) | V::C(_)) => return r, _ => {} }
                    }
                }
                self.throw_err(1, "Cannot convert object to primitive value")
            }
            V::C(_) => V::S("function () { [native code] }".into()),
            V::A(_) => V::S(self.to_str(v)),
            V::Re(_) => V::S(to_s(v)),
            _ => v.clone(),
        }
    }
    // строка латиницей → None, иначе её единицы UTF-16; для длинной строки ответ запоминается (одна запись)
    fn wide_of(&mut self, st: &Rc<str>) -> Option<Rc<[u16]>> {
        if st.len() < 256 { return if st.is_ascii() { None } else { Some(st.encode_utf16().collect::<Vec<u16>>().into()) }; }
        if let Some((k, w)) = &self.scache { if Rc::ptr_eq(k, st) { return w.clone(); } }
        let w: Option<Rc<[u16]>> = if st.is_ascii() { None } else { Some(st.encode_utf16().collect::<Vec<u16>>().into()) };
        self.scache = Some((st.clone(), w.clone()));
        w
    }
    fn to_str(&mut self, v: &V) -> Rc<str> {
        match v {
            V::S(s) => s.clone(),
            V::O(_) => { let p = self.to_prim(v, true); to_s(&p) }
            V::A(a) => {
                let items = a.borrow().clone(); let mut out = String::new();
                for (i, x) in items.iter().enumerate() { if i > 0 { out.push(',') } match x { V::U | V::H | V::N => {} x => out.push_str(&self.to_str(x)) } }
                out.into()
            }
            V::Sym(k) => format!("Symbol({})", self.sym_desc(*k)).into(),
            v => to_s(v),
        }
    }
    fn num(&mut self, v: &V) -> f64 { match v { V::O(_) => { let p = self.to_prim(v, false); to_n(&p) } V::A(_) => { let s = self.to_str(v); str_to_num(&s) } v => to_n(v) } }
    fn sym_desc(&self, k: u32) -> String { let s = &self.keys[k as usize][1..]; match s.find(':') { Some(i) if !s.starts_with("Symbol.") => s[i + 1..].to_string(), _ => s.to_string() } }
    fn bin_slow(&mut self, op: u32, a: &V, b: &V) -> V {
        if op == 39 { return self.op_in(a, b); }
        if op == 40 { return self.op_instanceof(a, b); }
        let obj = |v: &V| matches!(v, V::O(_) | V::C(_) | V::A(_) | V::Re(_));
        let nul = |v: &V| matches!(v, V::U | V::N);
        let conv = match op { 9 | 10 => obj(a) != obj(b) && !nul(a) && !nul(b), 11 | 12 => false, _ => obj(a) || obj(b) };
        if conv {
            let (a, b) = (a.clone(), b.clone());
            // подсказка «default»: у Date она строковая
            let dh = |v: &V| matches!(op, 0 | 9 | 10) && matches!(v, V::O(o) if matches!(o.borrow().kind, Kind::Date(_)));
            let (ha, hb) = (dh(&a), dh(&b));
            let pa = self.to_prim(&a, ha); if self.exc.is_some() { return V::U; }
            let pb = self.to_prim(&b, hb); if self.exc.is_some() { return V::U; }
            return binop_slow(op, &pa, &pb);
        }
        if op == 0 && (matches!(a, V::A(_)) || matches!(b, V::A(_))) {
            let (x, y) = (self.to_str(a), self.to_str(b)); let mut s = String::with_capacity(x.len() + y.len()); s.push_str(&x); s.push_str(&y); return V::S(s.into());
        }
        binop_slow(op, a, b)
    }
    fn proto_of(&self, v: &V) -> V {
        match v {
            V::O(o) => o.borrow().proto.clone(),
            V::C(c) => c.obj.get().map_or(self.pr.function.clone(), |o| o.borrow().proto.clone()),
            V::A(_) => self.pr.array.clone(), V::Nat(_) => self.pr.function.clone(), V::Re(r) => r.obj.get().map_or(self.pr.regexp.clone(), |o| o.borrow().proto.clone()),
            V::S(_) => self.pr.string.clone(), V::F(_) => self.pr.number.clone(), V::B(_) => self.pr.boolean.clone(), V::Big(_) => self.pr.bigint.clone(), V::Sym(_) => self.pr.symbol.clone(),
            _ => V::N,
        }
    }
    fn op_instanceof(&mut self, v: &V, f: &V) -> V {
        if !callable(f) { return self.throw_err(1, "Right-hand side of 'instanceof' is not callable"); }
        let f = match f { V::O(o) => match &o.borrow().kind { Kind::Bound(b) => b.0.clone(), _ => f.clone() }, _ => f.clone() };
        let p = self.get_prop(&f, self.kk.prototype);
        if !matches!(v, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { return V::B(false); }
        let mut q = self.proto_of(v);
        for _ in 0..10000 { if matches!(q, V::N | V::U) { break; } if seq_eq(&q, &p) { return V::B(true); } q = self.proto_of(&q); }
        V::B(false)
    }
    fn has_prop(&mut self, o: &V, k: u32) -> bool {
        let mut p = o.clone();
        for _ in 0..10000 {
            if self.own_has(&p, k) { return true; }
            p = self.proto_of(&p); if matches!(p, V::N | V::U) { return false; }
        }
        false
    }
    fn own_has(&mut self, o: &V, k: u32) -> bool {
        match o {
            V::O(m) => m.borrow().props.iter().any(|(x, _)| *x == k),
            V::C(c) => k == self.kk.prototype || c.obj.get().map_or(false, |m| m.borrow().props.iter().any(|(x, _)| *x == k)),
            V::Re(r) => &*self.keys[k as usize] == "lastIndex" || r.obj.get().map_or(false, |m| m.borrow().props.iter().any(|(x, _)| *x == k)),
            V::A(a) => k == self.k_length || { let s = &self.keys[k as usize]; is_index(s) && s.parse::<usize>().ok().and_then(|i| a.borrow().get(i).map(|x| !matches!(x, V::H))).unwrap_or(false) } || self.arr_extra(a).map_or(false, |ps| ps.iter().any(|(x, _)| *x == k)),
            V::S(s) => k == self.k_length || { let t = &self.keys[k as usize]; is_index(t) && t.parse::<usize>().unwrap() < s.encode_utf16().count() },
            _ => false,
        }
    }
    fn op_in(&mut self, k: &V, o: &V) -> V {
        if !matches!(o, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { return self.throw_err(1, "Cannot use 'in' operator to search for a key in a non-object"); }
        let kid = match self.elem_key(k) { Ok(i) => { if let V::A(a) = o { return V::B(a.borrow().get(i).map_or(false, |x| !matches!(x, V::H))); } self.ks(&i.to_string()) } Err(k) => k };
        V::B(self.has_prop(o, kid))
    }
    fn arr_extra(&self, a: &Rc<RefCell<Vec<V>>>) -> Option<&Vec<(u32, V)>> {
        if self.arr_props.is_empty() { return None; }
        self.arr_props.get(&(Rc::as_ptr(a) as usize)).map(|e| &e.1)
    }
    fn arr_set_extra(&mut self, a: &Rc<RefCell<Vec<V>>>, k: u32, v: V) {
        if self.arr_props.len() > self.arr_props_gc { self.arr_props.retain(|_, e| e.0.strong_count() > 0); self.arr_props_gc = self.arr_props.len() * 2 + 1024; }
        let e = self.arr_props.entry(Rc::as_ptr(a) as usize).or_insert_with(|| (Rc::downgrade(a), Vec::new()));
        match e.1.iter_mut().find(|(x, _)| *x == k) { Some(x) => x.1 = v, None => e.1.push((k, v)) }
    }
    // объект, в котором лежат свойства функции (создаётся при первой записи)
    fn reobj(&self, r: &Rc<ReObj>) -> Rc<RefCell<Obj>> {
        r.obj.get_or_init(|| Rc::new(RefCell::new(Obj { props: Vec::new(), proto: self.pr.regexp.clone(), kind: Kind::Plain, hidden: Vec::new() }))).clone()
    }
    fn fobj(&self, c: &Rc<Clo>) -> Rc<RefCell<Obj>> {
        c.obj.get_or_init(|| Rc::new(RefCell::new(Obj { props: Vec::new(), proto: self.pr.function.clone(), kind: Kind::Plain, hidden: Vec::new() }))).clone()
    }
    fn fn_prototype(&mut self, c: &Rc<Clo>) -> V {
        let o = self.fobj(c); let kp = self.kk.prototype;
        if let Some((_, v)) = o.borrow().props.iter().find(|(x, _)| *x == kp) { return v.clone(); }
        let p = new_o(&self.pr.object, Kind::Plain);
        if let V::O(pm) = &p { let kc = self.kk.constructor; pm.borrow_mut().props.push((kc, V::C(c.clone()))); pm.borrow_mut().hidden.push(kc); }
        let mut ob = o.borrow_mut(); ob.props.push((kp, p.clone())); ob.hidden.push(kp);
        p
    }
    fn call_getter(&mut self, g: V, recv: &V) -> V { if matches!(g, V::U) { return V::U; } self.call_fn(&g, recv.clone(), vec![]).unwrap_or(V::U) }
    fn find_setter(&self, o: &V, k: u32) -> Option<V> {
        let mut p = self.proto_of(o);
        for _ in 0..1000 {
            let nx = match &p {
                V::O(m) => { let mb = m.borrow(); if let Some((_, v)) = mb.props.iter().find(|(x, _)| *x == k) { return if let V::Acc(a) = v { Some(a.1.clone()) } else { None }; } mb.proto.clone() }
                V::C(c) => match c.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.function.clone() },
                _ => return None,
            };
            p = nx;
        }
        None
    }
    fn define_own(&mut self, o: &V, k: u32, v: V, hidden: bool) {
        let m = match o { V::O(m) => m.clone(), V::C(c) => self.fobj(c), V::Re(r) => self.reobj(r), V::A(a) => { let a = a.clone(); return self.set_elem(&V::A(a), &V::S(self.keys[k as usize].clone()), v); } _ => return };
        let mut mb = m.borrow_mut();
        match mb.props.iter_mut().find(|(x, _)| *x == k) { Some(x) => x.1 = v, None => mb.props.push((k, v)) }
        if hidden { if !mb.hidden.contains(&k) { mb.hidden.push(k) } } else { mb.hidden.retain(|x| *x != k) }
    }
    // собственные ключи: целые по возрастанию, затем строки в порядке добавления; символьные пропускаются
    fn own_keys(&mut self, o: &V, enum_only: bool) -> Vec<u32> {
        let raw: Vec<u32> = match o {
            V::O(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() }
            V::C(c) => match c.obj.get() { Some(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() } None => vec![] },
            V::Re(r) => match r.obj.get() { Some(m) => { let mb = m.borrow(); mb.props.iter().map(|(k, _)| *k).filter(|k| !enum_only || !mb.hidden.contains(k)).collect() } None => vec![] },
            V::A(a) => { let idx: Vec<usize> = a.borrow().iter().enumerate().filter(|(_, x)| !matches!(x, V::H)).map(|(i, _)| i).collect(); let mut v: Vec<u32> = idx.into_iter().map(|i| self.ks(&i.to_string())).collect(); if let Some(ps) = self.arr_extra(a) { v.extend(ps.iter().map(|x| x.0)) } if !enum_only { v.push(self.k_length) } v }
            V::S(s) => (0..s.encode_utf16().count()).map(|i| self.ks(&i.to_string())).collect(),
            _ => vec![],
        };
        let mut ints: Vec<(u64, u32)> = Vec::new(); let mut rest = Vec::new();
        for k in raw { if self.sym_key(k) { continue; } let s = &self.keys[k as usize]; if is_index(s) { ints.push((s.parse().unwrap(), k)) } else { rest.push(k) } }
        if ints.is_empty() { return rest; }
        ints.sort(); let mut out: Vec<u32> = ints.into_iter().map(|x| x.1).collect(); out.extend(rest); out
    }
    fn for_in_keys(&mut self, o: &V) -> Vec<V> {
        if let V::A(a) = o { if self.arr_extra(a).is_none() { return (0..a.borrow().len()).map(|i| V::S(i.to_string().into())).collect(); } }
        let mut seen: FxHashSet<u32> = FxHashSet::default(); let mut out = Vec::new(); let mut p = o.clone();
        for _ in 0..1000 {
            if matches!(p, V::U | V::N) { break; }
            let all = self.own_keys(&p, false); let en = self.own_keys(&p, true);
            for k in all { if seen.insert(k) && en.contains(&k) { out.push(V::S(self.keys[k as usize].clone())) } }
            p = self.proto_of(&p);
        }
        out
    }
    fn mk_iter(&self, xs: Vec<V>) -> V { new_o(&self.pr.iter, Kind::Iter(xs, 0)) }
    fn iter_result(&self, v: V, done: bool) -> V {
        V::O(Rc::new(RefCell::new(Obj { props: vec![(self.kk.value, v), (self.kk.done, V::B(done))], proto: self.pr.object.clone(), kind: Kind::Plain, hidden: Vec::new() })))
    }
    // всё, что отдаёт перебор for-of / Array.from / spread
    fn iterate(&mut self, v: &V) -> Option<Vec<V>> {
        match v {
            V::A(a) => return Some(a.borrow().iter().map(unh).collect()),
            V::S(s) => return Some(s.chars().map(|c| V::S(c.to_string().into())).collect()),
            V::O(o) => {
                let mut ob = o.borrow_mut();
                match &mut ob.kind {
                    Kind::Map(m) => return Some(m.items().into_iter().map(|(k, v)| arr(vec![k, v])).collect()),
                    Kind::Set(m) => return Some(m.items().into_iter().map(|(k, _)| k).collect()),
                    Kind::Iter(xs, i) => { let r = xs[*i..].to_vec(); *i = xs.len(); return Some(r); }
                    Kind::Typed(t) => return Some(t.values().into_iter().map(V::F).collect()),
                    _ => {}
                }
            }
            _ => {}
        }
        let f = if matches!(v, V::U | V::N) { V::U } else { self.get_prop(v, self.kk.iter) };
        if self.exc.is_some() { return None; }
        if !callable(&f) { self.throw_err(1, &format!("{} is not iterable", to_s(v))); return None; }
        let it = self.call_fn(&f, v.clone(), vec![])?;
        if let V::O(o) = &it { if let Kind::Iter(xs, i) = &mut o.borrow_mut().kind { let r = xs[*i..].to_vec(); *i = xs.len(); return Some(r); } }
        let nx = self.get_prop(&it, self.kk.next); if self.exc.is_some() { return None; }
        let mut out = Vec::new();
        for _ in 0..50_000_000 {
            let r = self.call_fn(&nx, it.clone(), vec![])?;
            let d = self.get_prop(&r, self.kk.done); if self.exc.is_some() { return None; }
            if truthy(&d) { break; }
            out.push(self.get_prop(&r, self.kk.value)); if self.exc.is_some() { return None; }
        }
        Some(out)
    }
    fn arr_like(&mut self, v: &V) -> Option<Vec<V>> {
        match v {
            V::A(a) => Some(a.borrow().clone()),
            V::O(_) if ta_of(v).is_some() => Some(ta_of(v).unwrap().values().into_iter().map(V::F).collect()),
            V::O(_) => {
                let l = self.get_prop(v, self.k_length); let n = self.num(&l); let n = if n.is_nan() { 0 } else { n as usize };
                let mut out = Vec::with_capacity(n.min(1 << 20));
                for i in 0..n { out.push(self.get_elem(v, &V::F(i as f64))); if self.exc.is_some() { return None; } }
                Some(out)
            }
            V::S(s) => Some(s.encode_utf16().map(|u| mkstr(&[u])).collect()),
            _ => Some(vec![]),
        }
    }
    fn cmpv(&mut self, f: &V, a: &V, b: &V) -> std::cmp::Ordering {
        use std::cmp::Ordering::*;
        if self.exc.is_some() { return Equal; }
        match (a, b) { (V::U, V::U) => return Equal, (V::U, _) => return Greater, (_, V::U) => return Less, _ => {} }
        if matches!(f, V::U) {
            if let (V::F(x), V::F(y)) = (a, b) { if x == y { return Equal; } }
            let (x, y) = (self.to_str(a), self.to_str(b));
            return x.encode_utf16().cmp(y.encode_utf16());
        }
        let r = self.call_fn(f, V::U, vec![a.clone(), b.clone()]).map_or(0.0, |r| self.num(&r));
        if r < 0.0 { Less } else if r > 0.0 { Greater } else { Equal }
    }
    fn msort(&mut self, v: Vec<V>, f: &V) -> Vec<V> {
        if v.len() <= 1 { return v; }
        if v.len() <= 8 {
            let mut v = v;
            for i in 1..v.len() { let mut j = i; while j > 0 && self.cmpv(f, &v[j - 1], &v[j]) == std::cmp::Ordering::Greater { v.swap(j - 1, j); j -= 1; } }
            return v;
        }
        let mut v = v; let right = v.split_off(v.len() / 2);
        let (l, r) = (self.msort(v, f), self.msort(right, f));
        let mut out = Vec::with_capacity(l.len() + r.len());
        let (mut li, mut ri) = (l.into_iter().peekable(), r.into_iter().peekable());
        loop {
            match (li.peek(), ri.peek()) {
                (Some(x), Some(y)) => { if self.cmpv(f, x, y) == std::cmp::Ordering::Greater { out.push(ri.next().unwrap()) } else { out.push(li.next().unwrap()) } }
                (Some(_), None) => out.push(li.next().unwrap()), (None, Some(_)) => out.push(ri.next().unwrap()), (None, None) => break,
            }
        }
        out
    }
    fn flat_into(&self, xs: &[V], depth: f64, out: &mut Vec<V>) {
        for x in xs { match x { V::A(a) if depth >= 1.0 => { let inner = a.borrow().clone(); self.flat_into(&inner, depth - 1.0, out) } x => out.push(x.clone()) } }
    }
    fn arr_native(&mut self, n: Nat, this: &V, args: &[V]) -> Option<V> {
        use Nat::*;
        let V::A(arc) = this else { return None };
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        let len = arc.borrow().len();
        Some(match n {
            Push => { let mut v = arc.borrow_mut(); v.extend_from_slice(args); V::F(v.len() as f64) }
            Pop => arc.borrow_mut().pop().unwrap_or(V::U),
            Shift => { let mut v = arc.borrow_mut(); if v.is_empty() { V::U } else { v.remove(0) } }
            Unshift => { let mut v = arc.borrow_mut(); v.splice(0..0, args.iter().cloned()); V::F(v.len() as f64) }
            Slice => { let v = arc.borrow(); let (b, e) = (rel(args.first(), len, 0), rel(args.get(1), len, len)); arr(if b < e { v[b..e].to_vec() } else { vec![] }) }
            Splice => {
                let st = rel(args.first(), len, 0);
                let dc = match args.len() { 0 => 0, 1 => len - st, _ => { let f = self.num(&args[1]); if f.is_nan() || f < 0.0 { 0 } else { (f as usize).min(len - st) } } };
                let removed: Vec<V> = arc.borrow_mut().splice(st..st + dc, args.iter().skip(2).cloned()).collect(); arr(removed)
            }
            Concat => { let mut v = arc.borrow().clone(); for x in args { match x { V::A(y) => v.extend(y.borrow().iter().cloned()), x => v.push(x.clone()) } } arr(v) }
            Join | ArrToString => {
                let sep: Rc<str> = match (n, a(0)) { (Join, V::U) | (ArrToString, _) => ",".into(), (_, s) => self.to_str(&s) };
                let items = arc.borrow().clone(); let mut out = String::new();
                for (i, x) in items.iter().enumerate() {
                    if i > 0 { out.push_str(&sep) }
                    match x { V::U | V::H | V::N => {} V::S(s) => out.push_str(s), V::F(_) | V::B(_) => push_s(&mut out, x), x => { let s = self.to_str(x); if self.exc.is_some() { return Some(V::U); } out.push_str(&s) } }
                }
                V::S(out.into())
            }
            Reverse => { arc.borrow_mut().reverse(); this.clone() }
            Sort => {
                let f = a(0); if !matches!(f, V::U) && !callable(&f) { return Some(self.throw_err(1, "The comparison function must be either a function or undefined")); }
                let (v, hs): (Vec<V>, Vec<V>) = arc.borrow().iter().cloned().partition(|x| !matches!(x, V::H)); let mut v = self.msort(v, &f); if self.exc.is_some() { return Some(V::U); } v.extend(hs); *arc.borrow_mut() = v; this.clone()
            }
            IndexOf => { let from = rel(args.get(1), len, 0); V::F(arc.borrow().iter().skip(from).position(|x| !matches!(x, V::H) && seq_eq(x, &a(0))).map_or(-1.0, |i| (i + from) as f64)) }
            LastIndexOf => {
                if len == 0 { return Some(V::F(-1.0)); }
                let from = match args.get(1) { None => len as f64 - 1.0, Some(v) => { let f = to_n(v).trunc(); if f < 0.0 { len as f64 + f } else { f.min(len as f64 - 1.0) } } };
                if from < 0.0 { return Some(V::F(-1.0)); }
                V::F(arc.borrow()[..=from as usize].iter().rposition(|x| seq_eq(x, &a(0))).map_or(-1.0, |i| i as f64))
            }
            Includes => { let from = rel(args.get(1), len, 0); let t = a(0); V::B(arc.borrow().iter().skip(from).map(unh).any(|x| seq_eq(&x, &t) || matches!((x, &t), (V::F(p), V::F(q)) if p.is_nan() && q.is_nan()))) }
            At => { let i = to_n(&a(0)); let i = if i.is_nan() { 0.0 } else { i.trunc() }; let i = if i < 0.0 { i + len as f64 } else { i }; if i >= 0.0 && (i as usize) < len { arc.borrow()[i as usize].clone() } else { V::U } }
            Fill => { let (b, e) = (rel(args.get(1), len, 0), rel(args.get(2), len, len)); let v = a(0); for x in arc.borrow_mut()[b.min(e)..e].iter_mut() { *x = v.clone(); } this.clone() }
            Keys => self.mk_iter((0..len).map(|i| V::F(i as f64)).collect()),
            Values => self.mk_iter(arc.borrow().iter().map(unh).collect()),
            Entries => self.mk_iter(arc.borrow().iter().enumerate().map(|(i, x)| arr(vec![V::F(i as f64), unh(x)])).collect()),
            Flat => { let d = match a(0) { V::U => 1.0, v => to_n(&v) }; let items = arc.borrow().clone(); let mut out = Vec::new(); self.flat_into(&items, d, &mut out); arr(out) }
            ForEach | Map | Filter | ASome | Every | Find | FindIndex | FindLast | FindLastIndex | FlatMap => {
                let f = a(0); if !callable(&f) { return Some(self.throw_err(1, &format!("{} is not a function", to_s(&f)))); }
                let th = a(1); let mut out = Vec::new();
                let rev = matches!(n, FindLast | FindLastIndex);
                for j in 0..len {
                    let i = if rev { len - 1 - j } else { j };
                    let got = arc.borrow().get(i).cloned();
                    let fnd = matches!(n, Find | FindIndex | FindLast | FindLastIndex);
                    let got = match got { Some(V::H) if fnd => Some(V::U), Some(V::H) => { if n == Map { out.push(V::H); } continue } g => g };
                    let Some(x) = got.or_else(|| if matches!(n, Find | FindIndex | FindLast | FindLastIndex) { Option::Some(V::U) } else { None }) else { continue };
                    let Some(r) = self.call_fn(&f, th.clone(), vec![x.clone(), V::F(i as f64), this.clone()]) else { return Some(V::U) };
                    match n {
                        Map => out.push(r),
                        FlatMap => match r { V::A(y) => out.extend(y.borrow().iter().cloned()), r => out.push(r) },
                        Filter => if truthy(&r) { out.push(x) },
                        ASome => if truthy(&r) { return Some(V::B(true)) },
                        Every => if !truthy(&r) { return Some(V::B(false)) },
                        Find | FindLast => if truthy(&r) { return Some(x) },
                        FindIndex | FindLastIndex => if truthy(&r) { return Some(V::F(i as f64)) },
                        _ => {}
                    }
                }
                match n { Map | Filter | FlatMap => arr(out), ASome => V::B(false), Every => V::B(true), FindIndex | FindLastIndex => V::F(-1.0), _ => V::U }
            }
            Reduce | ReduceRight => {
                let f = a(0); if !callable(&f) { return Some(self.throw_err(1, "reduce callback is not a function")); }
                let idx: Vec<usize> = if n == Reduce { (0..len).collect() } else { (0..len).rev().collect() };
                let it = idx.into_iter();
                let mut it = it.filter(|&i| !matches!(arc.borrow().get(i), Some(V::H))).collect::<Vec<_>>().into_iter();
                let mut acc = if args.len() > 1 { a(1) } else { match it.next() { Some(i) => arc.borrow()[i].clone(), None => return Some(self.throw_err(1, "Reduce of empty array with no initial value")) } };
                for i in it {
                    let Some(x) = arc.borrow().get(i).cloned() else { continue };
                    let Some(r) = self.call_fn(&f, V::U, vec![acc, x, V::F(i as f64), this.clone()]) else { return Some(V::U) };
                    acc = r;
                }
                acc
            }
            _ => return None,
        })
    }
    fn obj_tag(&self, v: &V) -> &'static str {
        match v {
            V::U => "Undefined", V::N => "Null", V::A(_) => "Array", V::S(_) => "String", V::F(_) => "Number", V::B(_) => "Boolean",
            V::C(_) | V::Nat(_) => "Function", V::Re(_) => "RegExp", V::Sym(_) => "Symbol",
            V::O(o) => match &o.borrow().kind { Kind::Fn(_) | Kind::Bound(_) | Kind::NatD(..) => "Function", Kind::Promise(_) => "Promise", Kind::Err => "Error", Kind::Date(_) => "Date", Kind::Map(_) => "Map", Kind::Set(_) => "Set", Kind::Iter(..) => "Array Iterator", _ => "Object" },
            _ => "Object",
        }
    }
    fn descriptor(&mut self, o: &V, k: u32) -> V {
        let found: Option<(V, bool)> = match o {
            V::O(m) => { let mb = m.borrow(); mb.props.iter().find(|(x, _)| *x == k).map(|(_, v)| (v.clone(), !mb.hidden.contains(&k))) }
            V::C(c) => { if k == self.kk.prototype { Some((self.fn_prototype(c), false)) } else { c.obj.get().and_then(|m| { let mb = m.borrow(); mb.props.iter().find(|(x, _)| *x == k).map(|(_, v)| (v.clone(), !mb.hidden.contains(&k))) }) } }
            V::A(_) | V::S(_) => if self.own_has(o, k) { let v = self.get_prop(o, k); Some((v, k != self.k_length)) } else { None },
            _ => None,
        };
        let Some((v, en)) = found else { return V::U };
        let d = new_o(&self.pr.object, Kind::Plain);
        let (kv, kg, kset, ke, kc, kw) = (self.kk.value, self.kk.get, self.kk.set, self.kk.enumerable, self.kk.configurable, self.kk.writable);
        if let V::O(dm) = &d {
            let mut dm = dm.borrow_mut();
            match v { V::Acc(acc) => { dm.props.push((kg, acc.0.clone())); dm.props.push((kset, acc.1.clone())); } v => { dm.props.push((kv, v)); dm.props.push((kw, V::B(true))); } }
            dm.props.push((ke, V::B(en))); dm.props.push((kc, V::B(true)));
        }
        d
    }
    fn define_by_desc(&mut self, o: &V, k: u32, d: &V) {
        if !matches!(d, V::O(_)) { self.throw_err(1, "Property description must be an object"); return; }
        let (kg, kset, kv, ke) = (self.kk.get, self.kk.set, self.kk.value, self.kk.enumerable);
        let hg = self.has_prop(d, kg); let hs = self.has_prop(d, kset);
        let existed = self.own_has(o, k);
        let en = if self.has_prop(d, ke) { let e = self.get_prop(d, ke); truthy(&e) } else if existed { match o { V::O(m) => !m.borrow().hidden.contains(&k), _ => true } } else { false };
        if hg || hs {
            let old = match o { V::O(m) => m.borrow().props.iter().find(|(x, _)| *x == k).and_then(|(_, v)| if let V::Acc(a) = v { Some((a.0.clone(), a.1.clone())) } else { None }), _ => None };
            let g = if hg { self.get_prop(d, kg) } else { old.as_ref().map_or(V::U, |x| x.0.clone()) };
            let s = if hs { self.get_prop(d, kset) } else { old.as_ref().map_or(V::U, |x| x.1.clone()) };
            if !matches!(s, V::U) { self.n_setters += 1; }
            self.define_own(o, k, V::Acc(Rc::new((g, s))), !en);
        } else {
            let v = if self.has_prop(d, kv) { self.get_prop(d, kv) } else if existed { self.get_prop(o, k) } else { V::U };
            self.define_own(o, k, v, !en);
        }
    }
    fn prop_key(&mut self, v: &V) -> u32 { match v { V::Sym(k) => *k, v => { let s = self.to_str(v); self.ks(&s) } } }

    // ---------- JSON ----------
    fn json_parse(&mut self, s: &str) -> V {
        let b = s.as_bytes(); let mut i = 0;
        match self.jp_val(b, &mut i, 0) {
            Some(v) => { while i < b.len() && b[i].is_ascii_whitespace() { i += 1; } if i == b.len() { v } else { self.throw_err(3, &format!("Unexpected non-whitespace character after JSON at position {}", i)) } }
            None => self.throw_err(3, &format!("Unexpected token in JSON at position {}", i)),
        }
    }
    fn jp_str(&mut self, b: &[u8], i: &mut usize) -> Option<String> {
        *i += 1; let mut out: Vec<u16> = Vec::new(); let mut plain = String::new(); let mut wide = false;
        loop {
            let st = *i;
            while *i < b.len() && b[*i] != b'"' && b[*i] != b'\\' && b[*i] >= 0x20 { *i += 1; }
            let seg = std::str::from_utf8(&b[st..*i]).ok()?;
            if wide { out.extend(seg.encode_utf16()) } else { plain.push_str(seg) }
            if *i >= b.len() || b[*i] < 0x20 { return None; }
            if b[*i] == b'"' { *i += 1; return Some(if wide { String::from_utf16_lossy(&out) } else { plain }); }
            if !wide { wide = true; out.extend(plain.encode_utf16()); }
            *i += 1; let c = *b.get(*i)?; *i += 1;
            match c {
                b'"' => out.push(34), b'\\' => out.push(92), b'/' => out.push(47), b'b' => out.push(8), b'f' => out.push(12), b'n' => out.push(10), b'r' => out.push(13), b't' => out.push(9),
                b'u' => { let h = std::str::from_utf8(b.get(*i..*i + 4)?).ok()?; out.push(u16::from_str_radix(h, 16).ok()?); *i += 4; }
                _ => return None,
            }
        }
    }
    fn jp_val(&mut self, b: &[u8], i: &mut usize, depth: usize) -> Option<V> {
        while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
        if depth > 5000 || *i >= b.len() { return None; }
        match b[*i] {
            b'{' => {
                *i += 1; let o = new_o(&self.pr.object, Kind::Plain);
                loop {
                    while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
                    if b.get(*i) == Some(&b'}') { *i += 1; return Some(o); }
                    if b.get(*i) != Some(&b'"') { return None; }
                    let k = self.jp_str(b, i)?; let k = self.ks(&k);
                    while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
                    if b.get(*i) != Some(&b':') { return None; } *i += 1;
                    let v = self.jp_val(b, i, depth + 1)?;
                    self.define_own(&o, k, v, false);
                    while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
                    match b.get(*i) { Some(b',') => { *i += 1; while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; } if b.get(*i) == Some(&b'}') { return None; } } Some(b'}') => {} _ => return None }
                }
            }
            b'[' => {
                *i += 1; let mut xs = Vec::new();
                loop {
                    while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
                    if b.get(*i) == Some(&b']') && xs.is_empty() { *i += 1; return Some(arr(xs)); }
                    xs.push(self.jp_val(b, i, depth + 1)?);
                    while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
                    match b.get(*i) { Some(b',') => *i += 1, Some(b']') => { *i += 1; return Some(arr(xs)); } _ => return None }
                }
            }
            b'"' => self.jp_str(b, i).map(|s| V::S(s.into())),
            b't' if b[*i..].starts_with(b"true") => { *i += 4; Some(V::B(true)) }
            b'f' if b[*i..].starts_with(b"false") => { *i += 5; Some(V::B(false)) }
            b'n' if b[*i..].starts_with(b"null") => { *i += 4; Some(V::N) }
            b'-' | b'0'..=b'9' => {
                let st = *i; if b[*i] == b'-' { *i += 1; }
                if *i >= b.len() || !b[*i].is_ascii_digit() { return None; }
                if b[*i] == b'0' { *i += 1; } else { while *i < b.len() && b[*i].is_ascii_digit() { *i += 1; } }
                if b.get(*i) == Some(&b'.') { *i += 1; let d = *i; while *i < b.len() && b[*i].is_ascii_digit() { *i += 1; } if *i == d { return None; } }
                if matches!(b.get(*i), Some(b'e' | b'E')) { *i += 1; if matches!(b.get(*i), Some(b'+' | b'-')) { *i += 1; } let d = *i; while *i < b.len() && b[*i].is_ascii_digit() { *i += 1; } if *i == d { return None; } }
                std::str::from_utf8(&b[st..*i]).ok()?.parse().ok().map(V::F)
            }
            _ => None,
        }
    }
    fn json_str(&mut self, v: V, key: &V, holder: &V, rep: &V, ind: &str, cur: &str, out: &mut String, depth: usize) -> bool {
        if depth > 2000 { self.throw_err(1, "Converting circular structure to JSON"); return false; }
        let mut v = v;
        if matches!(v, V::O(_)) {
            let f = self.get_prop(&v, self.kk.tojson); if self.exc.is_some() { return false; }
            if callable(&f) { match self.call_fn(&f, v.clone(), vec![key.clone()]) { Some(r) => v = r, None => return false } }
        }
        if callable(rep) { match self.call_fn(rep, holder.clone(), vec![key.clone(), v.clone()]) { Some(r) => v = r, None => return false } }
        let prim = if let V::O(o) = &v { if let Kind::Prim(p) = &o.borrow().kind { Some(p.clone()) } else { None } } else { None }; if let Some(p) = prim { v = p; }
        match &v {
            V::N => out.push_str("null"), V::B(b) => out.push_str(if *b { "true" } else { "false" }),
            V::F(f) => if f.is_finite() { out.push_str(&num_str(*f)) } else { out.push_str("null") },
            V::S(s) => json_quote(s, out),
            V::U | V::H | V::C(_) | V::Nat(_) | V::Sym(_) | V::Acc(_) => return false,
            V::O(o) if matches!(o.borrow().kind, Kind::Fn(_) | Kind::Bound(_) | Kind::NatD(..)) => return false,
            V::A(a) => {
                let items = a.borrow().clone();
                if items.is_empty() { out.push_str("[]"); return true; }
                let inner = format!("{}{}", cur, ind); out.push('[');
                for (i, x) in items.into_iter().enumerate() {
                    if i > 0 { out.push(',') } if !ind.is_empty() { out.push('\n'); out.push_str(&inner); }
                    if !self.json_str(x, &V::S(i.to_string().into()), &v, rep, ind, &inner, out, depth + 1) { if self.exc.is_some() { return false; } out.push_str("null"); }
                }
                if !ind.is_empty() { out.push('\n'); out.push_str(cur); } out.push(']');
            }
            _ => {
                let keys = self.own_keys(&v, true);
                let inner = format!("{}{}", cur, ind); out.push('{'); let mut first = true;
                for k in keys {
                    let x = self.get_prop(&v, k); if self.exc.is_some() { return false; }
                    let mark = out.len();
                    if !first { out.push(',') } if !ind.is_empty() { out.push('\n'); out.push_str(&inner); }
                    let ksv = V::S(self.keys[k as usize].clone()); json_quote(&self.keys[k as usize].clone(), out); out.push(':'); if !ind.is_empty() { out.push(' ') }
                    if self.json_str(x, &ksv, &v, rep, ind, &inner, out, depth + 1) { first = false; } else { if self.exc.is_some() { return false; } out.truncate(mark); }
                }
                if !first && !ind.is_empty() { out.push('\n'); out.push_str(cur); } out.push('}');
            }
        }
        true
    }

    // ---------- вызов встроенной функции ----------
    fn native(&mut self, n: Nat, this: V, args: &[V], nt: bool) -> V {
        use Nat::*;
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        if matches!(n, ReTest | ReExec | Match | MatchAll | Replace | ReplaceAll | Split | Search | RegExpCtor) { return self.re_native(n, this, args); }
        if matches!(n, PromiseCtor | PThen | PCatch | PFinally | PResolveS | PRejectS | PAll(_) | PWithResolvers | PFn(_) | QueueMicro | SetTimer(_) | ClearTimer | PerfNow | IdleLeft) { return self.async_native(n, this, args, nt); }
        if matches!(n, HostParse | HostExec | HostFetch | HostFetchAsync | HostConstruct | HostSetProto | Eval) { return self.host_native(n, this, args); }
        if matches!(n, GenNext(_) | AsyncStep(_)) { return self.gen_native(n, this, args); }
        if let GSlot(s, i) = n { return self.slot_get(s, i); }
        if let GSlotSet(s, i) = n { unsafe { (&mut *self.scripts[s as usize].s.get())[i as usize] = a(0); } return V::U; }
        if matches!(n, ABufCtor | ABufLen | ABufSlice | ABufIsView | TACtor(_) | TAFrom(_) | TAOf(_) | TALen | TAByteLen | TAByteOff | TABuf | TASet | TASub | DVCtor | DVGet(_) | DVSet(_)
            | TEncCtor | TDecCtor | TEncode | TDecode | Btoa | Atob) { return self.typed_native(n, this, args, nt); }
        if let V::A(_) = this { if let Some(v) = self.arr_native(n, &this, args) { return v; } }
        if let Some(t) = ta_of(&this) { if let Some(v) = self.ta_arr_method(n, &this, t, args) { return v; } }
        if let V::O(o) = &this {
            let plain = !matches!(o.borrow().kind, Kind::Prim(_) | Kind::Map(_) | Kind::Set(_));
            if plain && matches!(n, Slice | Join | IndexOf | LastIndexOf | Includes | ForEach | Map | Filter | ASome | Every | Reduce | ReduceRight | Find | FindIndex | At | Keys | Values | Entries) {
                let Some(xs) = self.arr_like(&this) else { return V::U };
                let t = arr(xs); if let Some(v) = self.arr_native(n, &t, args) { return v; }
            }
        }
        match n {
            CharCodeAt | IndexOf | LastIndexOf | Slice | Substring | Substr | ToLower | ToUpper | Trim | TrimStart | TrimEnd | CharAt | StartsWith | EndsWith | Includes
            | PadStart | PadEnd | Repeat | CodePointAt | At | LocaleCompare | Concat | Normalize | StrValue => {
                if matches!(this, V::U | V::N) { return self.throw_err(1, "String.prototype method called on null or undefined"); }
                let st = self.to_str(&this);
                if n == CharCodeAt && st.is_ascii() { let i = args.first().map_or(0.0, to_n); return if i >= 0.0 && (i as usize) < st.len() { V::F(st.as_bytes()[i as usize] as f64) } else if i.is_nan() && !st.is_empty() { V::F(st.as_bytes()[0] as f64) } else { V::F(f64::NAN) }; }
                // не нужен текст по единицам: работаем с самой строкой
                if matches!(n, ToLower | ToUpper | Trim | TrimStart | TrimEnd | Repeat | Concat | Normalize | StrValue) { return str_native::<u16>(n, &[], &st, args); }
                // латиница: индекс байта = индекс единицы UTF-16, перекодировать не надо
                let wide = self.wide_of(&st);
                match wide {
                    None if args.iter().all(|x| match x { V::S(t) => t.is_ascii(), V::O(_) | V::A(_) | V::C(_) | V::Re(_) => false, _ => true }) => str_native::<u8>(n, st.as_bytes(), &st, args),
                    None => { let w: Vec<u16> = st.encode_utf16().collect(); str_native::<u16>(n, &w, &st, args) }
                    Some(w) => str_native::<u16>(n, &w, &st, args),
                }
            }
            StrIter => { let s = self.to_str(&this); let xs = s.chars().map(|c| V::S(c.to_string().into())).collect(); self.mk_iter(xs) }
            LogErr => { let mut s = String::new(); for (i, x) in args.iter().enumerate() { if i > 0 { s.push(' ') } let t = self.to_str(x); s.push_str(&t); } eprintln!("{}", s); V::U }
            Log => { let mut s = String::new(); for (i, x) in args.iter().enumerate() { if i > 0 { s.push(' ') } let t = self.to_str(x); s.push_str(&t); } self.out.push_str(&s); self.out.push('\n'); V::U }
            M1(c) => {
                let x = args.first().map_or(f64::NAN, |v| self.num(v));
                V::F(match c {
                    0 => x.floor(), 1 => x.ceil(), 2 => { let r = (x + 0.5).floor(); if r == 0.0 && x < 0.0 { -0.0 } else if r - x > 0.5 { r - 1.0 } else { r } }, 3 => x.trunc(), 4 => x.sqrt(), 5 => x.abs(),
                    6 => x.sin(), 7 => x.cos(), 8 => x.tan(), 9 => x.atan(), 10 => x.exp(), 11 => x.ln(), 12 => if x.is_nan() || x == 0.0 { x } else { x.signum() },
                    13 => x.log2(), 14 => x.log10(), 15 => x.cbrt(), 16 => x.asin(), 17 => x.acos(), 18 => x as f32 as f64,
                    19 => (i32_(&V::F(x)) as u32).leading_zeros() as f64, 20 => x.sinh(), 21 => x.cosh(), 22 => x.tanh(), 23 => x.ln_1p(), 24 => x.exp_m1(),
                    _ => f64::NAN,
                })
            }
            Max | Min => {
                let mut r = if n == Max { f64::NEG_INFINITY } else { f64::INFINITY };
                for x in args { let f = self.num(x); if f.is_nan() { r = f64::NAN; } else if !r.is_nan() { r = if n == Max { if f > r || (f == 0.0 && r == 0.0 && r.is_sign_negative()) { f } else { r } } else if f < r || (f == 0.0 && r == 0.0 && f.is_sign_negative()) { f } else { r }; } }
                V::F(r)
            }
            Pow => { let (x, y) = (self.num(&a(0)), self.num(&a(1))); V::F(if y.is_nan() || (x.abs() == 1.0 && y.is_infinite()) { f64::NAN } else { x.powf(y) }) }
            Random => { self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17; V::F((self.rng >> 11) as f64 / (1u64 << 53) as f64) }
            Imul => V::F(i32_(&a(0)).wrapping_mul(i32_(&a(1))) as f64),
            Atan2 => V::F(self.num(&a(0)).atan2(self.num(&a(1)))),
            Hypot => { let mut s = 0.0; for x in args { let f = self.num(x); s += f * f; } V::F(s.sqrt()) }
            StrRaw => {
                let kr = self.ks("raw"); let raw = self.get_prop(&a(0), kr);
                let parts = self.arr_like(&raw).unwrap_or_default(); let mut out = String::new();
                for (i, p) in parts.iter().enumerate() { out += &self.to_str(p); if i + 1 < parts.len() { if let Some(x) = args.get(i + 1) { out += &self.to_str(x); } } }
                V::S(out.into())
            }
            FromCharCode => { let u: Vec<u16> = args.iter().map(|x| i32_(x) as u16).collect(); mkstr(&u) }
            FromCodePoint => {
                let mut u = Vec::new();
                for x in args { let f = self.num(x); if f < 0.0 || f > 1114111.0 || f != f.trunc() { return self.throw_err(2, &format!("Invalid code point {}", num_str(f))); } let c = f as u32; if c >= 0x10000 { let c = c - 0x10000; u.push(0xd800 + (c >> 10) as u16); u.push(0xdc00 + (c & 0x3ff) as u16); } else { u.push(c as u16) } }
                mkstr(&u)
            }
            ReToString => to_s(&this).into_v(),
            ObjectCtor => match a(0) { V::U | V::N => new_o(&self.pr.object, Kind::Plain), v @ (V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) => v, v => { let p = self.proto_of(&v); new_o(&p, Kind::Prim(v)) } },
            OKeys | OValues | OEntries => {
                let o = a(0); if matches!(o, V::U | V::N) { return self.throw_err(1, "Cannot convert undefined or null to object"); }
                let ks = self.own_keys(&o, true); let mut out = Vec::with_capacity(ks.len());
                for k in ks {
                    let kv = V::S(self.keys[k as usize].clone());
                    match n { OKeys => out.push(kv), _ => { let v = self.get_prop(&o, k); if self.exc.is_some() { return V::U; } out.push(if n == OValues { v } else { arr(vec![kv, v]) }) } }
                }
                arr(out)
            }
            OAssign => {
                let t = a(0); if matches!(t, V::U | V::N) { return self.throw_err(1, "Cannot convert undefined or null to object"); }
                for s in args.iter().skip(1) {
                    if matches!(s, V::U | V::N) { continue; }
                    for k in self.own_keys(s, true) { let v = self.get_prop(s, k); if self.exc.is_some() { return V::U; } self.set_prop(&t, k, v); if self.exc.is_some() { return V::U; } }
                }
                t
            }
            OCreate => {
                let p = a(0); if !matches!(p, V::O(_) | V::C(_) | V::N | V::A(_)) { return self.throw_err(1, "Object prototype may only be an Object or null"); }
                let o = new_o(&p, Kind::Plain);
                if let d @ V::O(_) = a(1) { for k in self.own_keys(&d, true) { let x = self.get_prop(&d, k); self.define_by_desc(&o, k, &x); } }
                o
            }
            ODefProp => {
                let o = a(0); if !matches!(o, V::O(_) | V::C(_) | V::A(_)) { return self.throw_err(1, "Object.defineProperty called on non-object"); }
                let k = self.prop_key(&a(1)); self.define_by_desc(&o, k, &a(2)); o
            }
            ODefProps => {
                let o = a(0); let d = a(1);
                for k in self.own_keys(&d, true) { let x = self.get_prop(&d, k); self.define_by_desc(&o, k, &x); if self.exc.is_some() { return V::U; } }
                o
            }
            OGetDesc => { let k = self.prop_key(&a(1)); self.descriptor(&a(0), k) }
            OGetDescs => { let src = a(0); let ks = self.own_keys(&src, false); let o = new_o(&self.pr.object, Kind::Plain); for k in ks { let d = self.descriptor(&src, k); self.define_own(&o, k, d, false); } o }
            OGetNames => { let ks = self.own_keys(&a(0), false); arr(ks.into_iter().map(|k| V::S(self.keys[k as usize].clone())).collect()) }
            OGetSyms => {
                let ks: Vec<u32> = match a(0) { V::O(m) => m.borrow().props.iter().map(|x| x.0).collect(), _ => vec![] };
                arr(ks.into_iter().filter(|k| self.sym_key(*k) && !self.keys[*k as usize].starts_with("\u{1}#")).map(V::Sym).collect())
            }
            OGetProto => { let o = a(0); if matches!(o, V::U | V::N) { return self.throw_err(1, "Cannot convert undefined or null to object"); } self.proto_of(&o) }
            OSetProto => {
                let (o, p) = (a(0), a(1));
                match &o { V::O(m) => m.borrow_mut().proto = p, V::C(c) => self.fobj(c).borrow_mut().proto = p, V::Re(r) => self.reobj(r).borrow_mut().proto = p, _ => {} }
                o
            }
            OIdent => a(0), OFalse => V::B(false), OTrue => V::B(true),
            OFreeze(l) => { if let V::O(o) = &a(0) { let mut ob = o.borrow_mut(); if !ob.hidden.contains(&NOEXT) { ob.hidden.push(NOEXT) } if l == 3 && !ob.hidden.contains(&FROZEN) { ob.hidden.push(FROZEN) } } a(0) }
            OIsFrozen(l) => { let r = match &a(0) { V::O(o) => { let ob = o.borrow(); let f = ob.hidden.contains(&FROZEN); let ne = ob.hidden.contains(&NOEXT); match l { 3 => f || (ne && ob.props.is_empty()), 2 => ne, _ => !ne } } _ => l != 1 }; V::B(r) }
            OIs => { let (x, y) = (a(0), a(1)); V::B(match (&x, &y) { (V::F(p), V::F(q)) => (p.is_nan() && q.is_nan()) || (p == q && p.is_sign_negative() == q.is_sign_negative()), _ => seq_eq(&x, &y) }) }
            OFromEntries => {
                let Some(items) = self.iterate(&a(0)) else { return V::U };
                let o = new_o(&self.pr.object, Kind::Plain);
                for it in items { let k = self.get_elem(&it, &V::F(0.0)); let v = self.get_elem(&it, &V::F(1.0)); let k = self.prop_key(&k); self.define_own(&o, k, v, false); }
                o
            }
            ProtoGet => { if matches!(this, V::U | V::N) { return self.throw_err(1, "Cannot convert undefined or null to object"); } self.proto_of(&this) }
            ProtoSet => { let p = a(0); if matches!(p, V::O(_) | V::N | V::C(_)) { match &this { V::O(m) => m.borrow_mut().proto = p, V::C(c) => self.fobj(c).borrow_mut().proto = p, V::Re(r) => self.reobj(r).borrow_mut().proto = p, _ => {} } } V::U }
            RApply => { let xs = match a(2) { V::U | V::N => vec![], v => match self.arr_like(&v) { Some(x) => x, None => return V::U } }; let f = a(0); if !callable(&f) { return self.throw_err(1, "Function.prototype.apply was called on a non-function"); } self.call_fn(&f, a(1), xs).unwrap_or(V::U) }
            RConstruct => {
                let f = a(0); if !callable(&f) { return self.throw_err(1, "Reflect.construct target is not a constructor"); }
                let nt = match a(2) { V::U => f.clone(), v => v };
                let xs = match a(1) { V::U | V::N => vec![], v => match self.arr_like(&v) { Some(x) => x, None => return V::U } };
                let p = self.get_prop(&nt, self.kk.prototype); let p = if matches!(p, V::O(_) | V::C(_) | V::N) { p } else { self.pr.object.clone() };
                let th = new_o(&p, Kind::Plain);
                self.new_target = true; let k = xs.len(); self.st.extend(xs);
                let r = self.invoke(f, th.clone(), k); if self.exc.is_some() { return V::U; }
                if matches!(r, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { r } else { th }
            }
            RGet => { let (o, k) = (a(0), a(1)); self.get_elem(&o, &k) }
            RSet => { let (o, k) = (a(0), a(1)); self.set_elem(&o, &k, a(2)); V::B(self.exc.is_none()) }
            RHas => { let (o, k) = (a(0), a(1)); self.op_in(&k, &o) }
            RDelete => {
                let (o, k) = (a(0), a(1));
                match (&o, self.elem_key(&k)) {
                    (V::A(x), Ok(i)) => { if let Some(e) = x.borrow_mut().get_mut(i) { *e = V::H; } }
                    (V::O(m), r) => { let kid = match r { Ok(i) => self.ks(&i.to_string()), Err(k) => k }; m.borrow_mut().props.retain(|(k, _)| *k != kid); }
                    _ => {}
                }
                V::B(true)
            }
            ROwnKeys => { let o = a(0); let ks = self.own_keys(&o, false); let mut v: Vec<V> = ks.into_iter().map(|k| V::S(self.keys[k as usize].clone())).collect(); if let V::O(m) = &o { let syms: Vec<u32> = m.borrow().props.iter().map(|x| x.0).filter(|k| self.sym_key(*k) && !self.keys[*k as usize].starts_with("\u{1}#")).collect(); for k in syms { v.push(V::Sym(k)); } } arr(v) }
            RDefProp => { let _ = self.native(ODefProp, V::U, args, false); V::B(self.exc.is_none()) }
            RTrue => V::B(true),
            HasOwn => { let k = self.prop_key(&a(0)); V::B(self.own_has(&this, k)) }
            OToString => {
                if let V::O(_) = &this { let t = self.get_prop(&this, self.kk.tostringtag); if let V::S(s) = t { return V::S(format!("[object {}]", s).into()); } }
                V::S(format!("[object {}]", self.obj_tag(&this)).into())
            }
            ValueOf => this,
            BigCtor => {
                if nt { return self.throw_err(1, "BigInt is not a constructor"); }
                let x = a(0); let x = if matches!(x, V::O(_) | V::A(_)) { self.to_prim(&x, false) } else { x };
                match &x {
                    V::F(f) if !(f.is_finite() && *f == f.trunc()) => self.throw_err(2, &format!("The number {} cannot be converted to a BigInt because it is not an integer", num_str(*f))),
                    V::U | V::N | V::Sym(_) => self.throw_err(1, &format!("Cannot convert {} to a BigInt", to_s(&x))),
                    _ => match big_of(&x) { Some(v) => V::Big(Rc::new(v)), None => self.throw_err(3, &format!("Cannot convert {} to a BigInt", to_s(&x))) },
                }
            }
            BigToString => {
                let x = match &this { V::Big(b) => **b, V::O(o) => match &o.borrow().kind { Kind::Prim(V::Big(b)) => **b, _ => 0 }, _ => return self.throw_err(1, "BigInt.prototype.toString requires that 'this' be a BigInt") };
                let r = match a(0) { V::U => 10, v => to_n(&v) as u32 };
                if !(2..=36).contains(&r) { return self.throw_err(2, "toString() radix must be between 2 and 36"); }
                let (neg, mut u) = (x < 0, x.unsigned_abs()); let mut d = Vec::new();
                loop { d.push(std::char::from_digit((u % r as u128) as u32, r).unwrap()); u /= r as u128; if u == 0 { break; } }
                if neg { d.push('-'); } d.reverse(); V::S(d.into_iter().collect::<String>().into())
            }
            BigAsN(signed) => { let bits = to_n(&a(0)); match big_of(&a(1)) { Some(x) if matches!(a(1), V::Big(_)) => V::Big(Rc::new(big_as_n(bits, x, signed))), _ => self.throw_err(1, "Cannot convert to a BigInt") } }
            IsProtoOf => { let v = a(0); let mut q = self.proto_of(&v); for _ in 0..10000 { if matches!(q, V::N | V::U) { break; } if seq_eq(&q, &this) { return V::B(true); } q = self.proto_of(&q); } V::B(false) }
            PropIsEnum => { let k = self.prop_key(&a(0)); let ks = self.own_keys(&this, true); V::B(ks.contains(&k)) }
            FCall => { let th = a(0); self.new_target = false; self.call_fn(&this, th, args.iter().skip(1).cloned().collect()).unwrap_or(V::U) }
            FApply => {
                let th = a(0); let xs = match a(1) { V::U | V::N => vec![], v => match self.arr_like(&v) { Some(x) => x, None => return V::U } };
                self.call_fn(&this, th, xs).unwrap_or(V::U)
            }
            FBind => {
                if !callable(&this) { return self.throw_err(1, "Bind must be called on a function"); }
                let nm = self.get_prop(&this, self.kk.name); let nm = format!("bound {}", if let V::S(x) = &nm { x.to_string() } else { String::new() });
                let ln = match self.get_prop(&this, self.k_length) { V::F(x) => (x - (args.len().max(1) - 1) as f64).max(0.0), _ => 0.0 };
                let o = new_o(&self.pr.function, Kind::Bound(Rc::new((this, a(0), args.iter().skip(1).cloned().collect()))));
                let (kn, kl) = (self.kk.name, self.k_length);
                self.define_own(&o, kn, V::S(nm.into()), true); self.define_own(&o, kl, V::F(ln), true);
                o
            }
            FToString => V::S("function () { [native code] }".into()),
            RetGlobal => self.global.clone(), Noop => V::U, RetThis => this,
            NToString | ToFixed => {
                let x = match &this { V::F(f) => *f, V::O(o) => match &o.borrow().kind { Kind::Prim(V::F(f)) => *f, _ => f64::NAN }, _ => return self.throw_err(1, "Number.prototype.toString requires that 'this' be a Number") };
                if n == NToString {
                    let r = match a(0) { V::U => 10, v => to_n(&v) as u32 };
                    if !(2..=36).contains(&r) { return self.throw_err(2, "toString() radix must be between 2 and 36"); }
                    V::S(radix_str(x, r).into())
                } else {
                    let d = to_n(&a(0)); let d = if d.is_nan() { 0.0 } else { d.trunc() };
                    if !(0.0..=100.0).contains(&d) { return self.throw_err(2, "toFixed() digits argument must be between 0 and 100"); }
                    V::S(to_fixed(x, d as usize).into())
                }
            }
            BoolToString => V::S(match &this { V::B(b) => if *b { "true" } else { "false" }, V::O(o) => match &o.borrow().kind { Kind::Prim(V::B(true)) => "true", _ => "false" }, _ => "false" }.into()),
            NIsFinite => V::B(matches!(a(0), V::F(f) if f.is_finite())), NIsNaN => V::B(matches!(a(0), V::F(f) if f.is_nan())),
            NIsInt => V::B(matches!(a(0), V::F(f) if f.is_finite() && f == f.trunc())),
            GIsNaN => V::B(self.num(&a(0)).is_nan()), GIsFinite => V::B(self.num(&a(0)).is_finite()),
            ParseInt => {
                let s = self.to_str(&a(0)); let t = s.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
                let (neg, t) = match t.as_bytes().first() { Some(b'-') => (true, &t[1..]), Some(b'+') => (false, &t[1..]), _ => (false, t) };
                let mut r = match a(1) { V::U => 0, v => i32_(&v) as u32 };
                let mut t = t;
                if r == 0 || r == 16 { if t.len() >= 2 && (t.starts_with("0x") || t.starts_with("0X")) { t = &t[2..]; r = 16; } }
                if r == 0 { r = 10; }
                if !(2..=36).contains(&r) { return V::F(f64::NAN); }
                let mut acc = 0f64; let mut any = false;
                for c in t.chars() { match c.to_digit(r) { Some(d) => { acc = acc * r as f64 + d as f64; any = true; } None => break } }
                if !any { V::F(f64::NAN) } else { V::F(if neg { -acc } else { acc }) }
            }
            ParseFloat => {
                let s = self.to_str(&a(0)); let t = s.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}'); let b = t.as_bytes();
                let mut i = 0; if matches!(b.first(), Some(b'+' | b'-')) { i = 1; }
                if t[i..].starts_with("Infinity") { return V::F(if b[0] == b'-' { f64::NEG_INFINITY } else { f64::INFINITY }); }
                let ds = i; while i < b.len() && b[i].is_ascii_digit() { i += 1; }
                if i < b.len() && b[i] == b'.' { i += 1; while i < b.len() && b[i].is_ascii_digit() { i += 1; } }
                if i == ds || (i == ds + 1 && b[ds] == b'.') { return V::F(f64::NAN); }
                if i < b.len() && (b[i] | 0x20) == b'e' { let mut j = i + 1; if matches!(b.get(j), Some(b'+' | b'-')) { j += 1; } let d = j; while j < b.len() && b[j].is_ascii_digit() { j += 1; } if j > d { i = j; } }
                V::F(t[..i].parse().unwrap_or(f64::NAN))
            }
            ArrayCtor => { if args.len() == 1 { if let V::F(f) = args[0] { if f < 0.0 || f != f.trunc() || f > 4.0e9 { return self.throw_err(2, "Invalid array length"); } return arr(vec![V::H; f as usize]); } } arr(args.to_vec()) }
            IsArray => V::B(matches!(a(0), V::A(_))),
            ArrFrom => {
                let src = a(0); if matches!(src, V::U | V::N) { return self.throw_err(1, "undefined is not iterable"); }
                let has_iter = matches!(src, V::A(_) | V::S(_)) || { let f = self.get_prop(&src, self.kk.iter); callable(&f) } || matches!(&src, V::O(o) if matches!(o.borrow().kind, Kind::Map(_) | Kind::Set(_) | Kind::Iter(..)));
                let Some(xs) = (if has_iter { self.iterate(&src) } else { self.arr_like(&src) }) else { return V::U };
                let f = a(1);
                if callable(&f) { let mut out = Vec::with_capacity(xs.len()); for (i, x) in xs.into_iter().enumerate() { let Some(r) = self.call_fn(&f, a(2), vec![x, V::F(i as f64)]) else { return V::U }; out.push(r); } arr(out) } else { arr(xs) }
            }
            ArrOf => arr(args.to_vec()),
            StringCtor => { let s = match a(0) { V::U if args.is_empty() => "".into(), V::Sym(k) => format!("Symbol({})", self.sym_desc(k)).into(), v => self.to_str(&v) }; if nt { let p = self.pr.string.clone(); new_o(&p, Kind::Prim(V::S(s))) } else { V::S(s) } }
            NumberCtor => { let f = if args.is_empty() { 0.0 } else { self.num(&a(0)) }; if nt { let p = self.pr.number.clone(); new_o(&p, Kind::Prim(V::F(f))) } else { V::F(f) } }
            BooleanCtor => { let b = truthy(&a(0)); if nt { let p = self.pr.boolean.clone(); new_o(&p, Kind::Prim(V::B(b))) } else { V::B(b) } }
            FunctionCtor => {
                let body = args.last().map(to_s).unwrap_or_else(|| "".into());
                if body.trim().trim_end_matches(';') == "return this" { V::Nat(RetGlobal) }
                else if self.host.comp.is_some() {
                    let mut ps = Vec::new(); for x in &args[..args.len().saturating_sub(1)] { ps.push(self.to_str(x).to_string()); }
                    let src = format!("(function anonymous({}\n) {{\n{}\n}})", ps.join(","), body);
                    match self.run_source(&src, "Function", true) { Ok(v) => v, Err(_) => V::U }
                }
                else { self.throw_err(0, "Function constructor is not supported") }
            }
            ErrCtor(kind) => {
                let o = if nt && matches!(this, V::O(_)) { this } else { let p = self.pr.errs[kind as usize].clone(); new_o(&p, Kind::Plain) };
                if let V::O(m) = &o { m.borrow_mut().kind = Kind::Err; }
                if !matches!(a(0), V::U) { let m = self.to_str(&a(0)); self.define_own(&o, self.kk.message, V::S(m), true); }
                if let V::O(_) = a(1) { let kc = self.ks("cause"); if self.has_prop(&a(1), kc) { let c = self.get_prop(&a(1), kc); self.define_own(&o, kc, c, true); } }
                let s = self.to_str(&o); let ks = self.ks("stack"); self.define_own(&o, ks, V::S(format!("{}\n    at <jsvm>", s).into()), true);
                o
            }
            ErrToString => {
                if !matches!(this, V::O(_)) { return self.throw_err(1, "Error.prototype.toString called on non-object"); }
                let nm = self.get_prop(&this, self.kk.name); let nm = if matches!(nm, V::U) { "Error".into() } else { self.to_str(&nm) };
                let ms = self.get_prop(&this, self.kk.message); let ms = if matches!(ms, V::U) { "".into() } else { self.to_str(&ms) };
                V::S(if nm.is_empty() { ms.to_string() } else if ms.is_empty() { nm.to_string() } else { format!("{}: {}", nm, ms) }.into())
            }
            SymbolCtor => {
                if nt { return self.throw_err(1, "Symbol is not a constructor"); }
                self.sym_n += 1; let d = match a(0) { V::U => "".into(), v => self.to_str(&v) };
                V::Sym(self.ks(&format!("\u{1}{}:{}", self.sym_n, d)))
            }
            SymFor => { let d = self.to_str(&a(0)); V::Sym(self.ks(&format!("\u{1}for:{}", d))) }
            SymToString => match this { V::Sym(k) => V::S(format!("Symbol({})", self.sym_desc(k)).into()), _ => V::U },
            SymDesc => match this { V::Sym(k) => V::S(self.sym_desc(k).into()), _ => V::U },
            MapCtor(set) => {
                if !nt { return self.throw_err(1, "Constructor Map requires 'new'"); }
                let o = if let V::O(_) = this { this } else { new_o(&self.pr.map, Kind::Plain) };
                if let V::O(m) = &o { m.borrow_mut().kind = if set { Kind::Set(MapData::default()) } else { Kind::Map(MapData::default()) }; }
                if !matches!(a(0), V::U | V::N) {
                    let Some(items) = self.iterate(&a(0)) else { return V::U };
                    let V::O(m) = &o else { unreachable!() };
                    for it in items {
                        if set { if let Kind::Set(d) = &mut m.borrow_mut().kind { d.set(it, V::U) } }
                        else { let k = self.get_elem(&it, &V::F(0.0)); let v = self.get_elem(&it, &V::F(1.0)); if let Kind::Map(d) = &mut m.borrow_mut().kind { d.set(k, v) } }
                    }
                }
                o
            }
            MGet | MSet | MHas | MDelete | MClear | MForEach | MKeys | MValues | MEntries | MSize | SAdd => {
                let V::O(m) = &this else { return self.throw_err(1, "Method Map.prototype called on incompatible receiver") };
                let mut mb = m.borrow_mut();
                let (d, set) = match &mut mb.kind { Kind::Map(d) => (d, false), Kind::Set(d) => (d, true), _ => { drop(mb); return self.throw_err(1, "Method Map.prototype called on incompatible receiver"); } };
                match n {
                    MGet => d.get(&a(0)).cloned().unwrap_or(V::U),
                    MSet | SAdd => { if set { d.set(a(0), V::U) } else { d.set(a(0), a(1)) } drop(mb); this }
                    MHas => V::B(d.get(&a(0)).is_some()),
                    MDelete => V::B(d.del(&a(0))),
                    MClear => { *d = MapData::default(); V::U }
                    MSize => V::F(d.live as f64),
                    MKeys | MValues | MEntries => {
                        let items = d.items(); drop(mb);
                        let xs = items.into_iter().map(|(k, v)| match (n, set) { (MKeys, _) | (MValues, true) => k, (MValues, false) => v, (_, true) => arr(vec![k.clone(), k]), _ => arr(vec![k, v]) }).collect();
                        self.mk_iter(xs)
                    }
                    MForEach => {
                        let items = d.items(); drop(mb); let f = a(0);
                        if !callable(&f) { return self.throw_err(1, "forEach callback is not a function"); }
                        for (k, v) in items { let args = if set { vec![k.clone(), k, this.clone()] } else { vec![v, k, this.clone()] }; if self.call_fn(&f, a(1), args).is_none() { return V::U; } }
                        V::U
                    }
                    _ => unreachable!(),
                }
            }
            ItNext => {
                let V::O(m) = &this else { return self.throw_err(1, "next called on incompatible receiver") };
                let r = match &mut m.borrow_mut().kind { Kind::Iter(xs, i) => if *i < xs.len() { *i += 1; Some(xs[*i - 1].clone()) } else { None }, _ => None };
                match r { Some(v) => self.iter_result(v, false), None => self.iter_result(V::U, true) }
            }
            JParse => { let s = self.to_str(&a(0)); let v = self.json_parse(&s); if self.exc.is_some() { return V::U; } let r = a(1); if callable(&r) { let _ = r; } v }
            JStringify => {
                let ind: String = match a(2) { V::F(f) => " ".repeat((f.max(0.0) as usize).min(10)), V::S(s) => s.chars().take(10).collect(), _ => String::new() };
                let rep = a(1); let holder = new_o(&self.pr.object, Kind::Plain);
                let mut out = String::new();
                if self.json_str(a(0), &V::S("".into()), &holder, &rep, &ind, "", &mut out, 0) { V::S(out.into()) } else { V::U }
            }
            DateNow => V::F(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)),
            DateCtor => {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64);
                if !nt { let d = new_o(&self.pr.date, Kind::Date(now)); return self.date_native(20, d, &[]); }
                let t = if args.is_empty() { now } else { self.date_ctor_t(args) };
                let o = if let V::O(_) = this { this } else { new_o(&self.pr.date, Kind::Plain) };
                if let V::O(m) = &o { m.borrow_mut().kind = Kind::Date(t); }
                o
            }
            DateM(c) => self.date_native(c, this, args),
            DGetTime => match &this { V::O(o) => match o.borrow().kind { Kind::Date(t) => V::F(t), _ => V::F(f64::NAN) }, _ => self.throw_err(1, "this is not a Date object.") },
            DToISO => {
                let t = match &this { V::O(o) => match o.borrow().kind { Kind::Date(t) => t, _ => f64::NAN }, _ => f64::NAN };
                if !t.is_finite() { return self.throw_err(2, "Invalid time value"); }
                let ms = t as i64; let days = ms.div_euclid(86_400_000); let rem = ms.rem_euclid(86_400_000);
                let (y, m, d) = days_to_civil(days);
                V::S(format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", y, m, d, rem / 3_600_000, rem / 60_000 % 60, rem / 1000 % 60, rem % 1000).into())
            }
            EncURI(comp) => {
                let s = self.to_str(&a(0)); let mut out = String::new();
                for ch in s.chars() {
                    let keep = ch.is_ascii_alphanumeric() || "-_.!~*'()".contains(ch) || (!comp && ";,/?:@&=+$#".contains(ch));
                    if keep { out.push(ch) } else { let mut b = [0u8; 4]; for x in ch.encode_utf8(&mut b).bytes() { out.push_str(&format!("%{:02X}", x)); } }
                }
                V::S(out.into())
            }
            DecURI => {
                let s = self.to_str(&a(0)); let b = s.as_bytes(); let mut out: Vec<u8> = Vec::with_capacity(b.len()); let mut i = 0;
                while i < b.len() {
                    if b[i] == b'%' { match s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { Some(x) => { out.push(x); i += 3; continue; } None => return self.throw_err(5, "URI malformed") } }
                    out.push(b[i]); i += 1;
                }
                match String::from_utf8(out) { Ok(s) => V::S(s.into()), Err(_) => self.throw_err(5, "URI malformed") }
            }
            Escape => {
                let s = self.to_str(&a(0)); let mut out = String::new();
                for u in s.encode_utf16() {
                    let c = u as u32;
                    if c < 128 && ((c as u8).is_ascii_alphanumeric() || "@*_+-./".contains(c as u8 as char)) { out.push(c as u8 as char) }
                    else if c < 256 { out.push_str(&format!("%{:02X}", c)) } else { out.push_str(&format!("%u{:04X}", c)) }
                }
                V::S(out.into())
            }
            Unescape => {
                let s = self.to_str(&a(0)); let u: Vec<u16> = s.encode_utf16().collect(); let mut out: Vec<u16> = Vec::with_capacity(u.len()); let mut i = 0;
                let hex = |sl: &[u16]| -> Option<u16> { let t = String::from_utf16(sl).ok()?; if t.len() != sl.len() { return None; } u16::from_str_radix(&t, 16).ok() };
                while i < u.len() {
                    if u[i] == b'%' as u16 {
                        if i + 6 <= u.len() && u[i + 1] == b'u' as u16 { if let Some(x) = hex(&u[i + 2..i + 6]) { out.push(x); i += 6; continue; } }
                        if i + 3 <= u.len() { if let Some(x) = hex(&u[i + 1..i + 3]) { out.push(x); i += 3; continue; } }
                    }
                    out.push(u[i]); i += 1;
                }
                mkstr(&out)
            }
            _ => self.throw_err(1, &format!("{:?} called on incompatible receiver", n)),
        }
    }

    // ---------- стартовое окружение ----------
    fn setup(&mut self) -> Vec<(String, V)> {
        use Nat::*;
        let pr = self.pr.clone();
        let fp = pr.function.clone();
        let meths = |vm: &mut VM, o: &V, xs: &[(&str, Nat)]| for (k, n) in xs { let k = vm.ks(k); vm.nat_names.entry(*n).or_insert(k); vm.define_own(o, k, V::Nat(*n), true); };
        let val = |vm: &mut VM, o: &V, k: &str, v: V| { let k = vm.ks(k); vm.define_own(o, k, v, true); };
        let getter = |vm: &mut VM, o: &V, k: &str, n: Nat| { let k = vm.ks(k); vm.define_own(o, k, V::Acc(Rc::new((V::Nat(n), V::U))), true); };
        let ctor = |vm: &mut VM, n: Nat, proto: &V| -> V {
            let c = new_o(&fp, Kind::Fn(n)); let (kp, kc) = (vm.kk.prototype, vm.kk.constructor);
            vm.define_own(&c, kp, proto.clone(), true); vm.define_own(proto, kc, c.clone(), true); c
        };
        let it = self.kk.iter;
        { let k = self.ks("__proto__"); let po = pr.object.clone(); self.define_own(&po, k, V::Acc(Rc::new((V::Nat(ProtoGet), V::Nat(ProtoSet)))), true); }
        meths(self, &pr.object, &[("hasOwnProperty", HasOwn), ("toString", OToString), ("toLocaleString", OToString), ("valueOf", ValueOf), ("isPrototypeOf", IsProtoOf), ("propertyIsEnumerable", PropIsEnum)]);
        meths(self, &pr.function, &[("call", FCall), ("apply", FApply), ("bind", FBind), ("toString", FToString)]);
        meths(self, &pr.array, &[("push", Push), ("pop", Pop), ("shift", Shift), ("unshift", Unshift), ("slice", Slice), ("splice", Splice), ("concat", Concat), ("join", Join),
            ("reverse", Reverse), ("sort", Sort), ("indexOf", IndexOf), ("lastIndexOf", LastIndexOf), ("includes", Includes), ("forEach", ForEach), ("map", Map), ("filter", Filter),
            ("reduce", Reduce), ("reduceRight", ReduceRight), ("some", ASome), ("every", Every), ("find", Find), ("findIndex", FindIndex), ("findLast", FindLast), ("findLastIndex", FindLastIndex),
            ("fill", Fill), ("keys", Keys), ("values", Values), ("entries", Entries), ("flat", Flat), ("flatMap", FlatMap), ("at", At), ("toString", ArrToString)]);
        self.define_own(&pr.array, it, V::Nat(Values), true);
        meths(self, &pr.string, &[("charCodeAt", CharCodeAt), ("indexOf", IndexOf), ("lastIndexOf", LastIndexOf), ("slice", Slice), ("substring", Substring), ("substr", Substr),
            ("toLowerCase", ToLower), ("toUpperCase", ToUpper), ("toLocaleLowerCase", ToLower), ("toLocaleUpperCase", ToUpper), ("trim", Trim), ("trimStart", TrimStart), ("trimEnd", TrimEnd),
            ("trimLeft", TrimStart), ("trimRight", TrimEnd), ("charAt", CharAt), ("startsWith", StartsWith), ("endsWith", EndsWith), ("includes", Includes), ("padStart", PadStart), ("padEnd", PadEnd),
            ("repeat", Repeat), ("codePointAt", CodePointAt), ("at", At), ("localeCompare", LocaleCompare), ("concat", Concat), ("normalize", Normalize), ("toString", StrValue), ("valueOf", StrValue),
            ("match", Match), ("matchAll", MatchAll), ("replace", Replace), ("replaceAll", ReplaceAll), ("split", Split), ("search", Search)]);
        self.define_own(&pr.string, it, V::Nat(StrIter), true);
        meths(self, &pr.number, &[("toString", NToString), ("toFixed", ToFixed), ("valueOf", ValueOf), ("toLocaleString", NToString)]);
        meths(self, &pr.boolean, &[("toString", BoolToString), ("valueOf", ValueOf)]);
        meths(self, &pr.bigint, &[("toString", BigToString), ("toLocaleString", BigToString), ("valueOf", ValueOf)]);
        { let tt = self.ks("\u{1}Symbol.toStringTag"); let pb = pr.bigint.clone(); self.define_own(&pb, tt, V::S("BigInt".into()), true); }
        meths(self, &pr.regexp, &[("test", ReTest), ("exec", ReExec), ("toString", ReToString)]);
        meths(self, &pr.symbol, &[("toString", SymToString)]); getter(self, &pr.symbol, "description", SymDesc);
        meths(self, &pr.map, &[("get", MGet), ("set", MSet), ("has", MHas), ("delete", MDelete), ("clear", MClear), ("forEach", MForEach), ("keys", MKeys), ("values", MValues), ("entries", MEntries)]);
        getter(self, &pr.map, "size", MSize); self.define_own(&pr.map, it, V::Nat(MEntries), true);
        meths(self, &pr.set, &[("add", SAdd), ("has", MHas), ("delete", MDelete), ("clear", MClear), ("forEach", MForEach), ("keys", MValues), ("values", MValues), ("entries", MEntries)]);
        getter(self, &pr.set, "size", MSize); self.define_own(&pr.set, it, V::Nat(MValues), true);
        meths(self, &pr.iter, &[("next", ItNext)]); self.define_own(&pr.iter, it, V::Nat(RetThis), true);
        meths(self, &pr.genp, &[("next", GenNext(0)), ("return", GenNext(1)), ("throw", GenNext(2))]); self.define_own(&pr.genp, it, V::Nat(RetThis), true);
        { let tt = self.ks("\u{1}Symbol.toStringTag"); let pg = pr.genp.clone(); self.define_own(&pg, tt, V::S("Generator".into()), true); }
        meths(self, &pr.date, &[("getTime", DGetTime), ("valueOf", DGetTime), ("toISOString", DToISO), ("toJSON", DToISO)]);
        { let dm: [(&str, u8); 42] = [("getFullYear", 0), ("getMonth", 1), ("getDate", 2), ("getDay", 3), ("getHours", 4), ("getMinutes", 5), ("getSeconds", 6), ("getMilliseconds", 7),
            ("getUTCFullYear", 0), ("getUTCMonth", 1), ("getUTCDate", 2), ("getUTCDay", 3), ("getUTCHours", 4), ("getUTCMinutes", 5), ("getUTCSeconds", 6), ("getUTCMilliseconds", 7),
            ("getTimezoneOffset", 8), ("getYear", 9), ("setTime", 10), ("setFullYear", 11), ("setMonth", 12), ("setDate", 13), ("setHours", 14), ("setMinutes", 15), ("setSeconds", 16), ("setMilliseconds", 17),
            ("setUTCFullYear", 11), ("setUTCMonth", 12), ("setUTCDate", 13), ("setUTCHours", 14), ("setUTCMinutes", 15), ("setUTCSeconds", 16), ("setUTCMilliseconds", 17),
            ("toString", 20), ("toDateString", 21), ("toTimeString", 22), ("toUTCString", 23), ("toGMTString", 23), ("toLocaleString", 24), ("toLocaleDateString", 25), ("toLocaleTimeString", 26),
            ("setYear", 11)];
          let list: Vec<(&str, Nat)> = dm.iter().map(|&(n, c)| (n, DateM(c))).collect(); meths(self, &pr.date, &list); }
        let ename = ["Error", "TypeError", "RangeError", "SyntaxError", "ReferenceError", "URIError", "EvalError"];
        meths(self, &pr.errs[0], &[("toString", ErrToString)]);
        let mut errs = Vec::new();
        for (i, nm) in ename.iter().enumerate() {
            let p = pr.errs[i].clone(); val(self, &p, "name", V::S((*nm).into())); val(self, &p, "message", V::S("".into()));
            let c = ctor(self, ErrCtor(i as u8), &p); if i == 0 { meths(self, &c, &[("captureStackTrace", Noop)]); val(self, &c, "stackTraceLimit", V::F(10.0)); } errs.push((nm.to_string(), c));
        }
        let object = ctor(self, ObjectCtor, &pr.object);
        meths(self, &object, &[("keys", OKeys), ("values", OValues), ("entries", OEntries), ("assign", OAssign), ("create", OCreate), ("defineProperty", ODefProp), ("defineProperties", ODefProps),
            ("getOwnPropertyDescriptor", OGetDesc), ("getOwnPropertyDescriptors", OGetDescs), ("getOwnPropertyNames", OGetNames), ("getOwnPropertySymbols", OGetSyms), ("getPrototypeOf", OGetProto), ("setPrototypeOf", OSetProto),
            ("freeze", OFreeze(3)), ("seal", OFreeze(2)), ("preventExtensions", OFreeze(1)), ("isFrozen", OIsFrozen(3)), ("isSealed", OIsFrozen(2)), ("isExtensible", OIsFrozen(1)), ("is", OIs), ("fromEntries", OFromEntries)]);
        { let rf = new_o(&pr.object, Kind::Plain); let k = self.ks("Reflect"); let g = self.global.clone(); self.define_own(&g, k, rf.clone(), true);
          meths(self, &rf, &[("apply", RApply), ("construct", RConstruct), ("get", RGet), ("set", RSet), ("has", RHas), ("deleteProperty", RDelete), ("ownKeys", ROwnKeys), ("defineProperty", RDefProp),
            ("getOwnPropertyDescriptor", OGetDesc), ("getPrototypeOf", OGetProto), ("setPrototypeOf", OSetProto), ("isExtensible", OIsFrozen(1)), ("preventExtensions", OFreeze(1))]); }
        let array = ctor(self, ArrayCtor, &pr.array); meths(self, &array, &[("isArray", IsArray), ("from", ArrFrom), ("of", ArrOf)]);
        let string = ctor(self, StringCtor, &pr.string); meths(self, &string, &[("fromCharCode", FromCharCode), ("fromCodePoint", FromCodePoint), ("raw", StrRaw)]);
        let number = ctor(self, NumberCtor, &pr.number);
        meths(self, &number, &[("isFinite", NIsFinite), ("isNaN", NIsNaN), ("isInteger", NIsInt), ("isSafeInteger", NIsInt), ("parseInt", ParseInt), ("parseFloat", ParseFloat)]);
        for (k, v) in [("MAX_SAFE_INTEGER", 9007199254740991.0), ("MIN_SAFE_INTEGER", -9007199254740991.0), ("EPSILON", f64::EPSILON), ("MAX_VALUE", f64::MAX), ("MIN_VALUE", 5e-324),
            ("POSITIVE_INFINITY", f64::INFINITY), ("NEGATIVE_INFINITY", f64::NEG_INFINITY), ("NaN", f64::NAN)] { val(self, &number, k, V::F(v)); }
        let boolean = ctor(self, BooleanCtor, &pr.boolean);
        let bigint = ctor(self, BigCtor, &pr.bigint); meths(self, &bigint, &[("asIntN", BigAsN(true)), ("asUintN", BigAsN(false))]);
        let function = ctor(self, FunctionCtor, &pr.function);
        let regexp = ctor(self, RegExpCtor, &pr.regexp);
        let symbol = ctor(self, SymbolCtor, &pr.symbol); meths(self, &symbol, &[("for", SymFor)]);
        for s in ["iterator", "asyncIterator", "toStringTag", "hasInstance", "toPrimitive", "species", "dispose", "asyncDispose", "isConcatSpreadable", "unscopables", "match", "replace", "search", "split"] {
            let k = self.ks(&format!("\u{1}Symbol.{}", s)); val(self, &symbol, s, V::Sym(k));
        }
        let map = ctor(self, MapCtor(false), &pr.map); let set = ctor(self, MapCtor(true), &pr.set);
        let wmap = { let p = new_o(&pr.map, Kind::Plain); ctor(self, MapCtor(false), &p) };
        let wset = { let p = new_o(&pr.set, Kind::Plain); ctor(self, MapCtor(true), &p) };
        let date = ctor(self, DateCtor, &pr.date); meths(self, &date, &[("now", DateNow), ("UTC", DateM(30)), ("parse", DateM(31))]);
        let math = new_o(&pr.object, Kind::Plain);
        let m1 = ["floor", "ceil", "round", "trunc", "sqrt", "abs", "sin", "cos", "tan", "atan", "exp", "log", "sign", "log2", "log10", "cbrt", "asin", "acos", "fround", "clz32", "sinh", "cosh", "tanh", "log1p", "expm1"];
        for (i, nm) in m1.iter().enumerate() { meths(self, &math, &[(*nm, M1(i as u8))]); }
        meths(self, &math, &[("max", Max), ("min", Min), ("pow", Pow), ("random", Random), ("imul", Imul), ("atan2", Atan2), ("hypot", Hypot)]);
        for (k, v) in [("PI", std::f64::consts::PI), ("E", std::f64::consts::E), ("LN2", std::f64::consts::LN_2), ("LN10", std::f64::consts::LN_10), ("LOG2E", std::f64::consts::LOG2_E),
            ("LOG10E", std::f64::consts::LOG10_E), ("SQRT2", std::f64::consts::SQRT_2), ("SQRT1_2", std::f64::consts::FRAC_1_SQRT_2)] { val(self, &math, k, V::F(v)); }
        let json = new_o(&pr.object, Kind::Plain); meths(self, &json, &[("parse", JParse), ("stringify", JStringify)]);
        let promise = ctor(self, PromiseCtor, &pr.promise);
        meths(self, &pr.promise, &[("then", PThen), ("catch", PCatch), ("finally", PFinally)]);
        meths(self, &promise, &[("resolve", PResolveS), ("reject", PRejectS), ("all", PAll(0)), ("allSettled", PAll(1)), ("race", PAll(2)), ("any", PAll(3)), ("withResolvers", PWithResolvers)]);
        let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(&pr.promise, tt, V::S("Promise".into()), true);
        let perf = new_o(&pr.object, Kind::Plain); meths(self, &perf, &[("now", PerfNow)]);
        let console = new_o(&pr.object, Kind::Plain); meths(self, &console, &[("log", Log), ("info", Log), ("warn", LogErr), ("error", LogErr), ("debug", Log)]);
        let mut g: Vec<(String, V)> = vec![
            ("Object".into(), object), ("Array".into(), array), ("String".into(), string), ("Number".into(), number), ("Boolean".into(), boolean), ("BigInt".into(), bigint), ("Function".into(), function),
            ("RegExp".into(), regexp), ("Symbol".into(), symbol), ("Map".into(), map), ("Set".into(), set), ("WeakMap".into(), wmap), ("WeakSet".into(), wset), ("Date".into(), date),
            ("Math".into(), math), ("JSON".into(), json), ("console".into(), console), ("Promise".into(), promise), ("performance".into(), perf),
            ("queueMicrotask".into(), V::Nat(QueueMicro)), ("setTimeout".into(), V::Nat(SetTimer(0))), ("setInterval".into(), V::Nat(SetTimer(1))),
            ("requestAnimationFrame".into(), V::Nat(SetTimer(2))), ("requestIdleCallback".into(), V::Nat(SetTimer(3))),
            ("clearTimeout".into(), V::Nat(ClearTimer)), ("clearInterval".into(), V::Nat(ClearTimer)), ("cancelAnimationFrame".into(), V::Nat(ClearTimer)), ("cancelIdleCallback".into(), V::Nat(ClearTimer)),
            ("parseInt".into(), V::Nat(ParseInt)), ("parseFloat".into(), V::Nat(ParseFloat)), ("isNaN".into(), V::Nat(GIsNaN)), ("isFinite".into(), V::Nat(GIsFinite)),
            ("NaN".into(), V::F(f64::NAN)), ("Infinity".into(), V::F(f64::INFINITY)),
            ("encodeURIComponent".into(), V::Nat(EncURI(true))), ("encodeURI".into(), V::Nat(EncURI(false))), ("decodeURIComponent".into(), V::Nat(DecURI)), ("decodeURI".into(), V::Nat(DecURI)), ("escape".into(), V::Nat(Escape)), ("unescape".into(), V::Nat(Unescape)),
        ];
        g.extend(errs);
        self.setup_typed(&mut g);
        let kn = self.kk.name;
        for (k, v) in &g { if let V::O(o) = v { let isf = matches!(o.borrow().kind, Kind::Fn(_)); if isf && !o.borrow().props.iter().any(|(x, _)| *x == kn) { self.define_own(v, kn, V::S(k.as_str().into()), true); } } }
        let glob = self.global.clone();
        for (k, v) in &g { val(self, &glob, k, v.clone()); }
        for k in ["globalThis", "window", "self", "global"] { val(self, &glob, k, glob.clone()); g.push((k.into(), glob.clone())); }
        g
    }
}
trait IntoV { fn into_v(self) -> V; }
impl IntoV for Rc<str> { fn into_v(self) -> V { V::S(self) } }
