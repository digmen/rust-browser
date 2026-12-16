// Перевод операторов: блоки, циклы, try, switch.
use super::*;
use super::compile_class::SC_MSG;

impl Comp {
    // выход из try-областей начиная с from (изнутри наружу): снять обработчик, выполнить finally
    pub(super) fn exit_tries(&mut self, from: usize) {
        let n = self.f().tries.len();
        for i in (from..n).rev() {
            let saved: Vec<(bool, Value, usize)> = self.f().tries.drain(i..).collect();
            let (h, fin, _) = saved[0].clone();
            if h { self.e(Op::TryPop, 0); }
            if !fin.is_null() { self.stmt(&fin); }
            self.f().tries.extend(saved);
        }
    }
    pub(super) fn loop_push(&mut self, lx: u32, lc: u32) { let f = self.f(); let name = f.pending.pop(); f.loops.push((name, lx, lc)); }
    pub(super) fn iter_scope(&mut self, s: &Value) -> Option<Value> {
        let t = ty(s);
        let head = match t { "ForStatement" => &s["init"], "ForInStatement" | "ForOfStatement" => &s["left"], _ => &Value::Null };
        let head_let = ty(head) == "VariableDeclaration" && head["kind"] != "var";
        if !(head_let || has_block_decl(&s["body"])) || !any_closure(&s["body"]) { return None; }
        let mut vars: Vec<String> = Vec::new();
        if t == "ForStatement" && head_let {
            for d in head["declarations"].as_array()? { if ty(&d["id"]) != "Identifier" { return None; } vars.push(d["id"]["name"].as_str()?.to_string()); }
        }
        let mut body = s["body"].clone();
        let own = self.f().pending.last().cloned();
        let mut c = Rw { vars: &vars, own, inner: Vec::new(), outer: Vec::new(), ok: true };
        rw_body(&mut body, false, false, &mut c);
        if !c.ok { return None; }
        let outer = c.outer;
        let mut stmts = if ty(&body) == "BlockStatement" { body["body"].as_array()?.to_vec() } else { vec![body] };
        let mut done = vec![lit_n(0), Value::Null]; for x in &vars { done.push(ident(x)); }
        stmts.push(json!({"type":"ReturnStatement","argument":{"type":"ArrayExpression","elements":done}}));
        self.ncls += 1; let r = format!(" r{}", self.ncls); self.declare(&r);
        let mut n = s.clone();
        let (params, args): (Vec<Value>, Vec<Value>) = match t {
            "ForInStatement" | "ForOfStatement" if head_let => {
                let k = format!(" k{}", self.ncls); self.declare(&k);
                n["left"] = ident(&k);
                (vec![head["declarations"][0]["id"].clone()], vec![ident(&k)])
            }
            _ => { if head_let { n["init"]["kind"] = json!("var"); } (vars.iter().map(|x| ident(x)).collect(), vars.iter().map(|x| ident(x)).collect()) }
        };
        let arrow = json!({"type":"ArrowFunctionExpression","id":null,"params":params,"body":{"type":"BlockStatement","body":stmts},"expression":false,"async":false,"generator":false});
        let mut nb = vec![json!({"type":"ExpressionStatement","expression":{"type":"AssignmentExpression","operator":"=","left":ident(&r),"right":{"type":"CallExpression","callee":arrow,"arguments":args,"optional":false}}})];
        for (i, x) in vars.iter().enumerate() { nb.push(json!({"type":"ExpressionStatement","expression":{"type":"AssignmentExpression","operator":"=","left":ident(x),"right":idx(&r, 2 + i as u32)}})); }
        let is = |c: u32, then: Value| json!({"type":"IfStatement","test":{"type":"BinaryExpression","operator":"===","left":idx(&r, 0),"right":lit_n(c)},"consequent":then,"alternate":null});
        nb.push(is(1, json!({"type":"BreakStatement","label":null})));
        nb.push(is(2, json!({"type":"ContinueStatement","label":null})));
        nb.push(is(3, json!({"type":"ReturnStatement","argument":idx(&r, 1)})));
        for (brk, l) in &outer {
            let test = json!({"type":"LogicalExpression","operator":"&&","left":{"type":"BinaryExpression","operator":"===","left":idx(&r, 0),"right":lit_n(if *brk { 4 } else { 5 })},
                "right":{"type":"BinaryExpression","operator":"===","left":idx(&r, 1),"right":lit_s(l)}});
            nb.push(json!({"type":"IfStatement","test":test,"consequent":{"type": if *brk { "BreakStatement" } else { "ContinueStatement" },"label":ident(l)},"alternate":null}));
        }
        n["body"] = json!({"type":"BlockStatement","body":nb});
        Some(n)
    }
    // for await (x of y) body — обычный цикл по итератору с await на каждом шаге; return() итератора при выходе
    fn for_await(&mut self, s: &Value) -> Value {
        let mut nm = || { let t = self.temp(); self.declare(&t); t };
        let (tv, tm, ts, ti, tr, td) = (nm(), nm(), nm(), nm(), nm(), nm());
        let asg = |n: &str, e: Value| json!({"type":"ExpressionStatement","expression":{"type":"AssignmentExpression","operator":"=","left":ident(n),"right":e}});
        let mem = |o: Value, p: &str| json!({"type":"MemberExpression","object":o,"property":ident(p),"computed":false,"optional":false});
        let sym = |p: &str| json!({"type":"MemberExpression","object":ident("Symbol"),"property":ident(p),"computed":false,"optional":false});
        let idxm = |o: Value, k: Value| json!({"type":"MemberExpression","object":o,"property":k,"computed":true,"optional":false});
        let call = |c: Value, a: Vec<Value>| json!({"type":"CallExpression","callee":c,"arguments":a,"optional":false});
        let awaitx = |e: Value| json!({"type":"AwaitExpression","argument":e});
        let lit_b = |b: bool| json!({"type":"Literal","value":b,"raw":if b { "true" } else { "false" }});
        let val = json!({"type":"ConditionalExpression","test":ident(&ts),"consequent":awaitx(mem(ident(&tr), "value")),"alternate":mem(ident(&tr), "value")});
        let l = &s["left"];
        let bind = if ty(l) == "VariableDeclaration" {
            json!({"type":"VariableDeclaration","kind":l["kind"].clone(),"declarations":[{"type":"VariableDeclarator","id":l["declarations"][0]["id"].clone(),"init":val}]})
        } else {
            json!({"type":"ExpressionStatement","expression":{"type":"AssignmentExpression","operator":"=","left":l.clone(),"right":val}})
        };
        let body = json!({"type":"BlockStatement","body":[
            asg(&td, lit_b(true)),
            asg(&tr, awaitx(call(mem(ident(&ti), "next"), vec![]))),
            {"type":"IfStatement","test":mem(ident(&tr), "done"),"consequent":{"type":"BreakStatement","label":null},"alternate":null},
            asg(&td, lit_b(false)),
            bind,
            s["body"].clone()]});
        let lp = json!({"type":"ForStatement","init":null,"test":null,"update":null,"body":body});
        let fin = json!({"type":"BlockStatement","body":[{"type":"IfStatement",
            "test":{"type":"LogicalExpression","operator":"&&","left":{"type":"UnaryExpression","operator":"!","prefix":true,"argument":ident(&td)},"right":mem(ident(&ti), "return")},
            "consequent":{"type":"ExpressionStatement","expression":awaitx(call(mem(ident(&ti), "return"), vec![]))},"alternate":null}]});
        json!({"type":"BlockStatement","body":[
            asg(&tv, s["right"].clone()),
            asg(&tm, idxm(ident(&tv), sym("asyncIterator"))),
            asg(&ts, json!({"type":"BinaryExpression","operator":"==","left":ident(&tm),"right":{"type":"Literal","value":null,"raw":"null"}})),
            asg(&ti, json!({"type":"ConditionalExpression","test":ident(&ts),"consequent":call(idxm(ident(&tv), sym("iterator")), vec![]),"alternate":call(mem(ident(&tm), "call"), vec![ident(&tv)])})),
            asg(&td, lit_b(false)),
            {"type":"TryStatement","block":{"type":"BlockStatement","body":[lp]},"handler":null,"finalizer":fin}]})
    }
    // объявления функций в блоке создаются при входе в блок и пишутся в одноимённую var-переменную функции
    // Annex B.3.2: имена функций блока (привязка блока, инициализируется при входе, без мёртвой зоны)
    pub(super) fn block_fn_decls(xs: &[Value]) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        for d in xs { if ty(d) == "FunctionDeclaration" { if let Some(n) = d["id"]["name"].as_str() { out.push((n.to_string(), false)); } } }
        out
    }
    // Annex B.3.2: копия в var-переменную делается, если она не конфликтует с лексическими именами объемлющих блоков и с параметрами
    pub(super) fn annex_copies(&mut self, xs: &[Value]) {
        if self.f().strict { return; }
        let lvl = self.fs.len() - 1;
        for d in xs {
            if ty(d) != "FunctionDeclaration" { continue; }
            let Some(n) = d["id"]["name"].as_str() else { continue };
            let n = n.to_string();
            let id = self.name(&n);
            let blocked = self.pnames.get(&lvl).map_or(false, |p| p.contains(&n)) || self.active.iter().any(|&(l, i)| l == lvl && i == id);
            // не нашлось var-объявления (eval): копия уходит в глобальный объект, как и запись по имени
            let tgt = if blocked { None } else { Some(self.resolve(&n).unwrap_or((u32::MAX, id))) };
            self.acopy.push((lvl, n, tgt));
        }
    }
    // вход в блок функций: копии, затем привязки функций и их создание; возвращает метку для выхода
    pub(super) fn block_fn_enter(&mut self, xs: &[Value]) -> (usize, Guard) {
        let mk = self.acopy.len();
        self.annex_copies(xs);
        let fnd = Comp::block_fn_decls(xs);
        let g = self.enter_block_x(&fnd, false, false, false, true);
        self.block_fns(xs);
        (mk, g)
    }
    pub(super) fn block_fn_leave(&mut self, mk: usize, g: Guard) { self.acopy.truncate(mk); self.leave_block(g, false); }
    pub(super) fn block_fns(&mut self, xs: &[Value]) {
        for d in xs {
            if ty(d) != "FunctionDeclaration" { continue; }
            let Some(n) = d["id"]["name"].as_str() else { continue };
            self.nochk += 1; let fid = self.func(d, false); self.nochk -= 1;
            self.e(Op::Closure, fid); self.store(n, false);
        }
    }
    pub(super) fn stmt(&mut self, s: &Value) {
        // отложенный оператор тела функции: строим дерево, переводим и сразу освобождаем
        if let Value::Deferred(_) = s { let t = s.force(); return self.stmt(&t); }
        if ty(s) == "ForOfStatement" && tru(&s["await"]) { let n = self.for_await(s); return self.stmt(&n); }
        if matches!(ty(s), "ForStatement" | "ForInStatement" | "ForOfStatement") {
            let hd = head_decls(s);
            if !hd.is_empty() {
                let g = self.enter_block(&hd, any_closure(&s["body"]), false, false);
                self.stmt_inner(s);
                self.leave_block(g, false);
                return;
            }
        }
        self.stmt_inner(s)
    }
    fn stmt_inner(&mut self, s: &Value) {
        if matches!(ty(s), "ForStatement" | "WhileStatement" | "DoWhileStatement" | "ForInStatement" | "ForOfStatement") {
            if let Some(n) = self.iter_scope(s) { self.stmt_inner(&n); return; }
        }
        match ty(s) {
            "ExpressionStatement" => self.expr_drop(&s["expression"]),
            "VariableDeclaration" => for d in s["declarations"].as_array().unwrap() {
                if !d["init"].is_null() { if let Some(n) = d["id"]["name"].as_str() { self.name_next(&d["init"], n) } self.expr(&d["init"]); self.declaring = s["kind"] != "var" || self.withs.is_empty(); self.bind(&d["id"]); self.declaring = false; }
                else if s["kind"] != "var" && ty(&d["id"]) == "Identifier" { self.e(Op::Undef, 0); self.declaring = true; self.bind(&d["id"]); self.declaring = false; }
                if s["kind"] != "var" { let mut ns = Vec::new(); pat_names(&d["id"], &mut ns); self.tdz_done(&ns); }
            },
            "BlockStatement" => {
                let xs = s["body"].as_array().unwrap();
                let ds = lex_decls(xs);
                let g = self.enter_block(&ds, if ds.is_empty() { false } else { any_closure(&s["body"]) }, true, false);
                let (mk, g2) = self.block_fn_enter(xs);
                for x in xs { self.stmt(x); }
                self.block_fn_leave(mk, g2);
                self.leave_block(g, false);
            }
            "IfStatement" => {
                let (le, lx) = (self.label(), self.label());
                self.expr(&s["test"]); self.e(Op::JF, le);
                let mc = if ty(&s["consequent"]) == "FunctionDeclaration" { Some(self.block_fn_enter(std::slice::from_ref(&s["consequent"]))) } else { None };
                self.stmt(&s["consequent"]);
                if let Some((mk, g)) = mc { self.block_fn_leave(mk, g); }
                if s["alternate"].is_null() { self.place(le); }
                else { self.e(Op::Jmp, lx); self.place(le); let ma = if ty(&s["alternate"]) == "FunctionDeclaration" { Some(self.block_fn_enter(std::slice::from_ref(&s["alternate"]))) } else { None }; self.stmt(&s["alternate"]); if let Some((mk, g)) = ma { self.block_fn_leave(mk, g); } }
                self.place(lx);
            }
            "ForStatement" | "WhileStatement" => {
                let (lt, lc, lx) = (self.label(), self.label(), self.label());
                let init = &s["init"];
                if !init.is_null() { if ty(init) == "VariableDeclaration" { self.stmt(init) } else { self.expr_drop(init) } }
                self.place(lt);
                if !s["test"].is_null() { self.expr(&s["test"]); self.e(Op::JF, lx); }
                self.loop_push(lx, lc); self.stmt(&s["body"]); self.f().loops.pop();
                self.place(lc);
                if !s["update"].is_null() { self.expr_drop(&s["update"]); }
                self.e(Op::Jmp, lt); self.place(lx);
            }
            "DoWhileStatement" => {
                let (lt, lc, lx) = (self.label(), self.label(), self.label());
                self.place(lt);
                self.loop_push(lx, lc); self.stmt(&s["body"]); self.f().loops.pop();
                self.place(lc); self.expr(&s["test"]); self.e(Op::JT, lt); self.place(lx);
            }
            "ForInStatement" | "ForOfStatement" => {
                let (lt, lx) = (self.label(), self.label());
                let tmp = self.temp(); self.declare(&tmp);
                self.expr(&s["right"]);
                self.e(if ty(s) == "ForInStatement" { Op::IterKeys } else { Op::IterVals }, 0); self.store(&tmp, false);
                self.place(lt); self.load(&tmp); self.e(Op::IterNext, lx);
                let of = ty(s) == "ForOfStatement";
                let l = &s["left"];
                if ty(l) == "VariableDeclaration" { self.declaring = true; self.bind(&l["declarations"][0]["id"]); self.declaring = false } else { self.bind(l) }
                self.loop_push(lx, lt);
                if of { let (lvl, li) = (self.fs.len(), self.f().loops.len() - 1); self.iters.push((lvl, li, tmp.clone())); }
                self.stmt(&s["body"]);
                if of { self.iters.pop(); }
                self.f().loops.pop();
                self.e(Op::Jmp, lt); self.place(lx);
                if ty(s) == "ForOfStatement" { self.load(&tmp); self.e(Op::IterEnd, 0); }
            }
            "SwitchStatement" => {
                let tmp = self.temp(); self.declare(&tmp);
                self.expr(&s["discriminant"]); self.store(&tmp, false);
                let cases = s["cases"].as_array().unwrap();
                let ls: Vec<u32> = cases.iter().map(|_| self.label()).collect(); let lx = self.label();
                let mut def = lx;
                for (c, &l) in cases.iter().zip(&ls) {
                    if c["test"].is_null() { def = l; continue; }
                    self.load(&tmp); self.expr(&c["test"]); self.e(Op::Bin, 11); self.e(Op::JT, l);
                }
                self.e(Op::Jmp, def);
                self.loop_push(lx, NOC);
                let all: Vec<Value> = cases.iter().flat_map(|c| c["consequent"].as_array().unwrap().iter().cloned()).collect();
                let ds = lex_decls(&all);
                let g = self.enter_block(&ds, !ds.is_empty() && any_closure(&s["cases"]), true, false);
                let (mk, g2) = self.block_fn_enter(&all);
                for (c, &l) in cases.iter().zip(&ls) { self.place(l); for x in c["consequent"].as_array().unwrap() { self.stmt(x); } }
                self.block_fn_leave(mk, g2);
                self.leave_block(g, false);
                self.f().loops.pop(); self.place(lx);
            }
            "LabeledStatement" => {
                let name = s["label"]["name"].as_str().unwrap().to_string();
                let b = &s["body"];
                if matches!(ty(b), "ForStatement" | "WhileStatement" | "DoWhileStatement" | "ForInStatement" | "ForOfStatement") {
                    self.f().pending.push(name); self.stmt(b);
                } else {
                    let lx = self.label(); self.f().loops.push((Some(name), lx, NOC)); self.stmt(b); self.f().loops.pop(); self.place(lx);
                }
            }
            "TryStatement" => {
                let (lc, lx) = (self.label(), self.label());
                let h = &s["handler"]; let fin = &s["finalizer"]; let has_fin = !fin.is_null();
                let depth = self.f().loops.len();
                self.e(Op::TryPush, lc);
                self.f().tries.push((true, fin.clone(), depth));
                self.stmt(&s["block"]);
                self.f().tries.pop();
                self.e(Op::TryPop, 0);
                if has_fin { self.stmt(fin); }
                self.e(Op::Jmp, lx); self.place(lc);
                if !h.is_null() {
                    let lf = self.label();
                    if has_fin { self.e(Op::TryPush, lf); self.f().tries.push((true, fin.clone(), depth)); }
                    let cd: Vec<(String, bool)> = if h["param"].is_null() { Vec::new() } else { let mut ns = Vec::new(); pat_names(&h["param"], &mut ns); ns.into_iter().map(|n| (n.to_string(), false)).collect() };
                    let g = self.enter_block_x(&cd, !cd.is_empty() && any_closure(&h["body"]), false, false, false);
                    if h["param"].is_null() { self.e(Op::Pop, 0) } else { self.declaring = true; self.bind(&h["param"]); self.declaring = false }
                    self.stmt(&h["body"]);
                    self.leave_block(g, false);
                    if has_fin { self.f().tries.pop(); self.e(Op::TryPop, 0); self.stmt(fin); self.e(Op::Jmp, lx); }
                    self.place(lf);
                }
                if has_fin {
                    let te = self.temp(); self.declare(&te); self.store(&te, false);
                    self.stmt(fin); self.load(&te); self.e(Op::Throw, 0);
                }
                self.place(lx);
            }
            "ThrowStatement" => { self.expr(&s["argument"]); self.e(Op::Throw, 0); }
            "ReturnStatement" if self.f().kind == 3 && !s["argument"].is_null() && s["_aw"].is_null() => {
                // в async-генераторе return x сначала ждёт x
                let mut s2 = s.clone(); s2["_aw"] = json!(true); s2["argument"] = json!({"type":"AwaitExpression","argument":s["argument"].clone()});
                self.stmt_inner(&s2)
            }
            "ReturnStatement" if self.sc_depth() == Some(0) => {
                // возврат из конструктора производного класса: объект как есть, undefined — this (после super()), иное — TypeError
                if s["argument"].is_null() { self.e(Op::Undef, 0) } else { self.expr(&s["argument"]) }
                // проверка значения — после выхода из try/catch/finally и закрытия итераторов: её ошибку ловит не внутренний catch
                if !self.f().tries.is_empty() { let tr = self.temp(); self.declare(&tr); self.store(&tr, false); self.exit_tries(0); self.load(&tr); }
                let l = self.label(); self.e(Op::ChkRet, l);
                let ok = self.label(); self.load(" sc"); self.e(Op::JT, ok); self.throw_new("ReferenceError", SC_MSG); self.place(ok);
                self.e(Op::Undef, 0); self.place(l);
                self.e(Op::Ret, 0)
            }
            "ReturnStatement" => if !self.f().tries.iter().any(|t| !t.1.is_null()) {
                if s["argument"].is_null() { self.e(Op::RetU, 0) } else { self.expr(&s["argument"]); self.e(Op::Ret, 0) }
            } else {
                if s["argument"].is_null() { self.e(Op::Undef, 0) } else { self.expr(&s["argument"]) }
                let tr = self.temp(); self.declare(&tr); self.store(&tr, false);
                self.exit_tries(0); self.load(&tr); self.e(Op::Ret, 0)
            },
            "BreakStatement" | "ContinueStatement" => {
                let brk = ty(s) == "BreakStatement"; let lab = s["label"]["name"].as_str().map(|x| x.to_string());
                let pos = self.f().loops.iter().rposition(|(n, _, lc)| match &lab { Some(l) => n.as_deref() == Some(l.as_str()), None => brk || *lc != NOC });
                let t = pos.map(|p| { let (_, lx, lc) = self.f().loops[p]; if brk { lx } else { lc } });
                match t { Some(t) if t != NOC => {
                    let p = pos.unwrap(); let from = self.f().tries.iter().position(|x| x.2 > p);
                    if let Some(from) = from { self.exit_tries(from); }
                    // выход из вложенных for-of закрывает их итераторы
                    let lvl = self.fs.len();
                    let inner: Vec<String> = self.iters.iter().rev().filter(|x| x.0 == lvl && x.1 > p).map(|x| x.2.clone()).collect();
                    for n in inner { self.load(&n); self.e(Op::IterEnd, 0); }
                    self.e(Op::Jmp, t)
                } _ => self.bad(s, false) }
            }
            "WithStatement" => {
                self.expr(&json!({"type":"CallExpression","callee":{"type":"Identifier","name":" wto"},"arguments":[s["object"].clone()],"optional":false}));
                let t = self.temp(); self.declare(&t); self.store(&t, false);
                let lvl = self.fs.len() - 1;
                self.withs.push((lvl, t)); self.stmt(&s["body"]); self.withs.pop();
            }
            "ClassDeclaration" => { self.class(s); let n = s["id"]["name"].as_str().unwrap_or(" ").to_string(); self.declaring = true; self.store(&n, false); self.declaring = false; self.tdz_done(&[&n]); }
            // Annex B.3.2: при вычислении объявления функции блока её значение копируется в var-переменную (если копия разрешена)
            "FunctionDeclaration" => {
                let lvl = self.fs.len() - 1;
                let n = s["id"]["name"].as_str().unwrap_or("").to_string();
                let tgt = self.acopy.iter().rev().find(|e| e.0 == lvl && e.1 == n).and_then(|e| e.2);
                if let Some((d, x)) = tgt { self.load(&n); if d == u32::MAX { self.f().code.push(Ins { op: Op::GSet, a: x, b: 0 }); } else if d == 0 { self.e(Op::Store, x); } else { self.e(Op::StoreUp, d << 16 | x); } }
            }
            "EmptyStatement" | "DebuggerStatement" => {}
            _ => self.bad(s, false),
        }
    }
    pub(super) fn expr_drop(&mut self, e: &Value) {
        match ty(e) {
            "AssignmentExpression" if ty(&e["left"]) == "Identifier" && e["operator"] == "=" && self.with_objs(e["left"]["name"].as_str().unwrap()).is_empty() => {
                self.name_next(&e["right"], e["left"]["name"].as_str().unwrap()); self.expr(&e["right"]); self.store(e["left"]["name"].as_str().unwrap(), false);
            }
            "UpdateExpression" if ty(&e["argument"]) == "Identifier" && self.with_objs(e["argument"]["name"].as_str().unwrap()).is_empty() => {
                let n = e["argument"]["name"].as_str().unwrap();
                self.load(n); self.e(if e["operator"] == "++" { Op::Inc } else { Op::Dec }, 0); self.store(n, false);
            }
            _ => { self.expr(e); self.e(Op::Pop, 0); }
        }
    }
}
