// Перевод классов в обычные функции и прототипы.
use super::*;

pub(super) const SC_MSG: &str = "Must call super constructor in derived class before accessing 'this' or returning from derived constructor";
impl Comp {
    // класс переводится в обычные функции: конструктор, методы на prototype, поля через скрытую функцию " iN"
    pub(super) fn class(&mut self, c: &Value) {
        let pend = self.fn_name.take();
        self.ncls += 1; let n = self.ncls; self.in_class += 1;
        let (cn, sn, inm) = (format!(" c{n}"), format!(" s{n}"), format!(" i{n}"));
        let derived = !c["superClass"].is_null();
        // внутри класса его имя — отдельная неизменяемая привязка (до создания класса она недоступна: TDZ)
        let inner: Option<String> = c["id"]["name"].as_str().map(String::from);
        let ig = inner.as_ref().map(|nm| self.enter_block(&[(nm.clone(), true)], true, true, false));
        self.declare(&cn);
        if derived { self.declare(&sn); self.expr(&c["superClass"]); self.store(&sn, false); }
        let mut ctor = None; let mut fields = Vec::new(); let mut statics = Vec::new(); let mut meths = Vec::new();
        for m in c["body"]["body"].as_array().unwrap() {
            match ty(m) {
                "MethodDefinition" if m["kind"] == "constructor" => ctor = Some(m["value"].clone()),
                "MethodDefinition" => meths.push(m),
                "PropertyDefinition" | "AccessorProperty" => if tru(&m["static"]) { statics.push(m) } else { fields.push(m) },
                "StaticBlock" => statics.push(m),
                _ => {}
            }
        }
        // приватные методы и аксессоры экземпляра: метка принадлежности ставится на объект при инициализации полей
        let has_pm = meths.iter().any(|m| ty(&m["key"]) == "PrivateIdentifier" && !tru(&m["static"]));
        let has_init = !fields.is_empty() || has_pm;
        if has_init { self.declare(&inm); }
        // приватные имена класса: у каждого класса свои, даже если написаны одинаково (#x во вложенном классе — другое имя)
        self.npriv += 1;
        let mut pnames: FxHashSet<String> = c["body"]["body"].as_array().unwrap().iter().filter(|m| ty(&m["key"]) == "PrivateIdentifier").filter_map(|m| m["key"]["name"].as_str().map(String::from)).collect();
        if has_pm {
            pnames.insert("\u{3}brand".into());
            for m in &meths { if ty(&m["key"]) == "PrivateIdentifier" && !tru(&m["static"]) { if let Some(n) = m["key"]["name"].as_str() { pnames.insert(format!("\u{4}{n}")); } } }
        }
        self.privs.push((self.npriv, pnames));
        self.cls.push((Some(if derived { sn.clone() } else { format!(" h{n}") }), if has_init { Some(inm.clone()) } else { None }, false));
        let mut f = ctor.unwrap_or_else(|| if derived {
            json!({"type":"FunctionExpression","params":[{"type":"RestElement","argument":{"type":"Identifier","name":" args"}}],
                "body":{"type":"BlockStatement","body":[{"type":"ExpressionStatement","expression":{"type":"CallExpression","callee":{"type":"Super"},
                "arguments":[{"type":"SpreadElement","argument":{"type":"Identifier","name":" args"}}]}}]}})
        } else { json!({"type":"FunctionExpression","params":[],"body":{"type":"BlockStatement","body":[]}}) });
        if derived { f[" derived"] = json!(true); let bd = f["body"]["body"].as_array_mut().unwrap(); let mut nv = bd.to_vec(); nv.push(json!({"type":"IfStatement","test":{"type":"UnaryExpression","operator":"!","argument":ident(" sc"),"prefix":true},"consequent":{"type":"ThrowStatement","argument":{"type":"NewExpression","callee":ident("ReferenceError"),"arguments":[lit_s(SC_MSG)]}},"alternate":null})); *bd = nv.into_boxed_slice(); }
        if !c["id"].is_null() { f["id"] = c["id"].clone(); } else if let Some(p) = pend { self.fn_name = Some(p); }
        // вызов класса без new
        {
            let cname = c["id"]["name"].as_str().map(String::from).or_else(|| self.fn_name.clone()).unwrap_or_default();
            let msg = format!("Class constructor {} cannot be invoked without 'new'", cname);
            let chk = json!({"type":"IfStatement","test":{"type":"BinaryExpression","operator":"===","left":{"type":"MetaProperty","meta":{"type":"Identifier","name":"new"},"property":{"type":"Identifier","name":"target"}},"right":{"type":"Identifier","name":"undefined"}},
                "consequent":{"type":"ThrowStatement","argument":{"type":"NewExpression","callee":{"type":"Identifier","name":"TypeError"},"arguments":[{"type":"Literal","value":msg.clone(),"raw":serde_json::to_string(&msg).unwrap()}]}},"alternate":null});
            let arr = f["body"]["body"].as_array_mut().unwrap();
            let mut v: Vec<Value> = std::mem::take(arr).into_vec();
            v.insert(0, chk);
            *arr = v.into_boxed_slice();
        }
        if !derived && has_init {
            let call = json!({"type":"ExpressionStatement","expression":{"type":"CallExpression","callee":{"type":"MemberExpression","object":{"type":"Identifier","name":inm},
                "property":{"type":"Identifier","name":"call"},"computed":false},"arguments":[{"type":"ThisExpression"}]}});
            { let bd = f["body"]["body"].as_array_mut().unwrap(); let mut nv = bd.to_vec(); nv.insert(0, call); *bd = nv.into_boxed_slice(); }
        }
        let fid = self.func(&f, false); self.e(Op::Closure, fid); self.store(&cn, false);
        // исходный текст класса для Function.prototype.toString
        if let (Some(src), Some(s), Some(e)) = (&self.cur_src, c["cstart"].as_i64(), c["cend"].as_i64()) {
            let (s, e) = ((s + self.cur_shift) as usize, (e + self.cur_shift) as usize);
            if s < e && e <= src.len() && src.is_char_boundary(s) && src.is_char_boundary(e) { let t: Rc<str> = Rc::from(&src[s..e]); self.class_src.push((fid, t)); }
        }
        if let Some(nm) = &inner { let was = self.declaring; self.load(&cn); self.declaring = true; self.store(nm, false); self.declaring = was; self.tdz_done(&[nm.as_str()]); }
        if derived { self.load(&cn); self.load(&sn); self.e(Op::ClsExt, 0); }
        else { self.load(&cn); self.e(Op::ClsExt, 1); }
        // вычисляемые ключи полей считаются один раз при определении класса, в порядке записи вместе с методами
        let mut ck: FxHashMap<usize, String> = FxHashMap::default();
        let order: Vec<&Value> = c["body"]["body"].as_array().unwrap().iter().filter(|m| (ty(m) == "MethodDefinition" && m["kind"] != "constructor") || ((ty(m) == "PropertyDefinition" || ty(m) == "AccessorProperty") && tru(&m["computed"]))).collect();
        for m in order {
            if ty(m) != "MethodDefinition" {
                self.cls.last_mut().unwrap().2 = tru(&m["static"]);
                self.e(Op::True, 0); self.expr(&m["key"]); self.e(Op::ToKey, 0); self.e(Op::Nip, 0); let t = self.temp(); self.declare(&t); self.store(&t, false); ck.insert(m as *const Value as usize, t);
                continue;
            }
            let st = tru(&m["static"]); self.cls.last_mut().unwrap().2 = st;
            self.load(&cn); if !st { let k = self.name("prototype"); self.e(Op::GetProp, k); }
            let kind = match m["kind"].as_str() { Some("get") => 1, Some("set") => 2, _ => 0 };
            let key = self.class_key(&m["key"], tru(&m["computed"]));
            if let Some(k) = key { let kn = pdisp(&self.strs[k as usize]); self.fn_name = Some(match kind { 1 => format!("get {kn}"), 2 => format!("set {kn}"), _ => kn }); }
            self.meth_next = true; let fid = self.func(&m["value"], false); self.e(Op::Closure, fid);
            match key { Some(k) => self.f().code.push(Ins { op: Op::InitMeth, a: k, b: kind }), None => self.f().code.push(Ins { op: Op::InitMethE, a: 0, b: kind }) }
            self.e(Op::Pop, 0);
        }
        let def = |m: &Value| json!({"type":"ExpressionStatement","expression":{"type":" Def","obj":{"type":"ThisExpression"},"key":match ck.get(&(m as *const Value as usize)) { Some(t) => json!({"type":"Identifier","name":t}), None => m["key"].clone() },"computed":m["computed"].clone(),
            "value":if m["value"].is_null() { json!({"type":"Identifier","name":"undefined"}) } else { m["value"].clone() }}});
        if has_init {
            self.cls.last_mut().unwrap().2 = false;
            let mut body: Vec<Value> = Vec::new();
            if has_pm { body.push(def(&json!({"key":{"type":"PrivateIdentifier","name":"\u{3}brand"},"computed":false,"value":null}))); }
            body.extend(fields.iter().map(|m| def(m)));
            let fe = json!({"type":"FunctionExpression","params":[]," field":true,"body":{"type":"BlockStatement","body":body}});
            let fid = self.func(&fe, false); self.e(Op::Closure, fid); self.store(&inm, false);
        }
        self.cls.last_mut().unwrap().2 = true;
        for m in statics {
            let body = if ty(m) == "StaticBlock" { m["body"].clone() } else { json!([def(m)]) };
            let call = json!({"type":"CallExpression","callee":{"type":"MemberExpression","object":{"type":"FunctionExpression","params":[]," field":true,"body":{"type":"BlockStatement","body":body}},
                "property":{"type":"Identifier","name":"call"},"computed":false},"arguments":[{"type":"Identifier","name":cn}]});
            self.expr_drop(&call);
        }
        self.cls.pop(); self.privs.pop(); self.in_class -= 1;
        if let Some(g) = ig { self.leave_block(g, false); }
        self.load(&cn);
    }
    // ключ метки класса, если приватное имя — метод/аксессор экземпляра: чтение до инициализации экземпляра — TypeError
    pub(super) fn brand_key(&self, name: &str) -> Option<String> {
        for (id, set) in self.privs.iter().rev() { if set.contains(name) { return if set.contains(&format!("\u{4}{name}")) { Some(format!("\u{1}#\u{3}brand\u{2}{}", id)) } else { None }; } }
        None
    }
    // ключ приватного имени: с номером ближайшего класса, где оно объявлено
    pub(super) fn pk(&self, name: &str) -> String {
        for (id, set) in self.privs.iter().rev() { if set.contains(name) { return format!("\u{1}#{}\u{2}{}", name, id); } }
        format!("\u{1}#{}", name)
    }
    // глубина конструктора производного класса, чей this сейчас виден (через стрелки), если он есть
    pub(super) fn sc_depth(&mut self) -> Option<u32> {
        let id = self.name(" sc"); let n = self.fs.len();
        for d in 0..n { let f = &self.fs[n - 1 - d]; if f.sc.names.borrow().contains_key(&id) { return Some(d as u32); } if !f.arrow { return None; } }
        None
    }
    // this в конструкторе производного класса до super() — ReferenceError
    pub(super) fn sc_check(&mut self) {
        if self.sc_depth().is_none() { return; }
        let ok = self.label(); self.load(" sc"); self.e(Op::JT, ok); self.throw_new("ReferenceError", SC_MSG); self.place(ok);
    }
    // ключ метода/поля: имя (Some) или вычисляемое значение на стеке (None)
    pub(super) fn class_key(&mut self, k: &Value, computed: bool) -> Option<u32> {
        if computed { self.expr(k); return None; }
        let s = match ty(k) {
            "Identifier" => k["name"].as_str().unwrap_or("?").to_string(),
            "PrivateIdentifier" => self.pk(k["name"].as_str().unwrap_or("?")),
            "Literal" => match &k["value"] { Value::String(s) => s.to_string(), Value::Number(n) => n.to_string(), _ => k.get("bigint").and_then(|r| r.as_str()).map_or("?".into(), |b| big_parse(b).map_or(b.to_string(), |v| v.to_string())) },
            _ => "?".into(),
        };
        Some(self.name(&s))
    }
    // объект, в котором ищется super.x: родитель (в static) или его prototype
    pub(super) fn super_home(&mut self) -> bool {
        let Some((Some(sn), _, st)) = self.cls.last().cloned() else { return false };
        // литерал объекта: home — сам объект; класс: его prototype (в static — сам класс); база — прототип home на момент обращения
        if sn.starts_with(" o") { self.load(&sn); }
        else { let cn = format!(" c{}", &sn[2..]); self.load(&cn); if !st { let k = self.name("prototype"); self.e(Op::GetProp, k); } }
        self.e(Op::ProtoOf, 0);
        true
    }
}
