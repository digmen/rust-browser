// Стартовое окружение: глобальные объекты и прототипы.
use super::*;

impl VM {
    // ---------- стартовое окружение ----------
    pub(super) fn setup(&mut self) -> Vec<(String, V)> {
        use Nat::*;
        let pr = self.pr.clone();
        let fp = pr.function.clone();
        let meths = |vm: &mut VM, o: &V, xs: &[(&str, Nat)]| for (k, n) in xs { let k = vm.ks(k); vm.nat_names.entry(*n).or_insert(k); vm.define_own(o, k, V::Nat(*n), true); };
        let val = |vm: &mut VM, o: &V, k: &str, v: V| { let k = vm.ks(k); vm.define_own(o, k, v, true); };
        let getter = |vm: &mut VM, o: &V, k: &str, n: Nat| { let k = vm.ks(k); vm.define_own(o, k, V::Acc(Rc::new((V::Nat(n), V::U))), true); };
        let ctor = |vm: &mut VM, n: Nat, proto: &V| -> V {
            let c = new_o(&fp, Kind::Fn(n)); let (kp, kc) = (vm.kk.prototype, vm.kk.constructor);
            vm.define_own(&c, kp, proto.clone(), true); vm.define_own(proto, kc, c.clone(), true);
            if let V::O(m) = &c { let mut mb = m.borrow_mut(); mb.set_flag(kp, RO_BIT, true); mb.set_flag(kp, NC_BIT, true); }
            c
        };
        let it = self.kk.iter;
        { let gn = self.ks("get __proto__"); let sn = self.ks("set __proto__"); self.nat_names.entry(ProtoGet).or_insert(gn); self.nat_names.entry(ProtoSet).or_insert(sn); self.nat_len.insert(ProtoSet, 1); } { let k = self.ks("__proto__"); let po = pr.object.clone(); self.define_own(&po, k, V::Acc(Rc::new((V::Nat(ProtoGet), V::Nat(ProtoSet)))), true); }
        for n in ["caller", "arguments"] { let k = self.ks(n); let fo = pr.function.clone(); self.define_own(&fo, k, V::Acc(Rc::new((V::Nat(FRestrictGet), V::Nat(FRestrictSet)))), true); }
        meths(self, &pr.object, &[("hasOwnProperty", HasOwn), ("toString", OToString), ("toLocaleString", OToLocale), ("valueOf", ValueOf), ("__defineGetter__", ODefAcc(true)), ("__defineSetter__", ODefAcc(false)), ("__lookupGetter__", OLookupAcc(true)), ("__lookupSetter__", OLookupAcc(false)), ("isPrototypeOf", IsProtoOf), ("propertyIsEnumerable", PropIsEnum)]);
        meths(self, &pr.function, &[("call", FCall), ("apply", FApply), ("bind", FBind), ("toString", FToString)]);
        meths(self, &pr.array, &[("push", Push), ("pop", Pop), ("shift", Shift), ("unshift", Unshift), ("slice", Slice), ("splice", Splice), ("concat", ACat), ("join", Join),
            ("reverse", Reverse), ("sort", Sort), ("indexOf", IndexOf), ("lastIndexOf", LastIndexOf), ("includes", Includes), ("forEach", ForEach), ("map", Map), ("filter", Filter),
            ("reduce", Reduce), ("reduceRight", ReduceRight), ("some", ASome), ("every", Every), ("find", Find), ("findIndex", FindIndex), ("findLast", FindLast), ("findLastIndex", FindLastIndex),
            ("fill", Fill), ("keys", Keys), ("values", Values), ("entries", Entries), ("flat", Flat), ("flatMap", FlatMap), ("at", At), ("toString", ArrToString),
            ("copyWithin", CopyWithin), ("toSorted", ToSorted), ("toReversed", ToReversed), ("toSpliced", ToSpliced), ("with", ArrWith)]);
        self.define_own(&pr.array, it, V::Nat(Values), true);
        meths(self, &pr.string, &[("charCodeAt", CharCodeAt), ("indexOf", SIndexOf), ("lastIndexOf", SLastIndexOf), ("slice", SSlice), ("substring", Substring), ("substr", Substr),
            ("toLowerCase", ToLower), ("toUpperCase", ToUpper), ("toLocaleLowerCase", SToLocLower), ("toLocaleUpperCase", SToLocUpper), ("trim", Trim), ("trimStart", TrimStart), ("trimEnd", TrimEnd),
            ("trimLeft", TrimStart), ("trimRight", TrimEnd), ("charAt", CharAt), ("startsWith", StartsWith), ("endsWith", EndsWith), ("includes", SIncludes), ("padStart", PadStart), ("padEnd", PadEnd),
            ("repeat", Repeat), ("codePointAt", CodePointAt), ("at", SAt), ("localeCompare", LocaleCompare), ("concat", Concat), ("normalize", Normalize), ("toString", StrValue), ("valueOf", SValueOf),
            ("isWellFormed", IsWF), ("toWellFormed", ToWF), ("anchor", StrHtml(0)), ("big", StrHtml(1)), ("blink", StrHtml(2)), ("bold", StrHtml(3)), ("fixed", StrHtml(4)), ("fontcolor", StrHtml(5)), ("fontsize", StrHtml(6)), ("italics", StrHtml(7)), ("link", StrHtml(8)), ("small", StrHtml(9)), ("strike", StrHtml(10)), ("sub", StrHtml(11)), ("sup", StrHtml(12)),
            ("match", Match), ("matchAll", MatchAll), ("replace", Replace), ("replaceAll", ReplaceAll), ("split", Split), ("search", Search)]);
        self.define_own(&pr.string, it, V::Nat(StrIter), true); { let nm = self.ks("[Symbol.iterator]"); self.nat_names.entry(StrIter).or_insert(nm); }
        meths(self, &pr.number, &[("toString", NToString), ("toFixed", ToFixed), ("toPrecision", NToPrec), ("toExponential", NToExp), ("valueOf", NumValueOf), ("toLocaleString", NToString)]);
        for n in [ToFixed, NToPrec, NToExp] { self.nat_len.insert(n, 1); }
        meths(self, &pr.boolean, &[("toString", BoolToString), ("valueOf", BoolValueOf)]);
        meths(self, &pr.bigint, &[("toString", BigToString), ("toLocaleString", BigToString), ("valueOf", BigValueOf)]);
        { let tt = self.ks("\u{1}Symbol.toStringTag"); let pb = pr.bigint.clone(); self.define_own(&pb, tt, V::S("BigInt".into()), true); if let V::O(m) = &pb { m.borrow_mut().set_flag(tt, RO_BIT, true); } }
        meths(self, &pr.regexp, &[("test", ReTest), ("exec", ReExec), ("toString", ReToString)]);
        for (i, nm) in ["hasIndices", "global", "ignoreCase", "multiline", "dotAll", "unicode", "unicodeSets", "sticky"].iter().enumerate() {
            let k = self.ks(nm); let gn = self.ks(&format!("get {}", nm)); self.nat_names.entry(ReFlagGet(i as u8)).or_insert(gn);
            self.define_own(&pr.regexp, k, V::Acc(Rc::new((V::Nat(ReFlagGet(i as u8)), V::U))), true);
        }
        getter(self, &pr.regexp, "flags", ReFlagsGet); getter(self, &pr.regexp, "source", ReSourceGet);
        for (nm, n) in [("flags", ReFlagsGet), ("source", ReSourceGet)] { let gn = self.ks(&format!("get {}", nm)); self.nat_names.entry(n).or_insert(gn); }
        for (i, (nm, len)) in [("match", 1), ("matchAll", 1), ("replace", 2), ("search", 1), ("split", 2)].iter().enumerate() {
            let k = self.ks(&format!("\u{1}Symbol.{}", nm)); let fnm = self.ks(&format!("[Symbol.{}]", nm));
            self.nat_names.entry(ReSym(i as u8)).or_insert(fnm); self.nat_len.insert(ReSym(i as u8), *len);
            self.define_own(&pr.regexp, k, V::Nat(ReSym(i as u8)), true);
        }
        meths(self, &pr.symbol, &[("toString", SymToString), ("valueOf", SymValueOf)]); getter(self, &pr.symbol, "description", SymDesc);
        { let k = self.ks("\u{1}Symbol.toPrimitive"); let nm = self.ks("[Symbol.toPrimitive]"); self.nat_names.entry(SymToPrim).or_insert(nm); self.nat_len.insert(SymToPrim, 1);
          let ps = pr.symbol.clone(); self.define_own(&ps, k, V::Nat(SymToPrim), true); if let V::O(m) = &ps { m.borrow_mut().set_flag(k, RO_BIT, true); }
          let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(&ps, tt, V::S("Symbol".into()), true); if let V::O(m) = &ps { m.borrow_mut().set_flag(tt, RO_BIT, true); } }
        {
            // методы коллекций: у каждого вида свой экземпляр с проверкой получателя (Map, Set, WeakMap, WeakSet)
            const NM: [&str; 13] = ["get", "set", "has", "delete", "clear", "forEach", "keys", "values", "entries", "get size", "add", "getOrInsert", "getOrInsertComputed"];
            const LN: [u32; 13] = [1, 2, 1, 1, 0, 1, 0, 0, 0, 0, 1, 2, 2];
            let mut reg = |vm: &mut VM, o: &V, kind: u8, xs: &[(&str, usize)]| for (k, w) in xs {
                let n = MB((kind << 4) | *w as u8); let nm = vm.ks(NM[*w]); vm.nat_names.entry(n).or_insert(nm); vm.nat_len.insert(n, LN[*w]);
                let k = vm.ks(k); let v = if *w == 9 { V::Acc(Rc::new((V::Nat(n), V::U))) } else { V::Nat(n) }; vm.define_own(o, k, v, true);
            };
            let ents = |vm: &mut VM, o: &V, kind: u8, w: usize| { let n = V::Nat(MB((kind << 4) | w as u8)); vm.define_own(o, it, n, true); };
            reg(self, &pr.map, 0, &[("get", 0), ("set", 1), ("has", 2), ("delete", 3), ("clear", 4), ("entries", 8), ("forEach", 5), ("keys", 6), ("values", 7), ("size", 9), ("getOrInsert", 11), ("getOrInsertComputed", 12)]);
            ents(self, &pr.map, 0, 8);
            meths(self, &pr.set, &[("union", SUnion), ("intersection", SInter), ("difference", SDiff), ("symmetricDifference", SSymDiff), ("isSubsetOf", SSubset), ("isSupersetOf", SSuperset), ("isDisjointFrom", SDisjoint)]);
            reg(self, &pr.set, 1, &[("has", 2), ("add", 10), ("delete", 3), ("clear", 4), ("entries", 8), ("forEach", 5), ("size", 9), ("values", 7), ("keys", 7)]);
            ents(self, &pr.set, 1, 7);
            for (p, t) in [(&pr.map, "Map"), (&pr.set, "Set")] { let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(p, tt, V::S(t.into()), true); if let V::O(m) = p { m.borrow_mut().set_flag(tt, RO_BIT, true); } }
        }
        meths(self, &pr.iter, &[("next", ItNext)]); self.define_own(&pr.iter, it, V::Nat(RetThis), true);
        meths(self, &pr.genp, &[("next", GenNext(0)), ("return", GenNext(1)), ("throw", GenNext(2))]); self.define_own(&pr.genp, it, V::Nat(RetThis), true);
        { let tt = self.ks("\u{1}Symbol.toStringTag"); let pg = pr.genp.clone(); self.define_own(&pg, tt, V::S("Generator".into()), true); if let V::O(m) = &pg { m.borrow_mut().set_flag(tt, RO_BIT, true); } }
        { let dm: Vec<(&str, u8)> = vec![("getFullYear", 0), ("getMonth", 1), ("getDate", 2), ("getDay", 3), ("getHours", 4), ("getMinutes", 5), ("getSeconds", 6), ("getMilliseconds", 7),
            ("getUTCFullYear", 0x40), ("getUTCMonth", 0x41), ("getUTCDate", 0x42), ("getUTCDay", 0x43), ("getUTCHours", 0x44), ("getUTCMinutes", 0x45), ("getUTCSeconds", 0x46), ("getUTCMilliseconds", 0x47),
            ("getTimezoneOffset", 8), ("getYear", 9), ("setTime", 10), ("setFullYear", 11), ("setMonth", 12), ("setDate", 13), ("setHours", 14), ("setMinutes", 15), ("setSeconds", 16), ("setMilliseconds", 17),
            ("setUTCFullYear", 0x4b), ("setUTCMonth", 0x4c), ("setUTCDate", 0x4d), ("setUTCHours", 0x4e), ("setUTCMinutes", 0x4f), ("setUTCSeconds", 0x50), ("setUTCMilliseconds", 0x51),
            ("toString", 20), ("toDateString", 21), ("toTimeString", 22), ("toUTCString", 23), ("toGMTString", 23), ("toLocaleString", 24), ("toLocaleDateString", 25), ("toLocaleTimeString", 26),
            ("setYear", 18), ("toJSON", 27), ("valueOf", 28), ("getTime", 29), ("toISOString", 32)];
          let list: Vec<(&str, Nat)> = dm.iter().map(|&(n, c)| (n, DateM(c))).collect(); meths(self, &pr.date, &list);
          let k = self.ks("\u{1}Symbol.toPrimitive"); let fnm = self.ks("[Symbol.toPrimitive]"); self.nat_names.entry(DateM(33)).or_insert(fnm); self.nat_len.insert(DateM(33), 1);
          let d = pr.date.clone(); self.define_own(&d, k, V::Nat(DateM(33)), true); if let V::O(m) = &d { let mut mb = m.borrow_mut(); mb.set_flag(k, RO_BIT, true); } }
        let ename = ["Error", "TypeError", "RangeError", "SyntaxError", "ReferenceError", "URIError", "EvalError", "AggregateError"];
        meths(self, &pr.errs[0], &[("toString", ErrToString)]);
        let mut errs = Vec::new();
        for (i, nm) in ename.iter().enumerate() {
            let p = pr.errs[i].clone(); val(self, &p, "name", V::S((*nm).into())); val(self, &p, "message", V::S("".into()));
            let c = ctor(self, ErrCtor(i as u8), &p); if i == 0 { meths(self, &c, &[("captureStackTrace", Noop)]); val(self, &c, "stackTraceLimit", V::F(10.0)); } errs.push((nm.to_string(), c));
        }
        let object = ctor(self, ObjectCtor, &pr.object);
        meths(self, &object, &[("keys", OKeys), ("values", OValues), ("entries", OEntries), ("assign", OAssign), ("create", OCreate), ("defineProperty", ODefProp), ("defineProperties", ODefProps),
            ("getOwnPropertyDescriptor", OGetDesc), ("getOwnPropertyDescriptors", OGetDescs), ("getOwnPropertyNames", OGetNames), ("getOwnPropertySymbols", OGetSyms), ("getPrototypeOf", OGetProto), ("setPrototypeOf", OSetProto),
            ("freeze", OFreeze(3)), ("seal", OFreeze(2)), ("preventExtensions", OFreeze(1)), ("isFrozen", OIsFrozen(3)), ("isSealed", OIsFrozen(2)), ("isExtensible", OIsFrozen(1)), ("is", OIs), ("fromEntries", OFromEntries), ("groupBy", OGroupBy), ("hasOwn", ObjHasOwn)]);
        { let rf = new_o(&pr.object, Kind::Plain); let k = self.ks("Reflect"); let g = self.global.clone(); self.define_own(&g, k, rf.clone(), true);
          meths(self, &rf, &[("apply", RApply), ("construct", RConstruct), ("get", RGet), ("set", RSet), ("has", RHas), ("deleteProperty", RDelete), ("ownKeys", ROwnKeys), ("defineProperty", RDefProp),
            ("getOwnPropertyDescriptor", RGetDesc), ("getPrototypeOf", RGetProto), ("setPrototypeOf", RSetProto), ("isExtensible", RIsExt), ("preventExtensions", RPrevExt)]);
          let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(&rf, tt, V::S("Reflect".into()), true); if let V::O(m) = &rf { let mut mb = m.borrow_mut(); mb.set_flag(tt, RO_BIT, true); } }
        let array = ctor(self, ArrayCtor, &pr.array); meths(self, &array, &[("isArray", IsArray), ("from", ArrFrom), ("of", ArrOf)]);
        let string = ctor(self, StringCtor, &pr.string); meths(self, &string, &[("fromCharCode", FromCharCode), ("fromCodePoint", FromCodePoint), ("raw", StrRaw)]);
        let number = ctor(self, NumberCtor, &pr.number);
        meths(self, &number, &[("isFinite", NIsFinite), ("isNaN", NIsNaN), ("isInteger", NIsInt), ("isSafeInteger", NIsSafe), ("parseInt", ParseInt), ("parseFloat", ParseFloat)]);
        for (k, v) in [("MAX_SAFE_INTEGER", 9007199254740991.0), ("MIN_SAFE_INTEGER", -9007199254740991.0), ("EPSILON", f64::EPSILON), ("MAX_VALUE", f64::MAX), ("MIN_VALUE", 5e-324),
            ("POSITIVE_INFINITY", f64::INFINITY), ("NEGATIVE_INFINITY", f64::NEG_INFINITY), ("NaN", f64::NAN)] { val(self, &number, k, V::F(v)); if let V::O(m) = &number { let kid = self.ks(k); let mut mb = m.borrow_mut(); mb.set_flag(kid, RO_BIT, true); mb.set_flag(kid, NC_BIT, true); } }
        let boolean = ctor(self, BooleanCtor, &pr.boolean);
        let bigint = ctor(self, BigCtor, &pr.bigint); meths(self, &bigint, &[("asIntN", BigAsN(true)), ("asUintN", BigAsN(false))]);
        let proxy = { let pp = new_o(&pr.object, Kind::Plain); let c = ctor(self, ProxyCtor, &pp); meths(self, &c, &[("revocable", ProxyRevocable)]); let k = self.ks("prototype"); if let V::O(m) = &c { m.borrow_mut().props.remove_key(k); } c };
        let function = ctor(self, FunctionCtor, &pr.function);
        // прототипы функций особых видов: у них свой constructor (GeneratorFunction, AsyncFunction, AsyncGeneratorFunction)
        { let mut ks = Vec::new(); for nm in ["GeneratorFunction", "AsyncFunction", "AsyncGeneratorFunction"] {
            let p = new_o(&fp, Kind::Plain); let c = ctor(self, FunctionCtor, &p); let kn = self.kk.name; self.define_own(&c, kn, V::S(nm.into()), true); ks.push(p);
        } let tt = self.ks("\u{1}Symbol.toStringTag"); for (p, nm) in ks.iter().zip(["GeneratorFunction", "AsyncFunction", "AsyncGeneratorFunction"]) { self.define_own(p, tt, V::S(nm.into()), true); if let V::O(m) = p { m.borrow_mut().set_flag(tt, RO_BIT, true); } } self.pr.fkind = ks; }
        let regexp = ctor(self, RegExpCtor, &pr.regexp); self.re_ctor = regexp.clone(); meths(self, &regexp, &[("escape", ReEscape)]);
        let symbol = ctor(self, SymbolCtor, &pr.symbol); meths(self, &symbol, &[("for", SymFor), ("keyFor", SymKeyFor)]);
        for s in ["iterator", "asyncIterator", "toStringTag", "hasInstance", "toPrimitive", "species", "dispose", "asyncDispose", "isConcatSpreadable", "unscopables", "match", "matchAll", "replace", "search", "split"] {
            let k = self.ks(&format!("\u{1}Symbol.{}", s)); val(self, &symbol, s, V::Sym(k));
            let pk = self.ks(s); if let V::O(m) = &symbol { let mut mb = m.borrow_mut(); mb.set_flag(pk, RO_BIT, true); mb.set_flag(pk, NC_BIT, true); }
        }
        { // Array.prototype: length 0 и @@unscopables (объект без прототипа, свойства перечислимые)
            let un = new_o(&V::N, Kind::Plain);
            for nm in ["at", "copyWithin", "entries", "fill", "find", "findIndex", "findLast", "findLastIndex", "flat", "flatMap", "includes", "keys", "toReversed", "toSorted", "toSpliced", "values"] { let kk = self.ks(nm); self.define_own(&un, kk, V::B(true), false); }
            let uk = self.ks("\u{1}Symbol.unscopables"); self.define_own(&pr.array, uk, un, true); if let V::O(m) = &pr.array { m.borrow_mut().set_flag(uk, RO_BIT, true); }
            let lk = self.ks("length"); self.define_own(&pr.array, lk, V::F(0.0), true); if let V::O(m) = &pr.array { m.borrow_mut().set_flag(lk, NC_BIT, true); }
        }
        let map = ctor(self, MapCtor(false), &pr.map); let set = ctor(self, MapCtor(true), &pr.set); meths(self, &map, &[("groupBy", MGroupBy)]);
        let wmap = { let p = new_o(&pr.object, Kind::Plain); let c = ctor(self, WMapCtor(false), &p);
            for (k, w) in [("delete", 3usize), ("get", 0), ("set", 1), ("has", 2), ("getOrInsert", 11), ("getOrInsertComputed", 12)] { let n = MB((2 << 4) | w as u8); let nm = self.ks(["get", "set", "has", "delete", "", "", "", "", "", "", "", "getOrInsert", "getOrInsertComputed"][w]); self.nat_names.entry(n).or_insert(nm); self.nat_len.insert(n, if w == 1 || w >= 11 { 2 } else { 1 }); let kk = self.ks(k); self.define_own(&p, kk, V::Nat(n), true); }
            let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(&p, tt, V::S("WeakMap".into()), true); if let V::O(m) = &p { m.borrow_mut().set_flag(tt, RO_BIT, true); } c };
        let wset = { let p = new_o(&pr.object, Kind::Plain); let c = ctor(self, WMapCtor(true), &p);
            for (k, w) in [("delete", 3usize), ("has", 2), ("add", 10)] { let n = MB((3 << 4) | w as u8); let nm = self.ks(["get", "set", "has", "delete", "clear", "forEach", "keys", "values", "entries", "get size", "add"][w]); self.nat_names.entry(n).or_insert(nm); self.nat_len.insert(n, 1); let kk = self.ks(k); self.define_own(&p, kk, V::Nat(n), true); }
            let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(&p, tt, V::S("WeakSet".into()), true); if let V::O(m) = &p { m.borrow_mut().set_flag(tt, RO_BIT, true); } c };
        let date = ctor(self, DateCtor, &pr.date); meths(self, &date, &[("now", DateNow), ("UTC", DateM(30)), ("parse", DateM(31))]);
        let math = new_o(&pr.object, Kind::Plain);
        let m1 = ["floor", "ceil", "round", "trunc", "sqrt", "abs", "sin", "cos", "tan", "atan", "exp", "log", "sign", "log2", "log10", "cbrt", "asin", "acos", "fround", "clz32", "sinh", "cosh", "tanh", "log1p", "expm1", "asinh", "acosh", "atanh"];
        for (i, nm) in m1.iter().enumerate() { meths(self, &math, &[(*nm, M1(i as u8))]); }
        meths(self, &math, &[("max", Max), ("min", Min), ("pow", Pow), ("random", Random), ("imul", Imul), ("atan2", Atan2), ("hypot", Hypot)]);
        for (k, v) in [("PI", std::f64::consts::PI), ("E", std::f64::consts::E), ("LN2", std::f64::consts::LN_2), ("LN10", std::f64::consts::LN_10), ("LOG2E", std::f64::consts::LOG2_E),
            ("LOG10E", std::f64::consts::LOG10_E), ("SQRT2", std::f64::consts::SQRT_2), ("SQRT1_2", std::f64::consts::FRAC_1_SQRT_2)] { val(self, &math, k, V::F(v)); if let V::O(m) = &math { let kid = self.ks(k); let mut mb = m.borrow_mut(); mb.set_flag(kid, RO_BIT, true); mb.set_flag(kid, NC_BIT, true); } }
        { let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(&math, tt, V::S("Math".into()), true); if let V::O(m) = &math { let mut mb = m.borrow_mut(); mb.set_flag(tt, RO_BIT, true); } }
        let json = new_o(&pr.object, Kind::Plain); meths(self, &json, &[("parse", JParse), ("stringify", JStringify)]);
        { let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(&json, tt, V::S("JSON".into()), true); if let V::O(m) = &json { m.borrow_mut().set_flag(tt, RO_BIT, true); } }
        let promise = ctor(self, PromiseCtor, &pr.promise);
        { // Symbol.species: геттер, возвращающий this
            let sp = self.ks("\u{1}Symbol.species"); let nm = self.ks("get [Symbol.species]"); self.nat_names.entry(SpeciesGet).or_insert(nm);
            for c in [&array, &regexp, &promise, &map, &set] { self.define_own(c, sp, V::Acc(Rc::new((V::Nat(SpeciesGet), V::U))), true); }
        }
        meths(self, &pr.promise, &[("then", PThen), ("catch", PCatch), ("finally", PFinally)]);
        meths(self, &promise, &[("resolve", PResolveS), ("reject", PRejectS), ("all", PAll(0)), ("allSettled", PAll(1)), ("race", PAll(2)), ("any", PAll(3)), ("allKeyed", PAll(4)), ("allSettledKeyed", PAll(5)), ("withResolvers", PWithResolvers), ("try", PTry)]);
        let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(&pr.promise, tt, V::S("Promise".into()), true); if let V::O(m) = &pr.promise { m.borrow_mut().set_flag(tt, RO_BIT, true); }
        let perf = new_o(&pr.object, Kind::Plain); meths(self, &perf, &[("now", PerfNow)]);
        let console = new_o(&pr.object, Kind::Plain); meths(self, &console, &[("log", Log), ("info", Log), ("warn", LogErr), ("error", LogErr), ("debug", Log)]);
        { let tt = self.ks("\u{1}Symbol.toStringTag"); self.define_own(&console, tt, V::S("console".into()), true); if let V::O(m) = &console { m.borrow_mut().set_flag(tt, RO_BIT, true); } }
        let mut g: Vec<(String, V)> = vec![
            ("Object".into(), object), ("Array".into(), array), ("String".into(), string), ("Number".into(), number), ("Boolean".into(), boolean), ("BigInt".into(), bigint), ("Proxy".into(), proxy), ("Function".into(), function),
            ("RegExp".into(), regexp), ("Symbol".into(), symbol), ("Map".into(), map), ("Set".into(), set), ("WeakMap".into(), wmap), ("WeakSet".into(), wset), ("Date".into(), date),
            ("Math".into(), math), ("JSON".into(), json), ("console".into(), console), ("Promise".into(), promise), ("performance".into(), perf),
            ("queueMicrotask".into(), V::Nat(QueueMicro)), ("structuredClone".into(), V::Nat(StructClone)), (" tostr".into(), V::Nat(TplStr)), (" wto".into(), V::Nat(WithObj)), (" wfind".into(), V::Nat(WithFind)), (" wget".into(), V::Nat(WithGet)), (" wset".into(), V::Nat(WithSet)), ("setTimeout".into(), V::Nat(SetTimer(0))), ("setInterval".into(), V::Nat(SetTimer(1))), ("setImmediate".into(), V::Nat(SetTimer(4))), ("clearImmediate".into(), V::Nat(ClearTimer)),
            ("requestAnimationFrame".into(), V::Nat(SetTimer(2))), ("requestIdleCallback".into(), V::Nat(SetTimer(3))), ("__afterFrame".into(), V::Nat(SetTimer(5))),
            ("clearTimeout".into(), V::Nat(ClearTimer)), ("clearInterval".into(), V::Nat(ClearTimer)), ("cancelAnimationFrame".into(), V::Nat(ClearTimer)), ("cancelIdleCallback".into(), V::Nat(ClearTimer)),
            (" impmeta".into(), V::Nat(ImportMeta)), (" impdyn".into(), V::Nat(ImportDyn)), ("parseInt".into(), V::Nat(ParseInt)), ("parseFloat".into(), V::Nat(ParseFloat)), ("isNaN".into(), V::Nat(GIsNaN)), ("isFinite".into(), V::Nat(GIsFinite)),
            ("NaN".into(), V::F(f64::NAN)), ("Infinity".into(), V::F(f64::INFINITY)),
            ("encodeURIComponent".into(), V::Nat(EncURI(true))), ("encodeURI".into(), V::Nat(EncURI(false))), ("decodeURIComponent".into(), V::Nat(DecURI)), ("decodeURI".into(), V::Nat(DecURI)), ("escape".into(), V::Nat(Escape)), ("unescape".into(), V::Nat(Unescape)),
        ];
        g.extend(errs);
        self.setup_typed(&mut g);
        self.setup_dispose(&mut g);
        self.setup_iter_helpers(&mut g);
        let kn = self.kk.name;
        for (k, v) in &g { if let V::O(o) = v { let isf = matches!(o.borrow().kind, Kind::Fn(_)); if isf && !o.borrow().props.pos(kn).is_some() { self.define_own(v, kn, V::S(k.as_str().into()), true); } } }
        let glob = self.global.clone();
        for (k, v) in &g { val(self, &glob, k, v.clone()); }
        for k in ["globalThis", "window", "self", "global"] { val(self, &glob, k, glob.clone()); g.push((k.into(), glob.clone())); }
        for k in ["NaN", "Infinity", "undefined"] { let kid = self.ks(k); if let V::O(m) = &glob { let mut mb = m.borrow_mut(); if mb.props.pos(kid).is_none() { mb.props.push((kid, V::U)); mb.hidden.push(kid); } mb.set_flag(kid, RO_BIT, true); mb.set_flag(kid, NC_BIT, true); } }
        self.n_setters += 1;
        g
    }
}
pub(super) trait IntoV { fn into_v(self) -> V; }
impl IntoV for Str { fn into_v(self) -> V { V::S(self) } }
