// Прямой eval: исходник переводится в стрелочную функцию внутри областей имён места вызова
// и выполняется в кадре вызывающего, поэтому видит его локальные переменные, this и arguments.
use super::*;

fn cv_set(rhs: Value) -> Value { json!({"type":"ExpressionStatement","expression":{"type":"AssignmentExpression","operator":"=","left":{"type":"Identifier","name":" cv"},"right":rhs}}) }
// if, циклы, switch, try и with дают undefined, если тело не дало значения (UpdateEmpty): " cv" сбрасывается перед ними
fn resets_cv(x: &Value) -> bool {
    let mut x = x;
    while ty(x) == "LabeledStatement" { x = &x["body"]; }
    matches!(ty(x), "IfStatement" | "WhileStatement" | "DoWhileStatement" | "ForStatement" | "ForInStatement" | "ForOfStatement" | "SwitchStatement" | "TryStatement" | "WithStatement")
}
// значение каждого оператора-выражения (вне вложенных функций) запоминается в скрытой переменной: это и есть результат eval
fn keep_completion(v: &mut Value, skip_directives: bool) {
    match v {
        Value::Array(xs) => {
            let mut prologue = skip_directives;
            let mut last_dir: Option<Value> = None; let mut at = 0usize; let mut resets: Vec<usize> = Vec::new();
            for (i, x) in xs.iter_mut().enumerate() {
                let is_dir = ty(x) == "ExpressionStatement" && x["expression"]["type"] == "Literal" && x["expression"]["value"].is_string();
                if prologue && is_dir { last_dir = Some(x["expression"].clone()); at = i + 1; continue; }
                prologue = false;
                keep_completion(x, false);
                if resets_cv(x) { resets.push(i); }
            }
            if !resets.is_empty() {
                let mut v = std::mem::take(xs).into_vec(); let mut off = 0;
                for i in resets { v.insert(i + off, cv_set(json!({"type":"UnaryExpression","operator":"void","prefix":true,"argument":{"type":"Literal","value":0,"raw":"0"}}))); off += 1; }
                *xs = v.into_boxed_slice();
            }
            // значение строки-директивы тоже результат eval: eval('"a"') === "a"
            if let Some(lit) = last_dir {
                let mut v = std::mem::take(xs).into_vec();
                v.insert(at, json!({"type":"ExpressionStatement","expression":{"type":"AssignmentExpression","operator":"=","left":{"type":"Identifier","name":" cv"},"right":lit}}));
                *xs = v.into_boxed_slice();
            }
        }
        Value::Object(m) => {
            let t = m.get("type").and_then(|t| t.as_str()).unwrap_or("").to_string();
            if is_fn(&t) || t == "ClassDeclaration" || t == "ClassExpression" { return; }
            if t == "ExpressionStatement" {
                let e = m.get_mut("expression").map(|x| x.take()).unwrap_or_default();
                if let Some(x) = m.get_mut("expression") { *x = json!({"type":"AssignmentExpression","operator":"=","left":{"type":"Identifier","name":" cv"},"right":e}); }
                return;
            }
            // вложенные операторы: тело цикла, ветки if, блоки, try, switch
            for (k, x) in m.iter_mut() {
                if matches!(*k, "body" | "consequent" | "alternate" | "block" | "handler" | "finalizer" | "cases") {
                    // тело без фигурных скобок (if (a) while (b) ;) оборачивается в блок, чтобы перед ним встал сброс значения
                    if x.is_object() && ty(x) != "BlockStatement" && ty(x) != "LabeledStatement" && !is_fn(ty(x)) && t != "LabeledStatement" && t != "CatchClause" && t != "SwitchCase" && t != "FunctionDeclaration" && t != "Program" && resets_cv(x) {
                        let inner = x.take(); *x = json!({"type":"BlockStatement","body":[inner]});
                    }
                    keep_completion(x, false);
                    // finally не меняет значение try: " cv" запоминается на входе и возвращается на выходе
                    if *k == "finalizer" && t == "TryStatement" {
                        if let Some(b) = x.get_mut("body").and_then(|b| b.as_array_mut()) {
                            let mut v = std::mem::take(b).into_vec();
                            v.insert(0, json!({"type":"VariableDeclaration","kind":"let","declarations":[{"type":"VariableDeclarator","id":{"type":"Identifier","name":" cvs"},"init":{"type":"Identifier","name":" cv"}}]}));
                            v.push(cv_set(json!({"type":"Identifier","name":" cvs"})));
                            *b = v.into_boxed_slice();
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

// ссылка на arguments (0), вызов super() (1), new.target (2) или любой super (3) вне вложенных обычных функций
fn eval_uses(v: &Value, what: u8) -> bool {
    match v {
        Value::Array(xs) => xs.iter().any(|x| eval_uses(x, what)),
        Value::Deferred(_) => eval_uses(&v.force(), what),
        Value::Object(m) => {
            let t = m.get("type").and_then(|t| t.as_str()).unwrap_or("");
            match t {
                "FunctionExpression" | "FunctionDeclaration" => return false,
                "Identifier" => return what == 0 && m.get("name").and_then(|n| n.as_str()) == Some("arguments"),
                "CallExpression" if what == 1 && ty(&v["callee"]) == "Super" => return true,
                "MetaProperty" => return what == 2 && v["meta"]["name"] == "new",
                "Super" => return what == 3,
                _ => {}
            }
            m.iter().any(|(k, x)| {
                if matches!(*k, "property" if t == "MemberExpression" && !tru(&v["computed"])) || (*k == "key" && !tru(&v["computed"])) { return false; }
                matches!(x, Value::Object(_) | Value::Array(_)) && eval_uses(x, what)
            })
        }
        _ => false,
    }
}

// разбор текста eval как тела метода класса: так принимаются new.target, super.x и приватные имена объемлющих классов
fn parse_as_method(src: &str, privs: &[String]) -> Option<Value> {
    let decl: String = privs.iter().map(|n| format!("#{n};")).collect();
    let wrapped = format!("(class{{{}m(){{{}\n}}}})", decl, src);
    let mut t = parse_tree_opt(&wrapped, 0, false)?;
    let members = t["body"][0]["expression"]["expression"]["body"]["body"].as_array()?;
    if t["body"].as_array()?.len() != 1 || members.len() != privs.len() + 1 { return None; }
    let body = members[privs.len()]["value"]["body"]["body"].clone();
    if let Some(b) = t.get_mut("body") { *b = body; }
    Some(t)
}

impl VM {
    pub(super) fn direct_eval(&mut self, args: Vec<V>, site: u32, me: &Rc<Frame>) -> V {
        let first = args.into_iter().next().unwrap_or(V::U);
        let V::S(src) = &first else { return first };
        let Some(mut cp) = self.host.comp.take() else { return self.throw_err(3, "eval is not available") };
        let (scope, cls, privs) = cp.eval_sites[site as usize].clone();
        // ближайшая не стрелочная функция места вызова: что в ней разрешено
        let (mut fk, mut in_fn) = (0u8, false);
        { let mut x = Some(scope.clone()); while let Some(sc) = x { if !sc.arrow { fk = sc.fk; in_fn = sc.parent.is_some(); break; } x = sc.parent.clone(); } }
        let ee = EVAL_EARLY.swap(true, std::sync::atomic::Ordering::Relaxed);
        let mut pt = parse_tree_opt(src, 0, false);
        if pt.is_none() && in_fn && (src.contains("new.target") || src.contains("super") || src.contains('#')) {
            let names: Vec<String> = privs.iter().flat_map(|(_, s)| s.iter().filter(|n| !n.starts_with('\u{3}') && !n.starts_with('\u{4}')).cloned()).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
            pt = parse_as_method(src, &names);
        }
        EVAL_EARLY.store(ee, std::sync::atomic::Ordering::Relaxed);
        let Some(mut tree) = pt else { self.host.comp = Some(cp); return self.throw_err(3, "Invalid or unexpected token") };
        { let body = &tree["body"];
          // в инициализаторе поля нельзя ни arguments, ни super(); super() можно только в конструкторе производного класса
          let bad = (fk & 1 != 0 && eval_uses(body, 0)) || (fk & 2 == 0 && eval_uses(body, 1)) || (!in_fn && eval_uses(body, 2)) || (fk & 7 == 0 && eval_uses(body, 3));
          if bad { self.host.comp = Some(cp); return self.throw_err(3, "Invalid or unexpected token"); } }
        cp.cls = cls; cp.privs = privs;
        let mut stmts: Vec<Value> = tree.get_mut("body").and_then(|b| b.as_array_mut()).map(|b| std::mem::take(b).into_vec()).unwrap_or_default();
        let body_probe = json!({"body": stmts.clone()});
        let strict = scope.strict || has_use_strict(&body_probe);
        let mut names: Vec<String> = Vec::new();
        if !strict { for s in &stmts { names.extend(eval_names(s)); } }
        // eval в выражениях параметров обычной функции не может объявлять arguments
        if !strict && scope.params.get() && !scope.arrow && names.iter().any(|n| n == "arguments") { self.host.comp = Some(cp); return self.throw_err(3, "Invalid or unexpected token"); }
        // var из eval не может совпасть с let/const/class той же функции, а в выражениях параметров — с именем параметра
        if !strict && !names.is_empty() {
            let clash = names.iter().any(|n| { let id = cp.name(n); scope.lexs.borrow().contains(&id) || (scope.params.get() && scope.names.borrow().contains_key(&id)) });
            if clash { self.host.comp = Some(cp); return self.throw_err(3, "Identifier has already been declared"); }
        }
        let mut arr = Value::from(std::mem::take(&mut stmts));
        keep_completion(&mut arr, true);
        let mut v = arr.as_array_mut().map(|b| std::mem::take(b).into_vec()).unwrap_or_default();
        // после директив: скрытая переменная результата; в конце — возврат её значения
        let npro = v.iter().take_while(|s| ty(s) == "ExpressionStatement" && s["expression"]["type"] == "Literal" && s["expression"]["value"].is_string()).count();
        v.insert(npro, json!({"type":"VariableDeclaration","kind":"let","declarations":[{"type":"VariableDeclarator","id":{"type":"Identifier","name":" cv"},"init":null}]}));
        v.push(json!({"type":"ReturnStatement","argument":{"type":"Identifier","name":" cv"}}));
        let node = json!({"type":"ArrowFunctionExpression","id":null,"params":[],"body":{"type":"BlockStatement","body":v},"expression":false,"async":false,"generator":false});
        // стек областей имён: от самой внешней к ближайшей (как при ленивом переводе)
        let mut chain = Vec::new(); let mut sc = Some(scope);
        while let Some(x) = sc { sc = x.parent.clone(); chain.push(x); }
        let saved = std::mem::take(&mut cp.fs);
        for x in chain.into_iter().rev() {
            cp.fs.push(FnC { strict: x.strict, arrow: x.arrow, sc: x, nslots: 0, nparams: 0, code: Vec::new(), labels: Vec::new(), loops: Vec::new(), tries: Vec::new(), pending: Vec::new(), args_slot: u32::MAX, rest: false, kind: 0 });
        }
        if strict { if let Some(f) = cp.fs.last_mut() { f.strict = true; } }
        for i in cp.strs.len()..self.keys.len() { let s = self.keys[i].clone(); cp.str_id.insert(s.clone(), i as u32); cp.strs.push(s); }
        // нестрогий eval: новые var и функции видны снаружи; без своей ячейки они уходят во внешнюю область или в глобальный объект
        let g = self.global.clone();
        if !strict {
            for n in &names {
                if cp.resolve(n).is_none() { let k = self.ks(n); if !self.own_has(&g, k) { self.set_prop(&g, k, V::U); } }
            }
            cp.eval_lvl = cp.fs.len() + 1;
        }
        let f0 = cp.fns.len();
        let nfid = cp.func(&node, false);
        cp.eval_lvl = 0;
        cp.fs = saved; cp.cls = Vec::new(); cp.privs = Vec::new();
        let mut stat = std::mem::take(&mut self.host.stat);
        install(self, &mut cp, f0, false, false, &mut stat);
        self.host.stat = stat;
        self.host.comp = Some(cp);
        let clo = Rc::new(Clo { fid: nfid, env: me.clone(), obj: std::cell::OnceCell::new() });
        self.reg_clo(&clo);
        // eval выполняется внутри чужого вызова: исключение остаётся у вызывающего
        self.invoke(V::C(clo), V::U, 0)
    }
}
