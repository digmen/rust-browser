// Прямой eval: исходник переводится в стрелочную функцию внутри областей имён места вызова
// и выполняется в кадре вызывающего, поэтому видит его локальные переменные, this и arguments.
use super::*;

// значение каждого оператора-выражения (вне вложенных функций) запоминается в скрытой переменной: это и есть результат eval
fn keep_completion(v: &mut Value, skip_directives: bool) {
    match v {
        Value::Array(xs) => {
            let mut prologue = skip_directives;
            for x in xs.iter_mut() {
                let is_dir = ty(x) == "ExpressionStatement" && x["expression"]["type"] == "Literal" && x["expression"]["value"].is_string();
                if prologue && is_dir { continue; }
                prologue = false;
                keep_completion(x, false);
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
            for (k, x) in m.iter_mut() { if matches!(*k, "body" | "consequent" | "alternate" | "block" | "handler" | "finalizer" | "cases") { keep_completion(x, false); } }
        }
        _ => {}
    }
}

impl VM {
    pub(super) fn direct_eval(&mut self, args: Vec<V>, site: u32, me: &Rc<Frame>) -> V {
        let first = args.into_iter().next().unwrap_or(V::U);
        let V::S(src) = &first else { return first };
        let Some(mut cp) = self.host.comp.take() else { return self.throw_err(3, "eval is not available") };
        let ee = EVAL_EARLY.swap(true, std::sync::atomic::Ordering::Relaxed); let pt = parse_tree_opt(src, 0, false); EVAL_EARLY.store(ee, std::sync::atomic::Ordering::Relaxed);
        let Some(mut tree) = pt else { self.host.comp = Some(cp); return self.throw_err(3, "Invalid or unexpected token") };
        let scope = cp.eval_sites[site as usize].clone();
        let mut stmts: Vec<Value> = tree.get_mut("body").and_then(|b| b.as_array_mut()).map(|b| std::mem::take(b).into_vec()).unwrap_or_default();
        let body_probe = json!({"body": stmts.clone()});
        let strict = scope.strict || has_use_strict(&body_probe);
        let mut names: Vec<String> = Vec::new();
        if !strict { for s in &stmts { names.extend(eval_names(s)); } }
        // eval в выражениях параметров обычной функции не может объявлять arguments
        if !strict && scope.params.get() && !scope.arrow && names.iter().any(|n| n == "arguments") { self.host.comp = Some(cp); return self.throw_err(3, "Invalid or unexpected token"); }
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
        cp.fs = saved;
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
