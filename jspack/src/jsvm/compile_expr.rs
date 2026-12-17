// Перевод выражений.
use super::*;

// Подпись вызываемого для TypeError «x.foo is not a function» (как печать вызова в V8): имена, this, точка, [ключ], f(...); сложное — «(intermediate value)»
fn callee_text(e: &Value, depth: u32) -> Option<String> {
    if depth > 6 { return None; }
    match ty(e) {
        "Identifier" => e["name"].as_str().map(|s| s.to_string()),
        "ThisExpression" => Some("this".into()),
        "ParenthesizedExpression" => callee_text(&e["expression"], depth + 1),
        "CallExpression" => callee_text(&e["callee"], depth + 1).map(|t| format!("{}(...)", t)),
        "MemberExpression" => {
            let o = callee_text(&e["object"], depth + 1).unwrap_or_else(|| "(intermediate value)".into());
            let p = &e["property"];
            let op = if tru(&e["optional"]) { "?." } else { "." };
            if tru(&e["computed"]) {
                match ty(p) {
                    "Identifier" => Some(format!("{}[{}]", o, p["name"].as_str()?)),
                    "Literal" => match &p["value"] { Value::String(v) => Some(format!("{}{}{}", o, op, v)), Value::Number(_) => Some(format!("{}[{}]", o, p["raw"].as_str()?)), _ => None },
                    _ => None,
                }
            } else if ty(p) == "PrivateIdentifier" { Some(format!("{}{}#{}", o, op, p["name"].as_str()?)) }
            else { Some(format!("{}{}{}", o, op, p["name"].as_str()?)) }
        }
        _ => None,
    }
}
impl Comp {
    pub(super) fn member_obj_key(&mut self, m: &Value) -> Option<u32> {
        if ty(&m["object"]) == "Super" { if !self.super_home() { self.e(Op::Undef, 0); self.unsup("super"); } } else { self.expr(&m["object"]); }
        if tru(&m["optional"]) { let l = *self.chain.last().unwrap(); self.e(Op::OptJ, l); }
        if tru(&m["computed"]) { self.expr(&m["property"]); None }
        else if ty(&m["property"]) == "PrivateIdentifier" {
            let pn = m["property"]["name"].as_str().unwrap_or("?");
            if let Some(bk) = self.brand_key(pn) { let k = self.name(&bk); self.e(Op::PrivChk, k); }
            let nm = self.pk(pn); Some(self.name(&nm))
        }
        else { Some(self.name(m["property"]["name"].as_str().unwrap_or("?"))) }
    }
    // super.x и super[x]: на стек идут this, [ключ], база; чтение и запись выполняются с получателем this
    pub(super) fn sup_get(&mut self, m: &Value) {
        self.expr(&json!({"type": "ThisExpression"}));
        let comp = tru(&m["computed"]);
        if comp { self.expr(&m["property"]); }
        if !self.super_home() { self.e(Op::Undef, 0); self.unsup("super"); }
        if comp { self.e(Op::SGetE, 0) } else { let k = self.name(m["property"]["name"].as_str().unwrap_or("?")); self.e(Op::SGetP, k) }
    }
    fn sup_refs(&mut self, t: &Value) -> (String, Option<String>, String) {
        let tt = self.temp(); self.declare(&tt); self.expr(&json!({"type": "ThisExpression"})); self.store(&tt, false);
        let tk = if tru(&t["computed"]) { let k = self.temp(); self.declare(&k); self.expr(&t["property"]); self.store(&k, false); Some(k) } else { None };
        let tb = self.temp(); self.declare(&tb);
        if !self.super_home() { self.e(Op::Undef, 0); self.unsup("super"); }
        self.store(&tb, false);
        (tt, tk, tb)
    }
    fn sup_load(&mut self, r: &(String, Option<String>, String), t: &Value) {
        self.load(&r.0); if let Some(k) = &r.1 { self.load(k); } self.load(&r.2);
        if r.1.is_some() { self.e(Op::SGetE, 0) } else { let k = self.name(t["property"]["name"].as_str().unwrap_or("?")); self.e(Op::SGetP, k) }
    }
    // записывает значение из временной переменной tv и оставляет его на стеке
    fn sup_save(&mut self, r: &(String, Option<String>, String), t: &Value, tv: &str) {
        self.load(&r.0); if let Some(k) = &r.1 { self.load(k); } self.load(&r.2); self.load(tv);
        if r.1.is_some() { self.e(Op::SSetE, 0) } else { let k = self.name(t["property"]["name"].as_str().unwrap_or("?")); self.e(Op::SSetP, k) }
    }
    pub(super) fn sup_assign(&mut self, e: &Value) {
        let op = e["operator"].as_str().unwrap(); let t = &e["left"];
        let r = self.sup_refs(t); let tv = self.temp(); self.declare(&tv);
        if matches!(op, "&&=" | "||=" | "??=") {
            let jop = match op { "&&=" => Op::JFK, "||=" => Op::JTK, _ => Op::JNK };
            let (l1, l2) = (self.label(), self.label());
            self.sup_load(&r, t); self.e(jop, l1);
            self.expr(&e["right"]); self.store(&tv, false); self.sup_save(&r, t, &tv);
            self.e(Op::Jmp, l2); self.place(l1); self.place(l2); return;
        }
        if op == "=" { self.expr(&e["right"]); }
        else {
            let b = match opi(&op[..op.len() - 1]) { Some(b) if b < 19 || b == 41 => b, _ => return self.bad(e, true) };
            self.sup_load(&r, t); self.expr(&e["right"]); self.e(Op::Bin, b);
        }
        self.store(&tv, false); self.sup_save(&r, t, &tv);
    }
    pub(super) fn sup_update(&mut self, e: &Value, inc: bool, post: bool) {
        let t = &e["argument"]; let r = self.sup_refs(t);
        let (told, tv) = (self.temp(), self.temp()); self.declare(&told); self.declare(&tv);
        self.sup_load(&r, t);
        if post { self.e(Op::ToNum, 0); self.e(Op::Dup, 0); self.store(&told, false); }
        self.e(if inc { Op::Inc } else { Op::Dec }, 0); self.store(&tv, false); self.sup_save(&r, t, &tv);
        if post { self.e(Op::Pop, 0); self.load(&told); }
    }
    // ToPropertyKey один раз для составного присваивания и ++/--: ключ-объект превращается в строку до чтения
    pub(super) fn tokey(&mut self, m: &Value) { if ty(&m["property"]) != "Literal" && ty(&m["property"]) != "TemplateLiteral" { self.e(Op::ToKey, 0); } }
    pub(super) fn args(&mut self, args: &[Value]) {
        for a in args { self.expr(a) }
    }
    // имя для безымянной функции/класса из места, куда её кладут (const f = () => …, { m: function(){} })
    pub(super) fn name_next(&mut self, v: &Value, n: &str) { let mut v = v; while ty(v) == "ParenthesizedExpression" { v = &v["expression"] } if is_fn(ty(v)) || ty(v) == "ClassExpression" { self.fn_name = Some(n.to_string()) } }
    pub(super) fn has_spread(xs: &[Value]) -> bool { xs.iter().any(|x| ty(x) == "SpreadElement") }
    pub(super) fn spread_list(&mut self, xs: &[Value]) {
        self.e(Op::MkArr, 0);
        for x in xs {
            if x.is_null() { self.e(Op::Undef, 1); self.e(Op::ArrPush, 0) }
            else if ty(x) == "SpreadElement" { self.expr(&x["argument"]); self.e(Op::ArrSpread, 0) }
            else { self.expr(x); self.e(Op::ArrPush, 0) }
        }
    }
    pub(super) fn expr(&mut self, e: &Value) {
        match ty(e) {
            "Identifier" => { let n = e["name"].as_str().unwrap(); if n == "undefined" && self.resolve(n).is_none() { self.e(Op::Undef, 0) } else { self.load(n) } }
            "Literal" => {
                if e.get("regex").map_or(false, |r| !r.is_null()) { self.regexes.push(e["raw"].as_str().unwrap_or("").to_string()); let k = self.konst(K::S(e["raw"].as_str().unwrap_or("").to_string())); self.e(Op::Regex, k); return; }
                if let Some(b) = e.get("bigint").and_then(|r| r.as_str()) { let v = big_parse(b).unwrap_or(0); let k = self.konst(K::Big(v)); self.e(Op::Const, k); return; }
                match &e["value"] {
                    Value::Null if e["raw"].as_str().map_or(false, |r| r != "null") => { let f = e["raw"].as_str().unwrap().replace('_', "").parse::<f64>().unwrap_or(f64::INFINITY); let k = self.konst(K::F(f)); self.e(Op::Const, k) }
                    Value::Null => self.e(Op::Null, 0), Value::Bool(b) => self.e(if *b { Op::True } else { Op::False }, 0),
                    Value::Number(n) => {
                        let f = n.as_f64().unwrap();
                        if f >= 0.0 && f < (1 << 24) as f64 && f == f.trunc() && !(f == 0.0 && f.is_sign_negative()) { self.e(Op::Int, f as u32) }
                        else { let k = self.konst(K::F(f)); self.e(Op::Const, k) }
                    }
                    Value::String(_) => {
                        let raw = e["raw"].as_str().unwrap();
                        let k = self.konst(K::S(unescape(&raw[1..raw.len() - 1]).replace('\u{F8FF}', "\\u"))); self.e(Op::Const, k)
                    }
                    _ => { let k = self.konst(K::F(f64::NAN)); self.e(Op::Const, k) } // нечисловые значения JSON (NaN/Infinity) — редкость
                }
            }
            "ParenthesizedExpression" => self.expr(&e["expression"]),
            "ThisExpression" => { self.sc_check(); if self.f().arrow && self.fs.iter().rev().skip_while(|f| f.arrow).next().is_some() { self.load(" this") } else { self.e(Op::This, 0) } },
            "TemplateLiteral" => {
                let qs = e["quasis"].as_array().unwrap(); let xs = e["expressions"].as_array().unwrap();
                let cooked = |q: &Value| q["value"]["cooked"].as_str().unwrap_or("").replace('\u{F8FF}', "\\u");
                let k = self.konst(K::S(cooked(&qs[0]))); self.e(Op::Const, k);
                for (i, x) in xs.iter().enumerate() {
                    // ${x}: строковое приведение (toString раньше valueOf), а не «+»
                    if matches!(ty(x), "Literal" | "TemplateLiteral") { self.expr(x); }
                    else { self.expr(&json!({"type":"CallExpression","callee":{"type":"Identifier","name":" tostr"},"arguments":[x.clone()],"optional":false})); }
                    self.e(Op::Bin, 0);
                    let s = cooked(&qs[i + 1]); if !s.is_empty() { let k = self.konst(K::S(s)); self.e(Op::Const, k); self.e(Op::Bin, 0); }
                }
            }
            "TaggedTemplateExpression" => {
                let mut args = vec![json!({"type": "\u{1}TplStrings", "quasis": e["quasi"]["quasis"].clone()})];
                args.extend(e["quasi"]["expressions"].as_array().unwrap().iter().cloned());
                let call = json!({"type": "CallExpression", "callee": e["tag"].clone(), "arguments": args, "optional": false});
                self.expr(&call);
            }
            "\u{1}TplStrings" => {
                let qs = e["quasis"].as_array().unwrap();
                for q in qs { match q["value"]["cooked"].as_str() { Some(c) => { let k = self.konst(K::S(c.replace('\u{F8FF}', "\\u"))); self.e(Op::Const, k) } None => self.e(Op::Undef, 0) } }
                self.e(Op::MkArr, qs.len() as u32);
                for q in qs { let k = self.konst(K::S(q["value"]["raw"].as_str().unwrap_or("").to_string())); self.e(Op::Const, k) }
                self.e(Op::MkArr, qs.len() as u32);
                self.ncls += 1; let k = self.konst(K::S(format!("\u{1}tpl{}", self.ncls))); self.e(Op::TplObj, k);
            }
            "BinaryExpression" => match opi(e["operator"].as_str().unwrap()) {
                Some(op) => {
                    if ty(&e["left"]) == "PrivateIdentifier" { let pn = self.pk(e["left"]["name"].as_str().unwrap_or("?")); let k = self.konst(K::S(pn)); self.e(Op::Const, k); } else { self.expr(&e["left"]); }
                    self.expr(&e["right"]); self.e(Op::Bin, op)
                }
                None => self.bad(e, true),
            },
            "LogicalExpression" => {
                let l = self.label(); self.expr(&e["left"]);
                self.e(match e["operator"].as_str().unwrap() { "&&" => Op::JFK, "||" => Op::JTK, _ => Op::JNK }, l);
                self.expr(&e["right"]); self.place(l);
            }
            "ConditionalExpression" => {
                let (le, lx) = (self.label(), self.label());
                self.expr(&e["test"]); self.e(Op::JF, le); self.expr(&e["consequent"]); self.e(Op::Jmp, lx);
                self.place(le); self.expr(&e["alternate"]); self.place(lx);
            }
            "SequenceExpression" => {
                let xs = e["expressions"].as_array().unwrap();
                for (i, x) in xs.iter().enumerate() { if i + 1 < xs.len() { self.expr_drop(x) } else { self.expr(x) } }
            }
            "AssignmentExpression" => {
                let op = e["operator"].as_str().unwrap();
                let t = &e["left"];
                if ty(t) == "MemberExpression" && ty(&t["object"]) == "Super" { return self.sup_assign(e); }
                if matches!(op, "&&=" | "||=" | "??=") {
                    let jop = match op { "&&=" => Op::JFK, "||=" => Op::JTK, _ => Op::JNK };
                    if ty(t) == "MemberExpression" {
                        let k = self.member_obj_key(t); let l1 = self.label(); let l2 = self.label();
                        if k.is_none() { self.tokey(t); } match k { Some(k) => { self.e(Op::Dup, 0); self.e(Op::GetProp, k); } None => { self.e(Op::Dup2, 0); self.e(Op::GetElem, 0); } }
                        self.e(jop, l1);
                        self.expr(&e["right"]);
                        match k { Some(k) => self.e(Op::SetProp, k), None => self.e(Op::SetElem, 0) }
                        self.e(Op::Jmp, l2); self.place(l1);
                        self.e(Op::Nip, 0); if k.is_none() { self.e(Op::Nip, 0); }
                        self.place(l2); return;
                    }
                    if ty(t) != "Identifier" { self.expr(&e["right"]); self.unsup("logical-assign-member"); return; }
                    let n = t["name"].as_str().unwrap(); let l = self.label();
                    let ws = self.with_objs(n);
                    if !ws.is_empty() { let r = self.with_ref(n, &ws); self.with_load(n, &r); self.e(jop, l); self.expr(&e["right"]); self.with_store(n, true, &r); self.place(l); return; }
                    self.load(n); self.e(jop, l);
                    self.name_next(&e["right"], n); self.expr(&e["right"]); self.store(n, true); self.place(l); return;
                }
                let bin = if op == "=" { None } else { match opi(&op[..op.len() - 1]) { Some(b) if b < 19 || b == 41 => Some(b), _ => return self.bad(e, true) } };
                match ty(t) {
                    "Identifier" => {
                        let n = t["name"].as_str().unwrap();
                        let ws = self.with_objs(n);
                        if !ws.is_empty() {
                            let r = self.with_ref(n, &ws);
                            if let Some(b) = bin { self.with_load(n, &r); self.expr(&e["right"]); self.e(Op::Bin, b); } else { self.name_next(&e["right"], n); self.expr(&e["right"]); }
                            self.with_store(n, true, &r); return;
                        }
                        if let Some(b) = bin { self.load(n); self.expr(&e["right"]); self.e(Op::Bin, b); } else { self.name_next(&e["right"], n); self.expr(&e["right"]); }
                        self.store(n, true);
                    }
                    "MemberExpression" => match self.member_obj_key(t) {
                        Some(k) => {
                            if let Some(b) = bin { self.e(Op::Dup, 0); self.e(Op::GetProp, k); self.expr(&e["right"]); self.e(Op::Bin, b); } else { self.expr(&e["right"]); }
                            self.e(Op::SetProp, k);
                        }
                        None => {
                            if bin.is_some() { self.tokey(t); }
                            if let Some(b) = bin { self.e(Op::Dup2, 0); self.e(Op::GetElem, 0); self.expr(&e["right"]); self.e(Op::Bin, b); } else { self.expr(&e["right"]); }
                            self.e(Op::SetElem, 0);
                        }
                    },
                    "ObjectPattern" | "ArrayPattern" => { self.expr(&e["right"]); self.e(Op::Dup, 0); self.bind(t); }
                    _ => self.bad(e, true),
                }
            }
            "UpdateExpression" => {
                let inc = (e["operator"] == "++") as u32; let post = !tru(&e["prefix"]) as u32;
                let t = &e["argument"];
                if ty(t) == "MemberExpression" && ty(&t["object"]) == "Super" { return self.sup_update(e, inc == 1, post == 1); }
                match ty(t) {
                    "Identifier" => {
                        let n = t["name"].as_str().unwrap();
                        let ws = self.with_objs(n);
                        if !ws.is_empty() {
                            let r = self.with_ref(n, &ws); self.with_load(n, &r);
                            if post == 1 { self.e(Op::ToNum, 0); self.e(Op::Dup, 0); }
                            self.e(if inc == 1 { Op::Inc } else { Op::Dec }, 0); self.with_store(n, post == 0, &r); return;
                        }
                        self.load(n);
                        if post == 1 { self.e(Op::ToNum, 0); self.e(Op::Dup, 0); }
                        self.e(if inc == 1 { Op::Inc } else { Op::Dec }, 0); self.store(n, post == 0);
                    }
                    "MemberExpression" => match self.member_obj_key(t) {
                        Some(k) => self.e(Op::UpdProp, k << 2 | inc << 1 | post),
                        None => { self.tokey(t); self.e(Op::UpdElem, inc << 1 | post) }
                    },
                    _ => self.bad(e, true),
                }
            }
            "UnaryExpression" => match e["operator"].as_str().unwrap() {
                "delete" => {
                    let a = &e["argument"];
                    // delete o?.a?.b: если цепочка оборвалась на null/undefined, результат — true (а не undefined)
                    if ty(a) == "ChainExpression" && ty(&a["expression"]) == "MemberExpression" {
                        let l = self.label(); self.chain.push(l);
                        match self.member_obj_key(&a["expression"]) { Some(k) => self.e(Op::DelProp, k), None => self.e(Op::DelElem, 0) }
                        self.chain.pop(); self.place(l);
                        self.e(Op::False, 0); self.e(Op::Bin, 12);
                    }
                    else if ty(a) == "MemberExpression" && ty(&a["object"]) == "Super" {
                        // delete super.x: this проверяется, ключ вычисляется без ToPropertyKey, затем всегда ReferenceError
                        self.expr(&json!({"type": "ThisExpression"})); self.e(Op::Pop, 0);
                        if tru(&a["computed"]) { self.expr(&a["property"]); self.e(Op::Pop, 0); }
                        self.throw_new("ReferenceError", "Unsupported reference to 'super'"); self.e(Op::True, 0);
                    }
                    else if ty(a) == "MemberExpression" { match self.member_obj_key(a) { Some(k) => self.e(Op::DelProp, k), None => self.e(Op::DelElem, 0) } }
                    else if ty(a) == "Identifier" && !self.with_objs(a["name"].as_str().unwrap()).is_empty() {
                        let n = a["name"].as_str().unwrap(); let ws = self.with_objs(n); let r = self.with_ref(n, &ws); let k = self.name(n);
                        let (l1, l2) = (self.label(), self.label());
                        self.load(&r); self.e(Op::JF, l1); self.load(&r); self.e(Op::DelProp, k); self.e(Op::Jmp, l2);
                        self.place(l1); if self.resolve(n).is_some() { self.e(Op::False, 0); } else { self.e(Op::True, 0); } self.place(l2);
                    }
                    else if ty(a) == "Identifier" && self.resolve(a["name"].as_str().unwrap()).is_some() { self.e(Op::False, 0); }
                    else { self.expr(a); self.e(Op::Pop, 0); self.e(Op::True, 0); }
                }
                "typeof" if ty(&e["argument"]) == "Identifier" && !self.with_objs(e["argument"]["name"].as_str().unwrap()).is_empty() => {
                    let n = e["argument"]["name"].as_str().unwrap(); let ws = self.with_objs(n); let r = self.with_ref(n, &ws); let k = self.name(n);
                    let (l1, l2) = (self.label(), self.label());
                    self.load(&r); self.e(Op::JF, l1); self.with_get(n, &r); self.e(Op::Jmp, l2);
                    self.place(l1);
                    if self.resolve(n).is_none() && n != "undefined" { self.f().code.push(Ins { op: Op::GGet, a: k, b: 1 }); } else if n == "undefined" && self.resolve(n).is_none() { self.e(Op::Undef, 0); } else { self.load_plain(n); }
                    self.place(l2); self.e(Op::Un, 36)
                }
                "typeof" if ty(&e["argument"]) == "Identifier" && self.resolve(e["argument"]["name"].as_str().unwrap()).is_none() && e["argument"]["name"] != "undefined" => {
                    let k = self.name(e["argument"]["name"].as_str().unwrap()); self.f().code.push(Ins { op: Op::GGet, a: k, b: 1 }); self.e(Op::Un, 36)
                }
                o => { self.expr(&e["argument"]); self.e(Op::Un, opi(o).unwrap()) }
            },
            "ChainExpression" => { let l = self.label(); self.chain.push(l); self.expr(&e["expression"]); self.chain.pop(); self.place(l); }
            "MemberExpression" if ty(&e["object"]) == "Super" => self.sup_get(e),
            "MemberExpression" => match self.member_obj_key(e) {
                Some(k) => self.e(Op::GetProp, k), None => self.e(Op::GetElem, 0),
            },
            "CallExpression" | "NewExpression" => {
                let args = e["arguments"].as_array().unwrap();
                let mut c = &e["callee"];
                // (o.m)() вызывает метод с this = o
                while ty(c) == "ParenthesizedExpression" && matches!(ty(&c["expression"]), "MemberExpression" | "ParenthesizedExpression") { c = &c["expression"]; }
                // (a?.b)(x): если a == null, вызывается undefined; иначе метод с this = a
                if ty(e) == "CallExpression" && ty(&e["callee"]) == "ParenthesizedExpression" && ty(&e["callee"]["expression"]) == "ChainExpression"
                    && ty(&e["callee"]["expression"]["expression"]) == "MemberExpression" && tru(&e["callee"]["expression"]["expression"]["optional"]) && ty(&e["callee"]["expression"]["expression"]["object"]) != "Super" {
                    let m = &e["callee"]["expression"]["expression"]; let t = self.temp(); self.declare(&t);
                    let id = json!({"type":"Identifier","name":t});
                    let mem = json!({"type":"MemberExpression","object":id,"property":m["property"].clone(),"computed":m["computed"].clone(),"optional":false});
                    let w = json!({"type":"ConditionalExpression",
                        "test":{"type":"BinaryExpression","operator":"==","left":{"type":"AssignmentExpression","operator":"=","left":id,"right":m["object"].clone()},"right":{"type":"Literal","value":null,"raw":"null"}},
                        "consequent":{"type":"CallExpression","callee":{"type":"Identifier","name":"undefined"},"arguments":e["arguments"].clone(),"optional":false},
                        "alternate":{"type":"CallExpression","callee":mem,"arguments":e["arguments"].clone(),"optional":false}});
                    self.expr(&w); return;
                }
                if ty(c) == "Super" {
                    let Some((Some(sn), init, _)) = self.cls.last().cloned() else { for a in args { self.expr(a) } self.unsup("super-call"); return; };
                    // в стрелке внутри конструктора this берётся из ячейки внешней функции
                    if self.f().arrow && self.fs.iter().rev().skip_while(|f| f.arrow).next().is_some() { self.load(" this") } else { self.e(Op::This, 0) }
                    self.load(&sn);
                    let spread = Self::has_spread(args);
                    if spread { self.spread_list(args); } else { self.args(args); }
                    // new.target переходит к родителю: new B() с родителем A даёт в A new.target === B
                    if self.resolve(" nt").is_some() { self.load(" nt"); self.e(Op::SetNT, 0); }
                    if spread { self.f().code.push(Ins { op: Op::SuperCall, a: 0, b: 1 }); } else { self.e(Op::SuperCall, args.len() as u32); }
                    if self.sc_depth().is_some() {
                        let ok = self.label(); self.load(" sc"); self.e(Op::JF, ok); self.throw_new("ReferenceError", "Super constructor may only be called once"); self.place(ok);
                        self.e(Op::True, 0); self.store(" sc", false);
                        if self.resolve(" this").map_or(false, |r| r.0 == 0) { self.e(Op::Dup, 0); self.store(" this", false); }
                    }
                    if let Some(i) = init { self.e(Op::Dup, 0); self.load(&i); self.e(Op::CallM, 0); self.e(Op::Pop, 0); }
                    return;
                }
                // прямой eval: имя eval, без распыления; места вызова запоминают области имён (см. direct_eval.rs)
                if ty(e) == "CallExpression" && ty(c) == "Identifier" && c["name"] == "eval" && !tru(&e["optional"]) && !Self::has_spread(args) {
                    self.expr(c); self.args(args);
                    let sc = self.snap_scope(0); self.eval_sites.push((sc, self.cls.clone(), self.privs.clone())); let site = (self.eval_sites.len() - 1) as u32;
                    self.f().code.push(Ins { op: Op::EvalCall, a: args.len() as u32, b: site });
                    return;
                }
                let wsc = if ty(e) == "CallExpression" && ty(c) == "Identifier" { self.with_objs(c["name"].as_str().unwrap()) } else { Vec::new() };
                let method = ty(e) == "CallExpression" && (ty(c) == "MemberExpression" || !wsc.is_empty());
                if method && ty(&c["object"]) == "Super" {
                    self.expr(&json!({"type": "ThisExpression"}));
                    self.sup_get(c);
                } else if !wsc.is_empty() {
                    // функция, найденная в объекте with, вызывается с этим объектом как this
                    let n = c["name"].as_str().unwrap(); let r = self.with_ref(n, &wsc); let k = self.name(n); let (l1, l2) = (self.label(), self.label());
                    self.load(&r); self.e(Op::JF, l1); self.load(&r); self.with_get(n, &r); self.e(Op::Jmp, l2);
                    self.place(l1); self.e(Op::Undef, 0); self.load_plain(n); self.place(l2);
                } else if method {
                    match self.member_obj_key(c) { Some(k) => self.e(Op::MethodGet, k), None => self.e(Op::MethodGetE, 0) }
                } else { self.expr(c); }
                if tru(&e["optional"]) { let l = *self.chain.last().unwrap(); self.f().code.push(Ins { op: Op::OptJ, a: l, b: method as u32 }); }
                let op = if ty(e) == "NewExpression" { Op::New } else if method { Op::CallM } else { Op::Call };
                // операнд b: бит 0 — распыление, бит 1 — только имя свойства (подпись длинная), с бита 2 — строка подписи плюс 1; нужен для «x.foo is not a function»
                let nb = { let t = callee_text(c, 0).filter(|t| t.len() <= 48);
                    match (t, ty(c) == "MemberExpression" && !tru(&c["computed"]) && ty(&c["property"]) == "Identifier") {
                        (Some(t), _) => (self.name(&t) + 1) << 2,
                        (None, true) => ((self.name(c["property"]["name"].as_str().unwrap()) + 1) << 2) | 2,
                        _ => 0 } };
                if Self::has_spread(args) { self.spread_list(args); self.f().code.push(Ins { op, a: 0, b: 1 | nb }); }
                else { self.args(args); self.f().code.push(Ins { op, a: args.len() as u32, b: nb }); }
            }
            "FunctionExpression" if e["id"]["name"].is_string() && e.get(" selfb").is_none() && self_ref(e) => {
                // имя функции-выражения видно внутри неё: (function(){ var f = function f(){..}; return f })()
                let n = e["id"]["name"].clone(); let mut inner = e.clone(); inner[" selfb"] = json!(true);
                let w = json!({"type":"CallExpression","arguments":[],"callee":{"type":"FunctionExpression"," selfn":n,"params":[],"body":{"type":"BlockStatement","body":[
                    {"type":"VariableDeclaration","kind":"var","declarations":[{"type":"VariableDeclarator","id":{"type":"Identifier","name":n},"init":inner}]},
                    {"type":"ReturnStatement","argument":{"type":"Identifier","name":n}}]}}});
                self.expr(&w)
            }
            "FunctionExpression" | "ArrowFunctionExpression" => { let mark = self.tdz_hits.len(); let fid = self.func(e, false); self.tdz_mark(mark); self.e(Op::Closure, fid) }
            "ClassExpression" if e["id"]["name"].is_string() && self_ref(e) => {
                // имя классового выражения видно внутри него: оборачиваем в функцию с объявлением класса
                let mut d = e.clone(); d["type"] = json!("ClassDeclaration"); let n = e["id"]["name"].clone();
                let w = json!({"type":"CallExpression","arguments":[],"optional":false,"callee":{"type":"FunctionExpression","params":[],"body":{"type":"BlockStatement","body":[
                    d, {"type":"ReturnStatement","argument":{"type":"Identifier","name":n}}]}}});
                self.expr(&w)
            }
            "ClassExpression" => self.class(e),
            "AwaitExpression" => { self.expr(&e["argument"]); self.e(Op::Yield, 0); }
            "YieldExpression" if self.f().kind == 3 => {
                // в async-генераторе yield и yield* помечаются объектом-обёрткой, await идёт обычным Yield
                let arg = if e["argument"].is_null() { json!({"type":"Identifier","name":"undefined"}) } else { e["argument"].clone() };
                let key = if tru(&e["delegate"]) { "\u{1}ad" } else { "\u{1}ay" };
                let w = json!({"type":"ObjectExpression","properties":[{"type":"Property","kind":"init","computed":false,"shorthand":false,"method":false,"key":{"type":"Literal","value":key},"value":arg}]});
                self.expr(&w); self.e(Op::YieldStar, 0);
            }
            "YieldExpression" => { if e["argument"].is_null() { self.e(Op::Undef, 0) } else { self.expr(&e["argument"]) } self.e(if tru(&e["delegate"]) { Op::YieldStar } else { Op::Yield }, 0); }
            "ArrayExpression" => {
                let xs = e["elements"].as_array().unwrap();
                if Self::has_spread(xs) { self.spread_list(xs); return; }
                for x in xs { if x.is_null() { self.e(Op::Undef, 1) } else if ty(x) == "SpreadElement" { self.expr(&x["argument"]); self.unsup("spread") } else { self.expr(x) } }
                self.e(Op::MkArr, xs.len() as u32);
            }
            "ObjectExpression" => {
                self.e(Op::NewObj, e["properties"].as_array().map_or(0, |a| a.len().min(64)) as u32);
                let home = e["properties"].as_array().unwrap().iter().any(|p| ty(p) == "Property" && ty(&p["value"]) == "FunctionExpression" && has_super(&p["value"]));
                if home { self.ncls += 1; let t = format!(" o{}", self.ncls); self.declare(&t); self.e(Op::Dup, 0); self.store(&t, false); self.cls.push((Some(t), None, false)); }
                for p in e["properties"].as_array().unwrap() {
                    if ty(p) == "SpreadElement" { self.expr(&p["argument"]); self.e(Op::ObjSpread, 0); continue; }
                    let k = &p["key"];
                    if tru(&p["computed"]) {
                        self.expr(k); if !matches!(ty(k), "Literal" | "TemplateLiteral") { self.e(Op::ToKey, 0); } if tru(&p["method"]) || p["kind"] != "init" { self.meth_next = true; } self.expr(&p["value"]); self.meth_next = false;
                        match p["kind"].as_str() { Some("get") => self.e(Op::InitAccE, 0), Some("set") => self.e(Op::InitAccE, 1), _ => { let nm = p["kind"] == "init" && anon_fn(&p["value"]); self.e(Op::InitElem, nm as u32) } }
                        continue;
                    }
                    let key = match ty(k) {
                        "Identifier" => k["name"].as_str().unwrap().to_string(),
                        "Literal" => match &k["value"] { Value::String(s) => s.to_string(), Value::Number(n) => n.to_string(), _ => k.get("bigint").and_then(|r| r.as_str()).map_or("?".into(), |b| big_parse(b).map_or(b.to_string(), |v| v.to_string())) },
                        _ => "?".into(),
                    };
                    let kid = self.name(&key); let own_proto = key == "__proto__" && (tru(&p["shorthand"]) || tru(&p["method"])); match p["kind"].as_str() { Some("init") if key == "__proto__" && !own_proto => {} Some("init") => self.name_next(&p["value"], &key), Some("get") => self.fn_name = Some(format!("get {key}")), Some("set") => self.fn_name = Some(format!("set {key}")), _ => {} } if tru(&p["method"]) || p["kind"] != "init" { self.meth_next = true; } self.expr(&p["value"]); self.meth_next = false;
                    match p["kind"].as_str() {
                        Some("get") => self.f().code.push(Ins { op: Op::InitAcc, a: kid, b: 0 }),
                        Some("set") => self.f().code.push(Ins { op: Op::InitAcc, a: kid, b: 1 }),
                        _ => self.f().code.push(Ins { op: Op::InitProp, a: kid, b: own_proto as u32 * 2 }),
                    }
                }
                if home { self.cls.pop(); }
            }
            " Def" => {
                self.expr(&e["obj"]);
                match self.class_key(&e["key"], tru(&e["computed"])) {
                    Some(k) => { let kn = pdisp(&self.strs[k as usize]); self.name_next(&e["value"], &kn); self.expr(&e["value"]); let pv = self.strs[k as usize].starts_with("\u{1}#") as u32; self.f().code.push(Ins { op: Op::InitProp, a: k, b: pv }) }
                    None => { let nm = anon_fn(&e["value"]); self.expr(&e["value"]); self.e(Op::InitElem, nm as u32) }
                }
            }
            "PrivateInExpression" => {
                let pn = self.pk(e["left"]["name"].as_str().unwrap_or("?")); let k = self.konst(K::S(pn)); self.e(Op::Const, k);
                self.expr(&e["right"]); self.e(Op::Bin, opi("in").unwrap());
            }
            "MetaProperty" if e["meta"]["name"] == "new" => { let id = self.name(" nt"); if self.fs.iter().any(|f| f.sc.names.borrow().contains_key(&id)) { self.load(" nt") } else { self.e(Op::Undef, 0) } }
            // в модуле вторым словом идёт номер модуля: от него считаются import.meta и адреса для import()
            "MetaProperty" if e["meta"]["name"] == "import" => { let a: Vec<Value> = self.mod_id.map(|id| vec![lit_n(id)]).unwrap_or_default(); self.expr(&json!({"type":"CallExpression","callee":ident(" impmeta"),"arguments":a,"optional":false})) }
            "ImportExpression" => { let mut a = vec![e["source"].clone()];
                let opt = !e["options"].is_null();
                // второе слово — номер модуля (в скрипте void 0), третье — параметры import(x, { with: { type: 'json' } })
                if let Some(id) = self.mod_id { a.push(lit_n(id)); } else if opt { a.push(json!({"type":"UnaryExpression","operator":"void","prefix":true,"argument":lit_n(0)})); }
                if opt { a.push(e["options"].clone()); } self.expr(&json!({"type":"CallExpression","callee":ident(" impdyn"),"arguments":a,"optional":false})) }
            "MetaProperty" | "Super" => { self.e(Op::Undef, 0); self.unsup(ty(e).to_string().as_str()); }
            _ => self.bad(e, true),
        }
    }
}

// в поддереве есть super (для методов литерала объекта)
pub(super) fn has_super(v: &Value) -> bool {
    match v {
        Value::Object(m) => ty(v) == "Super" || m.values().any(|x| matches!(x, Value::Object(_) | Value::Array(_)) && has_super(x)),
        Value::Array(xs) => xs.iter().any(has_super),
        Value::Deferred(_) => has_super(&v.force()),
        _ => false,
    }
}

pub(super) fn anon_fn(v: &Value) -> bool { let mut v = v; while ty(v) == "ParenthesizedExpression" { v = &v["expression"] } (is_fn(ty(v)) || ty(v) == "ClassExpression") && v["id"].is_null() }
