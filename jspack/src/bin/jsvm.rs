// jsvm: JS переводится в короткие команды исполнения (ячейки вместо имён, переходы по меткам),
// команды сжимаются Re-Pair и выполняются прямо из сжатого потока: курсор = место + стек недочитанных правил.
// Правила не пересекают начало функции и метки перехода, поэтому переход = поставить курсор в начало метки.
use oxc::allocator::Allocator;
use oxc::parser::Parser;
use oxc::span::SourceType;
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::Value;
use std::cell::{RefCell, UnsafeCell};
use std::rc::Rc;
use std::time::Instant;
#[path = "../jsre.rs"] mod jsre;
#[global_allocator] static ALLOC: mimalloc::MiMalloc = mimalloc::MiMalloc;

// ---------- разбор (как в jsrun) ----------
fn fix_surrogates(j: String) -> String {
    if !j.contains("\\u") { return j; }
    let b = j.as_bytes(); let mut out = String::with_capacity(j.len()); let mut i = 0; let mut last = 0;
    while i < b.len() {
        if b[i] == b'\\' {
            if i + 5 < b.len() && b[i + 1] == b'u' && (b[i + 2] | 0x20) == b'd' && matches!(b[i + 3] | 0x20, b'8'..=b'9' | b'a'..=b'f') {
                out.push_str(&j[last..i]); out.push('\u{F8FF}'); out.push_str(&j[i + 2..i + 6]); i += 6; last = i; continue;
            }
            i += 2; continue;
        }
        i += 1;
    }
    out.push_str(&j[last..]); out
}
fn parse_tree(src: &str) -> Option<Value> {
    use serde::Deserialize;
    let alloc = Allocator::default();
    let mut ret = Parser::new(&alloc, src, SourceType::script()).parse();
    let alloc2 = Allocator::default();
    if ret.diagnostics.has_errors() {
        ret = Parser::new(&alloc2, src, SourceType::mjs()).parse();
        if ret.diagnostics.has_errors() { return None; }
    }
    let j = fix_surrogates(ret.program.to_estree_json(false, false));
    let mut de = serde_json::Deserializer::from_str(&j);
    de.disable_recursion_limit();
    Some(Value::deserialize(&mut de).unwrap())
}
fn unescape(s: &str) -> String {
    let mut o = String::new(); let mut it = s.chars();
    while let Some(ch) = it.next() {
        if ch != '\\' { o.push(ch); continue; }
        match it.next() {
            Some('n') => o.push('\n'), Some('t') => o.push('\t'), Some('r') => o.push('\r'), Some('0') => o.push('\0'),
            Some('u') => { let h: String = it.by_ref().take(4).collect(); o.push(char::from_u32(u32::from_str_radix(&h, 16).unwrap_or(0xFFFD)).unwrap_or('\u{FFFD}')); }
            Some(x) => o.push(x), None => {}
        }
    }
    o
}

// ---------- команды ----------
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Op {
    Undef, Null, True, False, Int, Const, Load, Store, Tee, LoadUp, StoreUp, TeeUp, Bin, Un, ToNum, Inc, Dec,
    Jmp, JF, JT, JFK, JTK, JNK, GetProp, SetProp, GetElem, SetElem, UpdProp, UpdElem, Dup, Dup2, Pop,
    MethodGet, MethodGetE, Regex, Call, CallM, New, Ret, RetU, Closure, MkArr, NewObj, InitProp, InitElem, This, Unsup,
    OptJ, DefJ, IterKeys, IterVals, IterNext, TryPush, TryPop, Throw, DelProp, DelElem,
    // склеенные пары
    LL, LBin, IBin, BinJF, IncL, DecL, LBinJF, IBinJF, SetElemP, SetPropP, LLGetElem, LGetProp, LLSetElemP,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Ins { op: Op, a: u32, b: u32 }

const OPS: [&str; 42] = ["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "===", "!==", "&", "|", "^", "<<", ">>", ">>>",
    "&&", "||", "??", "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "++", "--", "!", "typeof", "~", "void", "in", "instanceof", "**"];
fn opi(s: &str) -> Option<u32> { OPS.iter().position(|o| *o == s).map(|i| i as u32) }

#[derive(Clone)]
enum K { F(f64), S(String) }

struct FnC { names: FxHashMap<u32, u32>, nslots: u32, nparams: u32, code: Vec<Ins>, labels: Vec<Option<u32>>,
    loops: Vec<(Option<String>, u32, u32)>, pending: Vec<String> }
struct FnOut { nslots: u32, nparams: u32, code: Vec<Ins>, labels: Vec<u32> }

// склейка частых пар команд в одну (не через метку перехода)
fn fuse(f: &mut FnOut) {
    let tgt: FxHashSet<u32> = f.labels.iter().copied().collect();
    let c = &f.code; let mut out: Vec<Ins> = Vec::with_capacity(c.len()); let mut map = vec![0u32; c.len() + 1];
    let mut i = 0;
    while i < c.len() {
        map[i] = out.len() as u32;
        let free = |k: usize| k < c.len() && !tgt.contains(&(k as u32));
        let (x, y, z) = (c[i], if free(i + 1) { Some(c[i + 1]) } else { None }, if free(i + 1) && free(i + 2) { Some(c[i + 2]) } else { None });
        let ins = |op, a| Ins { op, a, b: 0 }; let ins2 = |op, a, b| Ins { op, a, b };
        let got = match (x.op, y, z) {
            (Op::LBin, Some(Ins { op: Op::JF, a, .. }), _) => Some((ins2(Op::LBinJF, a, x.a), 2)),
            (Op::IBin, Some(Ins { op: Op::JF, a, .. }), _) => Some((ins2(Op::IBinJF, a, x.a), 2)),
            (Op::SetElem, Some(Ins { op: Op::Pop, .. }), _) => Some((ins(Op::SetElemP, 0), 2)),
            (Op::SetProp, Some(Ins { op: Op::Pop, .. }), _) => Some((ins(Op::SetPropP, x.a), 2)),
            (Op::Tee, Some(Ins { op: Op::Pop, .. }), _) => Some((ins(Op::Store, x.a), 2)),
            (Op::LL, Some(Ins { op: Op::GetElem, .. }), _) => Some((ins2(Op::LLGetElem, x.a >> 16, x.a & 0xffff), 2)),
            (Op::LL, Some(Ins { op: Op::SetElemP, .. }), _) => Some((ins2(Op::LLSetElemP, x.a >> 16, x.a & 0xffff), 2)),
            (Op::Load, Some(Ins { op: Op::GetProp, a, .. }), _) => Some((ins2(Op::LGetProp, x.a, a), 2)),
            (Op::Load, Some(Ins { op: Op::Inc, .. }), Some(Ins { op: Op::Store, a, .. })) if a == x.a => Some((ins(Op::IncL, a), 3)),
            (Op::Load, Some(Ins { op: Op::Dec, .. }), Some(Ins { op: Op::Store, a, .. })) if a == x.a => Some((ins(Op::DecL, a), 3)),
            (Op::Load, Some(Ins { op: Op::Bin, a , .. }), _) if x.a < 1 << 24 => Some((ins(Op::LBin, x.a << 8 | a), 2)),
            (Op::Int, Some(Ins { op: Op::Bin, a , .. }), _) if x.a < 1 << 24 => Some((ins(Op::IBin, x.a << 8 | a), 2)),
            (Op::Bin, Some(Ins { op: Op::JF, a , .. }), _) if a < 1 << 24 => Some((ins(Op::BinJF, a << 8 | x.a), 2)),
            (Op::Store, Some(Ins { op: Op::Load, a , .. }), _) if a == x.a => Some((ins(Op::Tee, a), 2)),
            (Op::Load, Some(Ins { op: Op::Load, a , .. }), Some(z)) if x.a < 1 << 16 && a < 1 << 16 && z.op != Op::Bin => Some((ins(Op::LL, x.a << 16 | a), 2)),
            _ => None,
        };
        match got { Some((n, k)) => { out.push(n); i += k; } None => { out.push(x); i += 1; } }
    }
    map[c.len()] = out.len() as u32;
    for l in f.labels.iter_mut() { *l = map[*l as usize]; }
    f.code = out;
}
const NOC: u32 = u32::MAX;

#[derive(Default)]
struct Comp { strs: Vec<String>, str_id: FxHashMap<String, u32>, consts: Vec<K>, const_id: FxHashMap<String, u32>,
    fns: Vec<FnOut>, fs: Vec<FnC>, bad: FxHashMap<String, usize>, bad_nodes: usize, last_top: Vec<(u32, u32)>,
    unsup: FxHashMap<String, usize>, unsup_nodes: usize, chain: Vec<u32>, tmp: u32, regexes: Vec<String> }

fn ty(v: &Value) -> &str { v.get("type").and_then(|t| t.as_str()).unwrap_or("") }
fn is_fn(t: &str) -> bool { matches!(t, "FunctionExpression" | "FunctionDeclaration" | "ArrowFunctionExpression") }
fn count_nodes(v: &Value) -> usize {
    match v { Value::Object(m) => (m.contains_key("type") as usize) + m.values().map(count_nodes).sum::<usize>(),
        Value::Array(xs) => xs.iter().map(count_nodes).sum(), _ => 0 }
}
fn tru(v: &Value) -> bool { *v == Value::Bool(true) }
fn pat_names<'v>(p: &'v Value, out: &mut Vec<&'v str>) {
    match ty(p) {
        "Identifier" => if let Some(n) = p["name"].as_str() { out.push(n) },
        "ObjectPattern" => for x in p["properties"].as_array().unwrap() { if ty(x) == "RestElement" { pat_names(&x["argument"], out) } else { pat_names(&x["value"], out) } },
        "ArrayPattern" => for x in p["elements"].as_array().unwrap() { if !x.is_null() { pat_names(x, out) } },
        "AssignmentPattern" => pat_names(&p["left"], out),
        "RestElement" => pat_names(&p["argument"], out),
        _ => {}
    }
}

impl Comp {
    fn name(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.str_id.get(s) { return i; }
        let i = self.strs.len() as u32; self.strs.push(s.to_string()); self.str_id.insert(s.to_string(), i); i
    }
    fn konst(&mut self, k: K) -> u32 {
        let key = match &k { K::F(f) => format!("f{}", f.to_bits()), K::S(s) => format!("s{}", s) };
        if let Some(&i) = self.const_id.get(&key) { return i; }
        let i = self.consts.len() as u32; self.consts.push(k); self.const_id.insert(key, i); i
    }
    fn f(&mut self) -> &mut FnC { self.fs.last_mut().unwrap() }
    fn e(&mut self, op: Op, a: u32) { self.f().code.push(Ins { op, a, b: 0 }); }
    fn label(&mut self) -> u32 { let f = self.f(); f.labels.push(None); (f.labels.len() - 1) as u32 }
    fn place(&mut self, l: u32) { let f = self.f(); f.labels[l as usize] = Some(f.code.len() as u32); }
    // поддерево совсем не переведено
    fn bad(&mut self, v: &Value, push: bool) {
        *self.bad.entry(ty(v).to_string()).or_insert(0) += 1; self.bad_nodes += count_nodes(v);
        let k = self.name(ty(v)); self.e(Op::Unsup, k); if !push { self.e(Op::Pop, 0); }
    }
    // узел переведён в команду, которую исполнитель пока не умеет
    fn unsup(&mut self, what: &str) {
        *self.unsup.entry(what.to_string()).or_insert(0) += 1; self.unsup_nodes += 1;
        let k = self.name(what); self.e(Op::Unsup, k);
    }
    fn declare(&mut self, s: &str) -> u32 {
        let id = self.name(s); let f = self.f();
        if let Some(&x) = f.names.get(&id) { return x; }
        let x = f.nslots; f.nslots += 1; f.names.insert(id, x); x
    }
    fn temp(&mut self) -> String { self.tmp += 1; format!(" t{}", self.tmp) }
    fn resolve(&mut self, s: &str) -> (u32, u32) {
        let id = self.name(s); let n = self.fs.len();
        for d in 0..n { if let Some(&x) = self.fs[n - 1 - d].names.get(&id) { return (d as u32, x); } }
        let top = &mut self.fs[0]; let x = top.nslots; top.nslots += 1; top.names.insert(id, x); ((n - 1) as u32, x)
    }
    fn load(&mut self, s: &str) { let (d, x) = self.resolve(s); if d == 0 { self.e(Op::Load, x) } else { self.e(Op::LoadUp, d << 16 | x) } }
    fn store(&mut self, s: &str, keep: bool) {
        let (d, x) = self.resolve(s);
        match (d, keep) { (0, false) => self.e(Op::Store, x), (0, true) => self.e(Op::Tee, x), (_, false) => self.e(Op::StoreUp, d << 16 | x), _ => self.e(Op::TeeUp, d << 16 | x) }
    }
    fn hoist<'v>(&mut self, v: &'v Value, fd: &mut Vec<&'v Value>) {
        match v {
            Value::Object(m) => {
                let t = ty(v);
                if is_fn(t) {
                    if t == "FunctionDeclaration" { if let Some(n) = m.get("id").and_then(|i| i.get("name")).and_then(|n| n.as_str()) { self.declare(n); fd.push(v); } }
                    return;
                }
                if t == "ClassDeclaration" { if let Some(n) = m.get("id").and_then(|i| i.get("name")).and_then(|n| n.as_str()) { self.declare(n); } }
                if t == "VariableDeclarator" { let mut ns = Vec::new(); pat_names(&m["id"], &mut ns); for n in ns { self.declare(n); } }
                if t == "CatchClause" && !m["param"].is_null() { let mut ns = Vec::new(); pat_names(&m["param"], &mut ns); for n in ns { self.declare(n); } }
                for x in m.values() { self.hoist(x, fd); }
            }
            Value::Array(xs) => for x in xs { self.hoist(x, fd); },
            _ => {}
        }
    }
    // значение на стеке раскладывается по образцу и снимается
    fn bind(&mut self, p: &Value) {
        match ty(p) {
            "Identifier" => self.store(p["name"].as_str().unwrap(), false),
            "ObjectPattern" => {
                for x in p["properties"].as_array().unwrap() {
                    if ty(x) == "RestElement" { self.e(Op::Dup, 0); self.unsup("RestElement"); self.bind(&x["argument"]); continue; }
                    self.e(Op::Dup, 0);
                    if tru(&x["computed"]) { self.expr(&x["key"]); self.e(Op::GetElem, 0); }
                    else { let k = match ty(&x["key"]) { "Identifier" => x["key"]["name"].as_str().unwrap().to_string(), _ => match &x["key"]["value"] { Value::String(s) => s.clone(), v => v.to_string() } }; let k = self.name(&k); self.e(Op::GetProp, k); }
                    self.bind(&x["value"]);
                }
                self.e(Op::Pop, 0);
            }
            "ArrayPattern" => {
                for (i, x) in p["elements"].as_array().unwrap().iter().enumerate() {
                    if x.is_null() { continue; }
                    self.e(Op::Dup, 0);
                    if ty(x) == "RestElement" { self.e(Op::Int, i as u32); self.unsup("ArrayRest"); self.bind(&x["argument"]); continue; }
                    self.e(Op::Int, i as u32); self.e(Op::GetElem, 0); self.bind(x);
                }
                self.e(Op::Pop, 0);
            }
            "AssignmentPattern" => { let l = self.label(); self.e(Op::DefJ, l); self.expr(&p["right"]); self.place(l); self.bind(&p["left"]); }
            "MemberExpression" => { self.unsup("MemberTarget"); self.e(Op::Pop, 0); }
            _ => { self.bad(p, false); self.e(Op::Pop, 0); }
        }
    }
    fn func(&mut self, node: &Value, program: bool) -> u32 {
        self.fs.push(FnC { names: FxHashMap::default(), nslots: 0, nparams: 0, code: Vec::new(), labels: Vec::new(), loops: Vec::new(), pending: Vec::new() });
        let body = if program { node } else { &node["body"] };
        let mut pats = Vec::new();
        if !program {
            for (i, p) in node["params"].as_array().unwrap().iter().enumerate() {
                if ty(p) == "Identifier" { self.declare(p["name"].as_str().unwrap()); }
                else { self.declare(&format!(" p{}", i)); pats.push((i, p)); }
            }
            let np = self.f().nslots; self.f().nparams = np;
            for (_, p) in &pats { let mut ns = Vec::new(); pat_names(p, &mut ns); for n in ns { self.declare(n); } }
        }
        if tru(&node["async"]) { self.unsup("async"); self.e(Op::Pop, 0); }
        if tru(&node["generator"]) { self.unsup("generator"); self.e(Op::Pop, 0); }
        for (i, p) in pats {
            if ty(p) == "RestElement" { self.unsup("rest-param"); self.bind(&p["argument"]); continue; }
            self.load(&format!(" p{}", i)); self.bind(p);
        }
        let mut fd = Vec::new();
        let exprbody = tru(&node["expression"]);
        if !exprbody { self.hoist(body, &mut fd); }
        for d in fd { let fid = self.func(d, false); self.e(Op::Closure, fid); let n = d["id"]["name"].as_str().unwrap(); self.store(n, false); }
        if exprbody { self.expr(body); self.e(Op::Ret, 0); }
        else { for s in body["body"].as_array().unwrap() { self.stmt(s); } }
        self.e(Op::RetU, 0);
        let f = self.fs.pop().unwrap();
        if program { self.last_top = f.names.iter().map(|(&k, &v)| (k, v)).collect(); }
        self.fns.push(FnOut { nslots: f.nslots, nparams: f.nparams, code: f.code, labels: f.labels.into_iter().map(|l| l.unwrap()).collect() });
        (self.fns.len() - 1) as u32
    }
    fn class(&mut self, c: &Value) {
        for m in c["body"]["body"].as_array().unwrap() {
            if ty(m) == "MethodDefinition" && is_fn(ty(&m["value"])) { let fid = self.func(&m["value"], false); self.e(Op::Closure, fid); self.e(Op::Pop, 0); }
            else if ty(m) == "PropertyDefinition" && !m["value"].is_null() { self.expr(&m["value"]); self.e(Op::Pop, 0); }
        }
        if !c["superClass"].is_null() { self.expr(&c["superClass"]); self.e(Op::Pop, 0); }
        self.unsup("class");
    }
    fn loop_push(&mut self, lx: u32, lc: u32) { let f = self.f(); let name = f.pending.pop(); f.loops.push((name, lx, lc)); }
    fn stmt(&mut self, s: &Value) {
        match ty(s) {
            "ExpressionStatement" => self.expr_drop(&s["expression"]),
            "VariableDeclaration" => for d in s["declarations"].as_array().unwrap() {
                if !d["init"].is_null() { self.expr(&d["init"]); self.bind(&d["id"]); }
                else if s["kind"] != "var" && ty(&d["id"]) == "Identifier" { self.e(Op::Undef, 0); self.bind(&d["id"]); }
            },
            "BlockStatement" => for x in s["body"].as_array().unwrap() { self.stmt(x); },
            "IfStatement" => {
                let (le, lx) = (self.label(), self.label());
                self.expr(&s["test"]); self.e(Op::JF, le); self.stmt(&s["consequent"]);
                if s["alternate"].is_null() { self.place(le); }
                else { self.e(Op::Jmp, lx); self.place(le); self.stmt(&s["alternate"]); }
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
                if ty(s) == "ForOfStatement" && tru(&s["await"]) { self.unsup("for-await"); }
                self.e(if ty(s) == "ForInStatement" { Op::IterKeys } else { Op::IterVals }, 0); self.store(&tmp, false);
                self.place(lt); self.load(&tmp); self.e(Op::IterNext, lx);
                let l = &s["left"];
                if ty(l) == "VariableDeclaration" { self.bind(&l["declarations"][0]["id"]) } else { self.bind(l) }
                self.loop_push(lx, lt); self.stmt(&s["body"]); self.f().loops.pop();
                self.e(Op::Jmp, lt); self.place(lx);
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
                for (c, &l) in cases.iter().zip(&ls) { self.place(l); for x in c["consequent"].as_array().unwrap() { self.stmt(x); } }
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
                let h = &s["handler"]; let fin = &s["finalizer"];
                if !h.is_null() { self.e(Op::TryPush, lc); } else { self.place(lc); }
                self.stmt(&s["block"]);
                if !h.is_null() { self.e(Op::TryPop, 0); }
                if !fin.is_null() { self.stmt(fin); }
                if !h.is_null() {
                    self.e(Op::Jmp, lx); self.place(lc);
                    if h["param"].is_null() { self.e(Op::Pop, 0) } else { self.bind(&h["param"]) }
                    self.stmt(&h["body"]);
                    if !fin.is_null() { self.stmt(fin); }
                }
                self.place(lx);
            }
            "ThrowStatement" => { self.expr(&s["argument"]); self.e(Op::Throw, 0); }
            "ReturnStatement" => if s["argument"].is_null() { self.e(Op::RetU, 0) } else { self.expr(&s["argument"]); self.e(Op::Ret, 0) },
            "BreakStatement" | "ContinueStatement" => {
                let brk = ty(s) == "BreakStatement"; let lab = s["label"]["name"].as_str().map(|x| x.to_string());
                let t = self.f().loops.iter().rev().find(|(n, _, lc)| match &lab { Some(l) => n.as_deref() == Some(l.as_str()), None => brk || *lc != NOC })
                    .map(|&(_, lx, lc)| if brk { lx } else { lc });
                match t { Some(t) if t != NOC => self.e(Op::Jmp, t), _ => self.bad(s, false) }
            }
            "ClassDeclaration" => { self.class(s); let n = s["id"]["name"].as_str().unwrap_or(" ").to_string(); self.store(&n, false); }
            "FunctionDeclaration" | "EmptyStatement" | "DebuggerStatement" => {}
            _ => self.bad(s, false),
        }
    }
    fn expr_drop(&mut self, e: &Value) {
        match ty(e) {
            "AssignmentExpression" if ty(&e["left"]) == "Identifier" && e["operator"] == "=" => {
                self.expr(&e["right"]); self.store(e["left"]["name"].as_str().unwrap(), false);
            }
            "UpdateExpression" if ty(&e["argument"]) == "Identifier" => {
                let n = e["argument"]["name"].as_str().unwrap();
                self.load(n); self.e(if e["operator"] == "++" { Op::Inc } else { Op::Dec }, 0); self.store(n, false);
            }
            _ => { self.expr(e); self.e(Op::Pop, 0); }
        }
    }
    fn member_obj_key(&mut self, m: &Value) -> Option<u32> {
        self.expr(&m["object"]);
        if tru(&m["optional"]) { let l = *self.chain.last().unwrap(); self.e(Op::OptJ, l); }
        if tru(&m["computed"]) { self.expr(&m["property"]); None }
        else if ty(&m["property"]) == "PrivateIdentifier" { self.unsup("#private"); self.e(Op::Pop, 0); Some(self.name("#")) }
        else { Some(self.name(m["property"]["name"].as_str().unwrap_or("?"))) }
    }
    fn args(&mut self, args: &[Value]) {
        for a in args { if ty(a) == "SpreadElement" { self.expr(&a["argument"]); self.unsup("spread"); } else { self.expr(a) } }
    }
    fn expr(&mut self, e: &Value) {
        match ty(e) {
            "Identifier" => { let n = e["name"].as_str().unwrap(); if n == "undefined" { self.e(Op::Undef, 0) } else { self.load(n) } }
            "Literal" => {
                if e.get("regex").map_or(false, |r| !r.is_null()) { self.regexes.push(e["raw"].as_str().unwrap_or("").to_string()); let k = self.konst(K::S(e["raw"].as_str().unwrap_or("").to_string())); self.e(Op::Regex, k); return; }
                if e.get("bigint").map_or(false, |r| !r.is_null()) { self.e(Op::Undef, 0); self.unsup("bigint"); return; }
                match &e["value"] {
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
            "ThisExpression" => self.e(Op::This, 0),
            "TemplateLiteral" => {
                let qs = e["quasis"].as_array().unwrap(); let xs = e["expressions"].as_array().unwrap();
                let cooked = |q: &Value| q["value"]["cooked"].as_str().unwrap_or("").replace('\u{F8FF}', "\\u");
                let k = self.konst(K::S(cooked(&qs[0]))); self.e(Op::Const, k);
                for (i, x) in xs.iter().enumerate() {
                    self.expr(x); self.e(Op::Bin, 0);
                    let s = cooked(&qs[i + 1]); if !s.is_empty() { let k = self.konst(K::S(s)); self.e(Op::Const, k); self.e(Op::Bin, 0); }
                }
            }
            "TaggedTemplateExpression" => { self.expr(&e["tag"]); self.expr(&e["quasi"]); self.e(Op::Pop, 0); self.unsup("tagged-template"); }
            "BinaryExpression" => match opi(e["operator"].as_str().unwrap()) {
                Some(op) => { self.expr(&e["left"]); self.expr(&e["right"]); self.e(Op::Bin, op) }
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
                if matches!(op, "&&=" | "||=" | "??=") {
                    if ty(t) != "Identifier" { self.expr(&e["right"]); self.unsup("logical-assign-member"); return; }
                    let n = t["name"].as_str().unwrap(); let l = self.label();
                    self.load(n); self.e(match op { "&&=" => Op::JFK, "||=" => Op::JTK, _ => Op::JNK }, l);
                    self.expr(&e["right"]); self.store(n, true); self.place(l); return;
                }
                let bin = if op == "=" { None } else { match opi(&op[..op.len() - 1]) { Some(b) if b < 19 || b == 41 => Some(b), _ => return self.bad(e, true) } };
                match ty(t) {
                    "Identifier" => {
                        let n = t["name"].as_str().unwrap();
                        if let Some(b) = bin { self.load(n); self.expr(&e["right"]); self.e(Op::Bin, b); } else { self.expr(&e["right"]); }
                        self.store(n, true);
                    }
                    "MemberExpression" => match self.member_obj_key(t) {
                        Some(k) => {
                            if let Some(b) = bin { self.e(Op::Dup, 0); self.e(Op::GetProp, k); self.expr(&e["right"]); self.e(Op::Bin, b); } else { self.expr(&e["right"]); }
                            self.e(Op::SetProp, k);
                        }
                        None => {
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
                match ty(t) {
                    "Identifier" => {
                        let n = t["name"].as_str().unwrap();
                        self.load(n);
                        if post == 1 { self.e(Op::ToNum, 0); self.e(Op::Dup, 0); }
                        self.e(if inc == 1 { Op::Inc } else { Op::Dec }, 0); self.store(n, post == 0);
                    }
                    "MemberExpression" => match self.member_obj_key(t) {
                        Some(k) => self.e(Op::UpdProp, k << 2 | inc << 1 | post),
                        None => self.e(Op::UpdElem, inc << 1 | post),
                    },
                    _ => self.bad(e, true),
                }
            }
            "UnaryExpression" => match e["operator"].as_str().unwrap() {
                "delete" => {
                    let a = &e["argument"];
                    if ty(a) == "MemberExpression" { match self.member_obj_key(a) { Some(k) => self.e(Op::DelProp, k), None => self.e(Op::DelElem, 0) } }
                    else { self.expr(a); self.e(Op::Pop, 0); self.e(Op::True, 0); }
                }
                o => { self.expr(&e["argument"]); self.e(Op::Un, opi(o).unwrap()) }
            },
            "ChainExpression" => { let l = self.label(); self.chain.push(l); self.expr(&e["expression"]); self.chain.pop(); self.place(l); }
            "MemberExpression" => match self.member_obj_key(e) {
                Some(k) => self.e(Op::GetProp, k), None => self.e(Op::GetElem, 0),
            },
            "CallExpression" | "NewExpression" => {
                let args = e["arguments"].as_array().unwrap();
                let c = &e["callee"];
                if ty(c) == "Super" { self.args(args); self.unsup("super-call"); return; }
                let method = ty(e) == "CallExpression" && ty(c) == "MemberExpression";
                if method {
                    match self.member_obj_key(c) { Some(k) => self.e(Op::MethodGet, k), None => self.e(Op::MethodGetE, 0) }
                } else { self.expr(c); }
                if tru(&e["optional"]) { let l = *self.chain.last().unwrap(); self.e(Op::OptJ, l); }
                self.args(args);
                self.e(if ty(e) == "NewExpression" { Op::New } else if method { Op::CallM } else { Op::Call }, args.len() as u32);
            }
            "FunctionExpression" | "ArrowFunctionExpression" => { let fid = self.func(e, false); self.e(Op::Closure, fid) }
            "ClassExpression" => self.class(e),
            "AwaitExpression" => { self.expr(&e["argument"]); self.unsup("await"); }
            "YieldExpression" => { if e["argument"].is_null() { self.e(Op::Undef, 0) } else { self.expr(&e["argument"]) } self.unsup("yield"); }
            "ArrayExpression" => {
                let xs = e["elements"].as_array().unwrap();
                for x in xs { if x.is_null() { self.e(Op::Undef, 0) } else if ty(x) == "SpreadElement" { self.expr(&x["argument"]); self.unsup("spread") } else { self.expr(x) } }
                self.e(Op::MkArr, xs.len() as u32);
            }
            "ObjectExpression" => {
                self.e(Op::NewObj, 0);
                for p in e["properties"].as_array().unwrap() {
                    if ty(p) == "SpreadElement" { self.expr(&p["argument"]); self.unsup("object-spread"); self.e(Op::Pop, 0); continue; }
                    let k = &p["key"];
                    if tru(&p["computed"]) { self.expr(k); self.expr(&p["value"]); if p["kind"] != "init" { self.unsup("accessor"); } self.e(Op::InitElem, 0); continue; }
                    let key = match ty(k) {
                        "Identifier" => k["name"].as_str().unwrap().to_string(),
                        "Literal" => match &k["value"] { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), _ => "?".into() },
                        _ => "?".into(),
                    };
                    let kid = self.name(&key); self.expr(&p["value"]);
                    if p["kind"] != "init" { self.unsup("accessor"); }
                    self.e(Op::InitProp, kid);
                }
            }
            "MetaProperty" | "Super" | "ImportExpression" | "PrivateInExpression" => { self.e(Op::Undef, 0); self.unsup(ty(e).to_string().as_str()); }
            _ => self.bad(e, true),
        }
    }
}

// ---------- сжатие ----------
// mark[i] != 0: на символе i начинается функция или метка; пары через такую границу не склеиваются
fn repair(seq: &mut Vec<u32>, mark: &mut Vec<u32>, nterm: u32) -> Vec<(u32, u32)> {
    let mut rules: Vec<(u32, u32)> = Vec::new();
    for _round in 0..200 {
        let mut cnt: FxHashMap<u64, u32> = FxHashMap::default();
        for i in 0..seq.len().saturating_sub(1) {
            if mark[i + 1] == u32::MAX { *cnt.entry(((seq[i] as u64) << 32) | seq[i + 1] as u64).or_insert(0) += 1; }
        }
        let mut best: Vec<(u64, u32)> = cnt.into_iter().filter(|&(_, c)| c >= 4).collect();
        if best.is_empty() { break; }
        best.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        best.truncate(50_000);
        let mut chosen: FxHashMap<u64, u32> = FxHashMap::default();
        for (k, _) in &best { let id = nterm + rules.len() as u32; rules.push(((k >> 32) as u32, *k as u32)); chosen.insert(*k, id); }
        let (mut ns, mut nm) = (Vec::with_capacity(seq.len()), Vec::with_capacity(seq.len()));
        let mut i = 0;
        while i < seq.len() {
            if i + 1 < seq.len() && mark[i + 1] == u32::MAX {
                if let Some(&id) = chosen.get(&(((seq[i] as u64) << 32) | seq[i + 1] as u64)) { ns.push(id); nm.push(mark[i]); i += 2; continue; }
            }
            ns.push(seq[i]); nm.push(mark[i]); i += 1;
        }
        *seq = ns; *mark = nm;
    }
    rules
}

struct Code { seq: Vec<u32>, rules: Vec<(u32, u32)>, base: u32 }
struct Cur { pos: u32, sp: usize, st: [u32; 64] }
impl Code {
    #[inline(always)]
    fn next(&self, c: &mut Cur) -> u32 {
        let mut s = if c.sp > 0 { c.sp -= 1; c.st[c.sp] } else { let s = self.seq[c.pos as usize]; c.pos += 1; s };
        while s >= self.base {
            let (a, b) = self.rules[(s - self.base) as usize];
            c.st[c.sp] = b; c.sp += 1; s = a;
        }
        s
    }
}

// ---------- значения ----------
#[derive(Clone)]
enum V { U, N, B(bool), F(f64), S(Rc<str>), A(Rc<RefCell<Vec<V>>>), O(Rc<RefCell<Vec<(u32, V)>>>), C(Rc<Clo>), Nat(Nat), It(Rc<RefCell<(Vec<V>, usize)>>), Re(Rc<ReObj>) }
#[derive(Clone, Copy, PartialEq)]
enum Nat { Log, Floor, Sqrt, Abs, Max, Min, ArrayCtor, Push, Pop, CharCodeAt, Join,
    ReTest, ReExec, Match, MatchAll, Replace, ReplaceAll, Split, Search, RegExpCtor,
    IndexOf, Slice, Substring, ToLower, ToUpper, Trim, CharAt, StartsWith, EndsWith, Includes, StringCtor }
// выражение: исходник хранится всегда, разобранный вид строится при первом использовании и общий у всех копий одного литерала
type ReCell = Rc<std::cell::OnceCell<Result<jsre::Regex, String>>>;
struct ReObj { pat: Rc<str>, flags: Rc<str>, comp: ReCell, last: std::cell::Cell<usize> }
struct Clo { fid: u32, env: Rc<Frame> }
struct Frame { s: UnsafeCell<Vec<V>>, up: Option<Rc<Frame>>, this: V }

#[inline(always)] fn heap(v: &V) -> bool { matches!(v, V::S(_) | V::A(_) | V::O(_) | V::C(_) | V::It(_) | V::Re(_)) }
#[inline(always)] fn drop_v(v: V) { if heap(&v) { drop(v) } else { std::mem::forget(v) } }
#[inline(always)] fn set_v(x: &mut V, r: V) { if heap(x) { *x = r } else { unsafe { std::ptr::write(x, r) } } }
fn truthy(v: &V) -> bool { match v { V::U | V::N => false, V::B(b) => *b, V::F(f) => *f != 0.0 && !f.is_nan(), V::S(s) => !s.is_empty(), _ => true } }
fn num_str(f: f64) -> String {
    if f.is_nan() { "NaN".into() } else if f.is_infinite() { if f > 0.0 { "Infinity".into() } else { "-Infinity".into() } }
    else if f == f.trunc() && f.abs() < 1e21 { format!("{}", f as i64) } else { format!("{}", f) }
}
fn push_s(out: &mut String, v: &V) {
    use std::fmt::Write;
    match v {
        V::S(s) => out.push_str(s),
        V::F(f) if *f == f.trunc() && f.abs() < 1e15 => { let _ = write!(out, "{}", *f as i64); }
        _ => out.push_str(&to_s(v)),
    }
}
fn to_s(v: &V) -> Rc<str> {
    match v {
        V::S(s) => s.clone(), V::F(f) => num_str(*f).into(), V::U => "undefined".into(), V::N => "null".into(),
        V::B(b) => (if *b { "true" } else { "false" }).into(),
        V::A(a) => a.borrow().iter().map(|x| match x { V::U | V::N => "".to_string(), x => to_s(x).to_string() }).collect::<Vec<_>>().join(",").into(),
        V::O(_) => "[object Object]".into(), V::Re(r) => format!("/{}/{}", r.pat, r.flags).into(), _ => "function".into(),
    }
}
fn to_n(v: &V) -> f64 {
    match v { V::F(f) => *f, V::B(b) => if *b { 1.0 } else { 0.0 }, V::N => 0.0, V::S(s) => { let t = s.trim(); if t.is_empty() { 0.0 } else { t.parse().unwrap_or(f64::NAN) } }, _ => f64::NAN }
}
fn i32_(v: &V) -> i32 { let f = to_n(v); if !f.is_finite() { 0 } else { (f.trunc() as i64 as u64 & 0xffff_ffff) as u32 as i32 } }
fn seq_eq(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::U, V::U) | (V::N, V::N) => true, (V::B(x), V::B(y)) => x == y, (V::F(x), V::F(y)) => x == y,
        (V::S(x), V::S(y)) => x == y, (V::A(x), V::A(y)) => Rc::ptr_eq(x, y), (V::O(x), V::O(y)) => Rc::ptr_eq(x, y),
        (V::C(x), V::C(y)) => Rc::ptr_eq(x, y), (V::Re(x), V::Re(y)) => Rc::ptr_eq(x, y), (V::Nat(x), V::Nat(y)) => x == y, _ => false,
    }
}
#[inline(always)]
fn binop(op: u32, a: &V, b: &V) -> V {
    if let (V::F(x), V::F(y)) = (a, b) {
        let (x, y) = (*x, *y);
        match op {
            0 => return V::F(x + y), 1 => return V::F(x - y), 2 => return V::F(x * y), 3 => return V::F(x / y),
            4 if x >= 0.0 && y > 0.0 && x < 9.0e15 && y < 9.0e15 && x == x.trunc() && y == y.trunc() => return V::F(((x as i64) % (y as i64)) as f64),
            5 => return V::B(x < y), 6 => return V::B(x > y), 7 => return V::B(x <= y), 8 => return V::B(x >= y),
            9 | 11 => return V::B(x == y), 10 | 12 => return V::B(x != y),
            _ => {}
        }
    }
    binop_slow(op, a, b)
}
fn binop_slow(op: u32, a: &V, b: &V) -> V {
    match op {
        0 => match (a, b) { (V::S(_), _) | (_, V::S(_)) => { let mut s = String::with_capacity(32); push_s(&mut s, a); push_s(&mut s, b); V::S(s.into()) }, _ => V::F(to_n(a) + to_n(b)) },
        1 => V::F(to_n(a) - to_n(b)), 2 => V::F(to_n(a) * to_n(b)), 3 => V::F(to_n(a) / to_n(b)), 4 => V::F(to_n(a) % to_n(b)),
        41 => V::F(to_n(a).powf(to_n(b))),
        5..=8 => {
            let r = if let (V::S(x), V::S(y)) = (a, b) { let o = x.cmp(y); match op { 5 => o.is_lt(), 6 => o.is_gt(), 7 => o.is_le(), _ => o.is_ge() } }
                else { let (x, y) = (to_n(a), to_n(b)); match op { 5 => x < y, 6 => x > y, 7 => x <= y, _ => x >= y } };
            V::B(r)
        }
        9 => V::B(seq_eq(a, b) || (matches!(a, V::U | V::N) && matches!(b, V::U | V::N)) || (matches!((a, b), (V::F(_), V::S(_)) | (V::S(_), V::F(_))) && to_n(a) == to_n(b))),
        10 => V::B(!truthy(&binop_slow(9, a, b))), 11 => V::B(seq_eq(a, b)), 12 => V::B(!seq_eq(a, b)),
        13 => V::F((i32_(a) & i32_(b)) as f64), 14 => V::F((i32_(a) | i32_(b)) as f64), 15 => V::F((i32_(a) ^ i32_(b)) as f64),
        16 => V::F(i32_(a).wrapping_shl(i32_(b) as u32 & 31) as f64), 17 => V::F((i32_(a) >> (i32_(b) as u32 & 31)) as f64),
        18 => V::F(((i32_(a) as u32) >> (i32_(b) as u32 & 31)) as f64),
        _ => panic!("оператор {} не поддержан", OPS[op as usize]),
    }
}

struct FnRt { start: u32, nslots: u32, nparams: u32, labels: Vec<u32>, leaf: bool }

struct VM<'a> {
    code: &'a Code, ins: &'a [Ins], fns: &'a [FnRt], consts: Vec<V>,
    keys: Vec<Rc<str>>, key_id: FxHashMap<Rc<str>, u32>, k_length: u32,
    st: Vec<V>, out: String, steps: u64, exc: Option<V>, pool: Vec<Vec<V>>, re_lit: Vec<Option<ReCell>>,
}

impl<'a> VM<'a> {
    fn key(&mut self, s: Rc<str>) -> u32 {
        if let Some(&i) = self.key_id.get(&s) { return i; }
        let i = self.keys.len() as u32; self.keys.push(s.clone()); self.key_id.insert(s, i); i
    }
    fn elem_key(&mut self, k: &V) -> Result<usize, u32> {
        match k { V::F(f) if *f >= 0.0 && *f == f.trunc() && *f < 4.0e9 => Ok(*f as usize), v => { let s = to_s(v); Err(self.key(s)) } }
    }
    fn get_prop(&mut self, o: &V, k: u32) -> V {
        match o {
            V::O(m) => m.borrow().iter().find(|(x, _)| *x == k).map_or(V::U, |(_, v)| v.clone()),
            V::A(a) if k == self.k_length => V::F(a.borrow().len() as f64),
            V::S(s) if k == self.k_length => V::F(s.encode_utf16().count() as f64),
            V::A(_) => match &*self.keys[k as usize] { "push" => V::Nat(Nat::Push), "pop" => V::Nat(Nat::Pop), "join" => V::Nat(Nat::Join), "slice" => V::Nat(Nat::Slice), "indexOf" => V::Nat(Nat::IndexOf), "includes" => V::Nat(Nat::Includes), _ => V::U },
            V::S(_) => V::Nat(match &*self.keys[k as usize] {
                "charCodeAt" => Nat::CharCodeAt, "match" => Nat::Match, "matchAll" => Nat::MatchAll, "replace" => Nat::Replace, "replaceAll" => Nat::ReplaceAll,
                "split" => Nat::Split, "search" => Nat::Search, "indexOf" => Nat::IndexOf, "slice" => Nat::Slice, "substring" => Nat::Substring,
                "toLowerCase" => Nat::ToLower, "toUpperCase" => Nat::ToUpper, "trim" => Nat::Trim, "charAt" => Nat::CharAt,
                "startsWith" => Nat::StartsWith, "endsWith" => Nat::EndsWith, "includes" => Nat::Includes, _ => return V::U }),
            V::Re(r) => match &*self.keys[k as usize] {
                "test" => V::Nat(Nat::ReTest), "exec" => V::Nat(Nat::ReExec), "lastIndex" => V::F(r.last.get() as f64),
                "source" => V::S(r.pat.clone()), "flags" => V::S(r.flags.clone()), "global" => V::B(r.flags.contains('g')),
                "ignoreCase" => V::B(r.flags.contains('i')), "multiline" => V::B(r.flags.contains('m')), "sticky" => V::B(r.flags.contains('y')), "unicode" => V::B(r.flags.contains('u')),
                _ => V::U },
            V::U | V::N => panic!("чтение свойства {} у undefined/null", self.keys[k as usize]),
            _ => V::U,
        }
    }
    fn set_prop(&mut self, o: &V, k: u32, v: V) {
        match o {
            V::O(m) => { let mut m = m.borrow_mut(); if let Some(x) = m.iter_mut().find(|(x, _)| *x == k) { x.1 = v; } else { m.push((k, v)); } }
            V::A(a) if k == self.k_length => { a.borrow_mut().resize(to_n(&v) as usize, V::U); }
            V::Re(r) if &*self.keys[k as usize] == "lastIndex" => r.last.set(to_n(&v).max(0.0) as usize),
            _ => panic!("запись свойства в такое значение не поддержана"),
        }
    }
    fn get_elem(&mut self, o: &V, k: &V) -> V {
        match (o, self.elem_key(k)) {
            (V::A(a), Ok(i)) => a.borrow().get(i).cloned().unwrap_or(V::U),
            (V::S(s), Ok(i)) => s.encode_utf16().nth(i).map_or(V::U, |u| V::S(String::from_utf16_lossy(&[u]).into())),
            (_, Ok(i)) => { let k = self.key(i.to_string().into()); self.get_prop(o, k) }
            (_, Err(k)) => self.get_prop(o, k),
        }
    }
    #[inline(always)]
    fn get_elem_fast(&mut self, o: &V, k: &V) -> V {
        match (o, k) {
            (V::A(arr), V::F(x)) if *x >= 0.0 && *x == x.trunc() && *x < 4.0e9 => arr.borrow().get(*x as usize).cloned().unwrap_or(V::U),
            _ => self.get_elem(o, k),
        }
    }
    #[inline(always)]
    fn set_elem_fast(&mut self, o: &V, k: &V, v: V) {
        match (o, k) {
            (V::A(arr), V::F(x)) if *x >= 0.0 && *x == x.trunc() && *x < 4.0e9 => {
                let i = *x as usize; let mut arr = arr.borrow_mut();
                if i < arr.len() { set_v(&mut arr[i], v) } else { arr.resize(i + 1, V::U); arr[i] = v; }
            }
            _ => self.set_elem(o, k, v),
        }
    }
    fn set_elem(&mut self, o: &V, k: &V, v: V) {
        match (o, self.elem_key(k)) {
            (V::A(a), Ok(i)) => { let mut a = a.borrow_mut(); if i >= a.len() { a.resize(i + 1, V::U); } a[i] = v; }
            (_, Ok(i)) => { let k = self.key(i.to_string().into()); self.set_prop(o, k, v) }
            (_, Err(k)) => self.set_prop(o, k, v),
        }
    }
    fn native(&mut self, n: Nat, this: V, args: &[V]) -> V {
        let a0 = || args.first().map_or(f64::NAN, to_n);
        if matches!(n, Nat::ReTest | Nat::ReExec | Nat::Match | Nat::MatchAll | Nat::Replace | Nat::ReplaceAll | Nat::Split | Nat::Search | Nat::RegExpCtor) { return self.re_native(n, this, args); }
        if matches!(n, Nat::IndexOf | Nat::Slice | Nat::Substring | Nat::ToLower | Nat::ToUpper | Nat::Trim | Nat::CharAt | Nat::StartsWith | Nat::EndsWith | Nat::Includes) { return str_native(n, this, args); }
        match n {
            Nat::Log => { let s: Vec<String> = args.iter().map(|a| to_s(a).to_string()).collect(); self.out.push_str(&s.join(" ")); self.out.push('\n'); V::U }
            Nat::Floor => V::F(a0().floor()), Nat::Sqrt => V::F(a0().sqrt()), Nat::Abs => V::F(a0().abs()),
            Nat::Max => V::F(args.iter().map(to_n).fold(f64::NEG_INFINITY, f64::max)),
            Nat::Min => V::F(args.iter().map(to_n).fold(f64::INFINITY, f64::min)),
            Nat::ArrayCtor => V::A(Rc::new(RefCell::new(vec![V::U; args.first().map_or(0.0, to_n) as usize]))),
            Nat::Push => match this { V::A(a) => { let mut a = a.borrow_mut(); a.extend_from_slice(args); V::F(a.len() as f64) } _ => panic!("push") },
            Nat::Pop => match this { V::A(a) => a.borrow_mut().pop().unwrap_or(V::U), _ => panic!("pop") },
            Nat::Join => match this { V::A(a) => { let sep = args.first().map_or(",".into(), to_s); V::S(a.borrow().iter().map(|x| match x { V::U | V::N => "".to_string(), x => to_s(x).to_string() }).collect::<Vec<_>>().join(&sep).into()) } _ => panic!("join") },
            Nat::CharCodeAt => match this { V::S(s) => { let i = args.first().map_or(0.0, to_n) as usize; s.encode_utf16().nth(i).map_or(V::F(f64::NAN), |u| V::F(u as f64)) } _ => panic!("charCodeAt") },
            Nat::StringCtor => V::S(args.first().map_or("".into(), to_s)),
            _ => unreachable!(),
        }
    }
    fn invoke(&mut self, f: V, this: V, n: usize) -> V {
        let base = self.st.len() - n;
        match f {
            V::C(clo) => {
                let fr = &self.fns[clo.fid as usize];
                let np = fr.nparams as usize; let ns = fr.nslots as usize;
                if self.st.len() + ns + 65536 > self.st.capacity() { panic!("переполнение стека вызовов"); }
                if fr.leaf {
                    // функция без вложенных функций: её ячейки живут прямо на общем стеке, без выделения памяти
                    if n > np { self.st.truncate(base + np) }
                    self.st.resize(base + ns, V::U);
                    let slots = unsafe { self.st.as_mut_ptr().add(base) };
                    let r = self.run(clo.fid, slots, Some(&clo.env), &this, None);
                    self.st.truncate(base);
                    return r;
                }
                let mut s: Vec<V> = self.pool.pop().unwrap_or_default();
                if n <= np { s.extend(self.st.drain(base..)); } else { s.extend(self.st.drain(base..).take(np)); self.st.truncate(base); }
                s.resize(ns, V::U);
                let frame = Rc::new(Frame { s: UnsafeCell::new(s), up: Some(clo.env.clone()), this });
                let slots = unsafe { (*frame.s.get()).as_mut_ptr() };
                let r = self.run(clo.fid, slots, frame.up.as_ref(), &frame.this, Some(&frame));
                if self.st.len() > base { self.st.truncate(base) }
                if let Ok(x) = Rc::try_unwrap(frame) { let mut v = x.s.into_inner(); v.clear(); if self.pool.len() < 256 { self.pool.push(v) } }
                r
            }
            V::Nat(nat) => { let args: Vec<V> = self.st.drain(base..).collect(); self.native(nat, this, &args) }
            _ => panic!("вызов не функции"),
        }
    }
    #[inline(always)]
    fn up(env: Option<&Rc<Frame>>, a: u32) -> (*mut V, ) {
        let mut p = unsafe { env.unwrap_unchecked() }; for _ in 1..(a >> 16) { p = p.up.as_ref().unwrap(); }
        (unsafe { (*p.s.get()).as_mut_ptr().add((a & 0xffff) as usize) },)
    }

    fn run(&mut self, fid: u32, slots: *mut V, env: Option<&Rc<Frame>>, this: &V, me: Option<&Rc<Frame>>) -> V {
        let code = self.code; let ins = self.ins; let f = &self.fns[fid as usize];
        let mut c = Cur { pos: f.start, sp: 0, st: [0; 64] };
        let mut handlers: Vec<(u32, usize)> = Vec::new();
        if self.st.len() + 65536 > self.st.capacity() { panic!("переполнение стека вызовов"); }
        // вершина стека держится в регистре; длина в self.st сверяется перед вызовами
        let mut top: *mut V = unsafe { self.st.as_mut_ptr().add(self.st.len()) };
        macro_rules! sync { () => { unsafe { self.st.set_len(top.offset_from(self.st.as_ptr()) as usize) } } }
        macro_rules! reload { () => { top = unsafe { self.st.as_mut_ptr().add(self.st.len()) } } }
        macro_rules! push { ($v:expr) => {{ let v = $v; unsafe { top.write(v); top = top.add(1); } }} }
        macro_rules! pop { () => { unsafe { top = top.sub(1); top.read() } } }
        macro_rules! last { () => { unsafe { &mut *top.sub(1) } } }
        macro_rules! throw { ($v:expr) => {{ let v = $v; match handlers.pop() {
            Some((l, sl)) => { sync!(); self.st.truncate(sl); reload!(); push!(v); c.pos = f.labels[l as usize]; c.sp = 0; continue; }
            None => { sync!(); self.exc = Some(v); return V::U; } } }} }
        macro_rules! check { () => { if self.exc.is_some() { let v = self.exc.take().unwrap(); throw!(v) } } }
        macro_rules! jump { ($l:expr) => {{ c.pos = unsafe { *f.labels.get_unchecked($l as usize) }; c.sp = 0; }} }
        loop {
            let t = code.next(&mut c);
            let Ins { op, a, b } = unsafe { *ins.get_unchecked(t as usize) };
            match op {
                Op::Int => push!(V::F(a as f64)),
                Op::Load => { let v = unsafe { (*slots.add(a as usize)).clone() }; push!(v) }
                Op::Store => { let v = pop!(); unsafe { set_v(&mut *slots.add(a as usize), v) } }
                Op::Tee => { let v = last!().clone(); unsafe { set_v(&mut *slots.add(a as usize), v) } }
                Op::LoadUp => { let (p,) = Self::up(env, a); let v = unsafe { (*p).clone() }; push!(v) }
                Op::StoreUp => { let v = pop!(); let (p,) = Self::up(env, a); unsafe { set_v(&mut *p, v) } }
                Op::TeeUp => { let v = last!().clone(); let (p,) = Self::up(env, a); unsafe { set_v(&mut *p, v) } }
                Op::LL => { let (x, y) = unsafe { ((*slots.add((a >> 16) as usize)).clone(), (*slots.add((a & 0xffff) as usize)).clone()) }; push!(x); push!(y) }
                Op::LBin => { let x = last!(); let r = binop(a & 0xff, x, unsafe { &*slots.add((a >> 8) as usize) }); set_v(x, r) }
                Op::IBin => { let x = last!(); let r = binop(a & 0xff, x, &V::F((a >> 8) as f64)); set_v(x, r) }
                Op::BinJF => { let b = pop!(); let x = pop!(); let r = binop(a & 0xff, &x, &b); let t = truthy(&r); drop_v(r); drop_v(x); drop_v(b); if !t { jump!(a >> 8) } }
                Op::IncL => { let x = unsafe { &mut *slots.add(a as usize) }; let r = V::F(to_n(x) + 1.0); set_v(x, r) }
                Op::DecL => { let x = unsafe { &mut *slots.add(a as usize) }; let r = V::F(to_n(x) - 1.0); set_v(x, r) }
                Op::LBinJF => { let x = pop!(); let r = binop(b & 0xff, &x, unsafe { &*slots.add((b >> 8) as usize) }); let t = truthy(&r); drop_v(r); drop_v(x); if !t { jump!(a) } }
                Op::IBinJF => { let x = pop!(); let r = binop(b & 0xff, &x, &V::F((b >> 8) as f64)); let t = truthy(&r); drop_v(r); drop_v(x); if !t { jump!(a) } }
                Op::SetElemP => { let v = pop!(); let k = pop!(); let o = pop!(); self.set_elem_fast(&o, &k, v); drop_v(k) }
                Op::LLSetElemP => { let v = pop!(); let (o, k) = unsafe { (&*slots.add(a as usize), &*slots.add(b as usize)) }; let o = o.clone(); self.set_elem_fast(&o, k, v) }
                Op::SetPropP => { let v = pop!(); let o = pop!(); self.set_prop(&o, a, v) }
                Op::LLGetElem => { let (o, k) = unsafe { (&*slots.add(a as usize), &*slots.add(b as usize)) }; let v = self.get_elem_fast(o, k); push!(v) }
                Op::LGetProp => { let o = unsafe { &*slots.add(a as usize) }; let v = self.get_prop(o, b); push!(v) }
                Op::Bin => { let b = pop!(); let x = last!(); let r = binop(a, x, &b); set_v(x, r); drop_v(b) }
                Op::Un => {
                    let x = pop!();
                    push!(match a {
                        35 => V::B(!truthy(&x)), 1 => V::F(-to_n(&x)), 0 => V::F(to_n(&x)), 37 => V::F(!i32_(&x) as f64), 38 => V::U,
                        36 => V::S(match x { V::U => "undefined", V::B(_) => "boolean", V::F(_) => "number", V::S(_) => "string", V::C(_) | V::Nat(_) => "function", _ => "object" }.into()),
                        _ => panic!("унарный {} не поддержан", OPS[a as usize]),
                    })
                }
                Op::ToNum => { let x = last!(); if !matches!(x, V::F(_)) { *x = V::F(to_n(x)); } }
                Op::Inc => { let x = last!(); let r = V::F(to_n(x) + 1.0); set_v(x, r) }
                Op::Dec => { let x = last!(); let r = V::F(to_n(x) - 1.0); set_v(x, r) }
                Op::Undef => push!(V::U), Op::Null => push!(V::N),
                Op::True => push!(V::B(true)), Op::False => push!(V::B(false)),
                Op::Const => push!(self.consts[a as usize].clone()),
                Op::Jmp => jump!(a),
                Op::JF => { let v = pop!(); let t = truthy(&v); drop_v(v); if !t { jump!(a) } }
                Op::JT => { let v = pop!(); let t = truthy(&v); drop_v(v); if t { jump!(a) } }
                Op::JFK => { if !truthy(last!()) { jump!(a) } else { drop_v(pop!()) } }
                Op::JTK => { if truthy(last!()) { jump!(a) } else { drop_v(pop!()) } }
                Op::JNK => { if !matches!(last!(), V::U | V::N) { jump!(a) } else { drop_v(pop!()) } }
                Op::GetProp => { let o = pop!(); let v = self.get_prop(&o, a); push!(v) }
                Op::SetProp => { let v = pop!(); let o = pop!(); self.set_prop(&o, a, v.clone()); push!(v) }
                Op::GetElem => {
                    let k = pop!(); let o = pop!();
                    let v = self.get_elem_fast(&o, &k);
                    drop_v(k); push!(v)
                }
                Op::SetElem => {
                    let v = pop!(); let k = pop!(); let o = pop!();
                    self.set_elem_fast(&o, &k, v.clone());
                    drop_v(k); push!(v)
                }
                Op::UpdProp => {
                    let o = pop!(); let old = to_n(&self.get_prop(&o, a >> 2)); let new = old + if a & 2 != 0 { 1.0 } else { -1.0 };
                    self.set_prop(&o, a >> 2, V::F(new)); push!(V::F(if a & 1 != 0 { old } else { new }))
                }
                Op::UpdElem => {
                    let k = pop!(); let o = pop!(); let old = to_n(&self.get_elem(&o, &k)); let new = old + if a & 2 != 0 { 1.0 } else { -1.0 };
                    self.set_elem(&o, &k, V::F(new)); push!(V::F(if a & 1 != 0 { old } else { new }))
                }
                Op::Dup => { let v = last!().clone(); push!(v) }
                Op::Dup2 => { let (x, y) = unsafe { ((*top.sub(2)).clone(), (*top.sub(1)).clone()) }; push!(x); push!(y) }
                Op::Pop => { drop_v(pop!()) }
                Op::MethodGet => { let o = last!().clone(); let v = self.get_prop(&o, a); push!(v) }
                Op::MethodGetE => { let k = pop!(); let o = last!().clone(); let v = self.get_elem(&o, &k); push!(v) }
                Op::Call => {
                    let n = a as usize; let fp = unsafe { top.sub(n + 1) }; let fv = unsafe { std::ptr::replace(fp, V::U) };
                    sync!(); let r = self.invoke(fv, V::U, n); top = fp; check!(); push!(r)
                }
                Op::CallM => {
                    let n = a as usize; let fp = unsafe { top.sub(n + 1) };
                    let fv = unsafe { std::ptr::replace(fp, V::U) }; let this = unsafe { std::ptr::replace(fp.sub(1), V::U) };
                    sync!(); let r = self.invoke(fv, this, n); top = unsafe { fp.sub(1) }; check!(); push!(r)
                }
                Op::New => {
                    let n = a as usize; let fp = unsafe { top.sub(n + 1) }; let fv = unsafe { std::ptr::replace(fp, V::U) };
                    let this = V::O(Rc::new(RefCell::new(Vec::new())));
                    sync!(); let r = self.invoke(fv, this.clone(), n); top = fp; check!();
                    push!(if matches!(r, V::O(_) | V::A(_) | V::C(_) | V::Re(_)) { r } else { this })
                }
                Op::Ret => { let v = pop!(); sync!(); return v }
                Op::RetU => { sync!(); return V::U }
                Op::Closure => push!(V::C(Rc::new(Clo { fid: a, env: unsafe { me.unwrap_unchecked() }.clone() }))),
                Op::MkArr => { sync!(); let n = self.st.len() - a as usize; let xs: Vec<V> = self.st.drain(n..).collect(); reload!(); push!(V::A(Rc::new(RefCell::new(xs)))) }
                Op::Regex => {
                    let cell = self.re_lit[a as usize].get_or_insert_with(|| Rc::new(std::cell::OnceCell::new())).clone();
                    let V::S(raw) = &self.consts[a as usize] else { unreachable!() };
                    let li = raw.rfind('/').unwrap();
                    push!(V::Re(Rc::new(ReObj { pat: raw[1..li].into(), flags: raw[li + 1..].into(), comp: cell, last: std::cell::Cell::new(0) })))
                }
                Op::NewObj => push!(V::O(Rc::new(RefCell::new(Vec::with_capacity(4))))),
                Op::InitProp => { let v = pop!(); let o = last!().clone(); self.set_prop(&o, a, v) }
                Op::InitElem => { let v = pop!(); let k = pop!(); let o = last!().clone(); self.set_elem(&o, &k, v) }
                Op::This => push!(this.clone()),
                Op::Unsup => panic!("не поддержано: {}", self.keys[a as usize]),
                Op::OptJ => { if matches!(last!(), V::U | V::N) { *last!() = V::U; jump!(a) } }
                Op::DefJ => { if !matches!(last!(), V::U) { jump!(a) } else { drop_v(pop!()) } }
                Op::IterKeys | Op::IterVals => {
                    let o = pop!();
                    let xs: Vec<V> = match (&o, op) {
                        (V::O(m), Op::IterKeys) => m.borrow().iter().map(|(k, _)| V::S(self.keys[*k as usize].clone())).collect(),
                        (V::A(a), Op::IterKeys) => (0..a.borrow().len()).map(|i| V::S(i.to_string().into())).collect(),
                        (V::A(a), Op::IterVals) => a.borrow().clone(),
                        (V::S(s), Op::IterVals) => s.chars().map(|ch| V::S(ch.to_string().into())).collect(),
                        (V::U | V::N, Op::IterKeys) => Vec::new(),
                        _ => panic!("перебор такого значения не поддержан"),
                    };
                    push!(V::It(Rc::new(RefCell::new((xs, 0)))))
                }
                Op::IterNext => {
                    let it = pop!();
                    let V::It(it) = it else { unreachable!() };
                    let mut itb = it.borrow_mut();
                    if itb.1 < itb.0.len() { let v = itb.0[itb.1].clone(); itb.1 += 1; push!(v) } else { drop(itb); jump!(a) }
                }
                Op::TryPush => { sync!(); handlers.push((a, self.st.len())) }
                Op::TryPop => { handlers.pop(); }
                Op::Throw => { let v = pop!(); throw!(v) }
                Op::DelProp => { let o = pop!(); if let V::O(m) = &o { m.borrow_mut().retain(|(k, _)| *k != a); } push!(V::B(true)) }
                Op::DelElem => {
                    let k = pop!(); let o = pop!();
                    match (&o, self.elem_key(&k)) {
                        (V::A(x), Ok(i)) => { if let Some(e) = x.borrow_mut().get_mut(i) { *e = V::U; } }
                        (V::O(m), r) => { let kid = match r { Ok(i) => self.key(i.to_string().into()), Err(k) => k }; m.borrow_mut().retain(|(k, _)| *k != kid); }
                        _ => {}
                    }
                    push!(V::B(true))
                }
            }
        }
    }
}

// ---------- строки и регулярные выражения ----------
fn u16s(v: &V) -> Vec<u16> { match v { V::S(s) => s.encode_utf16().collect(), v => to_s(v).encode_utf16().collect() } }
fn mkstr(u: &[u16]) -> V { V::S(String::from_utf16_lossy(u).into()) }
fn arr(xs: Vec<V>) -> V { V::A(Rc::new(RefCell::new(xs))) }
fn find16(h: &[u16], n: &[u16], from: usize) -> Option<usize> {
    if n.is_empty() { return if from <= h.len() { Some(from) } else { None }; }
    if n.len() > h.len() { return None; }
    (from..=h.len() - n.len()).find(|&i| &h[i..i + n.len()] == n)
}
// индекс JS: отрицательный считается от конца
fn rel(x: Option<&V>, len: usize, def: usize) -> usize {
    match x { None | Some(V::U) => def, Some(v) => { let f = to_n(v); let f = if f.is_nan() { 0.0 } else { f.trunc() };
        if f < 0.0 { (len as f64 + f).max(0.0) as usize } else { (f as usize).min(len) } } }
}
fn str_native(n: Nat, this: V, args: &[V]) -> V {
    let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
    if let V::A(xs) = &this {
        let xs = xs.borrow();
        return match n {
            Nat::Slice => { let (b, e) = (rel(args.first(), xs.len(), 0), rel(args.get(1), xs.len(), xs.len())); arr(if b < e { xs[b..e].to_vec() } else { vec![] }) }
            Nat::IndexOf => V::F(xs.iter().position(|x| seq_eq(x, &a(0))).map_or(-1.0, |i| i as f64)),
            Nat::Includes => V::B(xs.iter().any(|x| seq_eq(x, &a(0)) || (matches!((x, a(0)), (V::F(p), V::F(q)) if p.is_nan() && q.is_nan())))),
            _ => panic!("метод массива не поддержан"),
        };
    }
    let s = u16s(&this);
    match n {
        Nat::IndexOf => { let from = rel(args.get(1), s.len(), 0); V::F(find16(&s, &u16s(&a(0)), from).map_or(-1.0, |i| i as f64)) }
        Nat::Includes => V::B(find16(&s, &u16s(&a(0)), rel(args.get(1), s.len(), 0)).is_some()),
        Nat::Slice => { let (b, e) = (rel(args.first(), s.len(), 0), rel(args.get(1), s.len(), s.len())); if b < e { mkstr(&s[b..e]) } else { V::S("".into()) } }
        Nat::Substring => {
            let c = |x: Option<&V>, d: usize| match x { None | Some(V::U) => d, Some(v) => { let f = to_n(v); if f.is_nan() || f < 0.0 { 0 } else { (f as usize).min(s.len()) } } };
            let (x, y) = (c(args.first(), 0), c(args.get(1), s.len())); mkstr(&s[x.min(y)..x.max(y)])
        }
        Nat::ToLower => match &this { V::S(t) => V::S(t.to_lowercase().into()), _ => V::U },
        Nat::ToUpper => match &this { V::S(t) => V::S(t.to_uppercase().into()), _ => V::U },
        Nat::Trim => match &this { V::S(t) => V::S(t.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}').into()), _ => V::U },
        Nat::CharAt => { let i = args.first().map_or(0.0, to_n); if i >= 0.0 && (i as usize) < s.len() { mkstr(&s[i as usize..i as usize + 1]) } else { V::S("".into()) } }
        Nat::StartsWith => { let p = u16s(&a(0)); let at = rel(args.get(1), s.len(), 0); V::B(s[at..].starts_with(&p)) }
        Nat::EndsWith => { let p = u16s(&a(0)); let e = rel(args.get(1), s.len(), s.len()); V::B(s[..e].ends_with(&p)) }
        _ => unreachable!(),
    }
}
type Caps = Vec<Option<(usize, usize)>>;
// строка для поиска: ASCII ищется прямо по байтам (индексы те же, что в UTF-16), остальное — в UTF-16
enum Txt { A(Rc<str>), W(Vec<u16>) }
impl Txt {
    fn of(v: &V) -> Txt { let s = match v { V::S(s) => s.clone(), v => to_s(v) }; if s.is_ascii() { Txt::A(s) } else { Txt::W(s.encode_utf16().collect()) } }
    fn len(&self) -> usize { match self { Txt::A(s) => s.len(), Txt::W(w) => w.len() } }
    fn unit(&self, i: usize) -> u16 { match self { Txt::A(s) => s.as_bytes()[i] as u16, Txt::W(w) => w[i] } }
    fn sub(&self, a: usize, b: usize) -> V {
        match self { Txt::A(s) => if a == 0 && b == s.len() { V::S(s.clone()) } else { V::S(s[a..b].into()) }, Txt::W(w) => mkstr(&w[a..b]) }
    }
    fn push(&self, a: usize, b: usize, out: &mut String) { if a < b { match self { Txt::A(s) => out.push_str(&s[a..b]), Txt::W(w) => out.push_str(&String::from_utf16_lossy(&w[a..b])) } } }
    fn exec(&self, re: &jsre::Regex, at: usize) -> Option<Caps> { match self { Txt::A(s) => re.exec(s.as_bytes(), at), Txt::W(w) => re.exec(&w[..], at) } }
    fn find(&self, n: &Txt, from: usize) -> Option<usize> {
        match (self, n) {
            (Txt::A(h), Txt::A(n)) => { if from > h.len() { return None; } if n.is_empty() { return Some(from); } h[from..].find(&**n).map(|i| i + from) }
            _ => { let h: Vec<u16> = (0..self.len()).map(|i| self.unit(i)).collect(); let n: Vec<u16> = (0..n.len()).map(|i| n.unit(i)).collect(); find16(&h, &n, from) }
        }
    }
    fn whole(&self) -> V { self.sub(0, self.len()) }
}
impl<'a> VM<'a> {
    fn compiled<'r>(&mut self, r: &'r ReObj) -> Option<&'r jsre::Regex> {
        match r.comp.get_or_init(|| jsre::Regex::new(&r.pat, &r.flags)) {
            Ok(x) => Some(x),
            Err(e) => { self.exc = Some(V::S(format!("SyntaxError: Invalid regular expression: /{}/: {}", r.pat, e).into())); None }
        }
    }
    fn new_re(&mut self, pat: Rc<str>, flags: Rc<str>) -> Rc<ReObj> { Rc::new(ReObj { pat, flags, comp: Rc::new(std::cell::OnceCell::new()), last: std::cell::Cell::new(0) }) }
    // exec с учётом lastIndex (для g и y)
    fn re_exec(&mut self, r: &ReObj, s: &Txt) -> Option<Caps> {
        let re = self.compiled(r)?;
        let gy = re.global || re.sticky;
        let st = if gy { r.last.get() } else { 0 };
        if st > s.len() { r.last.set(0); return None; }
        let m = s.exec(re, st);
        if gy { r.last.set(m.as_ref().map_or(0, |m| m[0].unwrap().1)); }
        m
    }
    fn match_val(&mut self, s: &Txt, m: &Caps) -> V { arr(m.iter().map(|x| x.map_or(V::U, |(a, b)| s.sub(a, b))).collect()) }
    // все совпадения (для g): пустое совпадение сдвигает поиск на один знак
    fn all_matches(&mut self, r: &ReObj, s: &Txt) -> Option<Vec<Caps>> {
        let re = self.compiled(r)?; let mut out = Vec::new(); let mut at = 0;
        while at <= s.len() {
            let Some(m) = s.exec(re, at) else { break };
            let (a, b) = m[0].unwrap();
            at = if a == b { b + if re.unicode && b + 1 < s.len() && (0xd800..0xdc00).contains(&s.unit(b)) { 2 } else { 1 } } else { b };
            out.push(m);
            if re.sticky && at != b { break; }
        }
        r.last.set(0);
        Some(out)
    }
    fn to_re(&mut self, v: &V) -> Rc<ReObj> {
        match v { V::Re(r) => r.clone(), V::U => self.new_re("(?:)".into(), "".into()), v => { let p = to_s(v); self.new_re(p, "".into()) } }
    }
    // подстановка в строку замены: $$ $& $` $' $1..$99 $<имя>
    fn expand(&self, rep: &Txt, s: &Txt, m: &Caps, names: &[(String, usize)], out: &mut String) {
        let (ms, me) = m[0].unwrap(); let d = |c: u16| (c as u32).wrapping_sub(48) < 10;
        let (mut i, mut lit) = (0, 0);
        while i < rep.len() {
            if rep.unit(i) != 36 || i + 1 >= rep.len() { i += 1; continue; }
            let n = rep.unit(i + 1);
            let piece: Option<(Option<(usize, usize)>, usize)> = match n {
                36 => { rep.push(lit, i + 1, out); i += 2; lit = i; continue; }
                38 => Some((Some((ms, me)), 2)),
                96 => Some((Some((0, ms)), 2)),
                39 => Some((Some((me, s.len())), 2)),
                60 if !names.is_empty() => (i + 2..rep.len()).find(|&p| rep.unit(p) == 62).map(|p| {
                    let nm: String = String::from_utf16_lossy(&(i + 2..p).map(|t| rep.unit(t)).collect::<Vec<_>>());
                    (names.iter().find(|x| x.0 == nm).and_then(|&(_, g)| m[g]), p + 1 - i)
                }),
                _ if d(n) => {
                    let one = (n - 48) as usize;
                    let two = if i + 2 < rep.len() && d(rep.unit(i + 2)) { Some(one * 10 + (rep.unit(i + 2) - 48) as usize) } else { None };
                    let (g, len) = match two { Some(t) if t >= 1 && t < m.len() => (t, 3), _ => (one, 2) };
                    if g >= 1 && g < m.len() { Some((m[g], len)) } else { None }
                }
                _ => None,
            };
            match piece {
                Some((r, len)) => { rep.push(lit, i, out); if let Some((a, b)) = r { s.push(a, b, out); } i += len; lit = i; }
                None => i += 1,
            }
        }
        rep.push(lit, rep.len(), out);
    }
    fn call_fn(&mut self, f: &V, args: Vec<V>) -> Option<V> {
        let n = args.len(); self.st.extend(args);
        let r = self.invoke(f.clone(), V::U, n);
        if self.exc.is_some() { None } else { Some(r) }
    }
    fn replace_with(&mut self, s: &Txt, ms: Vec<Caps>, rep: &V, names: &[(String, usize)]) -> V {
        if ms.is_empty() { return s.whole(); }
        let mut out = String::with_capacity(s.len()); let mut last = 0;
        let rs = if matches!(rep, V::C(_) | V::Nat(_)) { None } else { Some(Txt::of(rep)) };
        for m in &ms {
            let (a, b) = m[0].unwrap();
            s.push(last, a, &mut out);
            match &rs {
                Some(r) => self.expand(r, s, m, names, &mut out),
                None => {
                    let mut xs: Vec<V> = m.iter().map(|x| x.map_or(V::U, |(a, b)| s.sub(a, b))).collect();
                    xs.push(V::F(a as f64)); xs.push(s.whole());
                    if !names.is_empty() {
                        let o: Vec<(u32, V)> = names.iter().map(|(nm, g)| (self.key(nm.as_str().into()), m[*g].map_or(V::U, |(a, b)| s.sub(a, b)))).collect();
                        xs.push(V::O(Rc::new(RefCell::new(o))));
                    }
                    let Some(r) = self.call_fn(rep, xs) else { return V::U };
                    push_s(&mut out, &r);
                }
            }
            last = b;
        }
        s.push(last, s.len(), &mut out);
        V::S(out.into())
    }
    fn re_native(&mut self, n: Nat, this: V, args: &[V]) -> V {
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        match n {
            Nat::RegExpCtor => {
                let (p, f) = match (a(0), a(1)) { (V::Re(r), V::U) => (r.pat.clone(), r.flags.clone()), (V::Re(r), f) => (r.pat.clone(), to_s(&f)), (V::U, f) => ("(?:)".into(), if matches!(f, V::U) { "".into() } else { to_s(&f) }), (p, V::U) => (to_s(&p), "".into()), (p, f) => (to_s(&p), to_s(&f)) };
                let r = self.new_re(p, f); if self.compiled(&r).is_none() { return V::U; } V::Re(r)
            }
            Nat::ReTest | Nat::ReExec => {
                let V::Re(r) = &this else { panic!("test/exec не у выражения") };
                let s = Txt::of(&a(0));
                match self.re_exec(r, &s) { Some(m) => if n == Nat::ReTest { V::B(true) } else { self.match_val(&s, &m) }, None => if n == Nat::ReTest { V::B(false) } else { V::N } }
            }
            Nat::Match | Nat::MatchAll | Nat::Search => {
                let s = Txt::of(&this); let r = self.to_re(&a(0));
                let Some(re) = self.compiled(&r) else { return V::U }; let (g, sticky) = (re.global, re.sticky);
                if n == Nat::Search { let m = if sticky { None } else { s.exec(self.compiled(&r).unwrap(), 0) }; return V::F(m.map_or(-1.0, |m| m[0].unwrap().0 as f64)); }
                if n == Nat::MatchAll {
                    if !g { self.exc = Some(V::S("TypeError: matchAll requires a global RegExp".into())); return V::U; }
                    let Some(ms) = self.all_matches(&r, &s) else { return V::U };
                    return arr(ms.iter().map(|m| self.match_val(&s, m)).collect());
                }
                if !g { r.last.set(0); return match self.re_exec(&r, &s) { Some(m) => self.match_val(&s, &m), None => V::N }; }
                let Some(ms) = self.all_matches(&r, &s) else { return V::U };
                if ms.is_empty() { V::N } else { arr(ms.iter().map(|m| { let (x, y) = m[0].unwrap(); s.sub(x, y) }).collect()) }
            }
            Nat::Replace | Nat::ReplaceAll => {
                let s = Txt::of(&this);
                match a(0) {
                    V::Re(r) => {
                        let Some(re) = self.compiled(&r) else { return V::U }; let g = re.global; let names = re.names.clone();
                        if n == Nat::ReplaceAll && !g { self.exc = Some(V::S("TypeError: replaceAll must be called with a global RegExp".into())); return V::U; }
                        let ms = if g { let Some(ms) = self.all_matches(&r, &s) else { return V::U }; ms } else { self.re_exec(&r, &s).into_iter().collect() };
                        self.replace_with(&s, ms, &a(1), &names)
                    }
                    p => {
                        let p = Txt::of(&p); let mut ms = Vec::new(); let mut at = 0;
                        while let Some(i) = s.find(&p, at) { ms.push(vec![Some((i, i + p.len()))]); if n == Nat::Replace { break; } at = i + p.len().max(1); if at > s.len() { break; } }
                        self.replace_with(&s, ms, &a(1), &[])
                    }
                }
            }
            Nat::Split => {
                let s = Txt::of(&this);
                let lim = match a(1) { V::U => u32::MAX as usize, v => (to_n(&v) as i64 as u64 & 0xffff_ffff) as usize };
                let mut out: Vec<V> = Vec::new();
                if lim == 0 { return arr(out); }
                match a(0) {
                    V::U => out.push(s.whole()),
                    V::Re(r) => {
                        let Some(re) = self.compiled(&r) else { return V::U };
                        if s.len() == 0 { if s.exec(re, 0).is_none() { out.push(s.whole()); } return arr(out); }
                        let (mut p, mut q) = (0usize, 0usize);
                        while q < s.len() {
                            let Some(m) = s.exec(re, q) else { break };
                            let (ms, e) = m[0].unwrap();
                            if ms >= s.len() { break; }
                            if e == p { q = ms + 1; continue; }
                            out.push(s.sub(p, ms)); if out.len() == lim { return arr(out); }
                            for g in &m[1..] { out.push(g.map_or(V::U, |(a, b)| s.sub(a, b))); if out.len() == lim { return arr(out); } }
                            p = e; q = if e == ms { e + 1 } else { e };
                        }
                        out.push(s.sub(p, s.len()));
                    }
                    sep => {
                        let sep = Txt::of(&sep);
                        if sep.len() == 0 { for i in 0..s.len() { out.push(s.sub(i, i + 1)); if out.len() == lim { break; } } return arr(out); }
                        let mut at = 0;
                        while let Some(i) = s.find(&sep, at) { out.push(s.sub(at, i)); if out.len() == lim { return arr(out); } at = i + sep.len(); }
                        out.push(s.sub(at, s.len()));
                    }
                }
                out.truncate(lim); arr(out)
            }
            _ => unreachable!(),
        }
    }
}

fn varint(x: u32) -> usize { match x { 0..=127 => 1, 128..=16383 => 2, 16384..=2097151 => 3, _ => 4 } }

fn main() { std::thread::Builder::new().stack_size(1 << 30).spawn(run).unwrap().join().unwrap(); }

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let prog = &args[1];
    let plain = args.iter().any(|a| a == "--plain");
    let with = args.iter().position(|a| a == "--with").map(|i| args[i + 1].clone());
    let reps: usize = args.iter().position(|a| a == "--reps").map_or(1, |i| args[i + 1].parse().unwrap());

    let mut cp = Comp::default();
    let v = parse_tree(&std::fs::read_to_string(prog).unwrap()).expect("программа не разобралась");
    let pfid = cp.func(&v, true);
    assert!(cp.bad.is_empty() && cp.unsup.is_empty(), "в программе есть неподдержанное: {:?} {:?}", cp.bad, cp.unsup);
    let top_names: Vec<(String, u32)> = cp.last_top.iter().map(|&(k, x)| (cp.strs[k as usize].clone(), x)).collect();
    let nprog_fns = cp.fns.len();
    let (mut src_bytes, mut yt_nodes, mut yt_files) = (0usize, 0usize, 0usize);
    if let Some(dir) = &with {
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path())
            .filter(|p| p.extension().map_or(false, |x| x == "js")).collect();
        files.sort();
        for f in files {
            let src = std::fs::read_to_string(&f).unwrap();
            if let Some(v) = parse_tree(&src) { src_bytes += src.len(); yt_nodes += count_nodes(&v); yt_files += 1; cp.func(&v, true); }
        }
    }

    if let Some(i) = args.iter().position(|a| a == "--regex-dump") { std::fs::write(&args[i + 1], cp.regexes.join("\n")).unwrap(); }
    // раскладка: все функции подряд; метки начала функций и переходов
    let nofuse = args.iter().any(|x| x == "--nofuse");
    if !nofuse { for f in cp.fns.iter_mut() { fuse(f); fuse(f); fuse(f); } }
    if args.iter().any(|x| x == "--dump") { for (i, f) in cp.fns.iter().enumerate() { eprintln!("fn {}: {:?}", i, f.code.iter().map(|x| format!("{:?} {}", x.op, x.a)).collect::<Vec<_>>()); } }
    let mut tid: FxHashMap<Ins, u32> = FxHashMap::default(); let mut ins: Vec<Ins> = Vec::new();
    let (mut seq, mut mark) = (Vec::new(), Vec::new());
    let mut starts = Vec::new();
    for f in &cp.fns {
        let s0 = seq.len(); starts.push(s0);
        for (i, x) in f.code.iter().enumerate() {
            let t = *tid.entry(*x).or_insert_with(|| { ins.push(*x); (ins.len() - 1) as u32 });
            seq.push(t); mark.push(if i == 0 || f.labels.contains(&(i as u32)) { (s0 + i) as u32 } else { u32::MAX });
        }
    }
    let n_ins = seq.len(); let n_prog_ins: usize = cp.fns[..nprog_fns].iter().map(|f| f.code.len()).sum();
    let plain_bytes: usize = seq.iter().map(|&t| varint(t)).sum();
    let nterm = ins.len() as u32;
    let rules = if plain { Vec::new() } else { repair(&mut seq, &mut mark, nterm) };
    // где каждая отмеченная позиция оказалась в сжатом потоке
    let mut pos_of: FxHashMap<u32, u32> = FxHashMap::default();
    for (p, &m) in mark.iter().enumerate() { if m != u32::MAX { pos_of.insert(m, p as u32); } }
    let fns: Vec<FnRt> = cp.fns.iter().zip(&starts).map(|(f, &s0)| FnRt {
        start: pos_of[&(s0 as u32)], nslots: f.nslots, nparams: f.nparams, leaf: !f.code.iter().any(|x| x.op == Op::Closure),
        labels: f.labels.iter().map(|&l| pos_of[&((s0 + l as usize) as u32)]).collect(),
    }).collect();
    let comp_bytes: usize = seq.iter().map(|&t| varint(t)).sum::<usize>() + rules.iter().map(|&(a, b)| varint(a) + varint(b)).sum::<usize>();
    let code = Code { seq, rules, base: nterm };
    let mut depth = 0usize;
    { let mut d = vec![0usize; code.rules.len()]; for (i, &(a, b)) in code.rules.iter().enumerate() {
        let g = |s: u32, d: &Vec<usize>| if s < code.base { 0 } else { d[(s - code.base) as usize] };
        d[i] = 1 + g(a, &d).max(g(b, &d)); depth = depth.max(d[i]); } }
    assert!(depth < 60, "правила слишком глубокие для курсора");

    let consts: Vec<V> = cp.consts.iter().map(|k| match k { K::F(f) => V::F(*f), K::S(s) => V::S(s.as_str().into()) }).collect();
    let keys: Vec<Rc<str>> = cp.strs.iter().map(|s| Rc::from(s.as_str())).collect();
    let key_id: FxHashMap<Rc<str>, u32> = keys.iter().enumerate().map(|(i, k)| (k.clone(), i as u32)).collect();
    let k_length = cp.str_id.get("length").copied().unwrap_or(u32::MAX - 1);
    let re_lit = vec![None; consts.len()];
    let mut vm = VM { code: &code, ins: &ins, fns: &fns, consts, keys, key_id, k_length, st: Vec::with_capacity(1 << 21), out: String::new(), steps: 0, exc: None, pool: Vec::new(), re_lit };
    let _ = vm.steps;

    let mk_obj = |vm: &mut VM, xs: &[(&str, Nat)]| { let v: Vec<(u32, V)> = xs.iter().map(|(k, n)| (vm.key((*k).into()), V::Nat(*n))).collect(); V::O(Rc::new(RefCell::new(v))) };
    let console = mk_obj(&mut vm, &[("log", Nat::Log)]);
    let math = mk_obj(&mut vm, &[("floor", Nat::Floor), ("sqrt", Nat::Sqrt), ("abs", Nat::Abs), ("max", Nat::Max), ("min", Nat::Min)]);
    let nslots = fns[pfid as usize].nslots as usize;
    let mut best = f64::MAX;
    for _ in 0..reps {
        vm.out.clear();
        let mut s = vec![V::U; nslots];
        for (name, slot) in &top_names {
            s[*slot as usize] = match name.as_str() { "console" => console.clone(), "Math" => math.clone(), "Array" => V::Nat(Nat::ArrayCtor), "RegExp" => V::Nat(Nat::RegExpCtor), "String" => V::Nat(Nat::StringCtor), _ => V::U };
        }
        let frame = Rc::new(Frame { s: UnsafeCell::new(s), up: None, this: V::U });
        let t0 = Instant::now();
        let sl = unsafe { (*frame.s.get()).as_mut_ptr() }; vm.run(pfid, sl, None, &V::U, Some(&frame));
        if let Some(e) = vm.exc.take() { panic!("необработанное исключение: {}", to_s(&e)); }
        best = best.min(t0.elapsed().as_secs_f64() * 1000.0);
    }
    print!("{}", vm.out);
    eprintln!("ms {:.1}  ({}; команд программы {}, всего команд {}, видов команд {}, правил {}, глубина {}, байт без сжатия {}, сжато {})",
        best, if plain { "без сжатия" } else { "из сжатого" }, n_prog_ins, n_ins, ins.len(), code.rules.len(), depth, plain_bytes, comp_bytes);
    let ins_bytes: usize = ins.iter().map(|i| 1 + varint(i.a) + if i.b != 0 { varint(i.b) } else { 0 }).sum();
    let str_bytes: usize = cp.strs.iter().map(|s| s.len() + 1).sum::<usize>() + cp.consts.iter().map(|k| match k { K::F(_) => 8, K::S(s) => s.len() + 1 }).sum::<usize>();
    eprintln!("размер: поток+правила {:.2} МБ, таблица команд {:.2} МБ, строки и числа {:.2} МБ, итого {:.2} МБ",
        comp_bytes as f64 / 1e6, ins_bytes as f64 / 1e6, str_bytes as f64 / 1e6, (comp_bytes + ins_bytes + str_bytes) as f64 / 1e6);
    if with.is_some() {
        let bad: usize = cp.bad_nodes;
        let mut b: Vec<_> = cp.bad.iter().collect(); b.sort_by(|x, y| y.1.cmp(x.1));
        eprintln!("YouTube: файлов {}, исходник {} байт, узлов {}, не переведено узлов {} ({:.1}%), чаще всего: {:?}",
            yt_files, src_bytes, yt_nodes, bad, 100.0 * bad as f64 / yt_nodes.max(1) as f64, &b[..b.len().min(12)]);
        let mut u: Vec<_> = cp.unsup.iter().collect(); u.sort_by(|x, y| y.1.cmp(x.1));
        eprintln!("переведено, но исполнитель ещё не умеет: {} мест: {:?}", cp.unsup_nodes, &u[..u.len().min(15)]);
    }
}

