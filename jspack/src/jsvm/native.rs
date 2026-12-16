// Вызов встроенной функции по номеру.
use super::*;

impl VM {
    // ---------- вызов встроенной функции ----------
    pub(super) fn native(&mut self, n: Nat, this: V, args: &[V], nt: bool) -> V {
        let r = self.native_inner(n, this, args, nt);
        // встроенные функции пишут через Set с броском: отказ записи — всегда TypeError
        if self.ro_fail.is_some() { let m = self.ro_fail.take().unwrap(); if self.exc.is_none() && !matches!(n, Nat::RSet) { return self.throw_err(1, &m); } }
        r
    }
    // ToString, который бросает TypeError на Symbol
    pub(super) fn to_str_t(&mut self, v: &V) -> Option<Str> {
        if matches!(v, V::Sym(_)) { self.throw_err(1, "Cannot convert a Symbol value to a string"); return None; }
        if let V::O(_) = v { let p = self.to_prim(v, true); if self.exc.is_some() { return None; } if matches!(p, V::Sym(_)) { self.throw_err(1, "Cannot convert a Symbol value to a string"); return None; } return Some(to_s(&p)); }
        let r = self.to_str(v); if self.exc.is_some() { None } else { Some(r) }
    }
    // this и аргументы строкового метода в порядке спецификации: this в строку, затем аргументы слева направо
    // (строки: ToString, числа: ToIntegerOrInfinity), у includes/startsWith/endsWith ещё запрет RegExp
    pub(super) fn str_prep(&mut self, n: Nat, this: &V, args: &[V]) -> Option<(Str, Vec<V>)> {
        use Nat::*;
        let st = self.to_str_t(this)?;
        // 0 — число, 1 — строка, 2 — строка с проверкой RegExp
        let kinds: &[u8] = match n { IndexOf | LastIndexOf => &[1, 0], Includes | StartsWith | EndsWith => &[2, 0], Slice | Substring | Substr => &[0, 0], At | CharAt | CharCodeAt | CodePointAt | Repeat => &[0], PadStart | PadEnd => &[0, 1], LocaleCompare | Normalize => &[1], _ => &[] };
        let heavy = |x: &V| matches!(x, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Sym(_) | V::Big(_) | V::Nat(_));
        let concat = n == Concat;
        if !args.iter().any(|x| heavy(x)) && !(matches!(n, CharCodeAt | CharAt | CodePointAt | At | Repeat) && matches!(args.first(), Some(V::F(f)) if f.abs() < 1.0 && *f != 0.0)) { return Some((st, args.to_vec())); }
        let mut out = args.to_vec();
        for i in 0..args.len() {
            let k = if concat { 1 } else { match kinds.get(i) { Some(k) => *k, None => continue } };
            let x = args[i].clone();
            if k == 0 {
                match &x {
                    V::Sym(_) => { self.throw_err(1, "Cannot convert a Symbol value to a number"); return None; }
                    V::Big(_) => { self.throw_err(1, "Cannot convert a BigInt value to a number"); return None; }
                    V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_) => { let p = if matches!(x, V::O(_)) { self.to_prim(&x, false) } else { x.clone() }; if self.exc.is_some() { return None; } if matches!(p, V::Sym(_)) { self.throw_err(1, "Cannot convert a Symbol value to a number"); return None; } if matches!(p, V::Big(_)) { self.throw_err(1, "Cannot convert a BigInt value to a number"); return None; } let f = self.num(&p); if self.exc.is_some() { return None; } out[i] = V::F(if f.is_nan() { 0.0 } else { f.trunc() }); }
                    V::F(f) => { out[i] = V::F(if f.is_nan() { 0.0 } else { f.trunc() }); }
                    _ => {}
                }
            } else {
                if k == 2 && heavy(&x) { let r = self.is_regexp(&x)?; if r { let nm = match n { Includes => "includes", StartsWith => "startsWith", _ => "endsWith" }; self.throw_err(1, &format!("First argument to String.prototype.{} must not be a regular expression", nm)); return None; } }
                if heavy(&x) { let t = self.to_str_t(&x)?; out[i] = V::S(t); }
            }
        }
        Some((st, out))
    }
    pub(super) fn str_method(&mut self, n: Nat, this: &V, args: &[V]) -> V {
        use Nat::*;
            if matches!(this, V::U | V::N) { return self.throw_err(1, "String.prototype method called on null or undefined"); }
            if n == StrValue { return match this { V::S(_) => this.clone(), V::O(m) if matches!(m.borrow().kind.prim(), Some(V::S(_))) => { let Some(p) = m.borrow().kind.prim().cloned() else { unreachable!() }; p } _ => self.throw_err(1, "String.prototype.toString requires that 'this' be a String") }; }
            let (st, pargs) = match self.str_prep(n, this, args) { Some(x) => x, None => return V::U }; let args = &pargs[..]; let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
            if n == CharCodeAt && st.is_ascii() { let i = args.first().map_or(0.0, to_n); let i = if i.is_nan() { 0.0 } else { i.trunc() }; return if i >= 0.0 && (i as usize) < st.len() { V::F(st.as_bytes()[i as usize] as f64) } else if i.is_nan() && !st.is_empty() { V::F(st.as_bytes()[0] as f64) } else { V::F(f64::NAN) }; }
            // предел длины строки, как в V8: RangeError вместо гигабайтной аллокации
            if let Some(m) = str_len_error(n, &st, args) { return self.throw_err(2, &m); }
            if n == LocaleCompare { let o = self.to_str(&a(0)); return V::F(locale_cmp(&st, &o) as f64); }
            if n == Normalize { let f = match a(0) { V::U => "NFC".to_string(), v => self.to_str(&v).to_string() }; if !matches!(f.as_str(), "NFC" | "NFD" | "NFKC" | "NFKD") { return self.throw_err(2, &format!("The normalization form should be one of NFC, NFD, NFKC, NFKD.")); } return V::S(normalize_str(&st, &f).into()); }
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
    pub(super) fn native_inner(&mut self, n: Nat, this: V, args: &[V], nt: bool) -> V {
        let orig = n;
        use Nat::*;
        let n = match n { SToLocLower => return self.str_method(ToLower, &this, args), SToLocUpper => return self.str_method(ToUpper, &this, args), SValueOf => return self.str_method(StrValue, &this, args), SIndexOf => IndexOf, SLastIndexOf => LastIndexOf, SIncludes => Includes, SSlice => Slice, SAt => At, o => { if matches!(o, CharCodeAt | Substring | Substr | ToLower | ToUpper | Trim | TrimStart | TrimEnd | CharAt | StartsWith | EndsWith | PadStart | PadEnd | Repeat | CodePointAt | LocaleCompare | Concat | Normalize | StrValue) { return self.str_method(o, &this, args); } o } };
        let sflag = matches!(orig, SIndexOf | SLastIndexOf | SIncludes | SSlice | SAt);
        if sflag { return self.str_method(n, &this, args); }
        // числовые аргументы-объекты: ToPrimitive один раз, до работы метода (valueOf/toString, TypeError)
        let numpos: &[usize] = match n { Slice | Substring | Substr | Splice | At | CharAt | CharCodeAt | CodePointAt | Repeat | PadStart | PadEnd | ToSpliced | ArrWith => &[0, 1], IndexOf | LastIndexOf | Includes | StartsWith | EndsWith => &[1], Fill => &[1, 2], CopyWithin => &[0, 1, 2], _ => &[] };
        // у array-like объекта сначала читается length, потом приводятся аргументы: порядок шагов спецификации важен
        let empty_arr = matches!(&this, V::A(a) if a.borrow().is_empty()) && matches!(n, IndexOf | LastIndexOf | Includes);
        let arrlike = empty_arr || matches!(&this, V::O(m) if !matches!(m.borrow().kind, Kind::Prim(_))) && matches!(n, Slice | Splice | At | IndexOf | LastIndexOf | Includes | Fill | CopyWithin | ArrWith);
        if !arrlike && !numpos.is_empty() && numpos.iter().any(|&i| matches!(args.get(i), Some(V::O(_) | V::Sym(_)))) {
            let mut v2 = args.to_vec();
            for &i in numpos { if let Some(V::O(_) | V::Sym(_)) = args.get(i) { let x = self.num(&args[i]); if self.exc.is_some() { return V::U; } v2[i] = V::F(x); } }
            return self.native_inner(n, this, &v2, nt);
        }
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        if matches!(n, ReTest | ReExec | Match | MatchAll | Replace | ReplaceAll | Split | Search | RegExpCtor) { return self.re_native(n, this, args, nt); }
        if matches!(n, ReToString | ReSym(_) | ReStrNext | ReFlagGet(_) | ReFlagsGet | ReSourceGet | ReEscape) { return self.re_proto_native(n, this, args); }
        if matches!(n, PromiseCtor | PThen | PCatch | PFinally | PResolveS | PRejectS | PAll(_) | PWithResolvers | PTry | PFn(_) | QueueMicro | SetTimer(_) | ClearTimer | PerfNow | IdleLeft) { return self.async_native(n, this, args, nt); }
        if matches!(n, HostParse | HostExec | HostExecModule | HostImportMap | HostFetch | HostFetchAsync | HostConstruct | HostSetProto | HostLayoutRect | Eval) { return self.host_native(n, this, args); }
        if matches!(n, GenNext(_) | AsyncStep(_) | AgStep(_) | AgRet(_)) { return self.gen_native(n, this, args); }
        if matches!(n, IterCtor | IterM(_) | IterF(_) | IterAcc(_) | HelpNext(_)) { return self.iter_native(n, this, args, nt); }
        if matches!(n, ProxyCtor | ProxyRevocable | ProxyRevoke) { return self.proxy_native(n, args, nt); }
        if let GSlot(s, i) = n { return self.slot_get(s, i); }
        if let Disp(c) = n { return self.disp_native(c, this, args, nt); }
        // свойство пространства имён модуля: чтение ячейки экспортёра, до инициализации — ReferenceError
        if let ModGet(s, i) = n { let v = self.slot_get(s, i); if matches!(&v, V::S(t) if &**t == TDZ_MARK) { return self.throw_err(4, "Cannot access binding before initialization"); } return v; }
        if let GSlotSet(s, i) = n { unsafe { (&mut *self.scripts[s as usize].s.get())[i as usize] = a(0); } return V::U; }
        if matches!(n, ABufCtor | ABufLen | ABufSlice | ABufIsView | ABufResize | ABufResizable | ABufMaxLen | ABufDetached | ABufTransfer(_) | TAToSorted | TAToReversed | TAWith | TACtor(_) | TAFrom(_) | TAOf(_) | TALen | TAByteLen | TAByteOff | TABuf | TASet | TASub | DVCtor | DVGet(_) | DVSet(_)
            | TEncCtor | TDecCtor | TEncode | TDecode | Btoa | Atob) { return self.typed_native(n, this, args, nt); }
        if n == ACat && (!(matches!(this, V::A(_)) && args.iter().all(|x| matches!(x, V::A(_)) || !matches!(x, V::O(_) | V::C(_) | V::Nat(_) | V::Re(_)))) || matches!(&this, V::A(a) if self.arr_extra(a).is_some()) || self.proto_idx()) { return self.concat_generic(&this, args); }
        if let V::A(arc) = &this {
            if matches!(n, Sort | Pop | Shift | Reverse | Unshift | Splice | CopyWithin | Fill) && self.proto_idx() && arc.borrow().iter().any(|x| matches!(x, V::H)) { return self.arr_generic_mut(n, &this, args); }
            if matches!(n, Join | Slice | Includes | ToReversed | ToSorted | ArrWith | Flat | FlatMap | ArrToString | ToSpliced) && self.proto_idx() && arc.borrow().iter().any(|x| matches!(x, V::H)) {
                let n_ = arc.borrow().len(); let mut vs = Vec::with_capacity(n_);
                for i in 0..n_ { let x = arc.borrow()[i].clone(); vs.push(if matches!(x, V::H) { self.arr_hole(&this, i).unwrap_or(V::H) } else { x }); if self.exc.is_some() { return V::U; } }
                let t = arr(vs); if let Some(v) = self.arr_native(n, &t, args) { return v; }
            }
            if matches!(n, ForEach | Map | Filter | ASome | Every | Reduce | ReduceRight | IndexOf | LastIndexOf) && self.proto_idx() && arc.borrow().iter().any(|x| matches!(x, V::H)) { return self.arr_generic(n, &this, args); }
            let sp = if matches!(n, Map | Filter | Slice | Splice | ACat | Flat | FlatMap) {
                let len = arc.borrow().len();
                let cl = match n {
                    Map => len as f64, Filter | ACat | Flat | FlatMap => 0.0,
                    Slice => { let (b, e) = (rel(args.first(), len, 0), rel(args.get(1), len, len)); e.saturating_sub(b) as f64 }
                    _ => { let st = rel(args.first(), len, 0); match args.len() { 0 => 0.0, 1 => (len - st) as f64, _ => { let f = to_n(&args[1]); if f.is_nan() || f < 0.0 { 0.0 } else { f.min((len - st) as f64).trunc() } } } }
                };
                match self.species_create(&this, cl) { Ok(x) => x, Err(()) => return V::U }
            } else { None };
            if self.guard_arrs != 0 && !matches!(n, HasOwn | PropIsEnum | IsProtoOf | OToString | OToLocale | ValueOf | ODefAcc(_) | OLookupAcc(_)) && self.arr_special(arc) {
                if matches!(n, Sort | Fill | CopyWithin | Reverse) { return self.arr_generic_mut(n, &this, args); }
                if matches!(n, ForEach | Map | Filter | ASome | Every | Reduce | ReduceRight | IndexOf | LastIndexOf) { return self.arr_generic(n, &this, args); }
                if !matches!(n, Push | Pop | Shift | Unshift | Splice | Reverse | Sort | Fill) { let vs = self.arr_values(arc); let t = arr(vs); if let Some(v) = self.arr_native(n, &t, args) { if let (Some(c), V::A(r)) = (&sp, &v) { let res = r.borrow().clone(); return self.species_fill(c, &res, matches!(n, Slice | ACat)); } return v; } }
            }
            if self.guard_arrs != 0 && matches!(n, Push | Pop | Shift | Unshift | Splice) && self.arr_flags(arc, usize::MAX - self.k_length as usize) & 1 != 0 { return self.arr_generic_mut(n, &this, args); }
            if self.guard_arrs != 0 && matches!(n, Push | Pop | Shift | Unshift | Splice | Reverse | Sort | Fill | CopyWithin) {
                let st = self.arr_st(arc);
                if (st >= 3 && !(matches!(n, Reverse | Sort | CopyWithin) && arc.borrow().len() < 2) && !(n == Fill && arc.borrow().is_empty())) || (st >= 1 && matches!(n, Push | Unshift) && !args.is_empty()) || (st >= 2 && matches!(n, Pop | Shift | Splice) && arc.borrow().len() > 0) {
                    let m = match n { Push | Unshift => format!("Cannot add property {}, object is not extensible", arc.borrow().len()), Pop | Shift => "Cannot delete property of [object Array]".to_string(), _ => "Cannot assign to read only property '0' of object '[object Array]'".to_string() };
                    return self.throw_err(1, &m);
                }
            }
            if let Some(v) = self.arr_native(n, &this, args) {
                if let (Some(c), V::A(r)) = (&sp, &v) { let res = r.borrow().clone(); return self.species_fill(c, &res, matches!(n, Slice | Splice | ACat)); }
                return v;
            }
        }
        else if n == Push && is_proxy(&this) { return self.px_push(&this, args); }
        if let Some(t) = ta_of(&this) { if let Some(v) = self.ta_arr_method(n, &this, t, args) { return v; } }
        if (matches!(n, ForEach | Map | Filter | ASome | Every | Reduce | ReduceRight) && matches!(this, V::S(_) | V::B(_) | V::F(_)))
            || (matches!(n, Find | FindIndex | FindLast | FindLastIndex | Join | Slice | IndexOf | LastIndexOf | Includes | At | Keys | Values | Entries | Flat | FlatMap | Fill | Reverse | Pop | Push | Shift | Unshift | Splice | CopyWithin | Sort | ToSorted | ToReversed | ToSpliced | ArrWith | ArrToString) && matches!(this, V::B(_) | V::F(_) | V::Sym(_) | V::Big(_))) {
            let p = self.proto_of(&this); let bx = new_o(&p, Kind::Prim(Box::new(this.clone()))); return self.native_inner(n, bx, args, nt);
        }
        if matches!(n, ForEach | Map | Filter | ASome | Every | Reduce | ReduceRight | IndexOf | LastIndexOf) && !matches!(this, V::A(_) | V::S(_)) && ta_of(&this).is_none() && !matches!(&this, V::O(o) if match o.borrow().kind { Kind::Map(_) | Kind::Set(_) => n == ForEach, Kind::Prim(ref p) if matches!(**p, V::S(_)) => matches!(n, IndexOf | LastIndexOf), _ => false }) { return self.arr_generic(n, &this, args); }
        if let V::O(o) = &this {
            let plain = match o.borrow().kind { Kind::Map(_) | Kind::Set(_) => false, Kind::Prim(ref p) if matches!(**p, V::S(_)) => !matches!(n, Slice | IndexOf | LastIndexOf | Includes | At), _ => true };
            if plain && matches!(n, Slice | Join | IndexOf | LastIndexOf | Includes | ForEach | Map | Filter | ASome | Every | Reduce | ReduceRight | Find | FindIndex | At | Keys | Values | Entries) {
                // Slice/Includes на array-like длиной больше 4e7: перебор по спецификации без плотной копии (array.rs)
                let xs = if matches!(n, Slice | Includes) && ta_of(&this).is_none() {
                    let Some(len) = self.arr_like_len(&this) else { return V::U };
                    if len > 4.0e7 { return self.arr_huge(n, &this, args, len); }
                    self.arr_like_n(&this, len)
                } else { self.arr_like(&this) };
                let Some(xs) = xs else { return V::U };
                let mut a2 = args.to_vec();
                let pos: &[usize] = if xs.is_empty() && matches!(n, IndexOf | LastIndexOf | Includes) { &[] } else { match n { Slice => &[0, 1], At => &[0], _ => &[1] } };
                for &i in pos { if let Some(V::O(_)) = a2.get(i) { let x = self.num(&a2[i]); if self.exc.is_some() { return V::U; } a2[i] = V::F(x); } }
                let t = arr(xs); if let Some(v) = self.arr_native(n, &t, &a2) { return v; }
            }
        }
        if matches!(n, Push | Pop | Shift | Unshift | Splice | Reverse | Fill | CopyWithin | FindLast | FindLastIndex | Sort | Flat | FlatMap | ToSorted | ToReversed | ToSpliced | ArrWith | ArrToString)
            && (!matches!(this, V::A(_) | V::S(_)) || (n == Sort && matches!(this, V::S(_)))) && ta_of(&this).is_none() && !is_proxy(&this) && !matches!(&this, V::O(o) if matches!(o.borrow().kind, Kind::Map(_) | Kind::Set(_))) { return self.arr_generic_mut(n, &this, args); }
        match n {
            CharCodeAt | IndexOf | LastIndexOf | Slice | Substring | Substr | ToLower | ToUpper | Trim | TrimStart | TrimEnd | CharAt | StartsWith | EndsWith | Includes
            | PadStart | PadEnd | Repeat | CodePointAt | At | LocaleCompare | Concat | Normalize | StrValue => self.str_method(n, &this, args),
            IsWF | ToWF => {
                if matches!(this, V::U | V::N) { return self.throw_err(1, "String.prototype method called on null or undefined"); }
                let Some(st) = self.to_str_t(&this) else { return V::U };
                if n == IsWF { V::B(!st.contains('\u{fffd}')) } else { V::S(st) }
            }
            StrHtml(i) => {
                if matches!(this, V::U | V::N) { return self.throw_err(1, "String.prototype method called on null or undefined"); }
                let st = self.to_str(&this);
                let (tag, attr) = [("a", "name"), ("big", ""), ("blink", ""), ("b", ""), ("tt", ""), ("font", "color"), ("font", "size"), ("i", ""), ("a", "href"), ("small", ""), ("strike", ""), ("sub", ""), ("sup", "")][i as usize];
                let open = if attr.is_empty() { format!("<{}>", tag) } else { let v = self.to_str(&a(0)); format!("<{} {}=\"{}\">", tag, attr, v.replace('"', "&quot;")) };
                V::S(format!("{}{}</{}>", open, st, tag).into())
            }
            StrIter => { if matches!(this, V::U | V::N) { return self.throw_err(1, "String.prototype[Symbol.iterator] called on null or undefined"); } let Some(s) = self.to_str_t(&this) else { return V::U }; let s = s; let xs = s.chars().map(|c| V::S(c.to_string().into())).collect(); self.mk_iter_t(xs, 1) }
            LogErr => { let mut s = String::new(); for (i, x) in args.iter().enumerate() { if i > 0 { s.push(' ') } let t = self.to_str(x); s.push_str(&t); } eprintln!("{}", s); V::U }
            Log => { let mut s = String::new(); for (i, x) in args.iter().enumerate() { if i > 0 { s.push(' ') } let t = self.to_str(x); s.push_str(&t); } self.out.push_str(&s); self.out.push('\n'); V::U }
            M1(c) => {
                let x = args.first().map_or(f64::NAN, |v| self.numx(v));
                V::F(match c {
                    0 => x.floor(), 1 => x.ceil(), 2 => { let r = (x + 0.5).floor(); if r == 0.0 && x < 0.0 { -0.0 } else if r - x > 0.5 { r - 1.0 } else { r } }, 3 => x.trunc(), 4 => x.sqrt(), 5 => x.abs(),
                    6 => x.sin(), 7 => x.cos(), 8 => x.tan(), 9 => x.atan(), 10 => x.exp(), 11 => x.ln(), 12 => if x.is_nan() || x == 0.0 { x } else { x.signum() },
                    13 => x.log2(), 14 => x.log10(), 15 => x.cbrt(), 16 => x.asin(), 17 => x.acos(), 18 => x as f32 as f64,
                    19 => (i32_(&V::F(x)) as u32).leading_zeros() as f64, 20 => x.sinh(), 21 => x.cosh(), 22 => x.tanh(), 23 => x.ln_1p(), 24 => x.exp_m1(),
                    25 => if x == 0.0 || !x.is_finite() { x } else { x.asinh() }, 26 => x.acosh(), 27 => if x == 0.0 { x } else { x.atanh() },
                    _ => f64::NAN,
                })
            }
            Max | Min => {
                let mut r = if n == Max { f64::NEG_INFINITY } else { f64::INFINITY };
                for x in args { let f = self.numx(x); if f.is_nan() { r = f64::NAN; } else if !r.is_nan() { r = if n == Max { if f > r || (f == 0.0 && r == 0.0 && r.is_sign_negative()) { f } else { r } } else if f < r || (f == 0.0 && r == 0.0 && f.is_sign_negative()) { f } else { r }; } }
                V::F(r)
            }
            Pow => { let (x, y) = (self.numx(&a(0)), self.numx(&a(1))); V::F(if y.is_nan() || (x.abs() == 1.0 && y.is_infinite()) { f64::NAN } else { x.powf(y) }) }
            Random => { self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17; V::F((self.rng >> 11) as f64 / (1u64 << 53) as f64) }
            Imul => V::F(i32_(&a(0)).wrapping_mul(i32_(&a(1))) as f64),
            Atan2 => { let (y, x) = (self.numx(&a(0)), self.numx(&a(1))); V::F(y.atan2(x)) },
            Hypot => { let mut s = 0.0; for x in args { let f = self.numx(x); s += f * f; } V::F(s.sqrt()) }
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
            ObjectCtor => match a(0) { V::U | V::N => new_o(&self.pr.object, Kind::Plain), v @ (V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) => v, v => { let p = self.proto_of(&v); new_o(&p, Kind::Prim(Box::new(v))) } },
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
                    let mut ks = self.own_keys(s, true); ks.extend(self.own_sym_keys(s, true));
                    for k in ks { let v = self.get_prop(s, k); if self.exc.is_some() { return V::U; } self.set_prop(&t, k, v); if self.exc.is_some() { return V::U; } }
                }
                t
            }
            OCreate => {
                let p = a(0); if !matches!(p, V::O(_) | V::C(_) | V::N | V::A(_)) { return self.throw_err(1, "Object prototype may only be an Object or null"); }
                let o = new_o(&p, Kind::Plain);
                if !matches!(a(1), V::U) { self.define_props(&o, &a(1)); if self.exc.is_some() { return V::U; } }
                o
            }
            ODefProp => {
                let o = a(0); if !matches!(o, V::O(_) | V::C(_) | V::A(_) | V::Nat(_) | V::Re(_)) { return self.throw_err(1, "Object.defineProperty called on non-object"); }
                let k = self.prop_key(&a(1)); if self.exc.is_some() { return V::U; }
                // TypedArray: индекс вне текущей длины нельзя определить (отсоединённый или сжатый буфер)
                if let Some(t) = ta_of(&o) { let ks = self.keys[k as usize].clone(); if is_index(&ks) && ks.parse::<usize>().map_or(true, |i| i >= t.cur()) { return self.throw_err(1, "Cannot define property on an invalid TypedArray index"); } }
                self.define_by_desc(&o, k, &a(2)); o
            }
            ODefProps => {
                let o = a(0); let d = a(1);
                if !matches!(o, V::O(_) | V::C(_) | V::A(_) | V::Nat(_) | V::Re(_)) { return self.throw_err(1, "Object.defineProperties called on non-object"); }
                self.define_props(&o, &d); if self.exc.is_some() { return V::U; }
                o
            }
            OGetDesc => { let k = self.prop_key(&a(1)); self.descriptor(&a(0), k) }
            OGetDescs => { let src = a(0); let ks = self.own_keys(&src, false); let o = new_o(&self.pr.object, Kind::Plain); for k in ks { let d = self.descriptor(&src, k); self.define_own(&o, k, d, false); } o }
            OGetNames => { if let V::O(m) = &a(0) { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); let ks = self.px_own_keys_all(&m); if self.exc.is_some() { return V::U; } return arr(ks.into_iter().filter(|k| !self.sym_key(*k)).map(|k| V::S(self.keys[k as usize].clone())).collect()); } } let ks = self.own_keys(&a(0), false); arr(ks.into_iter().map(|k| V::S(self.keys[k as usize].clone())).collect()) }
            OGetSyms => {
                let ks: Vec<u32> = match a(0) {
                    V::O(m) if matches!(m.borrow().kind, Kind::Proxy(_)) => { let ks = self.px_own_keys_all(&m); if self.exc.is_some() { return V::U; } ks }
                    V::O(m) => m.borrow().props.iter().map(|x| x.0).collect(),
                    V::C(c) => c.obj.get().map_or(vec![], |m| m.borrow().props.iter().map(|x| x.0).collect()),
                    _ => vec![] };
                arr(ks.into_iter().filter(|k| self.sym_key(*k) && !self.keys[*k as usize].starts_with("\u{1}#")).map(V::Sym).collect())
            }
            OGetProto => { let o = a(0); if matches!(o, V::U | V::N) { return self.throw_err(1, "Cannot convert undefined or null to object"); } self.get_proto(&o) }
            RGetDesc => { if !self.r_obj(&a(0)) { return V::U; } let k = self.prop_key(&a(1)); if self.exc.is_some() { return V::U; } self.descriptor(&a(0), k) }
            RGetProto => { if !self.r_obj(&a(0)) { return V::U; } self.get_proto(&a(0)) }
            RSetProto => {
                let (o, p) = (a(0), a(1));
                if !self.r_obj(&o) { return V::U; }
                if !matches!(p, V::O(_) | V::N | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) { return self.throw_err(1, "Object prototype may only be an Object or null"); }
                let r = self.set_proto(&o, &p); V::B(r && self.exc.is_none())
            }
            RIsExt => { if !self.r_obj(&a(0)) { return V::U; } let r = self.is_extensible(&a(0)); V::B(r && self.exc.is_none()) }
            RPrevExt => { if !self.r_obj(&a(0)) { return V::U; } let r = self.prevent_ext(&a(0)); V::B(r && self.exc.is_none()) }
            OSetProto => {
                let (o, p) = (a(0), a(1));
                if matches!(o, V::U | V::N) { return self.throw_err(1, "Object.setPrototypeOf called on null or undefined"); }
                if !matches!(p, V::O(_) | V::N | V::C(_)) { return self.throw_err(1, "Object prototype may only be an Object or null"); }
                if is_proxy(&o) { if !self.set_proto(&o, &p) && self.exc.is_none() { return self.throw_err(1, "'setPrototypeOf' on proxy: trap returned falsish"); } return o; }
                if let Some(m) = self.proto_set_error(&o, &p) { return self.throw_err(1, m); }
                match &o { V::O(m) => m.borrow_mut().proto = p, V::C(c) => self.fobj(c).borrow_mut().proto = p, V::Re(r) => self.reobj(r).borrow_mut().proto = p, V::A(x) => self.set_arr_proto(x, p), _ => {} }
                o
            }
            OFreeze(l) => {
                let x = a(0);
                if l == 1 && is_proxy(&x) { if !self.prevent_ext(&x) && self.exc.is_none() { return self.throw_err(1, "'preventExtensions' on proxy: trap returned falsish"); } return x; }
                let cell = match &x { V::O(o) => Some(o.clone()), V::C(c) => Some(self.fobj(c)), V::Re(r) => Some(self.reobj(r)), V::Nat(n) => Some(self.nat_obj(*n)), _ => None };
                if let Some(o) = cell { let mut ob = o.borrow_mut(); if !ob.hidden.contains(&NOEXT) { ob.hidden.push(NOEXT) } let f = if l == 3 { self.n_setters += 1; FROZEN } else if l == 2 { SEALED } else { 0 }; if f != 0 && !ob.hidden.contains(&f) { ob.hidden.push(f) } }
                if let V::A(arr) = &x { self.arr_set_st(arr, l, true); }
                x
            }
            OIsFrozen(l) => {
                let x = a(0);
                if l == 1 && is_proxy(&x) { let r = self.is_extensible(&x); return V::B(r && self.exc.is_none()); }
                let cell = match &x { V::O(o) => Some(o.clone()), V::C(c) => c.obj.get().cloned(), V::Re(r) => r.obj.get().cloned(), V::Nat(n) => self.nat_objs.get(n).cloned(), _ => None };
                let r = match &x {
                    V::A(arr) => { let st = self.arr_st(arr); match l { 3 => st >= 3 || (st >= 1 && arr.borrow().is_empty() && self.arr_extra(arr).is_none()), 2 => st >= 2 || (st >= 1 && arr.borrow().is_empty()), _ => st == 0 } }
                    V::O(_) | V::C(_) | V::Re(_) | V::Nat(_) => match cell {
                        Some(o) => { let ob = o.borrow(); let ne = ob.no_ext();
                            match l { 1 => !ne, 2 => ne && ob.props.iter().all(|(k, _)| ob.is_nc(*k)), _ => ne && ob.props.iter().all(|(k, v)| ob.is_nc(*k) && (matches!(v, V::Acc(_)) || ob.is_ro(*k))) } }
                        None => l == 1,
                    },
                    _ => l != 1 };
                V::B(r)
            }
            OIs => { let (x, y) = (a(0), a(1)); V::B(match (&x, &y) { (V::F(p), V::F(q)) => (p.is_nan() && q.is_nan()) || (p == q && p.is_sign_negative() == q.is_sign_negative()), _ => seq_eq(&x, &y) }) }
            // Object.groupBy(items, f): объект без прототипа, ключ — результат f, значение — массив элементов
            OGroupBy => {
                let Some(items) = self.iterate(&a(0)) else { return V::U };
                let f = a(1); if !callable(&f) { return self.throw_err(1, "callback is not a function"); }
                let o = new_o(&V::N, Kind::Plain);
                for (i, it) in items.into_iter().enumerate() {
                    let Some(k) = self.call_fn(&f, V::U, vec![it.clone(), V::F(i as f64)]) else { return V::U };
                    let k = self.prop_key(&k);
                    match self.get_prop(&o, k) { V::A(g) => g.borrow_mut().push(it), _ => self.define_own(&o, k, arr(vec![it]), false) }
                }
                o
            }
            OFromEntries => {
                let Some(items) = self.iterate(&a(0)) else { return V::U };
                let o = new_o(&self.pr.object, Kind::Plain);
                for it in items { let k = self.get_elem(&it, &V::F(0.0)); let v = self.get_elem(&it, &V::F(1.0)); let k = self.prop_key(&k); self.define_own(&o, k, v, false); }
                o
            }
            ProtoGet => { if matches!(this, V::U | V::N) { return self.throw_err(1, "Cannot convert undefined or null to object"); } self.get_proto(&this) }
            // Function.prototype.caller/arguments: у обычных нестрогих функций null, у остальных (строгие, стрелки, классы, методы, bind, встроенные) TypeError
            FRestrictGet => match &this { V::C(c) if { let c = c.clone(); self.fns[c.fid as usize].sloppy && self.fn_has_proto(&c) } => V::N, _ => self.throw_err(1, "'caller', 'callee', and 'arguments' properties may not be accessed on strict mode functions or the arguments objects for calls to them") },
            FRestrictSet => self.throw_err(1, "'caller', 'callee', and 'arguments' properties may not be accessed on strict mode functions or the arguments objects for calls to them"),
            ProtoSet => { if matches!(this, V::U | V::N) { return self.throw_err(1, "Object.prototype.__proto__ called on null or undefined"); } let p = a(0); if matches!(p, V::O(_) | V::N | V::C(_)) { if let Some(m) = self.proto_set_error(&this, &p) { return self.throw_err(1, m); } match &this { V::O(m) => m.borrow_mut().proto = p, V::C(c) => self.fobj(c).borrow_mut().proto = p, V::Re(r) => self.reobj(r).borrow_mut().proto = p, V::A(x) => self.set_arr_proto(x, p), _ => {} } } V::U }
            RApply => { let f = a(0); if !callable(&f) { return self.throw_err(1, "Function.prototype.apply was called on a non-function"); } let xs = match self.list_from(&a(2)) { Some(x) => x, None => return V::U }; self.call_fn(&f, a(1), xs).unwrap_or(V::U) }
            RConstruct => {
                let f = a(0); if !self.is_ctor(&f) { return self.throw_err(1, "Reflect.construct target is not a constructor"); }
                let nt = if args.len() > 2 { a(2) } else { f.clone() };
                if !self.is_ctor(&nt) { return self.throw_err(1, "Reflect.construct newTarget is not a constructor"); }
                let xs = match self.list_from(&a(1)) { Some(x) => x, None => return V::U };
                self.construct_with(f, xs, nt)
            }
            RGet => { let (o, k) = (a(0), a(1)); if !self.r_obj(&o) { return V::U; } if args.len() > 2 && matches!(o, V::O(_)) { let kid = match self.elem_key(&k) { Ok(i) => self.ks(&i.to_string()), Err(k) => k }; return self.get_prop_recv(&o, kid, &args[2]); } self.get_elem(&o, &k) }
            RSet => {
                let (o, k) = (a(0), a(1));
                if !self.r_obj(&o) { return V::U; }
                if !matches!(o, V::O(_)) { self.set_elem(&o, &k, a(2)); return V::B(self.exc.is_none()); }
                let kid = match self.elem_key(&k) { Ok(i) => self.ks(&i.to_string()), Err(k) => k };
                let r = if args.len() > 3 { Some(args[3].clone()) } else { None };
                if let Some(rv) = &r { if !matches!(rv, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) { return V::B(false); } }
                V::B(self.reflect_set(&o, kid, a(2), r.as_ref()))
            }
            RHas => { let (o, k) = (a(0), a(1)); if !self.r_obj(&o) { return V::U; } self.op_in(&k, &o) }
            RDelete => {
                let (o, k) = (a(0), a(1));
                if !self.r_obj(&o) { return V::U; }
                let kid = match self.elem_key(&k) { Ok(i) => self.ks(&i.to_string()), Err(k) => k };
                V::B(self.del_prop(&o, kid) && self.exc.is_none())
            }
            ROwnKeys => { let o = a(0); if !self.r_obj(&o) { return V::U; } if let V::O(m) = &o { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); let ks = self.px_own_keys_all(&m); return arr(ks.into_iter().map(|k| self.key_v(k)).collect()); } } let ks = self.own_keys(&o, false); let mut v: Vec<V> = ks.into_iter().map(|k| V::S(self.keys[k as usize].clone())).collect(); if let V::O(m) = &o { let syms: Vec<u32> = m.borrow().props.iter().map(|x| x.0).filter(|k| self.sym_key(*k) && !self.keys[*k as usize].starts_with("\u{1}#")).collect(); for k in syms { v.push(V::Sym(k)); } } arr(v) }
            RDefProp => { let o = a(0); if !matches!(o, V::O(_) | V::C(_) | V::A(_) | V::Nat(_) | V::Re(_)) { return self.throw_err(1, "Reflect.defineProperty called on non-object"); } let k = self.prop_key(&a(1)); if self.exc.is_some() { return V::U; } if !matches!(a(2), V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) { return self.throw_err(1, "Property description must be an object"); } if let V::O(m) = &o { if matches!(m.borrow().kind, Kind::Proxy(_)) { let m = m.clone(); return V::B(self.px_define(&m, k, &a(2))); } if m.borrow().hidden.iter().any(|&h| h == FROZEN || h == NOEXT) && (m.borrow().hidden.contains(&FROZEN) || m.borrow().props.pos(k).is_none()) { return V::B(false); } } self.define_by_desc(&o, k, &a(2)); if let Some(e) = self.exc.clone() { let msg = self.get_prop(&e, self.kk.message); let ms = if let V::S(m) = msg { m.to_string() } else { String::new() }; if ms.starts_with("Cannot redefine property") || ms.starts_with("Cannot define property") || ms.contains("is not extensible") { self.exc = None; return V::B(false); } return V::U; } V::B(true) }
            StructClone => { let mut seen = FxHashMap::default(); match self.sclone(&a(0), &mut seen) { Some(v) => v, None => V::U } }
            WithObj => match a(0) { V::U | V::N => self.throw_err(1, "Cannot convert undefined or null to object"), v @ (V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) => v, v => { let p = self.proto_of(&v); new_o(&p, Kind::Prim(Box::new(v))) } },
            // чтение и запись найденной привязки with: сначала повторная проверка наличия (в строгом режиме пропажа — ReferenceError)
            WithGet | WithSet => {
                let name = self.to_str(&a(1)); let k = self.ks(&name); let strict = truthy(&a(if n == WithGet { 2 } else { 3 }));
                let h = self.has_prop(&a(0), k); if self.exc.is_some() { return V::U; }
                if !h && strict { if self.miss.is_some() { self.miss_hit(k); } return self.throw_err(4, &format!("{} is not defined", name)); }
                if n == WithGet { if !h { return V::U; } self.get_prop(&a(0), k) }
                else { let v = a(2); self.set_prop(&a(0), k, v.clone()); if self.ro_fail.is_some() { let m = self.ro_fail.take().unwrap(); if strict { return self.throw_err(1, &m); } } v }
            }
            // with: первый объект списка, в котором есть имя и оно не закрыто @@unscopables; нет — undefined
            WithFind => {
                let name = self.to_str(&a(0)); let k = self.ks(&name); let uk = self.ks("\u{1}Symbol.unscopables");
                for w in args.iter().skip(1) {
                    let h = self.has_prop(w, k); if self.exc.is_some() { return V::U; }
                    if !h { continue; }
                    let u = self.get_prop(w, uk); if self.exc.is_some() { return V::U; }
                    if matches!(u, V::O(_) | V::C(_) | V::A(_) | V::Re(_) | V::Nat(_)) {
                        let b = self.get_prop(&u, k); if self.exc.is_some() { return V::U; }
                        if truthy(&b) { continue; }
                    }
                    return w.clone();
                }
                V::U
            }
            TplStr => match a(0) { V::Sym(_) => self.throw_err(1, "Cannot convert a Symbol value to a string"), v => V::S(self.to_str(&v)) },
            ObjHasOwn => { let o = a(0); if matches!(o, V::U | V::N) { return self.throw_err(1, "Cannot convert undefined or null to object"); } let k = self.prop_key(&a(1)); V::B(self.own_has(&o, k)) }
            HasOwn => { let k = self.prop_key(&a(0)); if self.exc.is_some() { return V::U; } if matches!(this, V::U | V::N) { return self.throw_err(1, "Cannot convert undefined or null to object"); } V::B(self.own_has(&this, k)) }
            OToString => {
                if !matches!(this, V::U | V::N) { let t = self.get_prop(&this, self.kk.tostringtag); if self.exc.is_some() { return V::U; } if let V::S(s) = t { return V::S(format!("[object {}]", s).into()); } }
                V::S(format!("[object {}]", self.obj_tag(&this)).into())
            }
            OToLocale => { if matches!(this, V::U | V::N) { return self.throw_err(1, "Object.prototype.toLocaleString called on null or undefined"); } let f = self.get_prop(&this, self.kk.tostring); if self.exc.is_some() { return V::U; } self.call_fn(&f, this, vec![]).unwrap_or(V::U) }
            ODefAcc(g) => {
                if matches!(this, V::U | V::N) { return self.throw_err(1, "Object.prototype.__defineGetter__ called on null or undefined"); }
                let f = a(1); if !callable(&f) { return self.throw_err(1, "Object.prototype.__defineGetter__: Expecting function"); }
                let k = self.prop_key(&a(0)); if self.exc.is_some() { return V::U; }
                let d = new_o(&self.pr.object, Kind::Plain);
                let (kg, ke, kc) = (self.ks(if g { "get" } else { "set" }), self.ks("enumerable"), self.ks("configurable"));
                self.define_own(&d, kg, f, true); self.define_own(&d, ke, V::B(true), true); self.define_own(&d, kc, V::B(true), true);
                self.define_by_desc(&this, k, &d); V::U
            }
            OLookupAcc(g) => {
                if matches!(this, V::U | V::N) { return self.throw_err(1, "Object.prototype.__lookupGetter__ called on null or undefined"); }
                let k = self.prop_key(&a(0)); if self.exc.is_some() { return V::U; }
                let kg = self.ks(if g { "get" } else { "set" });
                let mut p = this.clone();
                for _ in 0..10000 {
                    if matches!(p, V::U | V::N) { break; }
                    if self.exc.is_some() { return V::U; }
                    if self.own_has(&p, k) { let d = self.descriptor(&p, k); return if matches!(d, V::O(_)) { self.get_prop(&d, kg) } else { V::U }; }
                    p = self.get_proto(&p);
                }
                V::U
            }
            ValueOf => if matches!(this, V::U | V::N) { self.throw_err(1, "Cannot convert undefined or null to object") } else { this },
            NumValueOf | BoolValueOf => { let num = n == NumValueOf; match &this { V::F(_) if num => this, V::B(_) if !num => this, V::O(o) => match o.borrow().kind.prim() { Some(v @ V::F(_)) if num => v.clone(), Some(v @ V::B(_)) if !num => v.clone(), _ => { return self.throw_err(1, if num { "Number.prototype.valueOf requires that 'this' be a Number" } else { "Boolean.prototype.valueOf requires that 'this' be a Boolean" }) } }, _ => self.throw_err(1, if num { "Number.prototype.valueOf requires that 'this' be a Number" } else { "Boolean.prototype.valueOf requires that 'this' be a Boolean" }) } }
            BigCtor => {
                if nt { return self.throw_err(1, "BigInt is not a constructor"); }
                let x = a(0); let x = if matches!(x, V::O(_) | V::A(_)) { self.to_prim(&x, false) } else { x };
                match &x {
                    V::F(f) if !(f.is_finite() && *f == f.trunc()) => self.throw_err(2, &format!("The number {} cannot be converted to a BigInt because it is not an integer", num_str(*f))),
                    V::U | V::N | V::Sym(_) => self.throw_err(1, &format!("Cannot convert {} to a BigInt", to_s(&x))),
                    _ => match big_of(&x) { Some(v) => V::Big(Rc::new(v)), None => self.throw_err(3, &format!("Cannot convert {} to a BigInt", to_s(&x))) },
                }
            }
            BigValueOf => match &this { V::Big(_) => this.clone(), V::O(o) => match o.borrow().kind.prim() { Some(v @ V::Big(_)) => v.clone(), _ => return self.throw_err(1, "BigInt.prototype.valueOf requires that 'this' be a BigInt") }, _ => return self.throw_err(1, "BigInt.prototype.valueOf requires that 'this' be a BigInt") },
            BigToString => {
                let x: Bi = match &this { V::Big(b) => (**b).clone(), V::O(o) => match o.borrow().kind.prim() { Some(V::Big(b)) => (**b).clone(), _ => return self.throw_err(1, "BigInt.prototype.toString requires that 'this' be a BigInt") }, _ => return self.throw_err(1, "BigInt.prototype.toString requires that 'this' be a BigInt") };
                let r = match a(0) { V::U => 10, v => to_n(&v) as u32 };
                if !(2..=36).contains(&r) { return self.throw_err(2, "toString() radix must be between 2 and 36"); }
                V::S(big_radix(&x, r).into())
            }
            BigAsN(signed) => { let bits = to_n(&a(0)); match big_of(&a(1)) { Some(x) if matches!(a(1), V::Big(_)) => V::Big(Rc::new(big_as_n(bits, &x, signed))), _ => self.throw_err(1, "Cannot convert to a BigInt") } }
            IsProtoOf => { let v = a(0); if !matches!(v, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) { return V::B(false); } if matches!(this, V::U | V::N) { return self.throw_err(1, "Cannot convert undefined or null to object"); } let mut q = self.get_proto(&v); for _ in 0..10000 { if self.exc.is_some() { return V::U; } if matches!(q, V::N | V::U) { break; } if seq_eq(&q, &this) { return V::B(true); } q = self.get_proto(&q); } V::B(false) }
            PropIsEnum => { let k = self.prop_key(&a(0)); if self.exc.is_some() { return V::U; } if matches!(this, V::U | V::N) { return self.throw_err(1, "Cannot convert undefined or null to object"); } if matches!(this, V::O(_) | V::A(_) | V::C(_)) { let d = self.descriptor(&this, k); if matches!(d, V::U) { return V::B(false); } let e = self.kk.enumerable; return V::B(truthy(&self.get_prop(&d, e))); } let ks = self.own_keys(&this, true); V::B(ks.contains(&k)) }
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
            FToString => V::S(self.fn_to_string(&this)),
            RetGlobal => self.global.clone(), Noop => V::U, RetThis | SpeciesGet => this,
            NToString | ToFixed | NToPrec | NToExp => {
                let x = match &this { V::F(f) => *f, V::O(o) => match o.borrow().kind.prim() { Some(V::F(f)) => *f, _ => f64::NAN }, _ => return self.throw_err(1, "Number.prototype.toString requires that 'this' be a Number") };
                if matches!(&this, V::O(o) if !matches!(o.borrow().kind.prim(), Some(V::F(_)))) { return self.throw_err(1, "Number.prototype.toString requires that 'this' be a Number"); }
                if n == NToString {
                    let r = match a(0) { V::U => 10, v => { let t = self.num(&v); if self.exc.is_some() { return V::U; } t as u32 } };
                    if !(2..=36).contains(&r) { return self.throw_err(2, "toString() radix must be between 2 and 36"); }
                    V::S(radix_str(x, r).into())
                } else if n == NToPrec || n == NToExp {
                    if matches!(a(0), V::U) && n == NToPrec { return V::S(num_str(x).into()); }
                    let d = if matches!(a(0), V::Big(_)) { self.throw_err(1, "Cannot convert a BigInt value to a number"); f64::NAN } else { self.num(&a(0)) }; if self.exc.is_some() { return V::U; }
                    let d = if d.is_nan() { 0.0 } else { d.trunc() };
                    if !x.is_finite() { return V::S(num_str(x).into()); }
                    if n == NToPrec { if !(1.0..=100.0).contains(&d) { return self.throw_err(2, "toPrecision() argument must be between 1 and 100"); } }
                    else if !(0.0..=100.0).contains(&d) { return self.throw_err(2, "toExponential() argument must be between 0 and 100"); }
                    V::S(to_prec_exp(x, if matches!(a(0), V::U) { None } else { Some(d as usize) }, n == NToPrec).into())
                } else {
                    let d = if matches!(a(0), V::Big(_)) { self.throw_err(1, "Cannot convert a BigInt value to a number"); f64::NAN } else { self.num(&a(0)) }; if self.exc.is_some() { return V::U; }
                    let d = if d.is_nan() { 0.0 } else { d.trunc() };
                    if !(0.0..=100.0).contains(&d) { return self.throw_err(2, "toFixed() digits argument must be between 0 and 100"); }
                    V::S(to_fixed(x, d as usize).into())
                }
            }
            BoolToString => V::S(match &this { V::B(b) => if *b { "true" } else { "false" }, V::O(o) => match o.borrow().kind.prim() { Some(V::B(true)) => "true", _ => "false" }, _ => "false" }.into()),
            NIsFinite => V::B(matches!(a(0), V::F(f) if f.is_finite())), NIsNaN => V::B(matches!(a(0), V::F(f) if f.is_nan())),
            NIsSafe => V::B(matches!(a(0), V::F(f) if f.is_finite() && f == f.trunc() && f.abs() <= 9007199254740991.0)),
            NIsInt => V::B(matches!(a(0), V::F(f) if f.is_finite() && f == f.trunc())),
            // import.meta: в модуле свой объект на модуль (a(0) — номер модуля); в скрипте один на всё выполнение, адрес из location
            ImportMeta => {
                if let V::F(f) = a(0) { return self.mod_meta(f as usize); }
                let g = self.global.clone(); let k = self.ks(" importmeta"); let m = self.get_prop(&g, k);
                if !matches!(m, V::U) { return m; }
                let m = new_o(&V::N, Kind::Plain);
                let kl = self.ks("location"); let loc = self.get_prop(&g, kl); let kh = self.ks("href");
                let url = if matches!(loc, V::O(_)) { self.get_prop(&loc, kh) } else { V::S("".into()) };
                let ku = self.ks("url"); self.set_prop(&m, ku, url);
                self.define_own(&g, k, m.clone(), true); m
            }
            // import(...): обещание; загрузка, связывание и выполнение идут отдельной задачей (ImportRun), после возврата из текущего кода
            ImportDyn => {
                let p = self.new_promise();
                let s = self.to_str(&a(0)).to_string();
                if let Some(e) = self.exc.take() { self.settle(&p, false, e); return p; }
                let base = match a(1) {
                    V::F(f) => self.host.mods.list.get(f as usize).map(|r| r.key.clone()).unwrap_or_default(),
                    _ => {
                        let g = self.global.clone(); let kl = self.ks("location"); let loc = self.get_prop(&g, kl); let kh = self.ks("href");
                        let href = if matches!(loc, V::O(_)) { self.get_prop(&loc, kh) } else { V::U };
                        match href { V::S(h) if h.starts_with("http") => h.to_string(), _ => String::new() }
                    }
                };
                // import(x, { with: { type: 'json' } }): тип запроса дописывается к адресу меткой, как у статического import
                let mut s = s;
                if matches!(a(2), V::O(_)) {
                    let kw = self.ks("with"); let w = self.get_prop(&a(2), kw); let kt = self.ks("type");
                    if matches!(w, V::O(_)) { let t = self.get_prop(&w, kt); if matches!(&t, V::S(x) if &**x == "json") { s.push_str("\0json"); } }
                    if let Some(e) = self.exc.take() { self.settle(&p, false, e); return p; }
                }
                let f = self.natd(ImportRun, vec![p.clone(), V::S(s.as_str().into()), V::S(base.as_str().into())]);
                self.lp.micro.push_back(Job::Call { f, args: vec![] });
                p
            }
            ImportRun => {
                let Some(d) = self.cur_data.take() else { return V::U };
                let (p, s, base) = (d[0].clone(), self.to_str(&d[1]).to_string(), self.to_str(&d[2]).to_string());
                match self.mod_import(&base, &s) { Ok(ns) => self.resolve_p(&p, ns), Err(e) => self.settle(&p, false, e) }
                V::U
            }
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
            ArrayCtor => { if args.len() == 1 { if let V::F(f) = args[0] { if f < 0.0 || f != f.trunc() || f > 4.0e9 || f as usize > super::object::MAX_DENSE { return self.throw_err(2, "Invalid array length"); } return arr(vec![V::H; f as usize]); } } arr(args.to_vec()) }
            IsArray => V::B(matches!(a(0), V::A(_)) || (is_proxy(&a(0)) && matches!(proxy_target(&a(0)), V::A(_)))),
            ArrFrom | ArrOf if matches!(this, V::C(_)) => {
                // Class.from / Class.of у подкласса Array: результат принадлежит подклассу
                let r = self.native(n, V::U, args, nt); let kp = self.kk.prototype; let pr = self.get_prop(&this, kp);
                if let (V::A(x), V::O(_)) = (&r, &pr) { self.set_arr_proto(x, pr.clone()); }
                r
            }
            ArrFrom => {
                let src = a(0); if matches!(src, V::U | V::N) { return self.throw_err(1, "undefined is not iterable"); }
                let has_iter = matches!(src, V::A(_) | V::S(_)) || { let f = self.get_prop(&src, self.kk.iter); callable(&f) } || matches!(&src, V::O(o) if matches!(o.borrow().kind, Kind::Map(_) | Kind::Set(_) | Kind::Iter(..)));
                let f = a(1);
                // обычный итерируемый объект + функция отображения: брать по одному, а при ошибке функции закрыть итератор (return()),
                // иначе бесконечный итератор не кончается, а return() не вызывается
                if has_iter && callable(&f) && Self::iter_lazy_kind(&src) {
                    let Some(opened) = self.iter_open(&src) else { return V::U };
                    if let Some(rec) = opened {
                        if let V::A(r) = &rec {
                            let mut out = Vec::new(); let mut i = 0usize;
                            loop {
                                match self.iter_step(r) {
                                    Ok(Some(x)) => {
                                        let Some(m) = self.call_fn(&f, a(2), vec![x, V::F(i as f64)]) else { self.iter_close_one(&rec); return V::U };
                                        out.push(m); i += 1;
                                    }
                                    Ok(None) => return arr(out),
                                    Err(e) => { self.exc = Some(e); return V::U }
                                }
                            }
                        }
                    }
                }
                let Some(xs) = (if has_iter { self.iterate(&src) } else { self.arr_like(&src) }) else { return V::U };
                if callable(&f) { let mut out = Vec::with_capacity(xs.len()); for (i, x) in xs.into_iter().enumerate() { let Some(r) = self.call_fn(&f, a(2), vec![x, V::F(i as f64)]) else { return V::U }; out.push(r); } arr(out) } else { arr(xs) }
            }
            ArrOf => arr(args.to_vec()),
            StringCtor => { let s = match a(0) { V::U if args.is_empty() => "".into(), V::Sym(k) => format!("Symbol({})", self.sym_desc(k)).into(), v => self.to_str(&v) }; if nt { let p = self.pr.string.clone(); new_o(&p, Kind::Prim(Box::new(V::S(s)))) } else { V::S(s) } }
            NumberCtor => { let f = if args.is_empty() { 0.0 } else { self.num(&a(0)) }; if nt { let p = self.pr.number.clone(); new_o(&p, Kind::Prim(Box::new(V::F(f)))) } else { V::F(f) } }
            BooleanCtor => { let b = truthy(&a(0)); if nt { let p = self.pr.boolean.clone(); new_o(&p, Kind::Prim(Box::new(V::B(b)))) } else { V::B(b) } }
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
                // AggregateError(errors, message, options): сообщение и параметры сдвинуты на одну позицию
                let sh = (kind == 7) as usize;
                if kind == 7 { let errs = self.iterate(&a(0)).unwrap_or_default(); let ke = self.ks("errors"); self.define_own(&o, ke, arr(errs), true); }
                if !matches!(a(sh), V::U) { let m = self.to_str(&a(sh)); self.define_own(&o, self.kk.message, V::S(m), true); }
                if let V::O(_) = a(sh + 1) { let kc = self.ks("cause"); if self.has_prop(&a(sh + 1), kc) { let c = self.get_prop(&a(sh + 1), kc); self.define_own(&o, kc, c, true); } }
                let s = self.to_str(&o); let ks = self.ks("stack");
                // при JSVM_TRACE=1 в стек попадают имена выполняющихся функций (самая внутренняя первой)
                let fr = self.stack_frames();
                self.define_own(&o, ks, V::S(format!("{}{}", s, fr).into()), true);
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
                let d = match a(0) { V::U => "!:".into(), v => { let Some(t) = self.to_str_t(&v) else { return V::U }; format!(":{}", t) } }; self.sym_n += 1;
                V::Sym(self.ks(&format!("\u{1}{}{}", self.sym_n, d)))
            }
            SymToString | SymDesc | SymValueOf | SymToPrim => {
                let sv = match this { V::Sym(k) => Some(k), V::O(o) => if let Some(V::Sym(k)) = o.borrow().kind.prim() { Some(*k) } else { None }, _ => None };
                let Some(k) = sv else { return self.throw_err(1, "Symbol method called on incompatible receiver") };
                match n {
                    SymToString => V::S(format!("Symbol({})", self.sym_desc(k)).into()),
                    SymDesc => { let ks = &self.keys[k as usize]; if ks.ends_with("!:") && ks[1..ks.len() - 2].bytes().all(|b| b.is_ascii_digit()) { V::U } else { V::S(self.sym_desc(k).into()) } }
                    _ => V::Sym(k),
                }
            }
            SymFor => { let Some(d) = self.to_str_t(&a(0)) else { return V::U }; V::Sym(self.ks(&format!("\u{1}for:{}", d))) }
            SymKeyFor => match a(0) { V::Sym(k) => { let ks = self.keys[k as usize].clone(); match ks.strip_prefix("\u{1}for:") { Some(d) => V::S(d.into()), None => V::U } } _ => self.throw_err(1, "is not a symbol") },
            MGroupBy => {
                let Some(items) = self.iterate(&a(0)) else { return V::U };
                let f = a(1); if !callable(&f) { return self.throw_err(1, "callback is not a function"); }
                let m = new_o(&self.pr.map, Kind::Map(Box::new(MapData::default())));
                for (i, it) in items.into_iter().enumerate() {
                    let Some(k) = self.call_fn(&f, V::U, vec![it.clone(), V::F(i as f64)]) else { return V::U };
                    let V::O(mo) = &m else { unreachable!() };
                    let mut mb = mo.borrow_mut();
                    let Kind::Map(d) = &mut mb.kind else { unreachable!() };
                    match d.get(&k) { Some(V::A(g)) => g.borrow_mut().push(it), _ => d.set(k, arr(vec![it])) }
                }
                m
            }
            MapCtor(set) | WMapCtor(set) => {
                if !nt { return self.throw_err(1, if set { "Constructor Set requires 'new'" } else { "Constructor Map requires 'new'" }); }
                let weak = matches!(n, WMapCtor(_));
                let o = if let V::O(_) = this { this } else { new_o(&self.pr.map, Kind::Plain) };
                if let V::O(m) = &o { m.borrow_mut().kind = { let d = Box::new(if weak { MapData::new_weak() } else { MapData::default() }); if set { Kind::Set(d) } else { Kind::Map(d) } }; }
                if !matches!(a(0), V::U | V::N) {
                    let key = self.ks(if set { "add" } else { "set" });
                    let adder = self.get_prop(&o, key); if self.exc.is_some() { return V::U; }
                    if !callable(&adder) { let ad = self.to_str(&adder); return self.throw_err(1, &format!("'{}' returned for property '{}' of object '#<{}>' is not a function", ad, if set { "add" } else { "set" }, match (weak, set) { (false, false) => "Map", (false, true) => "Set", (true, false) => "WeakMap", _ => "WeakSet" })); }
                    let code = ((((weak as u8) << 1) | set as u8) << 4) | if set { 10 } else { 1 };
                    let V::O(m) = &o else { unreachable!() };
                    if matches!(&adder, V::Nat(MB(c)) if *c == code) && matches!(a(0), V::A(_) | V::S(_) | V::O(_)) && (!matches!(a(0), V::O(_)) || matches!(&a(0), V::O(ob) if matches!(ob.borrow().kind, Kind::Map(_) | Kind::Set(_)))) {
                        let Some(items) = self.iterate(&a(0)) else { return V::U };
                        for it in items {
                            if set { if weak && !self.can_weak(&it) { return self.throw_err(1, "Invalid value used in weak set"); } if let Kind::Set(d) = &mut m.borrow_mut().kind { d.set(it, V::U) } }
                            else { if !matches!(it, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) { let sv = self.to_str(&it); return self.throw_err(1, &format!("Iterator value {} is not an entry object", sv)); } let k = self.get_elem(&it, &V::F(0.0)); let v = self.get_elem(&it, &V::F(1.0)); if self.exc.is_some() { return V::U; } if weak && !self.can_weak(&k) { return self.throw_err(1, "Invalid value used as weak map key"); } if let Kind::Map(d) = &mut m.borrow_mut().kind { d.set(k, v) } }
                        }
                    } else {
                        let o2 = o.clone();
                        let ok = self.each_lazy(&a(0), &mut |vm: &mut VM, it: V| {
                            let args = if set { vec![it] } else {
                                if !matches!(it, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) { let sv = vm.to_str(&it); vm.throw_err(1, &format!("Iterator value {} is not an entry object", sv)); return false; }
                                let k = vm.get_elem(&it, &V::F(0.0)); if vm.exc.is_some() { return false; }
                                let v = vm.get_elem(&it, &V::F(1.0)); if vm.exc.is_some() { return false; }
                                vec![k, v]
                            };
                            vm.call_fn(&adder, o2.clone(), args).is_some()
                        });
                        if !ok { return V::U; }
                    }
                }
                o
            }
            MB(c) => {
                let (kind, w) = (c >> 4, (c & 15) as usize);
                let ok = match &this { V::O(m) => match &m.borrow().kind { Kind::Map(d) => kind == if d.weak.is_some() { 2 } else { 0 }, Kind::Set(d) => kind == if d.weak.is_some() { 3 } else { 1 }, _ => false }, _ => false };
                const BASE: [Nat; 13] = [MGet, MSet, MHas, MDelete, MClear, MForEach, MKeys, MValues, MEntries, MSize, SAdd, MGetOrInsert, MGetOrInsertComputed];
                if !ok { return self.throw_err(1, &format!("Method {}.prototype.{} called on incompatible receiver {}", ["Map", "Set", "WeakMap", "WeakSet"][kind as usize], ["get", "set", "has", "delete", "clear", "forEach", "keys", "values", "entries", "size", "add", "getOrInsert", "getOrInsertComputed"][w], to_s(&this))); }
                self.native(BASE[w], this, args, nt)
            }
            SUnion | SInter | SDiff | SSymDiff | SSubset | SSuperset | SDisjoint => self.set_op(n, &this, args),
            MGetOrInsert | MGetOrInsertComputed => {
                let V::O(m) = &this else { return self.throw_err(1, "Method Map.prototype.getOrInsert called on incompatible receiver") };
                let mut key = a(0); if let V::F(f) = key { if f == 0.0 { key = V::F(0.0); } }
                let weak = matches!(&m.borrow().kind, Kind::Map(d) if d.weak.is_some());
                if weak && !(matches!(key, V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) || matches!(key, V::Sym(k) if !self.keys[k as usize].starts_with("\u{1}for:"))) { return self.throw_err(1, "Invalid value used as weak map key"); }
                if n == MGetOrInsertComputed && !callable(&a(1)) { return self.throw_err(1, "callback is not a function"); }
                let cur = match &m.borrow().kind { Kind::Map(d) => d.get(&key).cloned(), _ => None };
                if let Some(v) = cur { return v; }
                let v = if n == MGetOrInsertComputed { match self.call_fn(&a(1), V::U, vec![key.clone()]) { Some(v) => v, None => return V::U } } else { a(1) };
                if let Kind::Map(d) = &mut m.borrow_mut().kind { d.set(key, v.clone()); }
                v
            }
            MGet | MSet | MHas | MDelete | MClear | MForEach | MKeys | MValues | MEntries | MSize | SAdd => {
                let V::O(m) = &this else { return self.throw_err(1, "Method Map.prototype called on incompatible receiver") };
                let mut mb = m.borrow_mut();
                let (d, set) = match &mut mb.kind { Kind::Map(d) => (d, false), Kind::Set(d) => (d, true), _ => { drop(mb); return self.throw_err(1, "Method Map.prototype called on incompatible receiver"); } };
                if matches!(n, MSet | SAdd) && d.weak.is_some() && !(matches!(a(0), V::O(_) | V::A(_) | V::C(_) | V::Re(_) | V::Nat(_)) || matches!(a(0), V::Sym(k) if !self.keys[k as usize].starts_with("\u{1}for:"))) {
                    drop(mb); return self.throw_err(1, if set { "Invalid value used in weak set" } else { "Invalid value used as weak map key" });
                }
                match n {
                    MGet => d.get(&a(0)).cloned().unwrap_or(V::U),
                    MSet | SAdd => { if set { d.set(a(0), V::U) } else { d.set(a(0), a(1)) } drop(mb); this }
                    MHas => V::B(d.get(&a(0)).is_some()),
                    MDelete => V::B(d.del(&a(0))),
                    MClear => { d.clear(); V::U }
                    MSize => V::F(d.live() as f64),
                    MKeys | MValues | MEntries => {
                        let pos = Rc::new(std::cell::Cell::new(0usize)); d.track(&pos); drop(mb);
                        let mode = match n { MKeys => 0u8, MValues => 1, _ => 2 };
                        new_o(&self.itp[if set { 3 } else { 2 }], Kind::MapIter(Box::new(MapIt { src: this.clone(), pos, mode })))
                    }
                    MForEach => {
                        // живой обход: элементы, добавленные в ходе обхода, тоже посещаются, удалённые — нет
                        d.lock += 1; drop(mb); let f = a(0);
                        let unlock = |m: &Rc<RefCell<Obj>>| { if let Kind::Map(d) | Kind::Set(d) = &mut m.borrow_mut().kind { d.lock = d.lock.saturating_sub(1); } };
                        if !callable(&f) { unlock(m); return self.throw_err(1, "forEach callback is not a function"); }
                        let mut i = 0;
                        loop {
                            let ent = { let mb = m.borrow(); match &mb.kind { Kind::Map(d) | Kind::Set(d) => d.ents.get(i).cloned(), _ => None } };
                            let Some(ent) = ent else { break };
                            i += 1;
                            let Some((k, v)) = ent else { continue };
                            let args = if set { vec![k.clone(), k, this.clone()] } else { vec![v, k, this.clone()] };
                            if self.call_fn(&f, a(1), args).is_none() { unlock(m); return V::U; }
                        }
                        unlock(m);
                        V::U
                    }
                    _ => unreachable!(),
                }
            }
            ItNext => {
                let V::O(m) = &this else { return self.throw_err(1, "next called on incompatible receiver") };
                if matches!(m.borrow().kind, Kind::MapIter(..)) { return match self.map_iter_step(m) { Some(v) => self.iter_result(v, false), None => self.iter_result(V::U, true) }; }
                if !matches!(m.borrow().kind, Kind::Iter(..)) { return self.throw_err(1, "next method called on incompatible receiver"); }
                let r = match &mut m.borrow_mut().kind { Kind::Iter(b) => if b.i < b.xs.len() { b.i += 1; Some(b.xs[b.i - 1].clone()) } else { None }, _ => None };
                match r { Some(v) => self.iter_result(v, false), None => self.iter_result(V::U, true) }
            }
            JParse => { let s = self.to_str(&a(0)); let v = self.json_parse(&s); if self.exc.is_some() { return V::U; }
                let r = a(1);
                if callable(&r) { let root = new_o(&self.pr.object, Kind::Plain); let ke = self.ks(""); self.define_own(&root, ke, v, false); return self.json_revive(&root, V::S("".into()), &r); }
                v }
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

}
