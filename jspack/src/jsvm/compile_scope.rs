// Блочные области: let/const/class с перекрытием имён, константы и зона временной недоступности (TDZ).
use super::*;

// имена, объявленные в функции: на уровне функции (параметры, var, функции, верхний уровень тела) и в блоках (число объявлений)
#[derive(Default)]
pub(super) struct Decls { pub(super) fnl: FxHashSet<String>, pub(super) blk: FxHashMap<String, u32> }
// что надо вернуть при выходе из блока
pub(super) struct Guard { saved: Vec<(u32, Option<u32>, bool, bool)>, ids: Vec<u32>, tdz: Vec<u32>, nactive: usize, ovl: u32 }
pub(super) const TDZ_MARK: &str = "\u{0}\u{0}tdz\u{0}";

// лексические объявления прямо в списке операторов: (имя, const)
pub(super) fn lex_decls(stmts: &[Value]) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    for s in stmts {
        if let Value::Deferred(d) = s { out.extend(d.summary().lex.iter().cloned()); continue; }
        match ty(s) {
            "VariableDeclaration" if s["kind"] != "var" => {
                let c = s["kind"] == "const";
                for d in s["declarations"].as_array().unwrap() { let mut ns = Vec::new(); pat_names(&d["id"], &mut ns); for n in ns { out.push((n.to_string(), c)); } }
            }
            "ClassDeclaration" => if let Some(n) = s["id"]["name"].as_str() { out.push((n.to_string(), false)); },
            _ => {}
        }
    }
    out
}
// объявления в голове цикла: for (let …), for (const … of …)
pub(super) fn head_decls(s: &Value) -> Vec<(String, bool)> {
    let head = match ty(s) { "ForStatement" => &s["init"], "ForInStatement" | "ForOfStatement" => &s["left"], _ => return Vec::new() };
    if ty(head) != "VariableDeclaration" || head["kind"] == "var" { return Vec::new(); }
    let c = head["kind"] == "const" && ty(s) != "ForStatement";
    let mut out = Vec::new();
    for d in head["declarations"].as_array().unwrap() { let mut ns = Vec::new(); pat_names(&d["id"], &mut ns); for n in ns { out.push((n.to_string(), c)); } }
    out
}
fn scan_walk(v: &Value, d: &mut Decls) {
    match v {
        Value::Object(m) => {
            let t = ty(v);
            if is_fn(t) { if t == "FunctionDeclaration" { if let Some(n) = m.get("id").and_then(|i| i.get("name")).and_then(|n| n.as_str()) { d.fnl.insert(n.to_string()); } } return; }
            match t {
                "VariableDeclaration" => {
                    for x in v["declarations"].as_array().unwrap() {
                        let mut ns = Vec::new(); pat_names(&x["id"], &mut ns);
                        for n in ns { if v["kind"] == "var" { d.fnl.insert(n.to_string()); } else { *d.blk.entry(n.to_string()).or_insert(0) += 1; } }
                    }
                    return;
                }
                "ClassDeclaration" => { if let Some(n) = m.get("id").and_then(|i| i.get("name")).and_then(|n| n.as_str()) { *d.blk.entry(n.to_string()).or_insert(0) += 1; } return; }
                "CatchClause" => { if !v["param"].is_null() { let mut ns = Vec::new(); pat_names(&v["param"], &mut ns); for n in ns { *d.blk.entry(n.to_string()).or_insert(0) += 1; } } }
                _ => {}
            }
            for x in m.values() { if matches!(x, Value::Object(_) | Value::Array(_)) { scan_walk(x, d); } }
        }
        Value::Array(xs) => for x in xs { scan_walk(x, d); },
        Value::Deferred(_) => scan_walk(&v.force(), d),
        _ => {}
    }
}
// порядок объявлений, который сделает hoist (вне eval): имена функций, классов, переменных и параметров catch.
// `true` — имя объявления функции: в строгом коде hoist такие имена не var-объявляет
fn hoist_log(v: &Value, out: &mut Vec<(String, bool)>) {
    match v {
        Value::Object(m) => {
            let t = ty(v);
            if is_fn(t) { if t == "FunctionDeclaration" { if let Some(n) = m.get("id").and_then(|i| i.get("name")).and_then(|n| n.as_str()) { out.push((n.to_string(), true)); } } return; }
            if t == "ClassDeclaration" { if let Some(n) = m.get("id").and_then(|i| i.get("name")).and_then(|n| n.as_str()) { out.push((n.to_string(), false)); } }
            if t == "VariableDeclarator" { let mut ns = Vec::new(); pat_names(&m["id"], &mut ns); out.extend(ns.into_iter().map(|n| (String::from(n), false))); }
            if t == "CatchClause" && !m["param"].is_null() { let mut ns = Vec::new(); pat_names(&m["param"], &mut ns); out.extend(ns.into_iter().map(|n| (String::from(n), false))); }
            for x in m.values() { hoist_log(x, out); }
        }
        Value::Array(xs) => for x in xs { hoist_log(x, out); },
        Value::Deferred(_) => hoist_log(&v.force(), out),
        _ => {}
    }
}
// всё, что переводчику нужно знать об операторе тела функции ещё до его перевода (оператор можно построить один раз и тут же освободить)
pub(super) fn summarize(v: &Value) -> jtree::Summ {
    let mut sm = jtree::Summ::default();
    sm.lex = lex_decls(std::slice::from_ref(v));
    if !((ty(v) == "VariableDeclaration" && v["kind"] != "var") || ty(v) == "ClassDeclaration") {
        let mut d = Decls::default(); scan_walk(v, &mut d);
        sm.fnl = d.fnl.into_iter().collect(); sm.blk = d.blk.into_iter().collect();
    }
    sm.flags = scan_fn(v, false, 7); sm.flags_arrow = scan_fn(v, true, 7);
    hoist_log(v, &mut sm.hoist);
    sm
}
// var-имена и функции в операторе eval-кода (без вложенных функций)
pub(super) fn eval_names(s: &Value) -> Vec<String> { let mut d = Decls::default(); scan_walk(s, &mut d); d.fnl.into_iter().collect() }
// тело функции: верхний уровень — на уровне функции, всё вложенное — блочное
pub(super) fn scan_decls(params: &[Value], body: &[Value]) -> Decls {
    let mut d = Decls::default();
    for p in params { let mut ns = Vec::new(); pat_names(p, &mut ns); for n in ns { d.fnl.insert(n.to_string()); } }
    for (n, _) in lex_decls(body) { d.fnl.insert(n); }
    for s in body {
        if let Value::Deferred(x) = s {
            let sm = x.summary();
            for n in &sm.fnl { d.fnl.insert(n.clone()); }
            for (n, c) in &sm.blk { *d.blk.entry(n.clone()).or_insert(0) += c; }
            continue;
        }
        // верхний уровень let/const/class уже учтён, в инициализаторах нет операторов
        if (ty(s) == "VariableDeclaration" && s["kind"] != "var") || ty(s) == "ClassDeclaration" { continue; }
        scan_walk(s, &mut d);
    }
    d
}

impl Comp {
    fn lvl(&self) -> usize { self.fs.len() - 1 }
    pub(super) fn is_const(&mut self, lvl: usize, id: u32) -> bool { self.fs[lvl].sc.consts.borrow().contains(&id) }
    // войти в блок с объявлениями; top — верхний уровень функции (имена не восстанавливаются)
    pub(super) fn enter_block(&mut self, decls: &[(String, bool)], closure: bool, tdz: bool, top: bool) -> Guard { self.enter_block_x(decls, closure, tdz, top, true) }
    // lex: имена лексические (let/const/class) — их запоминают, чтобы eval не мог объявить var с тем же именем
    pub(super) fn enter_block_x(&mut self, decls: &[(String, bool)], closure: bool, tdz: bool, top: bool, lex: bool) -> Guard {
        let mut g = Guard { saved: Vec::new(), ids: Vec::new(), tdz: Vec::new(), nactive: self.active.len(), ovl: 0 };
        if decls.is_empty() { return g; }
        let lvl = self.lvl();
        for (n, c) in decls {
            let id = self.name(n);
            let fresh = !top && match self.decls.last() {
                Some(d) => d.fnl.contains(n) || self.active.iter().any(|&(l, i)| l == lvl && i == id) || (closure && d.blk.get(n).map_or(false, |&k| k > 1)),
                None => false,
            };
            let old = self.fs[lvl].sc.names.borrow().get(&id).copied();
            let oldc = self.fs[lvl].sc.consts.borrow().contains(&id);
            if fresh {
                let f = self.f(); let x = f.nslots; f.nslots += 1; f.sc.names.borrow_mut().insert(id, x); g.ovl += 1;
            } else if old.is_none() { self.declare(n); }
            if *c { self.fs[lvl].sc.consts.borrow_mut().insert(id); } else { self.fs[lvl].sc.consts.borrow_mut().remove(&id); }
            let oldl = self.fs[lvl].sc.lexs.borrow().contains(&id); if lex { self.fs[lvl].sc.lexs.borrow_mut().insert(id); } g.saved.push((id, old, oldc, oldl)); g.ids.push(id);
            if tdz { self.tdz.insert((lvl, id)); g.tdz.push(id); }
            self.active.push((lvl, id));
        }
        self.ovl += g.ovl;
        g
    }
    pub(super) fn leave_block(&mut self, g: Guard, top: bool) {
        let lvl = self.lvl();
        for id in &g.tdz { self.tdz.remove(&(lvl, *id)); }
        self.active.truncate(g.nactive);
        self.ovl -= g.ovl;
        if top { return; }
        for (id, old, oldc, oldl) in g.saved.into_iter().rev() {
            let sc = self.fs[lvl].sc.clone();
            match old { Some(x) => { sc.names.borrow_mut().insert(id, x); } None => { sc.names.borrow_mut().remove(&id); } }
            if oldc { sc.consts.borrow_mut().insert(id); } else { sc.consts.borrow_mut().remove(&id); }
            if oldl { sc.lexs.borrow_mut().insert(id); } else { sc.lexs.borrow_mut().remove(&id); }
        }
    }
    // объявление завершено: имя доступно
    pub(super) fn tdz_done(&mut self, names: &[&str]) {
        if self.tdz.is_empty() { return; }
        let lvl = self.lvl();
        for n in names { let id = self.name(n); self.tdz.remove(&(lvl, id)); }
    }
    pub(super) fn throw_new(&mut self, cls: &str, msg: &str) {
        self.expr(&json!({"type":"NewExpression","callee":ident(cls),"arguments":[lit_s(msg)]}));
        self.e(Op::Throw, 0);
    }
    // копия цепочки областей на этот момент: отложенная функция увидит те же имена и после выхода из блока
    pub(super) fn snap_scope(&self) -> Rc<Scope> {
        let mut prev: Option<Rc<Scope>> = None;
        for f in &self.fs {
            prev = Some(Rc::new(Scope { names: RefCell::new(f.sc.names.borrow().clone()), consts: RefCell::new(f.sc.consts.borrow().clone()), lexs: RefCell::new(f.sc.lexs.borrow().clone()), strict: f.sc.strict, arrow: f.sc.arrow, params: std::cell::Cell::new(f.sc.params.get()), fk: f.sc.fk, parent: prev }));
        }
        prev.unwrap()
    }
}
