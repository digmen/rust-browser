// jsrun: исполнитель, который выполняет JS прямо из сжатых команд (Re-Pair), не разворачивая их.
// Курсор = место в потоке + стек недочитанных правил. Пропуск ветки (if/else, тело цикла) идёт
// целыми правилами за счёт сводки «сколько узлов открывает/закрывает правило».
use oxc::allocator::Allocator;
use oxc::parser::Parser;
use oxc::span::SourceType;
use rustc_hash::FxHashMap;
use serde_json::Value;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Atom { Null, True, False, Arr(u32), Str(u32), Num(u32), Shape(u32) }

#[derive(Default)]
struct Tables {
    atoms: Vec<Atom>, atom_id: FxHashMap<Atom, u32>,
    strs: Vec<String>, str_id: FxHashMap<String, u32>,
    nums: Vec<String>, num_id: FxHashMap<String, u32>,
    shapes: Vec<(Option<String>, Vec<String>)>, shape_id: FxHashMap<(Option<String>, Vec<String>), u32>,
}
impl Tables {
    fn atom(&mut self, a: Atom) -> u32 {
        if let Some(&i) = self.atom_id.get(&a) { return i; }
        let i = self.atoms.len() as u32; self.atoms.push(a.clone()); self.atom_id.insert(a, i); i
    }
    fn s(&mut self, s: &str) -> u32 {
        if let Some(&i) = self.str_id.get(s) { return i; }
        let i = self.strs.len() as u32; self.strs.push(s.to_string()); self.str_id.insert(s.to_string(), i); i
    }
    fn n(&mut self, s: String) -> u32 {
        if let Some(&i) = self.num_id.get(&s) { return i; }
        let i = self.nums.len() as u32; self.nums.push(s.clone()); self.num_id.insert(s, i); i
    }
    fn shape(&mut self, k: (Option<String>, Vec<String>)) -> u32 {
        if let Some(&i) = self.shape_id.get(&k) { return i; }
        let i = self.shapes.len() as u32; self.shapes.push(k.clone()); self.shape_id.insert(k, i); i
    }
}

// Порядок полей = порядок исполнения (наш формат, мы его выбираем). Остальные поля идут после.
fn key_order(ty: &str) -> &'static [&'static str] {
    match ty {
        "Program" | "BlockStatement" => &["body"],
        "ExpressionStatement" | "ParenthesizedExpression" => &["expression"],
        "VariableDeclaration" => &["kind", "declarations"],
        "VariableDeclarator" => &["id", "init"],
        "Identifier" => &["name"],
        "Literal" => &["raw"],
        "BinaryExpression" | "LogicalExpression" => &["left", "operator", "right"],
        "AssignmentExpression" => &["operator", "left", "right"],
        "UpdateExpression" | "UnaryExpression" => &["operator", "prefix", "argument"],
        "ConditionalExpression" | "IfStatement" => &["test", "consequent", "alternate"],
        "ForStatement" => &["init", "test", "update", "body"],
        "WhileStatement" => &["test", "body"],
        "DoWhileStatement" => &["body", "test"],
        "FunctionDeclaration" | "FunctionExpression" | "ArrowFunctionExpression" => &["id", "async", "generator", "expression", "params", "body"],
        "CallExpression" => &["callee", "optional", "arguments"],
        "NewExpression" => &["callee", "arguments"],
        "MemberExpression" => &["object", "computed", "optional", "property"],
        "ReturnStatement" => &["argument"],
        "ArrayExpression" => &["elements"],
        "ObjectExpression" => &["properties"],
        "Property" => &["kind", "computed", "method", "shorthand", "key", "value"],
        "BreakStatement" | "ContinueStatement" => &["label"],
        _ => &[],
    }
}

const FUNCS: [&str; 3] = ["FunctionExpression", "FunctionDeclaration", "ArrowFunctionExpression"];

fn enc(v: &Value, t: &mut Tables, seq: &mut Vec<u32>, brk: &mut Vec<bool>) {
    match v {
        Value::Null => { seq.push(t.atom(Atom::Null)); brk.push(false) }
        Value::Bool(b) => { seq.push(t.atom(if *b { Atom::True } else { Atom::False })); brk.push(false) }
        Value::Number(n) => { let i = t.n(n.to_string()); seq.push(t.atom(Atom::Num(i))); brk.push(false) }
        Value::String(s) => { let i = t.s(s); seq.push(t.atom(Atom::Str(i))); brk.push(false) }
        Value::Array(xs) => {
            seq.push(t.atom(Atom::Arr(xs.len() as u32))); brk.push(false);
            for x in xs { enc(x, t, seq, brk); }
        }
        Value::Object(m) => {
            let ty = m.get("type").and_then(|x| x.as_str()).map(|s| s.to_string());
            let mut keys: Vec<String> = Vec::new();
            if let Some(ty) = &ty { for k in key_order(ty) { if m.contains_key(*k) { keys.push(k.to_string()); } } }
            for k in m.keys() { if !(ty.is_some() && k == "type") && !keys.contains(k) { keys.push(k.clone()); } }
            let is_fn = ty.as_deref().map_or(false, |s| FUNCS.contains(&s));
            let sh = t.shape((ty, keys.clone()));
            seq.push(t.atom(Atom::Shape(sh))); brk.push(is_fn);
            for k in &keys { enc(&m[k], t, seq, brk); }
        }
    }
}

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

fn strip(v: &mut Value) {
    match v {
        Value::Object(m) => {
            m.remove("start"); m.remove("end");
            if m.get("type").and_then(|t| t.as_str()) == Some("Literal") && m.get("raw").map_or(false, |r| r.is_string())
                && m.get("value").map_or(false, |v| v.is_string() || v.is_number()) { m.remove("value"); }
            for x in m.values_mut() { strip(x); }
        }
        Value::Array(xs) => { for x in xs { strip(x); } }
        _ => {}
    }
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
    let mut v = Value::deserialize(&mut de).unwrap();
    strip(&mut v);
    Some(v)
}

fn varint(x: u32) -> usize { match x { 0..=127 => 1, 128..=16383 => 2, 16384..=2097151 => 3, _ => 4 } }

fn repair(seq: &mut Vec<u32>, brk: &mut Vec<bool>, nterm: u32) -> Vec<(u32, u32)> {
    let mut rules: Vec<(u32, u32)> = Vec::new();
    for _round in 0..200 {
        let mut cnt: FxHashMap<u64, u32> = FxHashMap::default();
        for i in 0..seq.len().saturating_sub(1) {
            if !brk[i + 1] { *cnt.entry(((seq[i] as u64) << 32) | seq[i + 1] as u64).or_insert(0) += 1; }
        }
        let mut best: Vec<(u64, u32)> = cnt.into_iter().filter(|&(_, c)| c >= 4).collect();
        if best.is_empty() { break; }
        best.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        best.truncate(50_000);
        let mut chosen: FxHashMap<u64, u32> = FxHashMap::default();
        for (k, _) in &best {
            let id = nterm + rules.len() as u32;
            rules.push(((k >> 32) as u32, *k as u32)); chosen.insert(*k, id);
        }
        let (mut ns, mut nb) = (Vec::with_capacity(seq.len()), Vec::with_capacity(seq.len()));
        let mut i = 0;
        while i < seq.len() {
            if i + 1 < seq.len() && !brk[i + 1] {
                if let Some(&id) = chosen.get(&(((seq[i] as u64) << 32) | seq[i + 1] as u64)) {
                    ns.push(id); nb.push(brk[i]); i += 2; continue;
                }
            }
            ns.push(seq[i]); nb.push(brk[i]); i += 1;
        }
        *seq = ns; *brk = nb;
    }
    rules
}

// ---------- чтение из сжатого ----------
#[derive(Clone)]
struct Cur { pos: u32, stack: Vec<u32> }
impl Cur {
    fn set(&mut self, h: &Cur) { self.pos = h.pos; self.stack.clear(); self.stack.extend_from_slice(&h.stack); }
}

struct Code { seq: Vec<u32>, rules: Vec<(u32, u32)>, base: u32, arity: Vec<i32>, rdelta: Vec<i32>, rmin: Vec<i32> }
impl Code {
    fn new(seq: Vec<u32>, rules: Vec<(u32, u32)>, t: &Tables) -> Code {
        let base = t.atoms.len() as u32;
        let arity: Vec<i32> = t.atoms.iter().map(|a| match a {
            Atom::Arr(n) => *n as i32, Atom::Shape(i) => t.shapes[*i as usize].1.len() as i32, _ => 0 }).collect();
        let (mut rdelta, mut rmin) = (Vec::with_capacity(rules.len()), Vec::with_capacity(rules.len()));
        for &(a, b) in &rules {
            let f = |s: u32, rd: &Vec<i32>, rm: &Vec<i32>| if s < base { let d = arity[s as usize] - 1; (d, d) } else { (rd[(s - base) as usize], rm[(s - base) as usize]) };
            let (da, ma) = f(a, &rdelta, &rmin); let (db, mb) = f(b, &rdelta, &rmin);
            rdelta.push(da + db); rmin.push(ma.min(da + mb));
        }
        Code { seq, rules, base, arity, rdelta, rmin }
    }
    #[inline]
    fn next(&self, c: &mut Cur) -> u32 {
        loop {
            let s = match c.stack.pop() { Some(s) => s, None => { let s = self.seq[c.pos as usize]; c.pos += 1; s } };
            if s >= self.base { let (a, b) = self.rules[(s - self.base) as usize]; c.stack.push(b); c.stack.push(a); } else { return s; }
        }
    }
    // пропустить одно поддерево целиком; правила, внутри которых поддерево не кончается, перешагиваются разом
    fn skip(&self, c: &mut Cur) {
        let mut need: i32 = 1;
        while need > 0 {
            let s = match c.stack.pop() { Some(s) => s, None => { let s = self.seq[c.pos as usize]; c.pos += 1; s } };
            if s < self.base { need += self.arity[s as usize] - 1; }
            else {
                let r = (s - self.base) as usize;
                if need + self.rmin[r] > 0 { need += self.rdelta[r]; }
                else { let (a, b) = self.rules[r]; c.stack.push(b); c.stack.push(a); }
            }
        }
    }
}

// ---------- значения и окружение ----------
#[derive(Clone)]
enum V { U, N, B(bool), F(f64), S(Rc<str>), A(Rc<RefCell<Vec<V>>>), O(Rc<RefCell<FxHashMap<Rc<str>, V>>>), C(Rc<Clo>), Nat(Nat) }
#[derive(Clone, Copy, PartialEq)]
enum Nat { Log, Floor, Sqrt, Abs, Max, Min, ArrayCtor }
struct Clo { h: Cur, env: Rc<Scope> }
struct Scope { vars: RefCell<Vec<(u32, V)>>, parent: Option<Rc<Scope>> }

enum Ctl { Normal, Break, Continue, Ret(V) }

#[derive(Clone, Copy, PartialEq, Debug)]
enum K { Program, ExprStmt, VarDecl, VarDeclr, Ident, Lit, Bin, Logic, Assign, Update, Unary, Cond, If, For, While, DoWhile,
    Block, FnDecl, FnExpr, Arrow, Call, New, Member, Return, Array, Object, Property, Break, Continue, Empty, Paren, Other }
#[derive(Clone, Copy)]
struct SI { k: K, extra: u32 }

fn kind_of(ty: &str) -> K {
    match ty {
        "Program" => K::Program, "ExpressionStatement" => K::ExprStmt, "VariableDeclaration" => K::VarDecl,
        "VariableDeclarator" => K::VarDeclr, "Identifier" => K::Ident, "Literal" => K::Lit, "BinaryExpression" => K::Bin,
        "LogicalExpression" => K::Logic, "AssignmentExpression" => K::Assign, "UpdateExpression" => K::Update,
        "UnaryExpression" => K::Unary, "ConditionalExpression" => K::Cond, "IfStatement" => K::If, "ForStatement" => K::For,
        "WhileStatement" => K::While, "DoWhileStatement" => K::DoWhile, "BlockStatement" => K::Block,
        "FunctionDeclaration" => K::FnDecl, "FunctionExpression" => K::FnExpr, "ArrowFunctionExpression" => K::Arrow,
        "CallExpression" => K::Call, "NewExpression" => K::New, "MemberExpression" => K::Member, "ReturnStatement" => K::Return,
        "ArrayExpression" => K::Array, "ObjectExpression" => K::Object, "Property" => K::Property,
        "BreakStatement" => K::Break, "ContinueStatement" => K::Continue, "EmptyStatement" => K::Empty, "ParenthesizedExpression" => K::Paren, _ => K::Other,
    }
}

// коды операторов
const OPS: [&str; 41] = ["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "===", "!==", "&", "|", "^", "<<", ">>", ">>>",
    "&&", "||", "??", "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "++", "--", "!", "typeof", "~", "void", "in", "instanceof"];

struct Names { length: u32, push: u32, pop: u32, char_code_at: u32 }

struct I<'a> {
    code: &'a Code, atoms: &'a [Atom], strs: &'a [String], info: Vec<SI>, ops: Vec<u8>,
    lit: Vec<Option<V>>, rcs: Vec<Option<Rc<str>>>, nm: Names, out: String, global: Rc<Scope>,
}

fn truthy(v: &V) -> bool {
    match v { V::U | V::N => false, V::B(b) => *b, V::F(f) => *f != 0.0 && !f.is_nan(), V::S(s) => !s.is_empty(), _ => true }
}
fn num_str(f: f64) -> String {
    if f.is_nan() { "NaN".into() } else if f.is_infinite() { if f > 0.0 { "Infinity".into() } else { "-Infinity".into() } }
    else if f == f.trunc() && f.abs() < 1e21 { format!("{}", f as i64) } else { format!("{}", f) }
}
fn to_s(v: &V) -> Rc<str> {
    match v {
        V::S(s) => s.clone(), V::F(f) => num_str(*f).into(), V::U => "undefined".into(), V::N => "null".into(),
        V::B(b) => (if *b { "true" } else { "false" }).into(),
        V::A(a) => a.borrow().iter().map(|x| match x { V::U | V::N => "".to_string(), x => to_s(x).to_string() }).collect::<Vec<_>>().join(",").into(),
        V::O(_) => "[object Object]".into(), _ => "function".into(),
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
        (V::C(x), V::C(y)) => Rc::ptr_eq(x, y), (V::Nat(x), V::Nat(y)) => x == y, _ => false,
    }
}
fn binop(op: u8, a: &V, b: &V) -> V {
    if let (V::F(x), V::F(y)) = (a, b) {
        let (x, y) = (*x, *y);
        match op {
            0 => return V::F(x + y), 1 => return V::F(x - y), 2 => return V::F(x * y),
            4 if x >= 0.0 && y > 0.0 && x < 9.0e15 && y < 9.0e15 && x == x.trunc() && y == y.trunc() => return V::F(((x as i64) % (y as i64)) as f64),
            5 => return V::B(x < y), 6 => return V::B(x > y), 7 => return V::B(x <= y), 8 => return V::B(x >= y),
            11 => return V::B(x == y), 12 => return V::B(x != y),
            _ => {}
        }
    }
    match op {
        0 => match (a, b) { (V::F(x), V::F(y)) => V::F(x + y), (V::S(_), _) | (_, V::S(_)) => { let mut s = to_s(a).to_string(); s.push_str(&to_s(b)); V::S(s.into()) }, _ => V::F(to_n(a) + to_n(b)) },
        1 => V::F(to_n(a) - to_n(b)), 2 => V::F(to_n(a) * to_n(b)), 3 => V::F(to_n(a) / to_n(b)), 4 => V::F(to_n(a) % to_n(b)),
        5..=8 => {
            let r = if let (V::S(x), V::S(y)) = (a, b) { let o = x.cmp(y); match op { 5 => o.is_lt(), 6 => o.is_gt(), 7 => o.is_le(), _ => o.is_ge() } }
                else { let (x, y) = (to_n(a), to_n(b)); match op { 5 => x < y, 6 => x > y, 7 => x <= y, _ => x >= y } };
            V::B(r)
        }
        9 => V::B(seq_eq(a, b) || (matches!(a, V::U | V::N) && matches!(b, V::U | V::N)) || (matches!((a, b), (V::F(_), V::S(_)) | (V::S(_), V::F(_))) && to_n(a) == to_n(b))),
        10 => V::B(!truthy(&binop(9, a, b))), 11 => V::B(seq_eq(a, b)), 12 => V::B(!seq_eq(a, b)),
        13 => V::F((i32_(a) & i32_(b)) as f64), 14 => V::F((i32_(a) | i32_(b)) as f64), 15 => V::F((i32_(a) ^ i32_(b)) as f64),
        16 => V::F(i32_(a).wrapping_shl(i32_(b) as u32 & 31) as f64), 17 => V::F((i32_(a) >> (i32_(b) as u32 & 31)) as f64),
        18 => V::F(((i32_(a) as u32) >> (i32_(b) as u32 & 31)) as f64),
        _ => panic!("оператор {} не поддержан", OPS[op as usize]),
    }
}

enum Key { Idx(usize), S(Rc<str>) }

impl<'a> I<'a> {
    #[inline] fn at(&self, c: &mut Cur) -> &'a Atom { &self.atoms[self.code.next(c) as usize] }
    #[inline] fn skip(&self, c: &mut Cur) { self.code.skip(c) }
    fn skip_n(&self, c: &mut Cur, n: u32) { for _ in 0..n { self.code.skip(c) } }
    fn arr(&self, c: &mut Cur) -> u32 { match self.at(c) { Atom::Arr(n) => *n, _ => panic!("ожидался список") } }
    fn sid(&self, c: &mut Cur) -> u32 { match self.at(c) { Atom::Str(i) => *i, _ => panic!("ожидалась строка") } }
    fn op(&self, c: &mut Cur) -> u8 { self.ops[self.sid(c) as usize] }
    fn rc(&mut self, id: u32) -> Rc<str> {
        if let Some(s) = &self.rcs[id as usize] { return s.clone(); }
        let s: Rc<str> = self.strs[id as usize].as_str().into(); self.rcs[id as usize] = Some(s.clone()); s
    }
    fn shape(&self, a: &Atom) -> Option<SI> { match a { Atom::Shape(i) => Some(self.info[*i as usize]), _ => None } }
    // имя из узла Identifier (символ формы уже прочитан)
    fn ident(&self, c: &mut Cur, si: SI) -> u32 { let id = self.sid(c); self.skip_n(c, si.extra); id }
    fn ident_node(&self, c: &mut Cur) -> u32 {
        let si = self.shape(self.at(c)).expect("ожидалось имя"); assert!(si.k == K::Ident, "ожидалось имя, а не {:?}", si.k); self.ident(c, si)
    }

    fn lookup(&self, env: &Rc<Scope>, id: u32) -> V {
        let mut s = Some(env);
        while let Some(sc) = s {
            for (k, v) in sc.vars.borrow().iter() { if *k == id { return v.clone(); } }
            s = sc.parent.as_ref();
        }
        panic!("{} не определено", self.strs[id as usize]);
    }
    fn assign(&self, env: &Rc<Scope>, id: u32, v: V) {
        let mut s = Some(env);
        while let Some(sc) = s {
            for (k, x) in sc.vars.borrow_mut().iter_mut() { if *k == id { *x = v; return; } }
            s = sc.parent.as_ref();
        }
        self.global.vars.borrow_mut().push((id, v));
    }
    fn declare(&self, env: &Rc<Scope>, id: u32, v: Option<V>) {
        let mut vars = env.vars.borrow_mut();
        for (k, x) in vars.iter_mut() { if *k == id { if let Some(v) = v { *x = v; } return; } }
        vars.push((id, v.unwrap_or(V::U)));
    }

    fn stmts(&mut self, c: &mut Cur, n: u32, env: &Rc<Scope>) -> Ctl {
        for _ in 0..n { let r = self.stmt(c, env); if !matches!(r, Ctl::Normal) { return r; } }
        Ctl::Normal
    }
    fn stmt(&mut self, c: &mut Cur, env: &Rc<Scope>) -> Ctl { let a = self.at(c); self.stmt_a(a, c, env) }

    // При break/return курсор бросается: его владелец (цикл или вызов) работает со своей копией.
    fn stmt_a(&mut self, a: &Atom, c: &mut Cur, env: &Rc<Scope>) -> Ctl {
        let si = match self.shape(a) { Some(si) => si, None => return Ctl::Normal };
        let r = match si.k {
            K::ExprStmt => { self.expr(c, env); Ctl::Normal }
            K::VarDecl => {
                self.skip(c);
                let n = self.arr(c);
                for _ in 0..n {
                    let dsi = self.shape(self.at(c)).unwrap();
                    let id = self.ident_node(c);
                    let ia = self.at(c);
                    let v = if matches!(ia, Atom::Null) { None } else { Some(self.expr_a(ia, c, env)) };
                    self.skip_n(c, dsi.extra);
                    self.declare(env, id, v);
                }
                Ctl::Normal
            }
            K::Block => { let n = self.arr(c); let r = self.stmts(c, n, env); if !matches!(r, Ctl::Normal) { return r; } Ctl::Normal }
            K::If => {
                let t = self.expr(c, env);
                if truthy(&t) { let r = self.stmt(c, env); if !matches!(r, Ctl::Normal) { return r; } self.skip(c); }
                else { self.skip(c); let r = self.stmt(c, env); if !matches!(r, Ctl::Normal) { return r; } }
                Ctl::Normal
            }
            K::For | K::While | K::DoWhile => {
                if si.k == K::For {
                    let ia = self.at(c);
                    if self.shape(ia).map_or(false, |s| s.k == K::VarDecl) { self.stmt_a(ia, c, env); } else { self.expr_a(ia, c, env); }
                }
                let (mut ht, mut hu, mut hb) = (None, None, None);
                match si.k {
                    K::For => { ht = Some(c.clone()); self.skip(c); hu = Some(c.clone()); self.skip(c); hb = Some(c.clone()); self.skip(c); }
                    K::While => { ht = Some(c.clone()); self.skip(c); hb = Some(c.clone()); self.skip(c); }
                    _ => { hb = Some(c.clone()); self.skip(c); ht = Some(c.clone()); self.skip(c); }
                }
                let (ht, hb) = (ht.unwrap(), hb.unwrap());
                let mut w = Cur { pos: 0, stack: Vec::with_capacity(64) };
                let mut first = si.k == K::DoWhile;
                loop {
                    if !first {
                        w.set(&ht);
                        let ta = self.at(&mut w);
                        if !matches!(ta, Atom::Null) && !truthy(&self.expr_a(ta, &mut w, env)) { break; }
                    }
                    first = false;
                    w.set(&hb);
                    match self.stmt(&mut w, env) { Ctl::Break => break, Ctl::Ret(v) => return Ctl::Ret(v), _ => {} }
                    if let Some(hu) = &hu { w.set(hu); self.expr(&mut w, env); }
                }
                Ctl::Normal
            }
            K::FnDecl => {
                let id = self.ident_node(c);
                let h = c.clone();
                self.skip_n(c, 5);
                let f = V::C(Rc::new(Clo { h, env: env.clone() }));
                self.declare(env, id, Some(f));
                Ctl::Normal
            }
            K::Return => { let v = self.expr(c, env); return Ctl::Ret(v); }
            K::Break => return Ctl::Break,
            K::Continue => return Ctl::Continue,
            K::Empty => Ctl::Normal,
            K::Program => { let n = self.arr(c); self.stmts(c, n, env); Ctl::Normal }
            k => panic!("оператор {:?} не поддержан", k),
        };
        self.skip_n(c, si.extra);
        r
    }

    fn expr(&mut self, c: &mut Cur, env: &Rc<Scope>) -> V { let a = self.at(c); self.expr_a(a, c, env) }

    fn literal(&mut self, id: u32) -> V {
        if let Some(v) = &self.lit[id as usize] { return v.clone(); }
        let raw = &self.strs[id as usize];
        let v = match raw.as_str() {
            "true" => V::B(true), "false" => V::B(false), "null" => V::N,
            r if r.starts_with('"') || r.starts_with('\'') => V::S(unescape(&r[1..r.len() - 1]).into()),
            r => {
                let r = r.replace('_', "");
                let f = if let Some(h) = r.strip_prefix("0x").or(r.strip_prefix("0X")) { i64::from_str_radix(h, 16).unwrap() as f64 } else { r.parse().unwrap_or(f64::NAN) };
                V::F(f)
            }
        };
        self.lit[id as usize] = Some(v.clone()); v
    }

    // объект и ключ из MemberExpression (форма уже прочитана)
    fn member(&mut self, c: &mut Cur, env: &Rc<Scope>, si: SI) -> (V, Key) {
        let o = self.expr(c, env);
        let computed = matches!(self.at(c), Atom::True);
        self.skip(c);
        let k = if computed {
            match self.expr(c, env) { V::F(f) if f >= 0.0 && f == f.trunc() => Key::Idx(f as usize), v => Key::S(to_s(&v)) }
        } else { let id = self.ident_node(c); Key::S(self.rc(id)) };
        self.skip_n(c, si.extra);
        (o, k)
    }
    fn get(&mut self, o: &V, k: &Key) -> V {
        match (o, k) {
            (V::A(a), Key::Idx(i)) => a.borrow().get(*i).cloned().unwrap_or(V::U),
            (V::A(a), Key::S(s)) if &**s == "length" => V::F(a.borrow().len() as f64),
            (V::S(s), Key::S(n)) if &**n == "length" => V::F(s.encode_utf16().count() as f64),
            (V::S(s), Key::Idx(i)) => s.encode_utf16().nth(*i).map_or(V::U, |u| V::S(String::from_utf16_lossy(&[u]).into())),
            (V::O(m), Key::S(s)) => m.borrow().get(s).cloned().unwrap_or(V::U),
            (V::O(m), Key::Idx(i)) => m.borrow().get(&*i.to_string()).cloned().unwrap_or(V::U),
            _ => V::U,
        }
    }
    fn put(&mut self, o: &V, k: Key, v: V) {
        match (o, k) {
            (V::A(a), Key::Idx(i)) => { let mut a = a.borrow_mut(); if i >= a.len() { a.resize(i + 1, V::U); } a[i] = v; }
            (V::O(m), Key::S(s)) => { m.borrow_mut().insert(s, v); }
            (V::O(m), Key::Idx(i)) => { m.borrow_mut().insert(i.to_string().into(), v); }
            _ => panic!("запись в такое значение не поддержана"),
        }
    }
    fn args(&mut self, c: &mut Cur, env: &Rc<Scope>) -> Vec<V> { let n = self.arr(c); (0..n).map(|_| self.expr(c, env)).collect() }

    fn call(&mut self, f: &V, args: Vec<V>) -> V {
        match f {
            V::C(clo) => {
                let mut c = clo.h.clone();
                self.skip(&mut c); self.skip(&mut c); // async, generator
                let exprbody = matches!(self.at(&mut c), Atom::True);
                let scope = Rc::new(Scope { vars: RefCell::new(Vec::with_capacity(4)), parent: Some(clo.env.clone()) });
                let n = self.arr(&mut c);
                let mut args = args.into_iter();
                for _ in 0..n { let id = self.ident_node(&mut c); scope.vars.borrow_mut().push((id, args.next().unwrap_or(V::U))); }
                if exprbody { self.expr(&mut c, &scope) }
                else {
                    let si = self.shape(self.at(&mut c)).unwrap(); assert!(si.k == K::Block);
                    let n = self.arr(&mut c);
                    match self.stmts(&mut c, n, &scope) { Ctl::Ret(v) => v, _ => V::U }
                }
            }
            V::Nat(n) => match n {
                Nat::Log => { let s: Vec<String> = args.iter().map(|a| to_s(a).to_string()).collect(); self.out.push_str(&s.join(" ")); self.out.push('\n'); V::U }
                Nat::Floor => V::F(to_n(&args[0]).floor()), Nat::Sqrt => V::F(to_n(&args[0]).sqrt()), Nat::Abs => V::F(to_n(&args[0]).abs()),
                Nat::Max => V::F(args.iter().map(to_n).fold(f64::NEG_INFINITY, f64::max)),
                Nat::Min => V::F(args.iter().map(to_n).fold(f64::INFINITY, f64::min)),
                Nat::ArrayCtor => V::A(Rc::new(RefCell::new(vec![V::U; args.first().map_or(0.0, to_n) as usize]))),
            },
            _ => panic!("вызов не функции"),
        }
    }

    fn update_target(&mut self, c: &mut Cur, env: &Rc<Scope>, f: &mut dyn FnMut(&V) -> V) -> (V, V) {
        let a = self.at(c); let si = self.shape(a).unwrap();
        match si.k {
            K::Ident => { let id = self.ident(c, si); let old = self.lookup(env, id); let new = f(&old); self.assign(env, id, new.clone()); (old, new) }
            K::Member => { let (o, k) = self.member(c, env, si); let old = self.get(&o, &k); let new = f(&old); self.put(&o, k, new.clone()); (old, new) }
            k => panic!("присваивание в {:?} не поддержано", k),
        }
    }

    fn expr_a(&mut self, a: &Atom, c: &mut Cur, env: &Rc<Scope>) -> V {
        let si = match self.shape(a) { Some(si) => si, None => return V::U };
        let v = match si.k {
            K::Ident => return { let id = self.ident(c, si); self.lookup(env, id) },
            K::Lit => { let id = self.sid(c); self.literal(id) }
            K::Paren => self.expr(c, env),
            K::Bin => { let l = self.expr(c, env); let op = self.op(c); let r = self.expr(c, env); binop(op, &l, &r) }
            K::Logic => {
                let l = self.expr(c, env); let op = self.op(c);
                let take_l = match op { 19 => !truthy(&l), 20 => truthy(&l), _ => !matches!(l, V::U | V::N) };
                if take_l { self.skip(c); l } else { self.expr(c, env) }
            }
            K::Cond => {
                let t = self.expr(c, env);
                if truthy(&t) { let v = self.expr(c, env); self.skip(c); v } else { self.skip(c); self.expr(c, env) }
            }
            K::Assign => {
                let op = self.op(c);
                let a = self.at(c); let tsi = self.shape(a).unwrap();
                match tsi.k {
                    K::Ident => {
                        let id = self.ident(c, tsi);
                        let r = self.expr(c, env);
                        let v = if op == 22 { r } else { let old = self.lookup(env, id); binop(op - 23, &old, &r) };
                        self.assign(env, id, v.clone()); v
                    }
                    K::Member => {
                        let (o, k) = self.member(c, env, tsi);
                        let r = self.expr(c, env);
                        let v = if op == 22 { r } else { let old = self.get(&o, &k); binop(op - 23, &old, &r) };
                        self.put(&o, k, v.clone()); v
                    }
                    k => panic!("присваивание в {:?} не поддержано", k),
                }
            }
            K::Update => {
                let op = self.op(c); let prefix = matches!(self.at(c), Atom::True);
                let d = if op == 33 { 1.0 } else { -1.0 };
                let (old, new) = self.update_target(c, env, &mut |o| V::F(to_n(o) + d));
                if prefix { new } else { V::F(to_n(&old)) }
            }
            K::Unary => {
                let op = self.op(c); self.skip(c); let x = self.expr(c, env);
                match op {
                    35 => V::B(!truthy(&x)), 1 => V::F(-to_n(&x)), 0 => V::F(to_n(&x)), 37 => V::F(!i32_(&x) as f64), 38 => V::U,
                    36 => V::S(match x { V::U => "undefined", V::B(_) => "boolean", V::F(_) => "number", V::S(_) => "string", V::C(_) | V::Nat(_) => "function", _ => "object" }.into()),
                    _ => panic!("унарный {} не поддержан", OPS[op as usize]),
                }
            }
            K::Member => { let (o, k) = self.member(c, env, si); return self.get(&o, &k); }
            K::Call => {
                let ca = self.at(c); let csi = self.shape(ca).unwrap();
                let (f, this) = if csi.k == K::Member { let (o, k) = self.member(c, env, csi); (self.get(&o, &k), Some((o, k))) } else { (self.expr_a(ca, c, env), None) };
                self.skip(c); // optional
                let args = self.args(c, env);
                self.skip_n(c, si.extra);
                // методы встроенных значений
                if let Some((o, Key::S(m))) = &this {
                    match (o, &**m) {
                        (V::A(a), "push") => { let mut a = a.borrow_mut(); a.extend(args); return V::F(a.len() as f64); }
                        (V::A(a), "pop") => return a.borrow_mut().pop().unwrap_or(V::U),
                        (V::S(s), "charCodeAt") => { let i = args.first().map_or(0.0, to_n) as usize; return s.encode_utf16().nth(i).map_or(V::F(f64::NAN), |u| V::F(u as f64)); }
                        _ => {}
                    }
                }
                return self.call(&f, args);
            }
            K::New => { let f = self.expr(c, env); let args = self.args(c, env); self.skip_n(c, si.extra); return self.call(&f, args); }
            K::FnExpr | K::Arrow => { self.skip(c); let h = c.clone(); self.skip_n(c, 5); V::C(Rc::new(Clo { h, env: env.clone() })) }
            K::Array => { let n = self.arr(c); let xs: Vec<V> = (0..n).map(|_| self.expr(c, env)).collect(); V::A(Rc::new(RefCell::new(xs))) }
            K::Object => {
                let n = self.arr(c); let mut m = FxHashMap::default();
                for _ in 0..n {
                    let psi = self.shape(self.at(c)).unwrap(); assert!(psi.k == K::Property);
                    self.skip(c); let computed = matches!(self.at(c), Atom::True); self.skip(c); self.skip(c);
                    let ka = self.at(c); let ksi = self.shape(ka).unwrap();
                    let key: Rc<str> = if computed { to_s(&self.expr_a(ka, c, env)) }
                        else if ksi.k == K::Ident { let id = self.ident(c, ksi); self.rc(id) }
                        else { to_s(&self.expr_a(ka, c, env)) };
                    let v = self.expr(c, env);
                    self.skip_n(c, psi.extra);
                    m.insert(key, v);
                }
                V::O(Rc::new(RefCell::new(m)))
            }
            k => panic!("выражение {:?} не поддержано", k),
        };
        self.skip_n(c, si.extra);
        v
    }
}

fn unescape(s: &str) -> String {
    let mut o = String::new(); let mut it = s.chars();
    while let Some(ch) = it.next() {
        if ch != '\\' { o.push(ch); continue; }
        match it.next() {
            Some('n') => o.push('\n'), Some('t') => o.push('\t'), Some('r') => o.push('\r'), Some('0') => o.push('\0'),
            Some('u') => { let h: String = it.by_ref().take(4).collect(); o.push(char::from_u32(u32::from_str_radix(&h, 16).unwrap()).unwrap_or('\u{FFFD}')); }
            Some(x) => o.push(x), None => {}
        }
    }
    o
}

fn main() { std::thread::Builder::new().stack_size(4 << 30).spawn(run).unwrap().join().unwrap(); }

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let prog = &args[1];
    let plain = args.iter().any(|a| a == "--plain");
    let with = args.iter().position(|a| a == "--with").map(|i| args[i + 1].clone());
    let reps: usize = args.iter().position(|a| a == "--reps").map_or(1, |i| args[i + 1].parse().unwrap());

    let mut t = Tables::default();
    let (mut seq, mut brk) = (Vec::new(), Vec::new());
    let v = parse_tree(&std::fs::read_to_string(prog).unwrap()).expect("программа не разобралась");
    enc(&v, &mut t, &mut seq, &mut brk); brk[0] = true;
    let prog_syms = seq.len();
    if let Some(dir) = &with {
        let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path())
            .filter(|p| p.extension().map_or(false, |x| x == "js")).collect();
        files.sort();
        for f in files {
            if let Some(v) = parse_tree(&std::fs::read_to_string(&f).unwrap()) { let s = seq.len(); enc(&v, &mut t, &mut seq, &mut brk); brk[s] = true; }
        }
    }
    let nterm = t.atoms.len() as u32;
    let rules = if plain { Vec::new() } else { repair(&mut seq, &mut brk, nterm) };
    // сколько символов занимает сама программа в сжатом потоке (до начала следующего файла)
    let prog_c = if with.is_some() { brk.iter().enumerate().skip(1).find(|(i, b)| **b && { let _ = i; true }).map(|(i, _)| i).unwrap_or(seq.len()) } else { seq.len() };
    let _ = prog_c;
    let code = Code::new(seq, rules, &t);
    let mut depth = 0usize; // самая глубокая вложенность правил
    { let mut d = vec![0usize; code.rules.len()]; for (i, &(a, b)) in code.rules.iter().enumerate() {
        let g = |s: u32, d: &Vec<usize>| if s < code.base { 0 } else { d[(s - code.base) as usize] };
        d[i] = 1 + g(a, &d).max(g(b, &d)); depth = depth.max(d[i]); } }

    let info: Vec<SI> = t.shapes.iter().map(|(ty, keys)| {
        let Some(ty) = ty else { return SI { k: K::Other, extra: 0 } };
        let ko = key_order(ty);
        let k = kind_of(ty);
        if keys.len() >= ko.len() && keys[..ko.len()].iter().zip(ko).all(|(a, b)| a == b) { SI { k, extra: (keys.len() - ko.len()) as u32 } }
        else { SI { k: K::Other, extra: 0 } }
    }).collect();
    let mut ops = vec![255u8; t.strs.len()];
    for (i, o) in OPS.iter().enumerate() { if let Some(&id) = t.str_id.get(*o) { ops[id as usize] = i as u8; } }
    let id = |s: &str| t.str_id.get(s).copied().unwrap_or(u32::MAX);
    let global = Rc::new(Scope { vars: RefCell::new(Vec::new()), parent: None });
    let obj = |xs: &[(&str, Nat)]| V::O(Rc::new(RefCell::new(xs.iter().map(|(k, n)| (Rc::<str>::from(*k), V::Nat(*n))).collect())));
    global.vars.borrow_mut().extend([
        (id("console"), obj(&[("log", Nat::Log)])),
        (id("Math"), obj(&[("floor", Nat::Floor), ("sqrt", Nat::Sqrt), ("abs", Nat::Abs), ("max", Nat::Max), ("min", Nat::Min)])),
        (id("Array"), V::Nat(Nat::ArrayCtor)), (id("undefined"), V::U),
    ]);
    let nstr = t.strs.len();
    let mut it = I { code: &code, atoms: &t.atoms, strs: &t.strs, info, ops, lit: vec![None; nstr], rcs: vec![None; nstr],
        nm: Names { length: id("length"), push: id("push"), pop: id("pop"), char_code_at: id("charCodeAt") }, out: String::new(), global: global.clone() };
    let _ = (&it.nm.length, &it.nm.push, &it.nm.pop, &it.nm.char_code_at);

    let mut best = f64::MAX;
    for _ in 0..reps {
        it.out.clear();
        global.vars.borrow_mut().truncate(4);
        let t0 = Instant::now();
        let mut c = Cur { pos: 0, stack: Vec::with_capacity(64) };
        it.stmt(&mut c, &global);
        best = best.min(t0.elapsed().as_secs_f64() * 1000.0);
    }
    print!("{}", it.out);
    let sizes: usize = code.seq.iter().map(|_| 0).sum::<usize>();
    let _ = sizes;
    eprintln!("ms {:.1}  ({}; символов программы до сжатия {}, правил {}, глубина правил {})",
        best, if plain { "без сжатия" } else { "из сжатого" }, prog_syms, code.rules.len(), depth);
    let _ = varint;
}
