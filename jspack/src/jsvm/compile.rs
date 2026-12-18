// Переводчик дерева в команды: таблицы строк и констант, области имён, функции.
use super::*;

// область имён функции: общая, чтобы лениво переводимые вложенные функции видели её имена и после выхода из объемлющей
pub(super) const SELF_BIT: u32 = 1 << 31;
// метка в consts: имя — привязка импорта модуля (чтение через ImpGet)
pub(super) const IMP_BIT: u32 = 1 << 30;
pub(super) struct Scope { pub(super) names: RefCell<FxHashMap<u32, u32>>, pub(super) consts: RefCell<FxHashSet<u32>>, pub(super) lexs: RefCell<FxHashSet<u32>>, pub(super) strict: bool, pub(super) arrow: bool, pub(super) params: std::cell::Cell<bool>, pub(super) fk: u8, pub(super) parent: Option<Rc<Scope>> }
// отложенная функция: где её текст и в каких областях имён он переводится
pub(super) struct LazyInfo {
    pub(super) src: Rc<str>,
    pub(super) start: u32,
    pub(super) end: u32,
    pub(super) async_: bool,
    pub(super) gen_: bool,
    pub(super) arrow: bool,
    pub(super) scope: Rc<Scope>,
    pub(super) strict: bool,
    // кэш кода: ключ записи этой функции (0 — не кэшируется) и её начало в исходном тексте скрипта или объемлющей функции
    pub(super) ukey: u64,
    pub(super) ofs: u32,
}
pub(super) struct FnC { pub(super) sc: Rc<Scope>, pub(super) nslots: u32, pub(super) nparams: u32, pub(super) code: Vec<Ins>, pub(super) labels: Vec<Option<u32>>,
    pub(super) loops: Vec<(Option<String>, u32, u32)>, pub(super) tries: Vec<(bool, Value, usize)>, pub(super) pending: Vec<String>, pub(super) args_slot: u32, pub(super) strict: bool, pub(super) arrow: bool, pub(super) rest: bool, pub(super) kind: u8 }
// JSVM_TRACE=1 JSVM_LAZY=1: начало текста каждой функции по её номеру, для подписей в error.stack
pub(super) static FN_SRC: std::sync::Mutex<std::collections::BTreeMap<u32, String>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
pub(super) fn fn_src_on() -> bool { static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new(); *ON.get_or_init(|| std::env::var("JSVM_TRACE").is_ok()) }
pub(super) struct FnOut {
    pub(super) arrow: bool,
    pub(super) nslots: u32,
    pub(super) nparams: u32,
    pub(super) code: Vec<Ins>,
    pub(super) labels: Vec<u32>,
    pub(super) args_slot: u32,
    pub(super) sloppy: bool,
    pub(super) strict: bool,
    pub(super) flen: u32,
    pub(super) rest: bool,
    pub(super) name: u32,
    pub(super) kind: u8,
    pub(super) early: bool,
}
// тело функции обращается к arguments (вложенные обычные функции не считаются, стрелочные — считаются)
// есть ли в теле стрелочная функция, обращающаяся к this (this у стрелки берётся из внешней функции)
// один проход вместо трёх: 1 = arguments, 2 = new.target, 4 = this внутри стрелки (или тела цикла)
pub(super) fn scan_fn(v: &Value, in_arrow: bool, need: u8) -> u8 {
    match v {
        Value::Object(m) => {
            let t = m.get("type").and_then(|t| t.as_str()).unwrap_or("");
            match t {
                "FunctionExpression" | "FunctionDeclaration" => return 0,
                "ArrowFunctionExpression" if lz_mark(v).is_some() => return lz_mark(v).unwrap() & need,
                "ThisExpression" => return if in_arrow { 4 & need } else { 0 },
                "Super" => return (if in_arrow { 4 } else { 0 } | 2) & need,
                "Identifier" => return match m.get("name").and_then(|n| n.as_str()) { Some("arguments") => 1 & need, Some("eval") => 7 & need, _ => 0 },
                "MetaProperty" if v["meta"]["name"] == "new" => return 2 & need,
                _ => {}
            }
            let ia = in_arrow || matches!(t, "ArrowFunctionExpression" | "ForStatement" | "WhileStatement" | "DoWhileStatement" | "ForInStatement" | "ForOfStatement");
            let mut got = 0;
            for x in m.values() { if matches!(x, Value::Object(_) | Value::Array(_)) { got |= scan_fn(x, ia, need & !got); if got == need { break; } } }
            got
        }
        Value::Array(xs) => { let mut got = 0; for x in xs { got |= scan_fn(x, in_arrow, need & !got); if got == need { break; } } got }
        Value::Deferred(d) => { let s = d.summary(); (if in_arrow { s.flags_arrow } else { s.flags }) & need }
        _ => 0,
    }
}
// значение свойства length у функции: параметры до первого со значением по умолчанию или rest
pub(super) fn fn_len(node: &Value) -> u32 { node["params"].as_array().map_or(0, |ps| ps.iter().take_while(|p| !matches!(ty(p), "AssignmentPattern" | "RestElement")).count() as u32) }
pub(super) fn has_use_strict(body: &Value) -> bool {
    body["body"].as_array().map_or(false, |xs| xs.iter().take_while(|s| ty(s) == "ExpressionStatement" && s["expression"]["type"] == "Literal" && s["expression"]["value"].is_string())
        .any(|s| s["expression"]["value"] == "use strict"))
}

pub(super) const NOC: u32 = u32::MAX;

// константа в таблице переводчика: строки делят память с таблицей исполнителя (V::S), своей копии нет
pub(super) enum KC { F(f64), S(Str), Big(i128) }
#[derive(Default)]
pub(super) struct Comp { pub(super) iters: Vec<(usize, usize, String)>, pub(super) withs: Vec<(usize, String)>, pub(super) strs: Vec<Str>, pub(super) str_id: FxHashMap<Str, u32>, pub(super) consts: Vec<KC>, pub(super) const_s: FxHashMap<Str, u32>, pub(super) const_n: FxHashMap<(bool, u64, i128), u32>,
    pub(super) fns: Vec<FnOut>, pub(super) fs: Vec<FnC>, pub(super) lazies: Vec<(u32, LazyInfo)>, pub(super) cur_src: Option<Rc<str>>, pub(super) class_src: Vec<(u32, Rc<str>)>, pub(super) cur_shift: i64, pub(super) slice: bool, pub(super) fn_base: usize, pub(super) bad: FxHashMap<String, usize>, pub(super) bad_nodes: usize, pub(super) last_top: Vec<(u32, u32)>,
    pub(super) unsup: FxHashMap<String, usize>, pub(super) unsup_nodes: usize, pub(super) chain: Vec<u32>, pub(super) tmp: u32, pub(super) regexes: Vec<String>,
    pub(super) cls: Vec<(Option<String>, Option<String>, bool)>, pub(super) privs: Vec<(u32, FxHashSet<String>)>, pub(super) npriv: u32, pub(super) ncls: u32, pub(super) fn_name: Option<String>, pub(super) meth_next: bool,
    pub(super) decls: Vec<Decls>, pub(super) active: Vec<(usize, u32)>, pub(super) tdz: FxHashSet<(usize, u32)>, pub(super) tdz_hits: Vec<(usize, u32)>, pub(super) nochk: u32, pub(super) blocks: Vec<usize>, pub(super) declaring: bool, pub(super) in_class: u32, pub(super) force_strict: bool, pub(super) has_imp: bool, pub(super) mod_imports: Vec<String>, pub(super) mod_id: Option<u32>, pub(super) eval_sites: Vec<(Rc<Scope>, Vec<(Option<String>, Option<String>, bool)>, Vec<(u32, FxHashSet<String>)>)>, pub(super) eval_lvl: usize, pub(super) pnames: FxHashMap<usize, FxHashSet<String>>, pub(super) acopy: Vec<(usize, String, Option<(u32, u32)>)>, pub(super) ukey: u64 }
impl Comp {
    pub(super) fn name(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.str_id.get(s) { return i; }
        let i = self.strs.len() as u32; let r: Str = Str::from(s); self.strs.push(r.clone()); self.str_id.insert(r, i); i
    }
    pub(super) fn konst(&mut self, k: K) -> u32 {
        let i = self.consts.len() as u32;
        match k {
            K::S(s) => {
                if let Some(&i) = self.const_s.get(s.as_str()) { return i; }
                let r: Str = Str::from(s); self.consts.push(KC::S(r.clone())); self.const_s.insert(r, i);
            }
            K::F(f) => {
                if let Some(&i) = self.const_n.get(&(false, f.to_bits(), 0)) { return i; }
                self.consts.push(KC::F(f)); self.const_n.insert((false, f.to_bits(), 0), i);
            }
            K::Big(b) => {
                if let Some(&i) = self.const_n.get(&(true, 0, b)) { return i; }
                self.consts.push(KC::Big(b)); self.const_n.insert((true, 0, b), i);
            }
        }
        i
    }
    pub(super) fn f(&mut self) -> &mut FnC { self.fs.last_mut().unwrap() }
    pub(super) fn e(&mut self, op: Op, a: u32) { self.f().code.push(Ins { op, a, b: 0 }); }
    pub(super) fn label(&mut self) -> u32 { let f = self.f(); f.labels.push(None); (f.labels.len() - 1) as u32 }
    pub(super) fn place(&mut self, l: u32) { let f = self.f(); f.labels[l as usize] = Some(f.code.len() as u32); }
    // поддерево совсем не переведено
    pub(super) fn bad(&mut self, v: &Value, push: bool) {
        *self.bad.entry(ty(v).to_string()).or_insert(0) += 1; self.bad_nodes += count_nodes(v);
        let k = self.name(ty(v)); self.e(Op::Unsup, k); if !push { self.e(Op::Pop, 0); }
    }
    // узел переведён в команду, которую исполнитель пока не умеет
    pub(super) fn unsup(&mut self, what: &str) {
        *self.unsup.entry(what.to_string()).or_insert(0) += 1; self.unsup_nodes += 1;
        let k = self.name(what); self.e(Op::Unsup, k);
    }
    pub(super) fn declare(&mut self, s: &str) -> u32 {
        let id = self.name(s); let f = self.f();
        if let Some(&x) = f.sc.names.borrow().get(&id) { return x; }
        let x = f.nslots; f.nslots += 1; f.sc.names.borrow_mut().insert(id, x); x
    }
    pub(super) fn temp(&mut self) -> String { self.tmp += 1; format!(" t{}", self.tmp) }
    // имя ищется в объемлющих функциях; не нашлось — это свойство глобального объекта (window)
    pub(super) fn resolve(&mut self, s: &str) -> Option<(u32, u32)> {
        let id = self.name(s); let n = self.fs.len();
        for d in 0..n { if let Some(&x) = self.fs[n - 1 - d].sc.names.borrow().get(&id) { return Some((d as u32, x)); } }
        None
    }
    // имена внутри with: объекты with, которые могут перекрыть имя (от внутреннего к внешнему); пусто — обычный доступ
    pub(super) fn with_objs(&mut self, s: &str) -> Vec<String> {
        if self.withs.is_empty() || self.declaring || s.starts_with(' ') { return Vec::new(); }
        let lvl = self.resolve(s).map(|(d, _)| self.fs.len() - 1 - d as usize);
        self.withs.iter().rev().filter(|(k, _)| lvl.map_or(true, |l| l <= *k)).map(|(_, t)| t.clone()).collect()
    }
    // ссылка на имя: объект with, где оно найдено, или undefined; результат кладётся во временную ячейку
    pub(super) fn with_ref(&mut self, s: &str, ws: &[String]) -> String {
        let mut args = vec![lit_s(s)];
        for w in ws { args.push(json!({"type":"Identifier","name":w})); }
        self.expr(&json!({"type":"CallExpression","callee":{"type":"Identifier","name":" wfind"},"arguments":args,"optional":false}));
        let t = self.temp(); self.declare(&t); self.store(&t, false); t
    }
    pub(super) fn with_call(&mut self, f: &str, args: Vec<Value>) {
        self.expr(&json!({"type":"CallExpression","callee":{"type":"Identifier","name":f},"arguments":args,"optional":false}));
    }
    pub(super) fn with_get(&mut self, s: &str, t: &str) {
        let st = self.f().strict;
        self.with_call(" wget", vec![json!({"type":"Identifier","name":t}), lit_s(s), json!({"type":"Literal","value":st,"raw":st.to_string()})]);
    }
    pub(super) fn with_load(&mut self, s: &str, t: &str) {
        let (l1, l2) = (self.label(), self.label());
        self.load(t); self.e(Op::JF, l1); self.with_get(s, t); self.e(Op::Jmp, l2);
        self.place(l1); self.load_plain(s); self.place(l2);
    }
    // значение на стеке записывается в найденный объект with или в обычную переменную; значение остаётся на стеке, если keep
    pub(super) fn with_store(&mut self, s: &str, keep: bool, t: &str) {
        let (l1, l2) = (self.label(), self.label()); let st = self.f().strict;
        let tv = self.temp(); self.declare(&tv); self.store(&tv, false);
        self.load(t); self.e(Op::JF, l1);
        self.with_call(" wset", vec![json!({"type":"Identifier","name":t}), lit_s(s), json!({"type":"Identifier","name":tv}), json!({"type":"Literal","value":st,"raw":st.to_string()})]);
        if !keep { self.e(Op::Pop, 0); } self.e(Op::Jmp, l2);
        self.place(l1); self.load(&tv); self.store_plain(s, keep); self.place(l2);
    }
    pub(super) fn load(&mut self, s: &str) {
        let ws = self.with_objs(s);
        if !ws.is_empty() { let t = self.with_ref(s, &ws); self.with_load(s, &t); return; }
        self.load_plain(s)
    }
    pub(super) fn store(&mut self, s: &str, keep: bool) {
        let ws = self.with_objs(s);
        if !ws.is_empty() { let t = self.with_ref(s, &ws); self.with_store(s, keep, &t); return; }
        self.store_plain(s, keep)
    }
    pub(super) fn load_plain(&mut self, s: &str) {
        let r = self.resolve(s);
        if let Some((d, x)) = r {
            if !self.tdz.is_empty() {
                let id = self.name(s); let lvl = self.fs.len() - 1 - d as usize;
                if self.tdz.contains(&(lvl, id)) {
                    if d == 0 { self.throw_new("ReferenceError", &format!("Cannot access '{}' before initialization", s)); self.e(Op::Undef, 0); return; }
                    if self.nochk == 0 {
                        // замыкание, созданное до объявления: ячейка помечается при создании замыкания, чтение проверяет метку
                        self.e(Op::LoadUp, d << 16 | x); self.e(Op::Dup, 0);
                        let k = self.konst(K::S(TDZ_MARK.to_string())); self.e(Op::Const, k); self.e(Op::Bin, 11);
                        let ok = self.label(); self.e(Op::JF, ok); self.e(Op::Pop, 0);
                        self.throw_new("ReferenceError", &format!("Cannot access '{}' before initialization", s));
                        self.place(ok); self.tdz_hits.push((lvl, x)); return;
                    }
                }
            }
        }
        match r { Some((0, x)) => self.e(Op::Load, x), Some((d, x)) => self.e(Op::LoadUp, d << 16 | x), None => { let k = self.name(s); self.f().code.push(Ins { op: Op::GGet, a: k, b: 0 }) } }
        // привязка импорта модуля: в ячейке ссылка на ячейку экспортёра, ImpGet её разыменовывает
        if self.has_imp { if let Some((d, _)) = r { let id = self.name(s); let lvl = self.fs.len() - 1 - d as usize; if self.fs[lvl].sc.consts.borrow().contains(&(id | IMP_BIT)) { self.e(Op::ImpGet, id); } } }
    }
    // после создания замыкания: ячейки let/const, до объявления которых оно обращается, получают метку «не инициализировано»
    pub(super) fn tdz_mark(&mut self, mark: usize) {
        if self.tdz_hits.len() <= mark { return; }
        let lvl = self.fs.len() - 1;
        let hits: Vec<(usize, u32)> = self.tdz_hits.drain(mark..).collect();
        for (l, x) in hits {
            if l == lvl { let k = self.konst(K::S(TDZ_MARK.to_string())); self.e(Op::Const, k); self.e(Op::Store, x); } else { self.tdz_hits.push((l, x)); }
        }
    }
    pub(super) fn store_plain(&mut self, s: &str, keep: bool) {
        let Some((d, x)) = self.resolve(s) else { let k = self.name(s); let st = self.f().strict as u32; self.f().code.push(Ins { op: Op::GSet, a: k, b: keep as u32 | st << 1 }); return };
        if !self.declaring && d > 0 {
            // имя функции-выражения внутри неё неизменяемо: в обычном режиме запись молча игнорируется
            let id = self.name(s); let lvl = self.fs.len() - 1 - d as usize;
            if self.fs[lvl].sc.consts.borrow().contains(&(id | SELF_BIT)) {
                if self.f().strict { self.e(Op::Pop, 0); self.throw_new("TypeError", "Assignment to constant variable."); }
                else if !keep { self.e(Op::Pop, 0); }
                return;
            }
        }
        // запись в let/const до объявления — ReferenceError (как и чтение)
        if !self.declaring && !self.tdz.is_empty() {
            let id = self.name(s); let lvl = self.fs.len() - 1 - d as usize;
            if self.tdz.contains(&(lvl, id)) {
                if d == 0 { self.throw_new("ReferenceError", &format!("Cannot access '{}' before initialization", s)); }
                else if self.nochk == 0 {
                    self.e(Op::LoadUp, d << 16 | x);
                    let k = self.konst(K::S(TDZ_MARK.to_string())); self.e(Op::Const, k); self.e(Op::Bin, 11);
                    let ok = self.label(); self.e(Op::JF, ok);
                    self.throw_new("ReferenceError", &format!("Cannot access '{}' before initialization", s));
                    self.place(ok); self.tdz_hits.push((lvl, x));
                }
            }
        }
        if !self.declaring { let id = self.name(s); let lvl = self.fs.len() - 1 - d as usize; if self.is_const(lvl, id) { self.e(Op::Pop, 0); self.throw_new("TypeError", "Assignment to constant variable."); return; } }
        match (d, keep) { (0, false) => self.e(Op::Store, x), (0, true) => self.e(Op::Tee, x), (_, false) => self.e(Op::StoreUp, d << 16 | x), _ => self.e(Op::TeeUp, d << 16 | x) }
    }
    pub(super) fn hoist<'v>(&mut self, v: &'v Value, fd: &mut Vec<&'v Value>) {
        match v {
            Value::Object(m) => {
                let t = ty(v);
                if is_fn(t) {
                    if t == "FunctionDeclaration" { if let Some(n) = m.get("id").and_then(|i| i.get("name")).and_then(|n| n.as_str()) { if self.eval_lvl != self.fs.len() && !self.f().strict { self.declare(n); } fd.push(v); } }
                    return;
                }
                // let/const/class и параметр catch объявляет сам блок (enter_block): объявленное здесь на всю функцию
                // заслоняло бы одноимённую внешнюю переменную выше по тексту.
                // var в нестрогом eval уходит во внешнюю область (или в глобальный объект), своей ячейки не получает
                if t == "VariableDeclaration" && (v["kind"] != "var" || self.eval_lvl == self.fs.len()) {
                    for d in m["declarations"].as_array().unwrap() { self.hoist(&d["init"], fd); }
                    return;
                }
                if t == "VariableDeclarator" { let mut ns = Vec::new(); pat_names(&m["id"], &mut ns); for n in ns { self.declare(n); } }
                for x in m.values() { self.hoist(x, fd); }
            }
            Value::Array(xs) => for x in xs { self.hoist(x, fd); },
            Value::Deferred(d) => {
                // в строгом коде имена функций блоков не var-объявляются: пропускаем их по сводке, не разворачивая оператор
                if self.eval_lvl != self.fs.len() { let strict = self.f().strict; let names = d.summary().hoist.clone(); for (n, is_fn) in &names { if !(strict && *is_fn) { self.declare(n); } } }
                else { let t = v.force(); let mut tmp = Vec::new(); self.hoist(&t, &mut tmp); }
            }
            _ => {}
        }
    }
    // [a.b, x = f(), ...c.d] = it: итератор шагает по одному элементу, цель вычисляется до шага, а при ошибке итератор закрывается
    fn bind_lazy(&mut self, p: &Value) {
        let it = self.temp(); self.declare(&it);
        self.e(Op::IterVals, 0); self.store(&it, false);
        for x in p["elements"].as_array().unwrap() {
            if x.is_null() { let ld = self.label(); self.load(&it); self.e(Op::IterNext, ld); self.e(Op::Pop, 0); self.place(ld); continue; }
            let rest = ty(x) == "RestElement";
            let (target, def) = if rest { (&x["argument"], None) } else if ty(x) == "AssignmentPattern" { (&x["left"], Some(&x["right"])) } else { (x, None) };
            // ссылка на цель вычисляется до шага итератора
            let member = ty(target) == "MemberExpression" && ty(&target["object"]) != "Super";
            let (mut to, mut tk) = (String::new(), String::new());
            if member {
                to = self.temp(); self.declare(&to); self.expr(&target["object"]); self.store(&to, false);
                if tru(&target["computed"]) { tk = self.temp(); self.declare(&tk); self.expr(&target["property"]); self.store(&tk, false); }
            }
            if rest { self.load(&it); self.e(Op::IterRest, 0); }
            else {
                let (ld, lh) = (self.label(), self.label());
                self.load(&it); self.e(Op::IterNext, ld); self.e(Op::Jmp, lh); self.place(ld); self.e(Op::Undef, 0); self.place(lh);
                if let Some(d) = def { let l = self.label(); self.e(Op::DefJ, l); if let Some(n) = target["name"].as_str() { self.name_next(d, n) } self.expr(d); self.place(l); }
            }
            if member {
                let t = self.temp(); self.declare(&t); self.store(&t, false);
                self.load(&to);
                if tru(&target["computed"]) { self.load(&tk); self.load(&t); self.e(Op::SetElemP, 0); }
                else { let k = p_key(&target["property"], self); self.load(&t); self.e(Op::SetPropP, k); }
            } else { self.bind(target); }
        }
        self.load(&it); self.e(Op::IterEnd, 0);
    }
    // значение на стеке раскладывается по образцу и снимается
    pub(super) fn bind(&mut self, p: &Value) {
        match ty(p) {
            "Identifier" => self.store(p["name"].as_str().unwrap(), false),
            "ObjectPattern" => {
                if p["properties"].as_array().unwrap().is_empty() { self.e(Op::Dup, 0); self.e(Op::MkArr, 0); self.e(Op::ObjRest, 0); self.e(Op::Pop, 0); }
                for x in p["properties"].as_array().unwrap() {
                    if ty(x) == "RestElement" {
                        self.e(Op::Dup, 0);
                        let mut n = 0;
                        for y in p["properties"].as_array().unwrap() {
                            if ty(y) == "RestElement" { break; }
                            if tru(&y["computed"]) { self.expr(&y["key"]); }
                            else { let k = match ty(&y["key"]) { "Identifier" => y["key"]["name"].as_str().unwrap().to_string(), _ => match &y["key"]["value"] { Value::String(s) => s.to_string(), Value::Null if y["key"].get("bigint").is_some() => y["key"]["bigint"].as_str().unwrap_or("?").to_string(), v => v.to_string() } }; let k = self.konst(K::S(k)); self.e(Op::Const, k); }
                            n += 1;
                        }
                        self.e(Op::MkArr, n); self.e(Op::ObjRest, 0); self.bind(&x["argument"]); continue;
                    }
                    self.e(Op::Dup, 0);
                    if tru(&x["computed"]) { self.expr(&x["key"]); self.e(Op::GetElem, 0); }
                    else { let k = match ty(&x["key"]) { "Identifier" => x["key"]["name"].as_str().unwrap().to_string(), _ => match &x["key"]["value"] { Value::String(s) => s.to_string(), Value::Null if x["key"].get("bigint").is_some() => x["key"]["bigint"].as_str().unwrap_or("?").to_string(), v => v.to_string() } }; let k = self.name(&k); self.e(Op::GetProp, k); }
                    self.bind(&x["value"]);
                }
                self.e(Op::Pop, 0);
            }
            "ArrayPattern" if pat_lazy(p) => self.bind_lazy(p),
            "ArrayPattern" => {
                // без остатка достаточно взять len значений (и закрыть итератор): кодируем число в a
                let take = { let els = p["elements"].as_array().unwrap(); if els.iter().any(|x| ty(x) == "RestElement") || els.len() >= 0xffff { u32::MAX } else { 0xFFFF_0000 | els.len() as u32 } };
                self.e(Op::ArrRest, take);
                for (i, x) in p["elements"].as_array().unwrap().iter().enumerate() {
                    if x.is_null() { continue; }
                    self.e(Op::Dup, 0);
                    if ty(x) == "RestElement" { self.e(Op::ArrRest, i as u32); self.bind(&x["argument"]); continue; }
                    self.e(Op::Int, i as u32); self.e(Op::GetElem, 0); self.bind(x);
                }
                self.e(Op::Pop, 0);
            }
            "AssignmentPattern" => { let l = self.label(); self.e(Op::DefJ, l); if let Some(n) = p["left"]["name"].as_str() { self.name_next(&p["right"], n) } self.expr(&p["right"]); self.place(l); self.bind(&p["left"]); }
            "MemberExpression" => {
                self.ncls += 1; let t = format!(" mt{}", self.ncls); self.declare(&t); self.store(&t, false);
                self.expr(&p["object"]);
                if tru(&p["computed"]) { self.expr(&p["property"]); self.load(&t); self.e(Op::SetElemP, 0); }
                else { let k = p["property"]["name"].as_str().unwrap_or("").to_string(); let k = if ty(&p["property"]) == "PrivateIdentifier" { self.pk(&k) } else { k }; let k = self.name(&k); self.load(&t); self.e(Op::SetPropP, k); }
            }
            _ => { self.bad(p, false); self.e(Op::Pop, 0); }
        }
    }
    // функция с вынесенным телом: переводится только заглушка (имя, число параметров), тело — при первом вызове
    pub(super) fn func_lazy(&mut self, node: &Value) -> u32 {
        let meth = std::mem::take(&mut self.meth_next);
        let fname = node["id"]["name"].as_str().map(String::from).or_else(|| self.fn_name.take()); self.fn_name = None;
        let fname = match fname { Some(n) => self.name(if n == "*default*" { "default" } else { n.as_str() }), None => u32::MAX };
        let arrow = ty(node) == "ArrowFunctionExpression";
        let strict = self.in_class > 0 || self.fs.last().map_or(false, |f| f.strict) || has_use_strict(&node["body"]);
        let ps = node["params"].as_array().unwrap();
        let mut seen: FxHashSet<&str> = FxHashSet::default(); let mut np = 0u32;
        for p in ps { if ty(p) == "Identifier" { if seen.insert(p["name"].as_str().unwrap()) { np += 1 } } else { np += 1 } }
        let rest = ps.last().map_or(false, |p| ty(p) == "RestElement");
        let (gen_, async_) = (tru(&node["generator"]), tru(&node["async"]));
        let src = self.cur_src.clone().expect("нет исходника для ленивой функции");
        let st = (node["start"].as_i64().unwrap() + self.cur_shift) as u32; let en = (node["end"].as_i64().unwrap() + self.cur_shift) as u32;
        // верхний уровень скрипта: у каждой отложенной функции свой срез текста, целый исходник после перевода освобождается
        let (ofs0, uk) = (st, if self.ukey != 0 { cc_mix(self.ukey, st as u64, en as u64) } else { 0 });
        let (src, st, en): (Rc<str>, u32, u32) = if self.slice { let t: Rc<str> = Rc::from(&src[st as usize..en as usize]); (t, 0, en - st) } else { (src, st, en) };
        self.fns.push(FnOut { arrow, nslots: 0, nparams: if rest { np - 1 } else { np }, code: vec![Ins { op: Op::RetU, a: 0, b: 0 }], labels: Vec::new(), args_slot: u32::MAX, sloppy: !strict && !arrow, strict, flen: fn_len(node), rest, name: fname, kind: (gen_ as u8) | ((async_ as u8) << 1) | ((meth as u8) << 2), early: false });
        let fid = (self.fn_base + self.fns.len() - 1) as u32;
        if fn_src_on() { FN_SRC.lock().unwrap().insert(fid, src.chars().take(160).collect::<String>().replace('\n', " ")); }
        // внутри блока имена блока исчезнут из области при выходе, а тело переводится потом: нужна копия
        let scope = match self.blocks.first() { Some(&l) => self.snap_scope(l), None => self.fs.last().unwrap().sc.clone() };
        self.lazies.push((fid, LazyInfo { src, start: st, end: en, async_, gen_, arrow, scope, strict, ukey: uk, ofs: ofs0 }));
        fid
    }
    pub(super) fn func(&mut self, node: &Value, program: bool) -> u32 {
        if !program && self.withs.is_empty() && lz_mark(node).is_some() { return self.func_lazy(node); }
        let meth = std::mem::take(&mut self.meth_next);
        let split;
        let node = if !program { match split_param_scope(node) { Some(n) => { split = n; &split } None => node } } else { node };
        let fname = node["id"]["name"].as_str().map(String::from).or_else(|| self.fn_name.take()); self.fn_name = None;
        let fname = match fname { Some(n) => self.name(if n == "*default*" { "default" } else { n.as_str() }), None => u32::MAX };
        let body = if program { node } else { &node["body"] };
        let arrow = ty(node) == "ArrowFunctionExpression";
        let strict = self.in_class > 0 || (program && self.force_strict) || self.fs.last().map_or(false, |f| f.strict) || (!tru(&node["expression"]) && has_use_strict(body));
        self.fs.push(FnC { sc: Rc::new(Scope { names: RefCell::new(FxHashMap::default()), consts: RefCell::new(FxHashSet::default()), lexs: RefCell::new(FxHashSet::default()), strict, arrow, params: std::cell::Cell::new(false), fk: (node.get(" field").is_some() as u8) | ((node.get(" derived").is_some() as u8) << 1) | ((meth as u8) << 2), parent: self.fs.last().map(|f| f.sc.clone()) }), nslots: 0, nparams: 0, code: Vec::new(), labels: Vec::new(), loops: Vec::new(), tries: Vec::new(), pending: Vec::new(), args_slot: u32::MAX, strict, arrow, rest: false, kind: if program { 0 } else { (tru(&node["generator"]) as u8) | ((tru(&node["async"]) as u8) << 1) } });
        let exprbody = tru(&node["expression"]);
        let empty: Vec<Value> = Vec::new();
        let stmts: &[Value] = if exprbody { &empty } else { body["body"].as_array().unwrap() };
        let params: &[Value] = if program { &empty } else { node["params"].as_array().unwrap() };
        self.decls.push(scan_decls(params, stmts));
        { let mut pset = FxHashSet::default(); for p in params.iter() { let mut ns = Vec::new(); pat_names(p, &mut ns); for n in ns { pset.insert(n.to_string()); } } self.pnames.insert(self.fs.len() - 1, pset); }
        // верхний уровень модуля: имена импортов — неизменяемые привязки с чтением через ImpGet
        if program && !self.mod_imports.is_empty() {
            let names = std::mem::take(&mut self.mod_imports); self.has_imp = true;
            for n in &names {
                self.decls.last_mut().unwrap().fnl.insert(n.clone()); self.declare(n);
                let id = self.name(n); let sc = self.f().sc.clone();
                sc.consts.borrow_mut().insert(id); sc.consts.borrow_mut().insert(id | IMP_BIT);
            }
        }
        let mut pats = Vec::new();
        if !program {
            for (i, p) in node["params"].as_array().unwrap().iter().enumerate() {
                if ty(p) == "Identifier" { self.declare(p["name"].as_str().unwrap()); }
                else { self.declare(&format!(" p{}", i)); pats.push((i, p)); }
            }
            let np = self.f().nslots; self.f().nparams = np;
            if node["params"].as_array().unwrap().last().map_or(false, |p| ty(p) == "RestElement") { self.f().nparams = np - 1; self.f().rest = true; }
            for (_, p) in &pats { let mut ns = Vec::new(); pat_names(p, &mut ns); for n in ns { self.declare(n); } }
        }
        // значения параметров по умолчанию тоже видят arguments, new.target и this стрелок
        let flags = if arrow { 0 } else { let need = if program { 4 } else { 7 }; let g = scan_fn(body, false, need); if program || g == need { g } else { g | scan_fn(&node["params"], false, need & !g) } };
        if !arrow && !program && flags & 1 != 0 { let s = self.declare("arguments"); self.f().args_slot = s; }
        if !arrow && !program && flags & 2 != 0 { let s = self.declare(" nt"); self.e(Op::NewTarget, 0); self.e(Op::Store, s); }
        if !arrow && flags & 4 != 0 { let s = self.declare(" this"); self.e(Op::This, 0); self.e(Op::Store, s); }
        if !arrow && !program && node.get(" derived").is_some() { let s = self.declare(" sc"); self.e(Op::False, 0); self.e(Op::Store, s); }
        // параметры с образцами недоступны, пока не вычислены (f(a = b, b = 1) бросает ReferenceError)
        let plvl = self.fs.len() - 1;
        if pats.iter().any(|(_, p)| ty(p) == "AssignmentPattern") {
            for p in params.iter() { let mut ns = Vec::new(); pat_names(p, &mut ns); for n in ns { let id = self.name(n); self.tdz.insert((plvl, id)); } }
        }
        self.f().sc.params.set(true);
        for (i, p) in pats {
            if !self.tdz.is_empty() { for (j, q) in params.iter().enumerate() { if j < i && ty(q) == "Identifier" { let mut ns = Vec::new(); pat_names(q, &mut ns); self.tdz_done(&ns); } } }
            let sd = std::mem::replace(&mut self.declaring, true);
            if ty(p) == "RestElement" { self.load(&format!(" p{}", i)); self.bind(&p["argument"]); }
            else { self.load(&format!(" p{}", i)); self.bind(p); }
            self.declaring = sd;
            if !self.tdz.is_empty() { let mut ns = Vec::new(); pat_names(p, &mut ns); self.tdz_done(&ns); }
        }
        if !self.tdz.is_empty() { for q in params.iter() { let mut ns = Vec::new(); pat_names(q, &mut ns); self.tdz_done(&ns); } }
        self.f().sc.params.set(false);
        if tru(&node["generator"]) && !program && node["params"].as_array().unwrap().iter().any(|p| ty(p) != "Identifier") { self.e(Op::GenStart, 0); }
        let mut fd = Vec::new();
        // объявления функций верхнего уровня создаются до блоков (в строгом коде тоже)
        if !exprbody && self.eval_lvl != self.fs.len() { for s in stmts.iter() { if ty(s) == "FunctionDeclaration" { if let Some(n) = s["id"]["name"].as_str() { self.declare(n); } } } }
        if !exprbody { self.hoist(body, &mut fd); }
        if let Some(n) = node.get(" selfn").and_then(|n| n.as_str()) { let id = self.name(n); self.f().sc.consts.borrow_mut().insert(id | SELF_BIT); }
        let top = lex_decls(stmts);
        let guard = self.enter_block(&top, false, true, true);
        // функции внутри блоков: только var-имя (undefined), сама функция создаётся при входе в блок (Annex B)
        fd.retain(|d| stmts.iter().any(|s| std::ptr::eq(s, *d)));
        // модуль с функциями-объявлениями: пролог (создание функций) выполняется при связывании, чтобы циклы видели функции до тела;
        // при выполнении метка « mr» поднята, и пролог пропускается (функции остаются теми же объектами)
        let modpro = if program && self.mod_id.is_some() && !fd.is_empty() { let mr = self.declare(" mr"); let (lb, lr) = (self.label(), self.label()); self.e(Op::Load, mr); self.e(Op::JT, lb); Some((mr, lb, lr)) } else { None };
        for d in fd { self.nochk += 1; let fid = self.func(d, false); self.nochk -= 1; self.e(Op::Closure, fid); let n = d["id"]["name"].as_str().unwrap(); self.store(n, false); }
        if let Some((mr, lb, lr)) = modpro { self.e(Op::Load, mr); self.e(Op::JF, lr); self.place(lb); }
        if exprbody { self.expr(body); self.e(Op::Ret, 0); }
        else { for s in stmts { self.stmt(s); } }
        if let Some((_, _, lr)) = modpro { self.place(lr); }
        self.e(Op::RetU, 0);
        self.leave_block(guard, true);
        self.decls.pop();
        let lvl = self.fs.len() - 1;
        self.tdz.retain(|k| k.0 < lvl); self.tdz_hits.retain(|k| k.0 < lvl);
        let f = self.fs.pop().unwrap();
        if program { self.last_top = f.sc.names.borrow().iter().map(|(&k, &v)| (k, v)).collect(); }
        let early_g = f.code.iter().any(|x| x.op == Op::GenStart);
        self.fns.push(FnOut { arrow: f.arrow, nslots: f.nslots, nparams: f.nparams, code: f.code, labels: f.labels.into_iter().map(|l| l.unwrap()).collect(), args_slot: f.args_slot, sloppy: !f.strict && !f.arrow, strict: f.strict, flen: if program { 0 } else { fn_len(node) }, rest: f.rest, name: fname, kind: f.kind | ((meth as u8) << 2), early: early_g });
        (self.fn_base + self.fns.len() - 1) as u32
    }
}

// у функции с выражениями в параметрах тело живёт в своей области: var из тела не затеняет имена в значениях по умолчанию,
// а одноимённый параметр копируется. Тело оборачивается в стрелку, которой параметры, названные в теле, передаются по значению.
fn split_param_scope(node: &Value) -> Option<Value> {
    if ty(node) == "ArrowFunctionExpression" && tru(&node["expression"]) { return None; }
    if tru(&node["async"]) || tru(&node["generator"]) { return None; }
    let params = node["params"].as_array()?;
    if !params.iter().any(|p| ty(p) == "AssignmentPattern") { return None; }
    let stmts = node["body"]["body"].as_array()?;
    let d = scan_decls(&[], stmts);
    if d.fnl.is_empty() { return None; }
    let mut pn: Vec<&str> = Vec::new();
    for p in params { pat_names(p, &mut pn); }
    fn mentions(v: &Value, ns: &FxHashSet<&str>) -> bool {
        match v {
            Value::Object(m) => (ty(v) == "Identifier" && m.get("name").and_then(|x| x.as_str()).map_or(false, |x| ns.contains(x))) || m.values().any(|x| mentions(x, ns)),
            Value::Array(xs) => xs.iter().any(|x| mentions(x, ns)),
            Value::Deferred(_) => mentions(&v.force(), ns),
            _ => false,
        }
    }
    let ns: FxHashSet<&str> = d.fnl.iter().map(|s| s.as_str()).collect();
    if !params.iter().any(|p| mentions(p, &ns)) { return None; }
    let pass: Vec<&str> = pn.iter().copied().filter(|n| d.fnl.contains(*n)).collect();
    let ids: Vec<Value> = pass.iter().map(|n| ident(n)).collect();
    let arrow = json!({"type":"ArrowFunctionExpression","id":null,"params":ids.clone(),"body":node["body"].clone(),"expression":false,"async":false,"generator":false});
    let call = json!({"type":"CallExpression","arguments":ids,"optional":false,"callee":arrow});
    let mut out = node.clone();
    out["body"] = json!({"type":"BlockStatement","body":[{"type":"ReturnStatement","argument":call}]});
    Some(out)
}

// имя свойства цели-MemberExpression без вычисления
fn p_key(prop: &Value, c: &mut Comp) -> u32 {
    let k = prop["name"].as_str().unwrap_or("").to_string();
    let k = if ty(prop) == "PrivateIdentifier" { c.pk(&k) } else { k };
    c.name(&k)
}
// нужен ли ленивый разбор массива: у цели есть ссылка с побочными эффектами или значение по умолчанию, которое может их иметь
fn pat_lazy(p: &Value) -> bool {
    p["elements"].as_array().unwrap().iter().any(|x| {
        if x.is_null() { return false; }
        let t = if ty(x) == "RestElement" { &x["argument"] } else if ty(x) == "AssignmentPattern" { &x["left"] } else { x };
        (ty(t) == "MemberExpression" && ty(&t["object"]) != "Super") || (ty(x) == "AssignmentPattern" && effectful(&x["right"]))
    })
}
fn effectful(n: &Value) -> bool {
    match n {
        Value::Object(m) => {
            match ty(n) {
                "FunctionExpression" | "ArrowFunctionExpression" | "ClassExpression" | "Literal" | "Identifier" => return false,
                "CallExpression" | "NewExpression" | "YieldExpression" | "AwaitExpression" | "MemberExpression" | "TaggedTemplateExpression" | "AssignmentExpression" | "UpdateExpression" | "ImportExpression" | "ChainExpression" | "SequenceExpression" => return true,
                _ => {}
            }
            m.values().any(effectful)
        }
        Value::Array(xs) => xs.iter().any(effectful),
        Value::Deferred(_) => effectful(&n.force()),
        _ => false,
    }
}
