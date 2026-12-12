// jsvm: JS переводится в короткие команды исполнения (ячейки вместо имён, переходы по меткам),
// команды сжимаются Re-Pair и выполняются прямо из сжатого потока: курсор = место + стек недочитанных правил.
// Правила не пересекают начало функции и метки перехода, поэтому переход = поставить курсор в начало метки.
use oxc::allocator::Allocator;
use oxc::parser::Parser;
use oxc::span::SourceType;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{RefCell, UnsafeCell};
use std::rc::{Rc, Weak};
use std::time::Instant;
#[path = "../jsre.rs"] mod jsre;
// компактное дерево разбора (замена serde_json::Value, см. jtree.rs); макрос json! — оттуда же
#[macro_use] #[path = "../jtree.rs"] mod jtree;
use jtree::Value;
// Аллокатор-счётчик: считает живые байты и их пик (нужно для замеров памяти, PROG_DBG=1)
struct Counting;
static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 {
        use std::sync::atomic::Ordering::Relaxed;
        let n = LIVE.fetch_add(l.size(), Relaxed) + l.size(); if n > PEAK.load(Relaxed) { PEAK.store(n, Relaxed); }
        unsafe { mimalloc::MiMalloc.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) { LIVE.fetch_sub(l.size(), std::sync::atomic::Ordering::Relaxed); unsafe { mimalloc::MiMalloc.dealloc(p, l) } }
    unsafe fn alloc_zeroed(&self, l: std::alloc::Layout) -> *mut u8 {
        use std::sync::atomic::Ordering::Relaxed;
        let n = LIVE.fetch_add(l.size(), Relaxed) + l.size(); if n > PEAK.load(Relaxed) { PEAK.store(n, Relaxed); }
        unsafe { mimalloc::MiMalloc.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: std::alloc::Layout, new: usize) -> *mut u8 {
        use std::sync::atomic::Ordering::Relaxed;
        if new >= l.size() { let n = LIVE.fetch_add(new - l.size(), Relaxed) + new - l.size(); if n > PEAK.load(Relaxed) { PEAK.store(n, Relaxed); } } else { LIVE.fetch_sub(l.size() - new, Relaxed); }
        unsafe { mimalloc::MiMalloc.realloc(p, l, new) }
    }
}
#[global_allocator] static ALLOC: Counting = Counting;
unsafe extern "C" { fn mi_process_info(elapsed: *mut usize, user: *mut usize, sys: *mut usize, cur_rss: *mut usize, peak_rss: *mut usize, cur_commit: *mut usize, peak_commit: *mut usize, faults: *mut usize); }
// «живое МБ / пик живого МБ / RSS МБ / пик RSS МБ» одной строкой
fn mem_line() -> String {
    use std::sync::atomic::Ordering::Relaxed;
    let mut z = [0usize; 8];
    unsafe { mi_process_info(&mut z[0], &mut z[1], &mut z[2], &mut z[3], &mut z[4], &mut z[5], &mut z[6], &mut z[7]); }
    format!("live {:.0} peak {:.0} rss {:.0} peak_rss {:.0} commit {:.0}", LIVE.load(Relaxed) as f64 / 1e6, PEAK.load(Relaxed) as f64 / 1e6, z[3] as f64 / 1e6, z[4] as f64 / 1e6, z[5] as f64 / 1e6)
}
static PROG_DBG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

// ---------- разбор (как в jsrun) ----------
// одиночные суррогаты \uD8xx в JSON: serde_json их не принимает, ставим перед ними метку U+F8FF (на 1 байт длиннее).
// Правка идёт на месте, с конца к началу, без второй копии строки (на больших скриптах копия стоила ~90 МБ пика).
fn fix_surrogates(j: String) -> String {
    if !j.contains("\\u") { return j; }
    let mut v = j.into_bytes();
    let mut pos: Vec<usize> = Vec::new();
    let (mut i, n) = (0usize, v.len());
    while i < n {
        if v[i] == b'\\' {
            if i + 5 < n && v[i + 1] == b'u' && (v[i + 2] | 0x20) == b'd' && matches!(v[i + 3] | 0x20, b'8'..=b'9' | b'a'..=b'f') { pos.push(i); i += 6; continue; }
            i += 2; continue;
        }
        i += 1;
    }
    if pos.is_empty() { return String::from_utf8(v).unwrap(); }
    v.reserve(pos.len());
    v.resize(n + pos.len(), 0);
    let mut end = n; // конец ещё не сдвинутого хвоста в старых координатах
    for (k, &p) in pos.iter().enumerate().rev() {
        // старый кусок [p+2, end) переезжает на k+1 вправо (после k+1 вставок), затем пишем метку на месте «\u»
        v.copy_within(p + 2..end, p + 2 + k + 1);
        let d = p + k;
        v[d..d + 3].copy_from_slice("\u{F8FF}".as_bytes());
        end = p;
    }
    String::from_utf8(v).unwrap()
}
// --serve: этапы загрузки для полосы в окне браузера: «PROG <этап> <a> <b> <мс от старта движка>»
static PROG_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static PROG_T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
fn prog(stage: &str, a: usize, b: usize) {
    if !PROG_ON.load(std::sync::atomic::Ordering::Relaxed) { return; }
    let ms = PROG_T0.get_or_init(Instant::now).elapsed().as_millis();
    use std::io::Write; let mut o = std::io::stdout().lock(); let _ = writeln!(o, "PROG {stage} {a} {b} {ms}"); let _ = o.flush();
    if *PROG_DBG.get_or_init(|| std::env::var("PROG_DBG").is_ok()) { eprintln!("MEM {stage} {a} {b} {ms}ms: {}", mem_line()); }
}
static PT: [std::sync::atomic::AtomicU64; 6] = [const { std::sync::atomic::AtomicU64::new(0) }; 6];
fn pt_add(i: usize, t: Instant) { PT[i].fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed); }
fn parse_tree(src: &str) -> Option<Value> { parse_tree_opt(src, 0, false) }
// порог выноса тел: JSVM_LAZY=1 — все функции (для проверки), 0 — выключено, иначе только скрипты от 20 КБ, функции от 48 байт
fn lazy_thr(len: usize) -> u32 {
    match std::env::var("JSVM_LAZY").as_deref() { Ok("1") => 1, Ok("0") => 0, Ok(n) if n.parse::<u32>().is_ok() => n.parse().unwrap(), _ => if len >= 20_000 { 48 } else { 0 } }
}

// ---- ленивые функции ----
// Тела больших функций не переводятся в дерево сразу: от них остаётся заглушка (параметры, имя, границы в исходнике),
// а само тело разбирается заново при первом вызове. Метка лежит в границах тела: старший бит конца и три бита флагов в начале.
const LZ_BIT: u32 = 1 << 31;
// метка заглушки: Some(флаги this/arguments/new.target как у scan_fn)
fn lz_mark(node: &Value) -> Option<u8> {
    let b = node.get("body")?; let e = b.get("end")?.as_u64()?;
    if e & LZ_BIT as u64 == 0 { return None; }
    Some(((b.get("start")?.as_u64()? >> 28) & 7) as u8)
}
// что тело берёт у внешней функции (this, arguments, new.target) и есть ли в нём super
#[derive(Default)]
struct Fl { f: u8, sup: bool }
impl<'a> oxc::ast_visit::VisitMut<'a> for Fl {
    fn visit_function(&mut self, _: &mut oxc::ast::ast::Function<'a>, _: oxc::syntax::scope::ScopeFlags) {}
    fn visit_this_expression(&mut self, _: &mut oxc::ast::ast::ThisExpression) { self.f |= 4 }
    fn visit_super(&mut self, _: &mut oxc::ast::ast::Super) { self.f |= 4; self.sup = true }
    fn visit_identifier_reference(&mut self, it: &mut oxc::ast::ast::IdentifierReference<'a>) { if it.name.as_str() == "arguments" { self.f |= 1 } }
    fn visit_new_target(&mut self, _: &mut oxc::ast::ast::NewTarget) { self.f |= 2 }
}
struct Stubber { thr: u32, no_stub: u32, skip_next: bool, why: [(u64, u64); 4] }
fn fnlike(e: &oxc::ast::ast::Expression) -> bool {
    use oxc::ast::ast::Expression as E;
    match e { E::FunctionExpression(_) | E::ArrowFunctionExpression(_) => true, E::ParenthesizedExpression(p) => fnlike(&p.expression),
        E::StaticMemberExpression(m) => fnlike(&m.object), _ => false }
}
impl Stubber {
    // вынести тело, если оно достаточно большое
    fn cut(&self, b: &mut oxc::ast::ast::FunctionBody) -> Option<u8> {
        if b.span.end - b.span.start < self.thr { return None; }
        let mut c = Fl::default(); oxc::ast_visit::VisitMut::visit_function_body(&mut c, b);
        if c.sup { return None; }
        b.span.start |= (c.f as u32) << 28; b.span.end |= LZ_BIT; b.statements.clear();
        Some(c.f)
    }
}
impl<'a> oxc::ast_visit::VisitMut<'a> for Stubber {
    fn visit_call_expression(&mut self, it: &mut oxc::ast::ast::CallExpression<'a>) {
        // сразу вызываемая функция выполнится тут же — откладывать нечего
        if fnlike(&it.callee) { self.skip_next = true; }
        oxc::ast_visit::walk_mut::walk_call_expression(self, it);
    }
    fn visit_function(&mut self, it: &mut oxc::ast::ast::Function<'a>, fl: oxc::syntax::scope::ScopeFlags) {
        let skip = std::mem::take(&mut self.skip_next);
        // у именованного выражения имя видно внутри (self_ref), внутри него ничего не откладываем
        let named = it.r#type == oxc::ast::ast::FunctionType::FunctionExpression && it.id.is_some();
        if let Some(b) = it.body.as_ref() { let n = (b.span.end - b.span.start) as u64; if n >= self.thr as u64 { let w = if skip { 0 } else if self.no_stub > 0 { 1 } else if named { 2 } else { 3 }; if w < 3 { self.why[w].0 += 1; self.why[w].1 += n; } } }
        if !skip && self.no_stub == 0 && !named {
            if let Some(b) = it.body.as_mut() { if self.cut(b).is_some() { return; } self.why[3].0 += 1; self.why[3].1 += (b.span.end - b.span.start) as u64; }
        }
        if named { self.no_stub += 1; }
        oxc::ast_visit::walk_mut::walk_function(self, it, fl);
        if named { self.no_stub -= 1; }
    }
    fn visit_arrow_function_expression(&mut self, it: &mut oxc::ast::ast::ArrowFunctionExpression<'a>) {
        let skip = std::mem::take(&mut self.skip_next);
        if !skip && self.no_stub == 0 {
            if let oxc::ast::ast::ArrowFunctionBody::FunctionBody(b) = &mut it.body { if self.cut(b).is_some() { return; } }
        }
        oxc::ast_visit::walk_mut::walk_arrow_function_expression(self, it);
    }
    fn visit_class(&mut self, it: &mut oxc::ast::ast::Class<'a>) {
        self.no_stub += 1; oxc::ast_visit::walk_mut::walk_class(self, it); self.no_stub -= 1;
    }
}

// thr > 0: тела функций от thr байт выносятся (см. выше); root: самую первую функцию не выносить (её разбирают как раз ради тела)
fn parse_tree_opt(src: &str, thr: u32, root: bool) -> Option<Value> {
    use serde::Deserialize;
    let t = Instant::now();
    let alloc = Allocator::default();
    let mut ret = Parser::new(&alloc, src, SourceType::script()).parse();
    let alloc2 = Allocator::default();
    if ret.diagnostics.has_errors() {
        ret = Parser::new(&alloc2, src, SourceType::mjs()).parse();
        if ret.diagnostics.has_errors() { return None; }
    }
    pt_add(0, t); let t = Instant::now();
    let dbg = src.len() > 1_000_000 && std::env::var("PROG_DBG").is_ok();
    if dbg { eprintln!("MEM parse {} байт: после oxc (арена {} МБ): {}", src.len(), alloc.used_bytes() / 1_000_000, mem_line()); }
    if thr > 0 {
        let mut s = Stubber { thr, no_stub: 0, skip_next: root, why: [(0, 0); 4] };
        oxc::ast_visit::VisitMut::visit_program(&mut s, &mut ret.program);
        if dbg { eprintln!("MEM parse: крупные функции без заглушки (число, байт): вызываемая сразу {:?}, внутри именованной/класса {:?}, именованная {:?}, не вынесена (super) {:?}", s.why[0], s.why[1], s.why[2], s.why[3]); }
    }
    let j = fix_surrogates(ret.program.to_estree_json(false, false));
    if dbg { eprintln!("MEM parse: JSON-строка {} МБ: {}", j.len() / 1_000_000, mem_line()); }
    // арена разбора больше не нужна: освобождаем до построения дерева, чтобы пики не складывались
    drop(ret); drop(alloc); drop(alloc2);
    if dbg { eprintln!("MEM parse: после освобождения арены: {}", mem_line()); }
    pt_add(1, t); let t = Instant::now();
    let mut de = serde_json::Deserializer::from_str(&j);
    de.disable_recursion_limit();
    let v = Value::deserialize(&mut de).unwrap(); pt_add(2, t);
    if dbg {
        eprintln!("MEM parse: дерево Value построено: {}", mem_line());
        // из чего состоит дерево: число узлов по типам (только для отладки)
        fn walk(v: &Value, c: &mut std::collections::HashMap<String, usize>, n: &mut usize) {
            match v {
                Value::Object(m) => { *n += 1; if let Some(Value::String(t)) = m.get("type") { *c.entry(t.clone()).or_default() += 1; } for x in m.values() { walk(x, c, n); } }
                Value::Array(a) => { for x in a { walk(x, c, n); } }
                _ => {}
            }
        }
        let (mut c, mut n) = (std::collections::HashMap::new(), 0usize); walk(&v, &mut c, &mut n);
        let mut cv: Vec<_> = c.into_iter().collect(); cv.sort_by(|a, b| b.1.cmp(&a.1));
        eprintln!("MEM parse: узлов {} ({} байт JSON на узел); топ: {:?}", n, j.len() / n.max(1), &cv[..cv.len().min(12)]);
        // где сидят узлы: по глубине вложенности функций с непустым телом (0 — вне функций); заглушек и всего функций
        fn walk2(v: &Value, d: usize, h: &mut [usize; 8], stubs: &mut usize, fns: &mut usize) {
            match v {
                Value::Object(m) => {
                    let mut d2 = d;
                    if let Some(Value::String(t)) = m.get("type") { if is_fn(t) { *fns += 1; if lz_mark(v).is_some() { *stubs += 1; } else if v["body"]["body"].as_array().map_or(false, |a| !a.is_empty()) { d2 = d + 1; } } h[d.min(7)] += 1; }
                    for x in m.values() { walk2(x, d2, h, stubs, fns); }
                }
                Value::Array(a) => { for x in a { walk2(x, d, h, stubs, fns); } }
                _ => {}
            }
        }
        let (mut h, mut stubs, mut fns) = ([0usize; 8], 0usize, 0usize); walk2(&v, 0, &mut h, &mut stubs, &mut fns);
        eprintln!("MEM parse: узлы по глубине функций {:?}; функций {}, из них заглушек {}", h, fns, stubs);
    }
    Some(v)
}
fn unescape(s: &str) -> String {
    let c: Vec<char> = s.chars().collect(); let mut o = String::with_capacity(s.len()); let mut i = 0;
    let hex = |c: &[char]| -> Option<u32> { if c.is_empty() { return None; } let t: String = c.iter().collect(); u32::from_str_radix(&t, 16).ok() };
    // \uXXXX или \u{...} начиная с позиции p (сразу после 'u'); возвращает код и новую позицию
    let uesc = |p: usize| -> Option<(u32, usize)> {
        if c.get(p) == Some(&'{') { let e = (p..c.len()).find(|&k| c[k] == '}')?; Some((hex(&c[p + 1..e])?, e + 1)) }
        else if p + 4 <= c.len() { Some((hex(&c[p..p + 4])?, p + 4)) } else { None }
    };
    while i < c.len() {
        let ch = c[i]; i += 1;
        if ch != '\\' { o.push(ch); continue; }
        let Some(&x) = c.get(i) else { break }; i += 1;
        match x {
            'n' => o.push('\n'), 't' => o.push('\t'), 'r' => o.push('\r'), 'b' => o.push('\u{8}'), 'f' => o.push('\u{c}'), 'v' => o.push('\u{b}'),
            '\r' => { if c.get(i) == Some(&'\n') { i += 1; } } '\n' | '\u{2028}' | '\u{2029}' => {}
            'x' => match c.get(i..i + 2).and_then(hex) { Some(v) => { o.push(char::from_u32(v).unwrap()); i += 2; } None => o.push('x') },
            'u' => match uesc(i) {
                Some((v, ni)) => {
                    i = ni;
                    if (0xD800..0xDC00).contains(&v) && c.get(i) == Some(&'\\') && c.get(i + 1) == Some(&'u') {
                        if let Some((lo, nj)) = uesc(i + 2) { if (0xDC00..0xE000).contains(&lo) { o.push(char::from_u32(0x10000 + ((v - 0xD800) << 10) + (lo - 0xDC00)).unwrap_or('\u{FFFD}')); i = nj; continue; } }
                    }
                    o.push(char::from_u32(v).unwrap_or('\u{FFFD}'));
                }
                None => o.push('u'),
            },
            '0'..='7' => {
                let mut v = x as u32 - 48; let mx = if x <= '3' { 2 } else { 1 }; let mut k = 0;
                while k < mx { match c.get(i) { Some(&d) if ('0'..='7').contains(&d) => { v = v * 8 + (d as u32 - 48); i += 1; k += 1; } _ => break } }
                o.push(char::from_u32(v).unwrap());
            }
            x => o.push(x),
        }
    }
    o
}

// ---------- команды ----------
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Op {
    Undef, Null, True, False, Int, Const, Load, Store, Tee, LoadUp, StoreUp, TeeUp, Bin, Un, ToNum, Inc, Dec,
    Jmp, JF, JT, JFK, JTK, JNK, GetProp, SetProp, GetElem, SetElem, UpdProp, UpdElem, Dup, Dup2, Pop,
    MethodGet, MethodGetE, Regex, Call, CallM, New, Ret, RetU, Closure, MkArr, NewObj, InitProp, InitElem, InitAcc, InitAccE, This, Unsup, ArrPush, ArrSpread, ObjSpread, InitMeth, InitMethE, ClsExt, SuperCall, Yield, YieldStar, TplObj, ObjRest, ArrRest, NewTarget,
    OptJ, DefJ, GGet, GSet, IterKeys, IterVals, IterNext, TryPush, TryPop, Throw, DelProp, DelElem, Nip,
    // склеенные пары
    LL, LBin, IBin, BinJF, IncL, DecL, LBinJF, IBinJF, SetElemP, SetPropP, LLGetElem, LGetProp, LLSetElemP,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Ins { op: Op, a: u32, b: u32 }

const OPS: [&str; 42] = ["+", "-", "*", "/", "%", "<", ">", "<=", ">=", "==", "!=", "===", "!==", "&", "|", "^", "<<", ">>", ">>>",
    "&&", "||", "??", "=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<=", ">>=", "++", "--", "!", "typeof", "~", "void", "in", "instanceof", "**"];
fn opi(s: &str) -> Option<u32> { OPS.iter().position(|o| *o == s).map(|i| i as u32) }

#[derive(Clone)]
enum K { F(f64), S(String), Big(i128) }

// область имён функции: общая, чтобы лениво переводимые вложенные функции видели её имена и после выхода из объемлющей
struct Scope { names: RefCell<FxHashMap<u32, u32>>, strict: bool, arrow: bool, parent: Option<Rc<Scope>> }
// отложенная функция: где её текст и в каких областях имён он переводится
struct LazyInfo { src: Rc<str>, start: u32, end: u32, async_: bool, gen_: bool, arrow: bool, scope: Rc<Scope> }
struct FnC { sc: Rc<Scope>, nslots: u32, nparams: u32, code: Vec<Ins>, labels: Vec<Option<u32>>,
    loops: Vec<(Option<String>, u32, u32)>, tries: Vec<(bool, Value, usize)>, pending: Vec<String>, args_slot: u32, strict: bool, arrow: bool, rest: bool, kind: u8 }
struct FnOut { nslots: u32, nparams: u32, code: Vec<Ins>, labels: Vec<u32>, args_slot: u32, sloppy: bool, rest: bool, name: u32, kind: u8 }
// тело функции обращается к arguments (вложенные обычные функции не считаются, стрелочные — считаются)
// есть ли в теле стрелочная функция, обращающаяся к this (this у стрелки берётся из внешней функции)
// один проход вместо трёх: 1 = arguments, 2 = new.target, 4 = this внутри стрелки (или тела цикла)
fn scan_fn(v: &Value, in_arrow: bool, need: u8) -> u8 {
    match v {
        Value::Object(m) => {
            let t = m.get("type").and_then(|t| t.as_str()).unwrap_or("");
            match t {
                "FunctionExpression" | "FunctionDeclaration" => return 0,
                "ArrowFunctionExpression" if lz_mark(v).is_some() => return lz_mark(v).unwrap() & need,
                "ThisExpression" | "Super" => return if in_arrow { 4 & need } else { 0 },
                "Identifier" => return if m.get("name").and_then(|n| n.as_str()) == Some("arguments") { 1 & need } else { 0 },
                "MetaProperty" if v["meta"]["name"] == "new" => return 2 & need,
                _ => {}
            }
            let ia = in_arrow || matches!(t, "ArrowFunctionExpression" | "ForStatement" | "WhileStatement" | "DoWhileStatement" | "ForInStatement" | "ForOfStatement");
            let mut got = 0;
            for x in m.values() { if matches!(x, Value::Object(_) | Value::Array(_)) { got |= scan_fn(x, ia, need & !got); if got == need { break; } } }
            got
        }
        Value::Array(xs) => { let mut got = 0; for x in xs { got |= scan_fn(x, in_arrow, need & !got); if got == need { break; } } got }
        _ => 0,
    }
}
fn has_use_strict(body: &Value) -> bool {
    body["body"].as_array().map_or(false, |xs| xs.iter().take_while(|s| ty(s) == "ExpressionStatement" && s["expression"]["type"] == "Literal" && s["expression"]["value"].is_string())
        .any(|s| s["expression"]["value"] == "use strict"))
}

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
    fns: Vec<FnOut>, fs: Vec<FnC>, lazies: Vec<(u32, LazyInfo)>, cur_src: Option<Rc<str>>, cur_shift: i64, bad: FxHashMap<String, usize>, bad_nodes: usize, last_top: Vec<(u32, u32)>,
    unsup: FxHashMap<String, usize>, unsup_nodes: usize, chain: Vec<u32>, tmp: u32, regexes: Vec<String>,
    cls: Vec<(Option<String>, Option<String>, bool)>, ncls: u32, fn_name: Option<String> }

fn ty(v: &Value) -> &str { v.get("type").and_then(|t| t.as_str()).unwrap_or("") }
fn is_fn(t: &str) -> bool { matches!(t, "FunctionExpression" | "FunctionDeclaration" | "ArrowFunctionExpression") }
// упоминает ли тело функции-выражения её собственное имя (и не перекрыто ли оно параметром)
fn self_ref(f: &Value) -> bool {
    let n = match f["id"]["name"].as_str() { Some(n) => n, None => return false };
    if f["params"].as_array().map_or(false, |ps| ps.iter().any(|p| p["name"].as_str() == Some(n))) { return false; }
    fn walk(v: &Value, n: &str) -> bool {
        match v {
            Value::Object(m) => {
                if m.get("type").and_then(|t| t.as_str()) == Some("Identifier") && m.get("name").and_then(|x| x.as_str()) == Some(n) { return true; }
                m.iter().any(|(k, x)| *k != "id" && walk(x, n))
            }
            Value::Array(xs) => xs.iter().any(|x| walk(x, n)),
            _ => false,
        }
    }
    walk(&f["body"], n)
}
fn count_nodes(v: &Value) -> usize {
    match v { Value::Object(m) => (m.contains_key("type") as usize) + m.values().map(count_nodes).sum::<usize>(),
        Value::Array(xs) => xs.iter().map(count_nodes).sum(), _ => 0 }
}

// ---- переменные цикла заново на каждый проход ----
// let/const внутри цикла, которые ловят замыкания, в Chrome свои на каждом проходе.
// Здесь переменные живут на уровне функции, поэтому тело такого цикла переводится
// как маленькая стрелочная функция, вызываемая на каждом проходе.
fn any_closure(v: &Value) -> bool {
    match v { Value::Object(m) => { let t = ty(v); if is_fn(t) || t == "ClassExpression" || t == "ClassDeclaration" { return true; } m.values().any(any_closure) }
        Value::Array(xs) => xs.iter().any(any_closure), _ => false }
}
fn has_block_decl(v: &Value) -> bool {
    match v { Value::Object(m) => { let t = ty(v); if is_fn(t) { return false; } if t == "VariableDeclaration" && v["kind"] != "var" { return true; } if t == "ClassDeclaration" { return true; } m.values().any(has_block_decl) }
        Value::Array(xs) => xs.iter().any(has_block_decl), _ => false }
}
fn lit_n(n: u32) -> Value { json!({"type":"Literal","value":n,"raw":n.to_string()}) }
fn ident(n: &str) -> Value { json!({"type":"Identifier","name":n}) }
fn idx(o: &str, i: u32) -> Value { json!({"type":"MemberExpression","object":ident(o),"property":lit_n(i),"computed":true,"optional":false}) }
// break/continue/return тела меняются на возврат кода: [код, значение, переменные...]
// 1 break, 2 continue, 3 return, 4 break к внешней метке, 5 continue к внешней метке
struct Rw<'a> { vars: &'a [String], own: Option<String>, inner: Vec<String>, outer: Vec<(bool, String)>, ok: bool }
fn lit_s(x: &str) -> Value { json!({"type":"Literal","value":x,"raw":serde_json::to_string(x).unwrap()}) }
fn rw_body(v: &mut Value, in_loop: bool, in_switch: bool, c: &mut Rw) {
    let vars = c.vars;
    let mk = |code: u32, val: Value| { let mut el = vec![lit_n(code), val]; for x in vars { el.push(ident(x)); } json!({"type":"ReturnStatement","argument":{"type":"ArrayExpression","elements":el}}) };
    let t = ty(v).to_string();
    match t.as_str() {
        _ if is_fn(&t) => return,
        "BreakStatement" | "ContinueStatement" => {
            let brk = t == "BreakStatement";
            match v["label"]["name"].as_str().map(|x| x.to_string()) {
                None => { if brk && !in_loop && !in_switch { *v = mk(1, Value::Null) } else if !brk && !in_loop { *v = mk(2, Value::Null) } }
                Some(l) if c.inner.contains(&l) => {}
                Some(l) if c.own.as_deref() == Some(l.as_str()) => { *v = mk(if brk { 1 } else { 2 }, Value::Null) }
                Some(l) => { if !c.outer.contains(&(brk, l.clone())) { c.outer.push((brk, l.clone())); } *v = mk(if brk { 4 } else { 5 }, lit_s(&l)) }
            }
            return
        }
        "ReturnStatement" => { let a = if v["argument"].is_null() { ident("undefined") } else { v["argument"].clone() }; *v = mk(3, a); return }
        "LabeledStatement" => {
            let l = v["label"]["name"].as_str().unwrap_or("").to_string(); c.inner.push(l);
            rw_body(&mut v["body"], in_loop, in_switch, c); c.inner.pop(); return
        }
        "Super" | "YieldExpression" | "AwaitExpression" | "MetaProperty" | "ClassDeclaration" | "ClassExpression" | "FunctionDeclaration" => { c.ok = false; return }
        "VariableDeclaration" if v["kind"] == "var" => { c.ok = false; return }
        "Identifier" if v["name"] == "arguments" => { c.ok = false; return }
        _ => {}
    }
    let lp = in_loop || matches!(t.as_str(), "ForStatement" | "WhileStatement" | "DoWhileStatement" | "ForInStatement" | "ForOfStatement");
    let sw = in_switch || t == "SwitchStatement";
    match v { Value::Object(m) => for (_, x) in m.iter_mut() { rw_body(x, lp, sw, c); if !c.ok { return } },
        Value::Array(xs) => for x in xs.iter_mut() { rw_body(x, in_loop, in_switch, c); if !c.ok { return } }, _ => {} }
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
        let key = match &k { K::F(f) => format!("f{}", f.to_bits()), K::S(s) => format!("s{}", s), K::Big(b) => format!("n{}", b) };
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
        if let Some(&x) = f.sc.names.borrow().get(&id) { return x; }
        let x = f.nslots; f.nslots += 1; f.sc.names.borrow_mut().insert(id, x); x
    }
    fn temp(&mut self) -> String { self.tmp += 1; format!(" t{}", self.tmp) }
    // имя ищется в объемлющих функциях; не нашлось — это свойство глобального объекта (window)
    fn resolve(&mut self, s: &str) -> Option<(u32, u32)> {
        let id = self.name(s); let n = self.fs.len();
        for d in 0..n { if let Some(&x) = self.fs[n - 1 - d].sc.names.borrow().get(&id) { return Some((d as u32, x)); } }
        None
    }
    fn load(&mut self, s: &str) {
        match self.resolve(s) { Some((0, x)) => self.e(Op::Load, x), Some((d, x)) => self.e(Op::LoadUp, d << 16 | x), None => { let k = self.name(s); self.f().code.push(Ins { op: Op::GGet, a: k, b: 0 }) } }
    }
    fn store(&mut self, s: &str, keep: bool) {
        let Some((d, x)) = self.resolve(s) else { let k = self.name(s); self.f().code.push(Ins { op: Op::GSet, a: k, b: keep as u32 }); return };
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
                    if ty(x) == "RestElement" {
                        self.e(Op::Dup, 0);
                        let mut n = 0;
                        for y in p["properties"].as_array().unwrap() {
                            if ty(y) == "RestElement" { break; }
                            if tru(&y["computed"]) { self.expr(&y["key"]); }
                            else { let k = match ty(&y["key"]) { "Identifier" => y["key"]["name"].as_str().unwrap().to_string(), _ => match &y["key"]["value"] { Value::String(s) => s.clone(), v => v.to_string() } }; let k = self.konst(K::S(k)); self.e(Op::Const, k); }
                            n += 1;
                        }
                        self.e(Op::MkArr, n); self.e(Op::ObjRest, 0); self.bind(&x["argument"]); continue;
                    }
                    self.e(Op::Dup, 0);
                    if tru(&x["computed"]) { self.expr(&x["key"]); self.e(Op::GetElem, 0); }
                    else { let k = match ty(&x["key"]) { "Identifier" => x["key"]["name"].as_str().unwrap().to_string(), _ => match &x["key"]["value"] { Value::String(s) => s.clone(), v => v.to_string() } }; let k = self.name(&k); self.e(Op::GetProp, k); }
                    self.bind(&x["value"]);
                }
                self.e(Op::Pop, 0);
            }
            "ArrayPattern" => {
                self.e(Op::ArrRest, u32::MAX);
                for (i, x) in p["elements"].as_array().unwrap().iter().enumerate() {
                    if x.is_null() { continue; }
                    self.e(Op::Dup, 0);
                    if ty(x) == "RestElement" { self.e(Op::ArrRest, i as u32); self.bind(&x["argument"]); continue; }
                    self.e(Op::Int, i as u32); self.e(Op::GetElem, 0); self.bind(x);
                }
                self.e(Op::Pop, 0);
            }
            "AssignmentPattern" => { let l = self.label(); self.e(Op::DefJ, l); self.expr(&p["right"]); self.place(l); self.bind(&p["left"]); }
            "MemberExpression" => {
                self.ncls += 1; let t = format!(" mt{}", self.ncls); self.declare(&t); self.store(&t, false);
                self.expr(&p["object"]);
                if tru(&p["computed"]) { self.expr(&p["property"]); self.load(&t); self.e(Op::SetElemP, 0); }
                else { let k = p["property"]["name"].as_str().unwrap_or("").to_string(); let k = if ty(&p["property"]) == "PrivateIdentifier" { format!("\u{1}#{}", k) } else { k }; let k = self.name(&k); self.load(&t); self.e(Op::SetPropP, k); }
            }
            _ => { self.bad(p, false); self.e(Op::Pop, 0); }
        }
    }
    // функция с вынесенным телом: переводится только заглушка (имя, число параметров), тело — при первом вызове
    fn func_lazy(&mut self, node: &Value) -> u32 {
        let fname = node["id"]["name"].as_str().map(String::from).or_else(|| self.fn_name.take()); self.fn_name = None;
        let fname = match fname { Some(n) => self.name(&n), None => u32::MAX };
        let arrow = ty(node) == "ArrowFunctionExpression";
        let strict = self.fs.last().map_or(false, |f| f.strict) || has_use_strict(&node["body"]);
        let ps = node["params"].as_array().unwrap();
        let mut seen: FxHashSet<&str> = FxHashSet::default(); let mut np = 0u32;
        for p in ps { if ty(p) == "Identifier" { if seen.insert(p["name"].as_str().unwrap()) { np += 1 } } else { np += 1 } }
        let rest = ps.last().map_or(false, |p| ty(p) == "RestElement");
        let (gen_, async_) = (tru(&node["generator"]), tru(&node["async"]));
        let src = self.cur_src.clone().expect("нет исходника для ленивой функции");
        let st = (node["start"].as_i64().unwrap() + self.cur_shift) as u32; let en = (node["end"].as_i64().unwrap() + self.cur_shift) as u32;
        self.fns.push(FnOut { nslots: 0, nparams: if rest { np - 1 } else { np }, code: vec![Ins { op: Op::RetU, a: 0, b: 0 }], labels: Vec::new(), args_slot: u32::MAX, sloppy: !strict && !arrow, rest, name: fname, kind: (gen_ as u8) | ((async_ as u8) << 1) });
        let fid = (self.fns.len() - 1) as u32;
        let scope = self.fs.last().unwrap().sc.clone();
        self.lazies.push((fid, LazyInfo { src, start: st, end: en, async_, gen_, arrow, scope }));
        fid
    }
    fn func(&mut self, node: &Value, program: bool) -> u32 {
        if !program && lz_mark(node).is_some() { return self.func_lazy(node); }
        let fname = node["id"]["name"].as_str().map(String::from).or_else(|| self.fn_name.take()); self.fn_name = None;
        let fname = match fname { Some(n) => self.name(&n), None => u32::MAX };
        let body = if program { node } else { &node["body"] };
        let arrow = ty(node) == "ArrowFunctionExpression";
        let strict = self.fs.last().map_or(false, |f| f.strict) || (!tru(&node["expression"]) && has_use_strict(body));
        self.fs.push(FnC { sc: Rc::new(Scope { names: RefCell::new(FxHashMap::default()), strict, arrow, parent: self.fs.last().map(|f| f.sc.clone()) }), nslots: 0, nparams: 0, code: Vec::new(), labels: Vec::new(), loops: Vec::new(), tries: Vec::new(), pending: Vec::new(), args_slot: u32::MAX, strict, arrow, rest: false, kind: if program { 0 } else { (tru(&node["generator"]) as u8) | ((tru(&node["async"]) as u8) << 1) } });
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
        let flags = if arrow { 0 } else { scan_fn(body, false, if program { 4 } else { 7 }) };
        if !arrow && !program && flags & 1 != 0 { let s = self.declare("arguments"); self.f().args_slot = s; }
        if !arrow && !program && flags & 2 != 0 { let s = self.declare(" nt"); self.e(Op::NewTarget, 0); self.e(Op::Store, s); }
        if !arrow && flags & 4 != 0 { let s = self.declare(" this"); self.e(Op::This, 0); self.e(Op::Store, s); }
        if self.f().kind == 3 { self.unsup("async generator"); self.e(Op::Pop, 0); }
        for (i, p) in pats {
            if ty(p) == "RestElement" { self.load(&format!(" p{}", i)); self.bind(&p["argument"]); continue; }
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
        if program { self.last_top = f.sc.names.borrow().iter().map(|(&k, &v)| (k, v)).collect(); }
        self.fns.push(FnOut { nslots: f.nslots, nparams: f.nparams, code: f.code, labels: f.labels.into_iter().map(|l| l.unwrap()).collect(), args_slot: f.args_slot, sloppy: !f.strict && !f.arrow, rest: f.rest, name: fname, kind: f.kind });
        (self.fns.len() - 1) as u32
    }
    // класс переводится в обычные функции: конструктор, методы на prototype, поля через скрытую функцию " iN"
    fn class(&mut self, c: &Value) {
        let pend = self.fn_name.take();
        self.ncls += 1; let n = self.ncls;
        let (cn, sn, inm) = (format!(" c{n}"), format!(" s{n}"), format!(" i{n}"));
        let derived = !c["superClass"].is_null();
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
        let has_init = !fields.is_empty();
        if has_init { self.declare(&inm); }
        self.cls.push((if derived { Some(sn.clone()) } else { None }, if has_init { Some(inm.clone()) } else { None }, false));
        let mut f = ctor.unwrap_or_else(|| if derived {
            json!({"type":"FunctionExpression","params":[{"type":"RestElement","argument":{"type":"Identifier","name":" args"}}],
                "body":{"type":"BlockStatement","body":[{"type":"ExpressionStatement","expression":{"type":"CallExpression","callee":{"type":"Super"},
                "arguments":[{"type":"SpreadElement","argument":{"type":"Identifier","name":" args"}}]}}]}})
        } else { json!({"type":"FunctionExpression","params":[],"body":{"type":"BlockStatement","body":[]}}) });
        if !c["id"].is_null() { f["id"] = c["id"].clone(); } else if let Some(p) = pend { self.fn_name = Some(p); }
        if !derived && has_init {
            let call = json!({"type":"ExpressionStatement","expression":{"type":"CallExpression","callee":{"type":"MemberExpression","object":{"type":"Identifier","name":inm},
                "property":{"type":"Identifier","name":"call"},"computed":false},"arguments":[{"type":"ThisExpression"}]}});
            f["body"]["body"].as_array_mut().unwrap().insert(0, call);
        }
        let fid = self.func(&f, false); self.e(Op::Closure, fid); self.store(&cn, false);
        if ty(c) == "ClassDeclaration" { if let Some(nm) = c["id"]["name"].as_str() { self.load(&cn); self.store(nm, false); } }
        if derived { self.load(&cn); self.load(&sn); self.e(Op::ClsExt, 0); }
        for m in meths {
            let st = tru(&m["static"]); self.cls.last_mut().unwrap().2 = st;
            self.load(&cn); if !st { let k = self.name("prototype"); self.e(Op::GetProp, k); }
            let kind = match m["kind"].as_str() { Some("get") => 1, Some("set") => 2, _ => 0 };
            let key = self.class_key(&m["key"], tru(&m["computed"]));
            if let Some(k) = key { let kn = self.strs[k as usize].trim_start_matches('\u{1}').to_string(); self.fn_name = Some(match kind { 1 => format!("get {kn}"), 2 => format!("set {kn}"), _ => kn }); }
            let fid = self.func(&m["value"], false); self.e(Op::Closure, fid);
            match key { Some(k) => self.f().code.push(Ins { op: Op::InitMeth, a: k, b: kind }), None => self.f().code.push(Ins { op: Op::InitMethE, a: 0, b: kind }) }
            self.e(Op::Pop, 0);
        }
        let def = |m: &Value| json!({"type":"ExpressionStatement","expression":{"type":" Def","obj":{"type":"ThisExpression"},"key":m["key"].clone(),"computed":m["computed"].clone(),
            "value":if m["value"].is_null() { json!({"type":"Identifier","name":"undefined"}) } else { m["value"].clone() }}});
        if has_init {
            self.cls.last_mut().unwrap().2 = false;
            let body: Vec<Value> = fields.iter().map(|m| def(m)).collect();
            let fe = json!({"type":"FunctionExpression","params":[],"body":{"type":"BlockStatement","body":body}});
            let fid = self.func(&fe, false); self.e(Op::Closure, fid); self.store(&inm, false);
        }
        self.cls.last_mut().unwrap().2 = true;
        for m in statics {
            let body = if ty(m) == "StaticBlock" { m["body"].clone() } else { json!([def(m)]) };
            let call = json!({"type":"CallExpression","callee":{"type":"MemberExpression","object":{"type":"FunctionExpression","params":[],"body":{"type":"BlockStatement","body":body}},
                "property":{"type":"Identifier","name":"call"},"computed":false},"arguments":[{"type":"Identifier","name":cn}]});
            self.expr_drop(&call);
        }
        self.cls.pop();
        self.load(&cn);
    }
    // ключ метода/поля: имя (Some) или вычисляемое значение на стеке (None)
    fn class_key(&mut self, k: &Value, computed: bool) -> Option<u32> {
        if computed { self.expr(k); return None; }
        let s = match ty(k) {
            "Identifier" => k["name"].as_str().unwrap_or("?").to_string(),
            "PrivateIdentifier" => format!("\u{1}#{}", k["name"].as_str().unwrap_or("?")),
            "Literal" => match &k["value"] { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), _ => "?".into() },
            _ => "?".into(),
        };
        Some(self.name(&s))
    }
    // объект, в котором ищется super.x: родитель (в static) или его prototype
    fn super_home(&mut self) -> bool {
        let Some((Some(sn), _, st)) = self.cls.last().cloned() else { return false };
        self.load(&sn); if !st { let k = self.name("prototype"); self.e(Op::GetProp, k); }
        true
    }
    // выход из try-областей начиная с from (изнутри наружу): снять обработчик, выполнить finally
    fn exit_tries(&mut self, from: usize) {
        let n = self.f().tries.len();
        for i in (from..n).rev() {
            let saved: Vec<(bool, Value, usize)> = self.f().tries.drain(i..).collect();
            let (h, fin, _) = saved[0].clone();
            if h { self.e(Op::TryPop, 0); }
            if !fin.is_null() { self.stmt(&fin); }
            self.f().tries.extend(saved);
        }
    }
    fn loop_push(&mut self, lx: u32, lc: u32) { let f = self.f(); let name = f.pending.pop(); f.loops.push((name, lx, lc)); }
    fn iter_scope(&mut self, s: &Value) -> Option<Value> {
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
        let mut stmts = if ty(&body) == "BlockStatement" { body["body"].as_array()?.clone() } else { vec![body] };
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
    fn stmt(&mut self, s: &Value) {
        if matches!(ty(s), "ForStatement" | "WhileStatement" | "DoWhileStatement" | "ForInStatement" | "ForOfStatement") {
            if let Some(n) = self.iter_scope(s) { self.stmt(&n); return; }
        }
        match ty(s) {
            "ExpressionStatement" => self.expr_drop(&s["expression"]),
            "VariableDeclaration" => for d in s["declarations"].as_array().unwrap() {
                if !d["init"].is_null() { if let Some(n) = d["id"]["name"].as_str() { self.name_next(&d["init"], n) } self.expr(&d["init"]); self.bind(&d["id"]); }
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
                    if h["param"].is_null() { self.e(Op::Pop, 0) } else { self.bind(&h["param"]) }
                    self.stmt(&h["body"]);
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
                    self.e(Op::Jmp, t)
                } _ => self.bad(s, false) }
            }
            "ClassDeclaration" => { self.class(s); let n = s["id"]["name"].as_str().unwrap_or(" ").to_string(); self.store(&n, false); }
            "FunctionDeclaration" | "EmptyStatement" | "DebuggerStatement" => {}
            _ => self.bad(s, false),
        }
    }
    fn expr_drop(&mut self, e: &Value) {
        match ty(e) {
            "AssignmentExpression" if ty(&e["left"]) == "Identifier" && e["operator"] == "=" => {
                self.name_next(&e["right"], e["left"]["name"].as_str().unwrap()); self.expr(&e["right"]); self.store(e["left"]["name"].as_str().unwrap(), false);
            }
            "UpdateExpression" if ty(&e["argument"]) == "Identifier" => {
                let n = e["argument"]["name"].as_str().unwrap();
                self.load(n); self.e(if e["operator"] == "++" { Op::Inc } else { Op::Dec }, 0); self.store(n, false);
            }
            _ => { self.expr(e); self.e(Op::Pop, 0); }
        }
    }
    fn member_obj_key(&mut self, m: &Value) -> Option<u32> {
        if ty(&m["object"]) == "Super" { if !self.super_home() { self.e(Op::Undef, 0); self.unsup("super"); } } else { self.expr(&m["object"]); }
        if tru(&m["optional"]) { let l = *self.chain.last().unwrap(); self.e(Op::OptJ, l); }
        if tru(&m["computed"]) { self.expr(&m["property"]); None }
        else if ty(&m["property"]) == "PrivateIdentifier" { Some(self.name(&format!("\u{1}#{}", m["property"]["name"].as_str().unwrap_or("?")))) }
        else { Some(self.name(m["property"]["name"].as_str().unwrap_or("?"))) }
    }
    fn args(&mut self, args: &[Value]) {
        for a in args { self.expr(a) }
    }
    // имя для безымянной функции/класса из места, куда её кладут (const f = () => …, { m: function(){} })
    fn name_next(&mut self, v: &Value, n: &str) { if is_fn(ty(v)) || ty(v) == "ClassExpression" { self.fn_name = Some(n.to_string()) } }
    fn has_spread(xs: &[Value]) -> bool { xs.iter().any(|x| ty(x) == "SpreadElement") }
    fn spread_list(&mut self, xs: &[Value]) {
        self.e(Op::MkArr, 0);
        for x in xs {
            if x.is_null() { self.e(Op::Undef, 1); self.e(Op::ArrPush, 0) }
            else if ty(x) == "SpreadElement" { self.expr(&x["argument"]); self.e(Op::ArrSpread, 0) }
            else { self.expr(x); self.e(Op::ArrPush, 0) }
        }
    }
    fn expr(&mut self, e: &Value) {
        match ty(e) {
            "Identifier" => { let n = e["name"].as_str().unwrap(); if n == "undefined" { self.e(Op::Undef, 0) } else { self.load(n) } }
            "Literal" => {
                if e.get("regex").map_or(false, |r| !r.is_null()) { self.regexes.push(e["raw"].as_str().unwrap_or("").to_string()); let k = self.konst(K::S(e["raw"].as_str().unwrap_or("").to_string())); self.e(Op::Regex, k); return; }
                if let Some(b) = e.get("bigint").and_then(|r| r.as_str()) { let v = big_parse(b).unwrap_or(0); let k = self.konst(K::Big(v)); self.e(Op::Const, k); return; }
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
            "ThisExpression" => if self.f().arrow && self.fs.iter().rev().skip_while(|f| f.arrow).next().is_some() { self.load(" this") } else { self.e(Op::This, 0) },
            "TemplateLiteral" => {
                let qs = e["quasis"].as_array().unwrap(); let xs = e["expressions"].as_array().unwrap();
                let cooked = |q: &Value| q["value"]["cooked"].as_str().unwrap_or("").replace('\u{F8FF}', "\\u");
                let k = self.konst(K::S(cooked(&qs[0]))); self.e(Op::Const, k);
                for (i, x) in xs.iter().enumerate() {
                    self.expr(x); self.e(Op::Bin, 0);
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
                    if ty(&e["left"]) == "PrivateIdentifier" { let k = self.konst(K::S(format!("\u{1}#{}", e["left"]["name"].as_str().unwrap_or("?")))); self.e(Op::Const, k); } else { self.expr(&e["left"]); }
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
                if matches!(op, "&&=" | "||=" | "??=") {
                    let jop = match op { "&&=" => Op::JFK, "||=" => Op::JTK, _ => Op::JNK };
                    if ty(t) == "MemberExpression" {
                        let k = self.member_obj_key(t); let l1 = self.label(); let l2 = self.label();
                        match k { Some(k) => { self.e(Op::Dup, 0); self.e(Op::GetProp, k); } None => { self.e(Op::Dup2, 0); self.e(Op::GetElem, 0); } }
                        self.e(jop, l1);
                        self.expr(&e["right"]);
                        match k { Some(k) => self.e(Op::SetProp, k), None => self.e(Op::SetElem, 0) }
                        self.e(Op::Jmp, l2); self.place(l1);
                        self.e(Op::Nip, 0); if k.is_none() { self.e(Op::Nip, 0); }
                        self.place(l2); return;
                    }
                    if ty(t) != "Identifier" { self.expr(&e["right"]); self.unsup("logical-assign-member"); return; }
                    let n = t["name"].as_str().unwrap(); let l = self.label();
                    self.load(n); self.e(jop, l);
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
                "typeof" if ty(&e["argument"]) == "Identifier" && self.resolve(e["argument"]["name"].as_str().unwrap()).is_none() && e["argument"]["name"] != "undefined" => {
                    let k = self.name(e["argument"]["name"].as_str().unwrap()); self.f().code.push(Ins { op: Op::GGet, a: k, b: 1 }); self.e(Op::Un, 36)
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
                if ty(c) == "Super" {
                    let Some((Some(sn), init, _)) = self.cls.last().cloned() else { for a in args { self.expr(a) } self.unsup("super-call"); return; };
                    self.e(Op::This, 0); self.load(&sn);
                    if Self::has_spread(args) { self.spread_list(args); self.f().code.push(Ins { op: Op::SuperCall, a: 0, b: 1 }); } else { self.args(args); self.e(Op::SuperCall, args.len() as u32); }
                    if let Some(i) = init { self.e(Op::Dup, 0); self.load(&i); self.e(Op::CallM, 0); self.e(Op::Pop, 0); }
                    return;
                }
                let method = ty(e) == "CallExpression" && ty(c) == "MemberExpression";
                if method && ty(&c["object"]) == "Super" {
                    self.e(Op::This, 0);
                    match self.member_obj_key(c) { Some(k) => self.e(Op::GetProp, k), None => self.e(Op::GetElem, 0) }
                } else if method {
                    match self.member_obj_key(c) { Some(k) => self.e(Op::MethodGet, k), None => self.e(Op::MethodGetE, 0) }
                } else { self.expr(c); }
                if tru(&e["optional"]) { let l = *self.chain.last().unwrap(); self.f().code.push(Ins { op: Op::OptJ, a: l, b: method as u32 }); }
                let op = if ty(e) == "NewExpression" { Op::New } else if method { Op::CallM } else { Op::Call };
                if Self::has_spread(args) { self.spread_list(args); self.f().code.push(Ins { op, a: 0, b: 1 }); }
                else { self.args(args); self.e(op, args.len() as u32); }
            }
            "FunctionExpression" if e["id"]["name"].is_string() && e.get(" selfb").is_none() && self_ref(e) => {
                // имя функции-выражения видно внутри неё: (function(){ var f = function f(){..}; return f })()
                let n = e["id"]["name"].clone(); let mut inner = e.clone(); inner[" selfb"] = json!(true);
                let w = json!({"type":"CallExpression","arguments":[],"callee":{"type":"FunctionExpression","params":[],"body":{"type":"BlockStatement","body":[
                    {"type":"VariableDeclaration","kind":"var","declarations":[{"type":"VariableDeclarator","id":{"type":"Identifier","name":n},"init":inner}]},
                    {"type":"ReturnStatement","argument":{"type":"Identifier","name":n}}]}}});
                self.expr(&w)
            }
            "FunctionExpression" | "ArrowFunctionExpression" => { let fid = self.func(e, false); self.e(Op::Closure, fid) }
            "ClassExpression" => self.class(e),
            "AwaitExpression" => { self.expr(&e["argument"]); self.e(Op::Yield, 0); }
            "YieldExpression" => { if e["argument"].is_null() { self.e(Op::Undef, 0) } else { self.expr(&e["argument"]) } self.e(if tru(&e["delegate"]) { Op::YieldStar } else { Op::Yield }, 0); }
            "ArrayExpression" => {
                let xs = e["elements"].as_array().unwrap();
                if Self::has_spread(xs) { self.spread_list(xs); return; }
                for x in xs { if x.is_null() { self.e(Op::Undef, 1) } else if ty(x) == "SpreadElement" { self.expr(&x["argument"]); self.unsup("spread") } else { self.expr(x) } }
                self.e(Op::MkArr, xs.len() as u32);
            }
            "ObjectExpression" => {
                self.e(Op::NewObj, 0);
                for p in e["properties"].as_array().unwrap() {
                    if ty(p) == "SpreadElement" { self.expr(&p["argument"]); self.e(Op::ObjSpread, 0); continue; }
                    let k = &p["key"];
                    if tru(&p["computed"]) {
                        self.expr(k); self.expr(&p["value"]);
                        match p["kind"].as_str() { Some("get") => self.e(Op::InitAccE, 0), Some("set") => self.e(Op::InitAccE, 1), _ => self.e(Op::InitElem, 0) }
                        continue;
                    }
                    let key = match ty(k) {
                        "Identifier" => k["name"].as_str().unwrap().to_string(),
                        "Literal" => match &k["value"] { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), _ => "?".into() },
                        _ => "?".into(),
                    };
                    let kid = self.name(&key); if p["kind"] == "init" { self.name_next(&p["value"], &key) } self.expr(&p["value"]);
                    match p["kind"].as_str() {
                        Some("get") => self.f().code.push(Ins { op: Op::InitAcc, a: kid, b: 0 }),
                        Some("set") => self.f().code.push(Ins { op: Op::InitAcc, a: kid, b: 1 }),
                        _ => self.e(Op::InitProp, kid),
                    }
                }
            }
            " Def" => {
                self.expr(&e["obj"]);
                match self.class_key(&e["key"], tru(&e["computed"])) {
                    Some(k) => { self.expr(&e["value"]); self.e(Op::InitProp, k) }
                    None => { self.expr(&e["value"]); self.e(Op::InitElem, 0) }
                }
            }
            "PrivateInExpression" => {
                let k = self.konst(K::S(format!("\u{1}#{}", e["left"]["name"].as_str().unwrap_or("?")))); self.e(Op::Const, k);
                self.expr(&e["right"]); self.e(Op::Bin, opi("in").unwrap());
            }
            "MetaProperty" if e["meta"]["name"] == "new" => { let id = self.name(" nt"); if self.fs.iter().any(|f| f.sc.names.borrow().contains_key(&id)) { self.load(" nt") } else { self.e(Op::Undef, 0) } }
            "MetaProperty" | "Super" | "ImportExpression" => { self.e(Op::Undef, 0); self.unsup(ty(e).to_string().as_str()); }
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

struct Code { seq: Vec<u32>, rules: Vec<(u32, u32)>, base: u32, ins: Vec<Ins> }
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
enum V { U, H, N, B(bool), F(f64), S(Rc<str>), A(Rc<RefCell<Vec<V>>>), O(Rc<RefCell<Obj>>), C(Rc<Clo>), Nat(Nat), It(Rc<RefCell<(Vec<V>, usize)>>), Re(Rc<ReObj>),
    Sym(u32), Acc(Rc<(V, V)>), Big(Rc<i128>) }
// объект: свойства в порядке добавления, прототип, особый вид; hidden — неперечисляемые ключи
// свойства объекта: список по порядку добавления; у больших объектов поверх него строится хэш-индекс
#[derive(Default)]
struct Props { v: Vec<(u32, V)>, idx: Option<Box<FxHashMap<u32, u32>>> }
impl std::ops::Deref for Props { type Target = Vec<(u32, V)>; fn deref(&self) -> &Vec<(u32, V)> { &self.v } }
impl Props {
    const BIG: usize = 24;
    fn from_vec(v: Vec<(u32, V)>) -> Props { let mut p = Props { v, idx: None }; p.reindex(); p }
    fn reindex(&mut self) { self.idx = if self.v.len() >= Self::BIG { Some(Box::new(self.v.iter().enumerate().map(|(i, x)| (x.0, i as u32)).collect())) } else { None }; }
    #[inline] fn pos(&self, k: u32) -> Option<usize> { match &self.idx { Some(m) => m.get(&k).map(|&i| i as usize), None => self.v.iter().position(|x| x.0 == k) } }
    #[inline] fn at(&self, k: u32) -> Option<&(u32, V)> { self.pos(k).map(|i| &self.v[i]) }
    #[inline] fn at_mut(&mut self, k: u32) -> Option<&mut (u32, V)> { match self.pos(k) { Some(i) => Some(&mut self.v[i]), None => None } }
    // значение по номеру места (ключ менять нельзя)
    #[inline] fn val_mut(&mut self, i: usize) -> &mut V { &mut self.v[i].1 }
    fn push(&mut self, x: (u32, V)) { let n = self.v.len() as u32; let k = x.0; self.v.push(x); match &mut self.idx { Some(m) => { m.insert(k, n); } None => if self.v.len() == Self::BIG { self.reindex(); } } }
    fn retain(&mut self, f: impl FnMut(&(u32, V)) -> bool) { self.v.retain(f); self.reindex(); }
}
struct Obj { props: Props, proto: V, kind: Kind, hidden: Vec<u32> }
enum Kind { Plain, Fn(Nat), Bound(Rc<(V, V, Vec<V>)>), NatD(Nat, Rc<Vec<V>>), Promise(Rc<RefCell<Prom>>), Map(MapData), Set(MapData), Iter(Vec<V>, usize), Date(f64), Err, Prim(V), Buf(Bytes), Typed(TA), DView(TA), Gen(Rc<RefCell<GenSt>>) }
#[derive(Clone)]
struct Protos { object: V, function: V, array: V, string: V, number: V, boolean: V, bigint: V, regexp: V, symbol: V, map: V, set: V, iter: V, date: V, promise: V, genp: V, errs: Vec<V>, typed: Vec<V> }
#[derive(Default, Clone, Copy)]
struct KK { message: u32, name: u32, prototype: u32, constructor: u32, tostring: u32, valueof: u32, iter: u32, next: u32, value: u32, done: u32,
    get: u32, set: u32, enumerable: u32, configurable: u32, writable: u32, tojson: u32, tostringtag: u32, proto: u32 }
include!("../jsvm_lib.rs");
include!("../jsvm_async.rs");
include!("../jsvm_typed.rs");
include!("../jsvm_host.rs");
include!("../jsvm_date.rs");
include!("../jsvm_gen.rs");
// выражение: исходник хранится всегда, разобранный вид строится при первом использовании и общий у всех копий одного литерала
type ReCell = Rc<std::cell::OnceCell<Result<jsre::Regex, String>>>;
struct ReObj { pat: Rc<str>, flags: Rc<str>, comp: ReCell, last: std::cell::Cell<usize>, obj: std::cell::OnceCell<Rc<RefCell<Obj>>> }
struct Clo { fid: u32, env: Rc<Frame>, obj: std::cell::OnceCell<Rc<RefCell<Obj>>> }
struct Frame { s: UnsafeCell<Vec<V>>, up: Option<Rc<Frame>>, this: V }

#[inline(always)] fn heap(v: &V) -> bool { matches!(v, V::S(_) | V::A(_) | V::O(_) | V::C(_) | V::It(_) | V::Re(_) | V::Acc(_) | V::Big(_)) }
#[inline(always)] fn drop_v(v: V) { if heap(&v) { drop(v) } else { std::mem::forget(v) } }
#[inline(always)] fn set_v(x: &mut V, r: V) { if heap(x) { *x = r } else { unsafe { std::ptr::write(x, r) } } }
fn truthy(v: &V) -> bool { match v { V::U | V::H | V::N => false, V::B(b) => *b, V::F(f) => *f != 0.0 && !f.is_nan(), V::S(s) => !s.is_empty(), V::Big(b) => **b != 0, _ => true } }
// число в строку по правилам JS (кратчайшие цифры, экспонента вне 1e-7..1e21)
fn num_str(f: f64) -> String {
    if f.is_nan() { return "NaN".into(); } if f.is_infinite() { return if f > 0.0 { "Infinity".into() } else { "-Infinity".into() }; }
    if f == 0.0 { return "0".into(); }
    if f == f.trunc() && f.abs() < 1e15 { return format!("{}", f as i64); }
    let e = format!("{:e}", f.abs()); let (m, ex) = e.split_once('e').unwrap();
    let digits: String = m.chars().filter(|c| *c != '.').collect(); let k = digits.len() as i32; let n = ex.parse::<i32>().unwrap() + 1;
    let body = if k <= n && n <= 21 { format!("{}{}", digits, "0".repeat((n - k) as usize)) }
        else if 0 < n && n <= 21 { format!("{}.{}", &digits[..n as usize], &digits[n as usize..]) }
        else if -6 < n && n <= 0 { format!("0.{}{}", "0".repeat((-n) as usize), digits) }
        else { let x = n - 1; format!("{}{}e{}{}", &digits[..1], if k > 1 { format!(".{}", &digits[1..]) } else { String::new() }, if x < 0 { "-" } else { "+" }, x.abs()) };
    if f < 0.0 { format!("-{}", body) } else { body }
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
        V::S(s) => s.clone(), V::F(f) => num_str(*f).into(), V::U | V::H => "undefined".into(), V::N => "null".into(),
        V::B(b) => (if *b { "true" } else { "false" }).into(),
        V::A(a) => a.borrow().iter().map(|x| match x { V::U | V::H | V::N => "".to_string(), x => to_s(x).to_string() }).collect::<Vec<_>>().join(",").into(),
        V::Big(b) => b.to_string().into(), V::O(_) => "[object Object]".into(), V::Re(r) => format!("/{}/{}", r.pat, r.flags).into(), V::Sym(_) => "Symbol()".into(), _ => "function".into(),
    }
}
fn to_n(v: &V) -> f64 {
    match v { V::F(f) => *f, V::B(b) => if *b { 1.0 } else { 0.0 }, V::N => 0.0, V::S(s) => str_to_num(s), V::A(_) => str_to_num(&to_s(v)), V::Big(b) => **b as f64, _ => f64::NAN }
}
fn i32_(v: &V) -> i32 { let f = to_n(v); if !f.is_finite() { 0 } else { (f.trunc() as i64 as u64 & 0xffff_ffff) as u32 as i32 } }
// == между примитивами (объекты сюда приходят уже приведёнными)
fn loose_eq(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::U | V::N, V::U | V::N) => true, (V::U | V::N, _) | (_, V::U | V::N) => false,
        (V::B(_), _) => loose_eq(&V::F(to_n(a)), b), (_, V::B(_)) => loose_eq(a, &V::F(to_n(b))),
        (V::F(_), V::S(_)) | (V::S(_), V::F(_)) => to_n(a) == to_n(b),
        (V::Big(x), V::F(y)) | (V::F(y), V::Big(x)) => **x as f64 == *y,
        (V::Big(x), V::S(y)) | (V::S(y), V::Big(x)) => big_parse(y.trim()).map_or(false, |v| v == **x),
        _ => seq_eq(a, b),
    }
}
fn seq_eq(a: &V, b: &V) -> bool {
    match (a, b) {
        (V::U, V::U) | (V::N, V::N) => true, (V::B(x), V::B(y)) => x == y, (V::F(x), V::F(y)) => x == y,
        (V::S(x), V::S(y)) => x == y, (V::A(x), V::A(y)) => Rc::ptr_eq(x, y), (V::O(x), V::O(y)) => Rc::ptr_eq(x, y),
        (V::C(x), V::C(y)) => Rc::ptr_eq(x, y), (V::Re(x), V::Re(y)) => Rc::ptr_eq(x, y), (V::Nat(x), V::Nat(y)) => x == y, (V::Sym(x), V::Sym(y)) => x == y, (V::Big(x), V::Big(y)) => x == y, _ => false,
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
    if matches!(a, V::Big(_)) || matches!(b, V::Big(_)) { if let Some(r) = big_bin(op, a, b) { return r; } }
    match op {
        0 => match (a, b) { (V::S(_), _) | (_, V::S(_)) => { let mut s = String::with_capacity(32); push_s(&mut s, a); push_s(&mut s, b); V::S(s.into()) }, _ => V::F(to_n(a) + to_n(b)) },
        1 => V::F(to_n(a) - to_n(b)), 2 => V::F(to_n(a) * to_n(b)), 3 => V::F(to_n(a) / to_n(b)), 4 => V::F(to_n(a) % to_n(b)),
        41 => V::F(to_n(a).powf(to_n(b))),
        5..=8 => {
            let r = if let (V::S(x), V::S(y)) = (a, b) { let o = x.cmp(y); match op { 5 => o.is_lt(), 6 => o.is_gt(), 7 => o.is_le(), _ => o.is_ge() } }
                else { let (x, y) = (to_n(a), to_n(b)); match op { 5 => x < y, 6 => x > y, 7 => x <= y, _ => x >= y } };
            V::B(r)
        }
        9 => V::B(loose_eq(a, b)),
        10 => V::B(!truthy(&binop_slow(9, a, b))), 11 => V::B(seq_eq(a, b)), 12 => V::B(!seq_eq(a, b)),
        13 => V::F((i32_(a) & i32_(b)) as f64), 14 => V::F((i32_(a) | i32_(b)) as f64), 15 => V::F((i32_(a) ^ i32_(b)) as f64),
        16 => V::F(i32_(a).wrapping_shl(i32_(b) as u32 & 31) as f64), 17 => V::F((i32_(a) >> (i32_(b) as u32 & 31)) as f64),
        18 => V::F(((i32_(a) as u32) >> (i32_(b) as u32 & 31)) as f64),
        _ => V::U,
    }
}

// BigInt: 128 бит хватает для всего, что делает YouTube (64-битные поля protobuf)
fn big_parse(s: &str) -> Option<i128> {
    let t: String = s.trim().trim_end_matches('n').chars().filter(|c| *c != '_').collect();
    let (neg, t) = if let Some(r) = t.strip_prefix('-') { (true, r.to_string()) } else { (false, t.trim_start_matches('+').to_string()) };
    let l = t.to_ascii_lowercase();
    let v = if let Some(h) = l.strip_prefix("0x") { u128::from_str_radix(h, 16).ok()? as i128 } else if let Some(o) = l.strip_prefix("0o") { i128::from_str_radix(o, 8).ok()? }
        else if let Some(b) = l.strip_prefix("0b") { i128::from_str_radix(b, 2).ok()? } else if l.is_empty() { 0 } else { l.parse::<i128>().ok()? };
    Some(if neg { v.wrapping_neg() } else { v })
}
fn big_of(v: &V) -> Option<i128> {
    match v { V::Big(b) => Some(**b), V::B(b) => Some(*b as i128), V::F(f) if f.is_finite() && *f == f.trunc() => Some(*f as i128), V::S(s) => big_parse(s), _ => None }
}
fn big_bin(op: u32, a: &V, b: &V) -> Option<V> {
    let big = |x: i128| V::Big(Rc::new(x));
    match op {
        0 if matches!(a, V::S(_)) || matches!(b, V::S(_)) => None,
        5..=8 => { let (x, y) = (big_of(a).map(|v| v as f64).unwrap_or_else(|| to_n(a)), big_of(b).map(|v| v as f64).unwrap_or_else(|| to_n(b)));
            if let (Some(p), Some(q)) = (big_of(a), big_of(b)) { return Some(V::B(match op { 5 => p < q, 6 => p > q, 7 => p <= q, _ => p >= q })); }
            Some(V::B(match op { 5 => x < y, 6 => x > y, 7 => x <= y, _ => x >= y })) }
        9 | 10 | 11 | 12 => None,
        _ => {
            let (x, y) = (big_of(a)?, big_of(b)?);
            Some(match op {
                0 => big(x.wrapping_add(y)), 1 => big(x.wrapping_sub(y)), 2 => big(x.wrapping_mul(y)),
                3 => big(if y == 0 { 0 } else { x.wrapping_div(y) }), 4 => big(if y == 0 { 0 } else { x.wrapping_rem(y) }),
                41 => big(x.wrapping_pow(y.clamp(0, 127) as u32)),
                13 => big(x & y), 14 => big(x | y), 15 => big(x ^ y),
                16 => big(if y >= 0 { x.wrapping_shl(y.min(127) as u32) } else { x >> (-y).min(127) as u32 }),
                17 => big(if y >= 0 { x >> y.min(127) as u32 } else { x.wrapping_shl((-y).min(127) as u32) }),
                _ => return None,
            })
        }
    }
}
fn big_as_n(bits: f64, x: i128, signed: bool) -> i128 {
    let n = bits.max(0.0) as u32;
    if n == 0 { return 0; } if n >= 127 { return x; }
    let m = (1i128 << n) - 1; let u = x & m;
    if signed && n > 0 && (u >> (n - 1)) & 1 == 1 { u - (1i128 << n) } else { u }
}

struct FnRt { seg: u32, start: u32, nslots: u32, nparams: u32, labels: Vec<u32>, leaf: bool, args_slot: u32, sloppy: bool, rest: bool, name: u32, kind: u8, lazy: bool }

struct VM {
    segs: Vec<Box<Code>>, fns: Vec<Box<FnRt>>, consts: Vec<V>, gcache: Vec<u32>, scripts: Vec<Rc<Frame>>,
    keys: Vec<Rc<str>>, key_id: FxHashMap<Rc<str>, u32>, k_length: u32,
    st: Vec<V>, out: String, steps: u64, exc: Option<V>, pool: Vec<Vec<V>>, re_lit: Vec<Option<ReCell>>,
    pr: Protos, kk: KK, global: V, arr_props: FxHashMap<usize, (Weak<RefCell<Vec<V>>>, Vec<(u32, V)>)>, arr_props_gc: usize,
    n_setters: usize, new_target: bool, rng: u64, sym_n: u32, lp: Loop, cur_data: Option<Rc<Vec<V>>>,
    host: Host, last_exc: Option<V>, dbg_key: u32, dbg_fn: Vec<u32>, dbg_on: bool, nat_names: std::collections::HashMap<Nat, u32>,
    ylds: Vec<*const Yielder<GIn, V>>, gen_bypass: bool, gen_ret: Option<V>, costacks: Vec<DefaultStack>, genstacks: Vec<Vec<V>>, tpl: FxHashMap<u32, V>, cur_nt: V, stk_lo: usize, scache: Option<(Rc<str>, Option<Rc<[u16]>>)>,
}

impl VM {
    fn key(&mut self, s: Rc<str>) -> u32 {
        if let Some(&i) = self.key_id.get(&s) { return i; }
        let i = self.keys.len() as u32; self.keys.push(s.clone()); self.key_id.insert(s, i); i
    }
    fn elem_key(&mut self, k: &V) -> Result<usize, u32> {
        match k {
            V::F(f) if *f >= 0.0 && *f == f.trunc() && *f < 4.0e9 => Ok(*f as usize),
            V::Sym(k) => Err(*k),
            V::S(s) if is_index(s) => Ok(s.parse().unwrap()),
            V::O(_) | V::A(_) => { let s = self.to_str(k); Err(self.key(s)) }
            v => { let s = to_s(v); Err(self.key(s)) }
        }
    }
    fn dbg_ctx(&self, prev: u32) -> String {
        let names: Vec<String> = self.dbg_fn.iter().rev().take(8).map(|&i| { let n = self.fns[i as usize].name; format!("{}#{}", if (n as usize) < self.keys.len() { &*self.keys[n as usize] } else { "?" }, i) }).collect();
        format!(" [до этого читали {:?}; стек {}]", &*self.keys[prev as usize], names.join(" < "))
    }
    fn get_prop(&mut self, o: &V, k: u32) -> V {
        let prev = std::mem::replace(&mut self.dbg_key, k);
        match o {
            V::O(m) => {
                let r = { let mb = m.borrow(); mb.props.at(k).map(|(_, v)| v.clone()) };
                match r {
                    Some(V::Acc(a)) => self.call_getter(a.0.clone(), o),
                    Some(v) => v,
                    None => {
                        let p = { let mb = m.borrow(); if k == self.k_length { if let Kind::Prim(V::S(s)) = &mb.kind { return V::F(s.encode_utf16().count() as f64); } }
                            if let Kind::Typed(t) = &mb.kind { let ks = &self.keys[k as usize]; if is_index(ks) { return t.get(ks.parse().unwrap_or(usize::MAX)); } } mb.proto.clone() };
                        self.lookup(p, k, o)
                    }
                }
            }
            V::A(a) => {
                if k == self.k_length { return V::F(a.borrow().len() as f64); }
                let t = &self.keys[k as usize];
                if t.as_bytes().first().map_or(false, |b| b.is_ascii_digit()) && is_index(t) { let i: usize = t.parse().unwrap(); return a.borrow().get(i).map_or(V::U, unh); }
                if let Some(ps) = self.arr_extra(a) { if let Some((_, v)) = ps.iter().find(|(x, _)| *x == k) { let v = v.clone(); return if let V::Acc(acc) = v { self.call_getter(acc.0.clone(), o) } else { v }; } }
                let p = self.pr.array.clone(); self.lookup(p, k, o)
            }
            V::S(s) => {
                if k == self.k_length { return V::F(if s.is_ascii() { s.len() } else { s.encode_utf16().count() } as f64); }
                let t = &self.keys[k as usize];
                if t.as_bytes().first().map_or(false, |b| b.is_ascii_digit()) && is_index(t) {
                    let i: usize = t.parse().unwrap();
                    return if s.is_ascii() { s.get(i..i + 1).map_or(V::U, |c| V::S(c.into())) } else { s.encode_utf16().nth(i).map_or(V::U, |u| mkstr(&[u])) };
                }
                let p = self.pr.string.clone(); self.lookup(p, k, o)
            }
            V::C(c) => {
                if k == self.kk.prototype { return self.fn_prototype(c); }
                let p = match c.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.function.clone() };
                let r = self.lookup(p, k, o);
                if matches!(r, V::U) && k == self.k_length { return V::F(self.fns[c.fid as usize].nparams as f64); }
                if k == self.kk.name && c.obj.get().map_or(true, |m| !m.borrow().props.pos(k).is_some()) { let n = self.fns[c.fid as usize].name; return V::S(if n == u32::MAX { "".into() } else { self.keys[n as usize].clone() }); }
                r
            }
            V::Re(r) => match &*self.keys[k as usize] {
                "lastIndex" => V::F(r.last.get() as f64),
                "source" => V::S(r.pat.clone()), "flags" => V::S(r.flags.clone()), "global" => V::B(r.flags.contains('g')),
                "ignoreCase" => V::B(r.flags.contains('i')), "multiline" => V::B(r.flags.contains('m')), "sticky" => V::B(r.flags.contains('y')), "unicode" => V::B(r.flags.contains('u')),
                _ => { let p = match r.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.regexp.clone() }; self.lookup(p, k, o) }
            },
            V::Nat(n) if k == self.kk.name || k == self.k_length => {
                if k == self.kk.name { if let Some(&nk) = self.nat_names.get(n) { return V::S(self.keys[nk as usize].clone()); } }
                let p = self.proto_of(o); let r = self.lookup(p, k, o);
                if matches!(r, V::U) { if k == self.kk.name { V::S("".into()) } else { V::F(0.0) } } else { r }
            }
            V::U | V::N => {
                let mut msg = format!("Cannot read properties of {} (reading '{}')", if matches!(o, V::U) { "undefined" } else { "null" }, self.key_disp(k));
                if self.dbg_on { msg += &self.dbg_ctx(prev); }
                self.throw_err(1, &msg)
            }
            _ => { let p = self.proto_of(o); self.lookup(p, k, o) }
        }
    }
    fn key_disp(&self, k: u32) -> String { if self.sym_key(k) { format!("Symbol({})", self.sym_desc(k)) } else { self.keys[k as usize].to_string() } }
    fn lookup(&mut self, mut p: V, k: u32, recv: &V) -> V {
        for _ in 0..10000 {
            let nx = match &p {
                V::O(m) => {
                    let mb = m.borrow();
                    if let Some((_, v)) = mb.props.at(k) { let v = v.clone(); drop(mb); return match v { V::Acc(a) => self.call_getter(a.0.clone(), recv), v => v }; }
                    mb.proto.clone()
                }
                V::C(c) => match c.obj.get() { Some(m) => V::O(m.clone()), None => self.pr.function.clone() },
                _ => return V::U,
            };
            p = nx;
        }
        V::U
    }
    fn call_setter(&mut self, s: V, recv: &V, v: V) { if matches!(s, V::U) { return; } let _ = self.call_fn(&s, recv.clone(), vec![v]); }
    fn set_prop(&mut self, o: &V, k: u32, v: V) {
        match o {
            V::O(m) => {
                let acc = {
                    let mut mb = m.borrow_mut();
                    let fz = !mb.hidden.is_empty() && mb.hidden.contains(&FROZEN);
                    match mb.props.at_mut(k) { Some(x) => { if let V::Acc(a) = &x.1 { Some(a.1.clone()) } else { if !fz { x.1 = v; } return; } } None => None }
                };
                if let Some(st) = acc { self.call_setter(st, o, v); return; }
                if self.n_setters > 0 || k == self.kk.proto { if let Some(st) = self.find_setter(o, k) { self.call_setter(st, o, v); return; } }
                let mut mb = m.borrow_mut(); if !mb.hidden.is_empty() && mb.hidden.contains(&NOEXT) { return; } mb.props.push((k, v));
            }
            V::A(a) => {
                if k == self.k_length {
                    let n = self.num(&v); if n < 0.0 || n != n.trunc() || n > 4.0e9 { self.throw_err(2, "Invalid array length"); return; }
                    a.borrow_mut().resize(n as usize, V::H); return;
                }
                let t = &self.keys[k as usize];
                if is_index(t) { let i: usize = t.parse().unwrap(); let mut ab = a.borrow_mut(); if i >= ab.len() { ab.resize(i + 1, V::H); } ab[i] = v; return; }
                let a = a.clone(); self.arr_set_extra(&a, k, v);
            }
            V::C(c) => { if k == self.kk.prototype { self.define_own(o, k, v, true); return; } let m = self.fobj(c); let mo = V::O(m); self.set_prop(&mo, k, v) }
            V::Re(r) if &*self.keys[k as usize] == "lastIndex" => r.last.set(to_n(&v).max(0.0) as usize),
            V::Re(r) => { let m = self.reobj(r); let mo = V::O(m); self.set_prop(&mo, k, v) }
            V::U | V::N => {
                let msg = format!("Cannot set properties of {} (setting '{}')", if matches!(o, V::U) { "undefined" } else { "null" }, self.key_disp(k));
                self.throw_err(1, &msg);
            }
            _ => {}
        }
    }
    fn init_acc(&mut self, o: &V, k: u32, set: u32, f: V) {
        let fo; let o = if let V::C(c) = o { fo = V::O(self.fobj(c)); &fo } else { o };
        let V::O(m) = o else { return };
        let mut mb = m.borrow_mut();
        let old = mb.props.pos(k);
        let (g, st) = match old.map(|i| &mb.props[i].1) { Some(V::Acc(a)) => (a.0.clone(), a.1.clone()), _ => (V::U, V::U) };
        let acc = if set == 1 { self.n_setters += 1; (g, f) } else { (f, st) };
        let nv = V::Acc(Rc::new(acc));
        match old { Some(i) => *mb.props.val_mut(i) = nv, None => mb.props.push((k, nv)) }
    }
    fn get_elem(&mut self, o: &V, k: &V) -> V {
        match (o, self.elem_key(k)) {
            (V::A(a), Ok(i)) => a.borrow().get(i).map_or(V::U, unh),
            (V::S(s), Ok(i)) => s.encode_utf16().nth(i).map_or(V::U, |u| V::S(String::from_utf16_lossy(&[u]).into())),
            (V::O(m), Ok(i)) if matches!(m.borrow().kind, Kind::Typed(_)) => { if let Kind::Typed(t) = &m.borrow().kind { t.get(i) } else { V::U } }
            (_, Ok(i)) => { let k = self.key(i.to_string().into()); self.get_prop(o, k) }
            (_, Err(k)) => self.get_prop(o, k),
        }
    }
    #[inline(always)]
    fn get_elem_fast(&mut self, o: &V, k: &V) -> V {
        match (o, k) {
            (V::A(arr), V::F(x)) if *x >= 0.0 && *x == x.trunc() && *x < 4.0e9 => arr.borrow().get(*x as usize).map_or(V::U, unh),
            _ => self.get_elem(o, k),
        }
    }
    #[inline(always)]
    fn set_elem_fast(&mut self, o: &V, k: &V, v: V) {
        match (o, k) {
            (V::A(arr), V::F(x)) if *x >= 0.0 && *x == x.trunc() && *x < 4.0e9 => {
                let i = *x as usize; let mut arr = arr.borrow_mut();
                if i < arr.len() { set_v(&mut arr[i], v) } else { arr.resize(i + 1, V::H); arr[i] = v; }
            }
            _ => self.set_elem(o, k, v),
        }
    }
    fn set_elem(&mut self, o: &V, k: &V, v: V) {
        match (o, self.elem_key(k)) {
            (V::A(a), Ok(i)) => { let mut a = a.borrow_mut(); if i >= a.len() { a.resize(i + 1, V::H); } a[i] = v; }
            (V::O(m), Ok(i)) if matches!(m.borrow().kind, Kind::Typed(_)) => { let t = if let Kind::Typed(t) = &m.borrow().kind { t.clone() } else { unreachable!() }; let x = self.num(&v); t.set(i, x); }
            (_, Ok(i)) => { let k = self.key(i.to_string().into()); self.set_prop(o, k, v) }
            (_, Err(k)) => self.set_prop(o, k, v),
        }
    }
    // перевести тело отложенной функции (первый вызов): текст разбирается заново, переводится в своих областях имён
    #[cold]
    fn compile_lazy(&mut self, fid: u32) {
        let Some(info) = self.host.lazy.remove(&fid) else { return };
        let Some(mut cp) = self.host.comp.take() else { return };
        let text = &info.src[info.start as usize..info.end as usize];
        let head = if info.arrow { "(" } else if text.starts_with('(') {
            match (info.async_, info.gen_) { (false, false) => "(function", (false, true) => "(function*", (true, false) => "(async function", (true, true) => "(async function*" }
        } else { "(" };
        let w = format!("{}{})", head, text);
        let thr = self.host.lazy_thr;
        let tree = parse_tree_opt(&w, thr, true);
        let mut node: Option<&Value> = tree.as_ref().and_then(|t| t["body"].get(0)).map(|s| &s["expression"]);
        while let Some(n) = node { if ty(n) == "ParenthesizedExpression" { node = Some(&n["expression"]) } else { break } }
        let Some(node) = node.filter(|n| is_fn(ty(n))) else { self.host.comp = Some(cp); return };
        cp.cur_src = Some(info.src.clone());
        cp.cur_shift = info.start as i64 - head.len() as i64;
        // стек областей имён: от самой внешней к ближайшей
        let mut chain = Vec::new(); let mut sc = Some(info.scope.clone());
        while let Some(x) = sc { sc = x.parent.clone(); chain.push(x); }
        let saved = std::mem::take(&mut cp.fs);
        for x in chain.into_iter().rev() {
            cp.fs.push(FnC { strict: x.strict, arrow: x.arrow, sc: x, nslots: 0, nparams: 0, code: Vec::new(), labels: Vec::new(), loops: Vec::new(), tries: Vec::new(), pending: Vec::new(), args_slot: u32::MAX, rest: false, kind: 0 });
        }
        for i in cp.strs.len()..self.keys.len() { let s = self.keys[i].to_string(); cp.str_id.insert(s.clone(), i as u32); cp.strs.push(s); }
        let f0 = cp.fns.len();
        let nfid = cp.func(node, false);
        cp.fs = saved;
        let mut stat = std::mem::take(&mut self.host.stat);
        install(self, &mut cp, f0, false, false, &mut stat);
        self.host.stat = stat;
        let nf = &self.fns[nfid as usize];
        let (seg, start, nslots, nparams, leaf, args_slot, sloppy, rest, kind) = (nf.seg, nf.start, nf.nslots, nf.nparams, nf.leaf, nf.args_slot, nf.sloppy, nf.rest, nf.kind);
        let labels = nf.labels.clone();
        let old = &mut self.fns[fid as usize];
        *old = Box::new(FnRt { seg, start, nslots, nparams, labels, leaf, args_slot, sloppy, rest, name: old.name, kind, lazy: false });
        self.host.comp = Some(cp);
    }
    fn invoke(&mut self, f: V, this: V, n: usize) -> V {
        let base = self.st.len() - n;
        let nt = std::mem::replace(&mut self.new_target, false);
        match f {
            V::C(clo) => {
                if unsafe { (**self.fns.as_ptr().add(clo.fid as usize)).lazy } { self.compile_lazy(clo.fid); }
                let fr: &FnRt = unsafe { &**self.fns.as_ptr().add(clo.fid as usize) };
                let np = fr.nparams as usize; let ns = fr.nslots as usize; let asl = fr.args_slot;
                let this = if fr.sloppy && matches!(this, V::U | V::N) { self.global.clone() } else { this };
                if nt { self.cur_nt = V::C(clo.clone()); } else if !matches!(self.cur_nt, V::U) { self.cur_nt = V::U; }
                if fr.kind != 0 {
                    if self.gen_bypass { self.gen_bypass = false; }
                    else { let args: Vec<V> = self.st.drain(base..).collect(); return self.gen_make(clo.clone(), this, args, fr.kind); }
                }
                if self.st.len() + ns + 65536 > self.st.capacity() { self.st.truncate(base); return self.throw_err(2, "Maximum call stack size exceeded"); }
                let argsv = if asl != u32::MAX { Some(arr(self.st[base..].to_vec())) } else { None };
                let restv = if fr.rest { Some(arr(if n > np { self.st[base + np..].to_vec() } else { Vec::new() })) } else { None };
                if fr.leaf {
                    // функция без вложенных функций: её ячейки живут прямо на общем стеке, без выделения памяти
                    if n > np { self.st.truncate(base + np) }
                    self.st.resize(base + ns, V::U);
                    if let Some(av) = argsv { self.st[base + asl as usize] = av; }
                    if let Some(rv) = restv { self.st[base + np] = rv; }
                    let slots = unsafe { self.st.as_mut_ptr().add(base) };
                    let r = self.run(clo.fid, slots, Some(&clo.env), &this, None);
                    self.st.truncate(base);
                    return r;
                }
                let mut s: Vec<V> = self.pool.pop().unwrap_or_default();
                if n <= np { s.extend(self.st.drain(base..)); } else { s.extend(self.st.drain(base..).take(np)); self.st.truncate(base); }
                s.resize(ns, V::U);
                if let Some(av) = argsv { s[asl as usize] = av; }
                if let Some(rv) = restv { s[np] = rv; }
                let frame = Rc::new(Frame { s: UnsafeCell::new(s), up: Some(clo.env.clone()), this });
                let slots = unsafe { (*frame.s.get()).as_mut_ptr() };
                let r = self.run(clo.fid, slots, frame.up.as_ref(), &frame.this, Some(&frame));
                if self.st.len() > base { self.st.truncate(base) }
                if let Ok(x) = Rc::try_unwrap(frame) { let mut v = x.s.into_inner(); v.clear(); if self.pool.len() < 256 { self.pool.push(v) } }
                r
            }
            V::Nat(nat) => { let args: Vec<V> = self.st.drain(base..).collect(); self.native(nat, this, &args, nt) }
            V::O(ref o) => {
                let k = match &o.borrow().kind { Kind::Fn(n) => Some(Ok(*n)), Kind::Bound(b) => Some(Err(b.clone())), Kind::NatD(n, d) => { self.cur_data = Some(d.clone()); Some(Ok(*n)) } _ => None };
                match k {
                    Some(Ok(nat)) => { let args: Vec<V> = self.st.drain(base..).collect(); self.native(nat, this, &args, nt) }
                    Some(Err(b)) => {
                        let extra: Vec<V> = b.2.clone(); let cnt = extra.len();
                        self.st.splice(base..base, extra);
                        let th = if nt { this } else { b.1.clone() };
                        self.new_target = nt;
                        self.invoke(b.0.clone(), th, n + cnt)
                    }
                    None => { self.st.truncate(base); let mut m = String::from("object is not a function"); if self.dbg_on { let pk = self.dbg_key; m += &self.dbg_ctx(pk); let kd = { let ob = o.borrow(); ob.props.iter().take(6).map(|(k, _)| self.keys[*k as usize].to_string()).collect::<Vec<_>>().join(",") }; m += &format!(" ключи объекта: {}", kd); } self.throw_err(1, &m) }
                }
            }
            _ => { self.st.truncate(base); let mut m = format!("{} is not a function", to_s(&f));
                if self.dbg_on { let names: Vec<String> = self.dbg_fn.iter().rev().take(8).map(|&i| { let n = self.fns[i as usize].name; format!("{}#{}", if (n as usize) < self.keys.len() { &*self.keys[n as usize] } else { "?" }, i) }).collect();
                    m = format!("{} [свойство {:?}; стек {}]", m, &*self.keys[self.dbg_key as usize], names.join(" < ")); }
                self.throw_err(1, &m) }
        }
    }
    #[inline(always)]
    fn up(env: Option<&Rc<Frame>>, a: u32) -> (*mut V, ) {
        let mut p = unsafe { env.unwrap_unchecked() }; for _ in 1..(a >> 16) { p = p.up.as_ref().unwrap(); }
        (unsafe { (*p.s.get()).as_mut_ptr().add((a & 0xffff) as usize) },)
    }

    fn run(&mut self, fid: u32, slots: *mut V, env: Option<&Rc<Frame>>, this: &V, me: Option<&Rc<Frame>>) -> V {
        // глубокая рекурсия: как в Chrome — RangeError вместо падения всего процесса
        let probe = 0u8; if (&probe as *const u8 as usize) < self.stk_lo {
            if self.dbg_on { let names: Vec<String> = self.dbg_fn.iter().rev().take(40).map(|&i| { let n = self.fns[i as usize].name; format!("{}#{}", if (n as usize) < self.keys.len() { &*self.keys[n as usize] } else { "?" }, i) }).collect(); eprintln!("переполнение стека, глубина {}: {}", self.dbg_fn.len(), names.join(" < ")); }
            return self.throw_err(2, "Maximum call stack size exceeded"); }
        if self.dbg_on { self.dbg_fn.push(fid); let r = self.run_in(fid, slots, env, this, me); self.dbg_fn.pop(); return r; }
        self.run_in(fid, slots, env, this, me)
    }
    fn run_in(&mut self, fid: u32, slots: *mut V, env: Option<&Rc<Frame>>, this: &V, me: Option<&Rc<Frame>>) -> V {
        let f: &FnRt = unsafe { &**self.fns.as_ptr().add(fid as usize) }; let code: &Code = unsafe { &*(&*self.segs[f.seg as usize] as *const Code) }; let ins = &code.ins[..];
        let mut c = Cur { pos: f.start, sp: 0, st: [0; 64] };
        let mut handlers: Vec<(u32, usize)> = Vec::new();
        // родительский конструктор вернул свой объект: дальше this — он (так делает Polymer для <template>)
        let mut this_r: Option<V> = None;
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
        macro_rules! bin { ($op:expr, $x:expr, $y:expr) => {{ let (op, x, y): (u32, &V, &V) = ($op, $x, $y);
            if let (V::F(_), V::F(_)) = (x, y) { binop(op, x, y) }
            else if op != 39 && op != 40 && !matches!(x, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) && !matches!(y, V::O(_) | V::C(_) | V::A(_) | V::Re(_)) { binop_slow(op, x, y) }
            else { sync!(); let r = self.bin_slow(op, x, y); check!(); r } }} }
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
                Op::LBin => { let x = last!(); let r = bin!(a & 0xff, &*x, unsafe { &*slots.add((a >> 8) as usize) }); set_v(x, r) }
                Op::IBin => { let x = last!(); let yv = V::F((a >> 8) as f64); let r = bin!(a & 0xff, &*x, &yv); set_v(x, r) }
                Op::BinJF => { let b = pop!(); let x = pop!(); let r = bin!(a & 0xff, &x, &b); let t = truthy(&r); drop_v(r); drop_v(x); drop_v(b); if !t { jump!(a >> 8) } }
                Op::IncL => { let x = unsafe { &mut *slots.add(a as usize) }; let r = if let V::Big(b) = x { V::Big(Rc::new(**b + 1)) } else { V::F(to_n(x) + 1.0) }; set_v(x, r) }
                Op::DecL => { let x = unsafe { &mut *slots.add(a as usize) }; let r = if let V::Big(b) = x { V::Big(Rc::new(**b - 1)) } else { V::F(to_n(x) - 1.0) }; set_v(x, r) }
                Op::LBinJF => { let x = pop!(); let r = bin!(b & 0xff, &x, unsafe { &*slots.add((b >> 8) as usize) }); let t = truthy(&r); drop_v(r); drop_v(x); if !t { jump!(a) } }
                Op::IBinJF => { let x = pop!(); let yv = V::F((b >> 8) as f64); let r = bin!(b & 0xff, &x, &yv); let t = truthy(&r); drop_v(r); drop_v(x); if !t { jump!(a) } }
                Op::SetElemP => { let v = pop!(); let k = pop!(); let o = pop!(); sync!(); self.set_elem_fast(&o, &k, v); drop_v(k); check!() }
                Op::LLSetElemP => { let o = pop!(); let (k, v) = unsafe { (&*slots.add(a as usize), &*slots.add(b as usize)) }; let v = v.clone(); sync!(); self.set_elem_fast(&o, k, v); check!() }
                Op::SetPropP => { let v = pop!(); let o = pop!(); sync!(); self.set_prop(&o, a, v); check!() }
                Op::LLGetElem => { let (o, k) = unsafe { (&*slots.add(a as usize), &*slots.add(b as usize)) }; sync!(); let v = self.get_elem_fast(o, k); check!(); push!(v) }
                Op::LGetProp => { let o = unsafe { &*slots.add(a as usize) }; sync!(); let v = self.get_prop(o, b); check!(); push!(v) }
                Op::Bin => { let b = pop!(); let x = last!(); let r = bin!(a, &*x, &b); set_v(x, r); drop_v(b) }
                Op::Un => {
                    let x = pop!();
                    let xn = if (a == 0 || a == 1 || a == 37) && matches!(x, V::O(_) | V::A(_)) { sync!(); let r = self.num(&x); check!(); V::F(r) } else { x };
                    let x = xn;
                    push!(match a {
                        1 if matches!(x, V::Big(_)) => if let V::Big(b) = &x { V::Big(Rc::new(b.wrapping_neg())) } else { V::U }, 37 if matches!(x, V::Big(_)) => if let V::Big(b) = &x { V::Big(Rc::new(!**b)) } else { V::U },
                        35 => V::B(!truthy(&x)), 1 => V::F(-to_n(&x)), 0 => V::F(to_n(&x)), 37 => V::F(!i32_(&x) as f64), 38 => V::U,
                        36 => V::S(match &x { V::U | V::H => "undefined", V::B(_) => "boolean", V::F(_) => "number", V::S(_) => "string", V::Sym(_) => "symbol", V::Big(_) => "bigint", V::C(_) | V::Nat(_) => "function",
                            V::O(o) if matches!(o.borrow().kind, Kind::Fn(_) | Kind::Bound(_) | Kind::NatD(..)) => "function", _ => "object" }.into()),
                        _ => panic!("унарный {} не поддержан", OPS[a as usize]),
                    })
                }
                Op::ToNum => { let x = last!(); if !matches!(x, V::F(_) | V::Big(_)) { *x = V::F(to_n(x)); } }
                Op::Inc => { let x = last!(); let r = if let V::Big(b) = x { V::Big(Rc::new(**b + 1)) } else { V::F(to_n(x) + 1.0) }; set_v(x, r) }
                Op::Dec => { let x = last!(); let r = if let V::Big(b) = x { V::Big(Rc::new(**b - 1)) } else { V::F(to_n(x) - 1.0) }; set_v(x, r) }
                Op::Undef => push!(if a == 1 { V::H } else { V::U }), Op::Null => push!(V::N),
                Op::True => push!(V::B(true)), Op::False => push!(V::B(false)),
                Op::Const => push!(self.consts[a as usize].clone()),
                Op::Jmp => jump!(a),
                Op::JF => { let v = pop!(); let t = truthy(&v); drop_v(v); if !t { jump!(a) } }
                Op::JT => { let v = pop!(); let t = truthy(&v); drop_v(v); if t { jump!(a) } }
                Op::JFK => { if !truthy(last!()) { jump!(a) } else { drop_v(pop!()) } }
                Op::JTK => { if truthy(last!()) { jump!(a) } else { drop_v(pop!()) } }
                Op::JNK => { if !matches!(last!(), V::U | V::N) { jump!(a) } else { drop_v(pop!()) } }
                Op::GetProp => { let o = pop!(); sync!(); let v = self.get_prop(&o, a); check!(); push!(v) }
                Op::SetProp => { let v = pop!(); let o = pop!(); sync!(); self.set_prop(&o, a, v.clone()); check!(); push!(v) }
                Op::GetElem => {
                    let k = pop!(); let o = pop!();
                    sync!(); let v = self.get_elem_fast(&o, &k); check!();
                    drop_v(k); push!(v)
                }
                Op::SetElem => {
                    let v = pop!(); let k = pop!(); let o = pop!();
                    sync!(); self.set_elem_fast(&o, &k, v.clone()); check!();
                    drop_v(k); push!(v)
                }
                Op::UpdProp => {
                    let o = pop!(); sync!(); let ov = self.get_prop(&o, a >> 2); check!(); let old = self.num(&ov); let new = old + if a & 2 != 0 { 1.0 } else { -1.0 };
                    self.set_prop(&o, a >> 2, V::F(new)); check!(); push!(V::F(if a & 1 != 0 { old } else { new }))
                }
                Op::UpdElem => {
                    let k = pop!(); let o = pop!(); sync!(); let ov = self.get_elem(&o, &k); check!(); let old = self.num(&ov); let new = old + if a & 2 != 0 { 1.0 } else { -1.0 };
                    self.set_elem(&o, &k, V::F(new)); check!(); push!(V::F(if a & 1 != 0 { old } else { new }))
                }
                Op::Dup => { let v = last!().clone(); push!(v) }
                Op::Dup2 => { let (x, y) = unsafe { ((*top.sub(2)).clone(), (*top.sub(1)).clone()) }; push!(x); push!(y) }
                Op::Pop => { drop_v(pop!()) }
                Op::Nip => { let v = pop!(); drop_v(pop!()); push!(v) }
                Op::MethodGet => { let o = last!().clone(); sync!(); let v = self.get_prop(&o, a); check!(); push!(v) }
                Op::MethodGetE => { let k = pop!(); let o = last!().clone(); sync!(); let v = self.get_elem(&o, &k); check!(); push!(v) }
                Op::Call => {
                    let n = if b == 1 { let av = pop!(); sync!(); let xs = match self.iterate(&av) { Some(x) => x, None => { self.throw_err(1, "Spread syntax requires an iterable"); Vec::new() } }; check!(); if self.st.len() + xs.len() + 65536 > self.st.capacity() { self.throw_err(2, "Maximum call stack size exceeded"); check!(); } let k = xs.len(); self.st.extend(xs); reload!(); k } else { a as usize }; let fp = unsafe { top.sub(n + 1) }; let fv = unsafe { std::ptr::replace(fp, V::U) };
                    sync!(); let r = self.invoke(fv, V::U, n); top = fp; check!(); push!(r)
                }
                Op::CallM => {
                    let n = if b == 1 { let av = pop!(); sync!(); let xs = match self.iterate(&av) { Some(x) => x, None => { self.throw_err(1, "Spread syntax requires an iterable"); Vec::new() } }; check!(); if self.st.len() + xs.len() + 65536 > self.st.capacity() { self.throw_err(2, "Maximum call stack size exceeded"); check!(); } let k = xs.len(); self.st.extend(xs); reload!(); k } else { a as usize }; let fp = unsafe { top.sub(n + 1) };
                    let fv = unsafe { std::ptr::replace(fp, V::U) }; let this = unsafe { std::ptr::replace(fp.sub(1), V::U) };
                    sync!(); let r = self.invoke(fv, this, n); top = unsafe { fp.sub(1) }; check!(); push!(r)
                }
                Op::New => {
                    let n = if b == 1 { let av = pop!(); sync!(); let xs = match self.iterate(&av) { Some(x) => x, None => { self.throw_err(1, "Spread syntax requires an iterable"); Vec::new() } }; check!(); if self.st.len() + xs.len() + 65536 > self.st.capacity() { self.throw_err(2, "Maximum call stack size exceeded"); check!(); } let k = xs.len(); self.st.extend(xs); reload!(); k } else { a as usize }; let fp = unsafe { top.sub(n + 1) }; let fv = unsafe { std::ptr::replace(fp, V::U) };
                    sync!();
                    let mut tg = fv.clone();
                    for _ in 0..64 { let nx = match &tg { V::O(o) => match &o.borrow().kind { Kind::Bound(bd) => Some(bd.0.clone()), _ => None }, _ => None }; match nx { Some(x) => tg = x, None => break } }
                    let proto = match &tg { V::C(cl) => self.fn_prototype(cl), V::O(_) => { let k = self.kk.prototype; self.get_prop(&tg, k) } _ => V::U };
                    check!();
                    let proto = if matches!(proto, V::O(_) | V::C(_)) { proto } else { self.pr.object.clone() };
                    let this = new_o(&proto, Kind::Plain);
                    self.new_target = true;
                    let r = self.invoke(fv, this.clone(), n); top = fp; check!();
                    push!(if matches!(r, V::O(_) | V::A(_) | V::C(_) | V::Re(_)) { r } else { this })
                }
                Op::Ret => { let v = pop!(); sync!(); if let Some(t) = this_r { if !matches!(v, V::O(_) | V::A(_) | V::C(_) | V::Re(_)) { drop_v(v); return t } } return v }
                Op::RetU => { sync!(); return this_r.unwrap_or(V::U) }
                Op::Closure => push!(V::C(Rc::new(Clo { fid: a, env: unsafe { me.unwrap_unchecked() }.clone(), obj: std::cell::OnceCell::new() }))),
                Op::InitMeth | Op::InitMethE => {
                    let fv = pop!(); let k = if op == Op::InitMethE { let kv = pop!(); sync!(); let k = self.prop_key(&kv); check!(); k } else { a };
                    let o = last!().clone();
                    if b == 0 { self.define_own(&o, k, fv, true) } else { self.init_acc(&o, k, b - 1, fv); let o = if let V::C(c) = &o { V::O(self.fobj(c)) } else { o }; if let V::O(m) = &o { let mut mb = m.borrow_mut(); if !mb.hidden.contains(&k) { mb.hidden.push(k) } } }
                }
                Op::ClsExt => {
                    let sv = pop!(); let cv = pop!(); sync!();
                    let pp = if matches!(sv, V::N) { V::N } else { let kp = self.kk.prototype; self.get_prop(&sv, kp) }; check!();
                    if let V::C(cl) = &cv { let p = self.fn_prototype(cl); if let V::O(pm) = &p { pm.borrow_mut().proto = pp; } if !matches!(sv, V::N) { self.fobj(cl).borrow_mut().proto = sv; } }
                }
                Op::SuperCall => {
                    let n = if b == 1 { let av = pop!(); sync!(); let xs = self.iterate(&av).unwrap_or_default(); let k = xs.len(); self.st.extend(xs); reload!(); k } else { a as usize };
                    let fp = unsafe { top.sub(n + 1) };
                    let fv = unsafe { std::ptr::replace(fp, V::U) }; let this = unsafe { std::ptr::replace(fp.sub(1), V::U) };
                    let user = matches!(fv, V::C(_));
                    sync!(); self.new_target = true; let r = self.invoke(fv, this.clone(), n); top = unsafe { fp.sub(1) }; check!();
                    let repl = user && matches!((&r, &this), (V::O(rm), V::O(tm)) if !Rc::ptr_eq(rm, tm));
                    if repl { this_r = Some(r.clone()); push!(r) } else {
                    // родитель встроенный (Error, Map…): он вернул свой объект — переносим его содержимое в this
                    if let (V::O(rm), V::O(tm)) = (&r, &this) { if !Rc::ptr_eq(rm, tm) {
                        let mut rb = rm.borrow_mut(); let mut tb = tm.borrow_mut();
                        tb.kind = std::mem::replace(&mut rb.kind, Kind::Plain);
                        let props = std::mem::take(&mut rb.props); let hid = std::mem::take(&mut rb.hidden);
                        for (k, v) in props.v { if let Some(x) = tb.props.at_mut(k) { x.1 = v } else { tb.props.push((k, v)) } }
                        for h in hid { if !tb.hidden.contains(&h) { tb.hidden.push(h) } }
                    } }
                    push!(this) }
                }
                Op::ArrPush => { let v = pop!(); if let V::A(xs) = last!() { xs.borrow_mut().push(v) } }
                Op::ArrSpread => { let v = pop!(); sync!(); let it = self.iterate(&v); if it.is_none() { self.throw_err(1, "Spread syntax requires an iterable"); } check!(); if let V::A(xs) = last!() { xs.borrow_mut().extend(it.unwrap()) } }
                Op::ObjSpread => { let v = pop!(); let o = last!().clone(); sync!(); if !matches!(v, V::U | V::N) { for k in self.own_keys(&v, true) { let x = self.get_prop(&v, k); check!(); self.define_own(&o, k, x, false); } } check!() }
                Op::MkArr => { sync!(); let n = self.st.len() - a as usize; let xs: Vec<V> = self.st.drain(n..).collect(); reload!(); push!(V::A(Rc::new(RefCell::new(xs)))) }
                Op::Regex => {
                    let cell = self.re_lit[a as usize].get_or_insert_with(|| Rc::new(std::cell::OnceCell::new())).clone();
                    let V::S(raw) = &self.consts[a as usize] else { unreachable!() };
                    let li = raw.rfind('/').unwrap();
                    push!(V::Re(Rc::new(ReObj { pat: raw[1..li].into(), flags: raw[li + 1..].into(), comp: cell, last: std::cell::Cell::new(0), obj: Default::default() })))
                }
                Op::NewObj => push!(V::O(Rc::new(RefCell::new(Obj { props: Props::default(), proto: self.pr.object.clone(), kind: Kind::Plain, hidden: Vec::new() })))),
                Op::InitProp => { let v = pop!(); let o = last!().clone(); if a == self.kk.proto { if let V::O(m) = &o { if matches!(v, V::O(_) | V::N | V::C(_)) { m.borrow_mut().proto = v; } } } else { self.define_own(&o, a, v, false) } }
                Op::InitElem => { let v = pop!(); let k = pop!(); let o = last!().clone(); sync!(); let kid = self.prop_key(&k); check!(); self.define_own(&o, kid, v, false) }
                Op::InitAcc => { let fv = pop!(); let o = last!().clone(); self.init_acc(&o, a, b, fv) }
                Op::InitAccE => { let fv = pop!(); let k = pop!(); let o = last!().clone(); sync!(); let kid = self.prop_key(&k); check!(); self.init_acc(&o, kid, a, fv) }
                Op::This => push!(match &this_r { Some(t) => t.clone(), None => this.clone() }),
                Op::GGet => { sync!(); let v = self.gget(a, b != 0); check!(); push!(v) }
                Op::GSet => { let v = if b != 0 { last!().clone() } else { pop!() }; sync!(); self.gset(a, v); check!() }
                Op::Unsup => { let m = format!("не поддержано: {}", self.keys[a as usize]); sync!(); self.throw_err(3, &m); check!() }
                Op::OptJ => { if matches!(last!(), V::U | V::N) { if b != 0 { drop_v(pop!()); } *last!() = V::U; jump!(a) } }
                Op::DefJ => { if !matches!(last!(), V::U) { jump!(a) } else { drop_v(pop!()) } }
                Op::IterKeys | Op::IterVals => {
                    let o = pop!();
                    sync!();
                    if op == Op::IterVals && gen_of(&o).map_or(false, |g| g.borrow().kind == 1) { push!(o); continue; }
                    let xs: Vec<V> = if op == Op::IterKeys { self.for_in_keys(&o) } else { let r = self.iterate(&o); check!(); r.unwrap_or_default() };
                    push!(V::It(Rc::new(RefCell::new((xs, 0)))))
                }
                Op::IterNext => {
                    let it = pop!();
                    let it = match it { V::It(it) => it, g => {
                        sync!(); let r = self.gen_resume(&g, GIn::Next(V::U)); reload!();
                        match r { Ok(GStep::Yielded(v)) => push!(v), Ok(GStep::Done(_)) => jump!(a), Err(e) => throw!(e) }
                        continue;
                    } };
                    let mut itb = it.borrow_mut();
                    if itb.1 < itb.0.len() { let v = itb.0[itb.1].clone(); itb.1 += 1; push!(v) } else { drop(itb); jump!(a) }
                }
                Op::NewTarget => { let v = std::mem::replace(&mut self.cur_nt, V::U); push!(v) }
                Op::ObjRest => {
                    let ex = pop!(); let src = pop!(); sync!();
                    let exk: Vec<u32> = match &ex { V::A(x) => { let xs = x.borrow().clone(); xs.iter().map(|k| match k { V::Sym(s) => *s, k => { let s = to_s(k); self.key(s) } }).collect() } _ => Vec::new() };
                    let o = new_o(&self.pr.object, Kind::Plain);
                    if !matches!(src, V::U | V::N) { for k in self.own_keys(&src, true) { if exk.contains(&k) { continue; } let x = self.get_prop(&src, k); check!(); self.define_own(&o, k, x, false); } }
                    reload!(); push!(o)
                }
                Op::ArrRest => {
                    let src = pop!();
                    if a == u32::MAX && matches!(src, V::A(_)) { push!(src); continue; }
                    sync!();
                    let xs = self.iterate(&src); check!(); reload!();
                    let xs = xs.unwrap_or_default(); push!(arr(xs.into_iter().skip(if a == u32::MAX { 0 } else { a as usize }).collect()))
                }
                Op::TplObj => {
                    let raw = pop!(); let cooked = pop!();
                    let v = match self.tpl.get(&a) { Some(v) => v.clone(), None => {
                        sync!(); let kr = self.ks("raw"); self.set_prop(&cooked, kr, raw); reload!();
                        self.tpl.insert(a, cooked.clone()); cooked } };
                    push!(v)
                }
                Op::Yield | Op::YieldStar => {
                    let v = pop!(); sync!();
                    let r = if op == Op::Yield { self.gen_suspend(v) } else { self.yield_star(v) };
                    reload!();
                    match r {
                        GIn::Next(x) => push!(x),
                        GIn::Throw(e) => throw!(e),
                        GIn::Ret(x) => { self.gen_ret = Some(x); throw!(V::Sym(GEN_RET_MARK)) }
                    }
                }
                Op::TryPush => { sync!(); handlers.push((a, self.st.len())) }
                Op::TryPop => { handlers.pop(); }
                Op::Throw => { let v = pop!(); throw!(v) }
                Op::DelProp => { let o = pop!(); match &o { V::O(m) => m.borrow_mut().props.retain(|(k, _)| *k != a), V::C(c) => self.fobj(c).borrow_mut().props.retain(|(k, _)| *k != a), V::Re(r) => { if let Some(m) = r.obj.get() { m.borrow_mut().props.retain(|(k, _)| *k != a) } } _ => {} } push!(V::B(true)) }
                Op::DelElem => {
                    let k = pop!(); let o = pop!();
                    match (&o, self.elem_key(&k)) {
                        (V::A(x), Ok(i)) => { if let Some(e) = x.borrow_mut().get_mut(i) { *e = V::H; } }
                        (V::O(m), r) => { let kid = match r { Ok(i) => self.key(i.to_string().into()), Err(k) => k }; m.borrow_mut().props.retain(|(k, _)| *k != kid); }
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
// дырка в массиве читается как undefined
#[inline(always)] fn unh(v: &V) -> V { if let V::H = v { V::U } else { v.clone() } }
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
enum Txt { A(Rc<str>), W(Vec<u16>) }
type Caps = Vec<Option<(usize, usize)>>;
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
impl VM {
    fn compiled<'r>(&mut self, r: &'r ReObj) -> Option<&'r jsre::Regex> {
        match r.comp.get_or_init(|| jsre::Regex::new(&r.pat, &r.flags)) {
            Ok(x) => Some(x),
            Err(e) => { let m = format!("Invalid regular expression: /{}/: {}", r.pat, e); self.throw_err(3, &m); None }
        }
    }
    fn new_re(&mut self, pat: Rc<str>, flags: Rc<str>) -> Rc<ReObj> { Rc::new(ReObj { pat, flags, comp: Rc::new(std::cell::OnceCell::new()), last: std::cell::Cell::new(0), obj: Default::default() }) }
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
    fn match_val(&mut self, s: &Txt, m: &Caps, names: &[(String, usize)]) -> V {
        let a = Rc::new(RefCell::new(m.iter().map(|x| x.map_or(V::U, |(a, b)| s.sub(a, b))).collect::<Vec<V>>()));
        let (ki, kin, kg) = (self.ks("index"), self.ks("input"), self.ks("groups"));
        self.arr_set_extra(&a, ki, V::F(m[0].unwrap().0 as f64)); self.arr_set_extra(&a, kin, s.whole());
        let g = self.groups_obj(s, m, names); self.arr_set_extra(&a, kg, g);
        V::A(a)
    }
    fn groups_obj(&mut self, s: &Txt, m: &Caps, names: &[(String, usize)]) -> V {
        if names.is_empty() { return V::U; }
        let o = new_o(&self.pr.object, Kind::Plain);
        for (nm, g) in names { let k = self.ks(nm); let v = m[*g].map_or(V::U, |(a, b)| s.sub(a, b)); self.define_own(&o, k, v, false); }
        o
    }
    fn re_names(&mut self, r: &ReObj) -> Vec<(String, usize)> { self.compiled(r).map_or(Vec::new(), |x| x.names.clone()) }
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
    fn replace_with(&mut self, s: &Txt, ms: Vec<Caps>, rep: &V, names: &[(String, usize)]) -> V {
        if ms.is_empty() { return s.whole(); }
        let mut out = String::with_capacity(s.len()); let mut last = 0;
        let rs = if callable(rep) { None } else { Some(Txt::of(rep)) };
        for m in &ms {
            let (a, b) = m[0].unwrap();
            s.push(last, a, &mut out);
            match &rs {
                Some(r) => self.expand(r, s, m, names, &mut out),
                None => {
                    let mut xs: Vec<V> = m.iter().map(|x| x.map_or(V::U, |(a, b)| s.sub(a, b))).collect();
                    xs.push(V::F(a as f64)); xs.push(s.whole());
                    if !names.is_empty() {
                        let o = self.groups_obj(s, m, names); xs.push(o);
                    }
                    let Some(r) = self.call_fn(rep, V::U, xs) else { return V::U };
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
                let V::Re(r) = &this else { return self.throw_err(1, "RegExp.prototype.exec called on incompatible receiver") };
                let s = Txt::of(&a(0));
                match self.re_exec(r, &s) { Some(m) => if n == Nat::ReTest { V::B(true) } else { let nm = self.re_names(r); self.match_val(&s, &m, &nm) }, None => if n == Nat::ReTest { V::B(false) } else { V::N } }
            }
            Nat::Match | Nat::MatchAll | Nat::Search => {
                let s = Txt::of(&this); let r = self.to_re(&a(0));
                let Some(re) = self.compiled(&r) else { return V::U }; let (g, sticky) = (re.global, re.sticky);
                if n == Nat::Search { let m = if sticky { None } else { s.exec(self.compiled(&r).unwrap(), 0) }; return V::F(m.map_or(-1.0, |m| m[0].unwrap().0 as f64)); }
                if n == Nat::MatchAll {
                    if !g { return self.throw_err(1, "String.prototype.matchAll called with a non-global RegExp argument"); }
                    let Some(ms) = self.all_matches(&r, &s) else { return V::U };
                    let nm = self.re_names(&r); let xs: Vec<V> = ms.iter().map(|m| self.match_val(&s, m, &nm)).collect(); return self.mk_iter(xs);
                }
                if !g { r.last.set(0); let nm = self.re_names(&r); return match self.re_exec(&r, &s) { Some(m) => self.match_val(&s, &m, &nm), None => V::N }; }
                let Some(ms) = self.all_matches(&r, &s) else { return V::U };
                if ms.is_empty() { V::N } else { arr(ms.iter().map(|m| { let (x, y) = m[0].unwrap(); s.sub(x, y) }).collect()) }
            }
            Nat::Replace | Nat::ReplaceAll => {
                let s = Txt::of(&this);
                match a(0) {
                    V::Re(r) => {
                        let Some(re) = self.compiled(&r) else { return V::U }; let g = re.global; let names = re.names.clone();
                        if n == Nat::ReplaceAll && !g { return self.throw_err(1, "replaceAll must be called with a global RegExp"); }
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

const STACK_MAIN: usize = 1 << 30;
fn main() { std::thread::Builder::new().stack_size(STACK_MAIN).spawn(run).unwrap().join().unwrap(); }

#[derive(Default)]
struct Stat { prog_ins: usize, all_ins: usize, kinds: usize, rules: usize, depth: usize, plain_bytes: usize, comp_bytes: usize, ins_bytes: usize }

// перевести разобранный скрипт в команды, сжать отдельным куском и подключить к исполнителю
fn load_script(vm: &mut VM, cp: &mut Comp, tree: &Value, plain: bool, nofuse: bool, st: &mut Stat) -> (u32, Vec<(String, u32)>) {
    for i in cp.strs.len()..vm.keys.len() { let s = vm.keys[i].to_string(); cp.str_id.insert(s.clone(), i as u32); cp.strs.push(s); }
    let f0 = cp.fns.len();
    let t = Instant::now(); let pfid = cp.func(tree, true); pt_add(3, t);
    let top: Vec<(String, u32)> = cp.last_top.iter().map(|&(k, x)| (cp.strs[k as usize].clone(), x)).collect();
    install(vm, cp, f0, plain, nofuse, st);
    (pfid, top)
}

// подключить переведённые функции cp.fns[f0..] к исполнителю: общие таблицы, склейка, сжатие отдельным куском
fn install(vm: &mut VM, cp: &mut Comp, f0: usize, plain: bool, nofuse: bool, st: &mut Stat) {
    for i in vm.keys.len()..cp.strs.len() { let k = vm.key(cp.strs[i].as_str().into()); debug_assert_eq!(k as usize, i); }
    for k in &cp.consts[vm.consts.len()..] { vm.consts.push(match k { K::F(f) => V::F(*f), K::S(s) => V::S(s.as_str().into()), K::Big(b) => V::Big(Rc::new(*b)) }); }
    vm.re_lit.resize(vm.consts.len(), None);
    vm.gcache.resize(vm.keys.len(), u32::MAX);
    if !nofuse { for f in cp.fns[f0..].iter_mut() { fuse(f); fuse(f); fuse(f); } }
    let mut tid: FxHashMap<Ins, u32> = FxHashMap::default(); let mut ins: Vec<Ins> = Vec::new();
    let (mut seq, mut mark) = (Vec::new(), Vec::new());
    let mut starts = Vec::new();
    for f in &cp.fns[f0..] {
        let s0 = seq.len(); starts.push(s0);
        for (i, x) in f.code.iter().enumerate() {
            let t = *tid.entry(*x).or_insert_with(|| { ins.push(*x); (ins.len() - 1) as u32 });
            seq.push(t); mark.push(if i == 0 || f.labels.contains(&(i as u32)) { (s0 + i) as u32 } else { u32::MAX });
        }
    }
    let n_ins = seq.len();
    st.all_ins += n_ins; if f0 == 0 { st.prog_ins = n_ins; }
    st.plain_bytes += seq.iter().map(|&t| varint(t)).sum::<usize>();
    let nterm = ins.len() as u32;
    let t = Instant::now(); let rules = if plain { Vec::new() } else { repair(&mut seq, &mut mark, nterm) }; pt_add(4, t);
    let mut pos_of: FxHashMap<u32, u32> = FxHashMap::default();
    for (p, &m) in mark.iter().enumerate() { if m != u32::MAX { pos_of.insert(m, p as u32); } }
    let seg = vm.segs.len() as u32;
    for (f, &s0) in cp.fns[f0..].iter().zip(&starts) {
        vm.fns.push(Box::new(FnRt { seg, start: pos_of[&(s0 as u32)], nslots: f.nslots, nparams: f.nparams, leaf: !f.code.iter().any(|x| x.op == Op::Closure), args_slot: f.args_slot, sloppy: f.sloppy, rest: f.rest, name: f.name, kind: f.kind, lazy: false,
            labels: f.labels.iter().map(|&l| pos_of[&((s0 + l as usize) as u32)]).collect() }));
        // команды уже лежат в сжатом куске; исходный список больше не нужен
    }
    for f in cp.fns[f0..].iter_mut() { f.code = Vec::new(); f.labels = Vec::new(); }
    st.comp_bytes += seq.iter().map(|&t| varint(t)).sum::<usize>() + rules.iter().map(|&(a, b)| varint(a) + varint(b)).sum::<usize>();
    st.ins_bytes += ins.iter().map(|i| 1 + varint(i.a) + if i.b != 0 { varint(i.b) } else { 0 }).sum::<usize>();
    st.kinds += ins.len(); st.rules += rules.len();
    let code = Code { seq, rules, base: nterm, ins };
    let mut d = vec![0usize; code.rules.len()];
    for (i, &(a, b)) in code.rules.iter().enumerate() {
        let g = |s: u32, d: &Vec<usize>| if s < code.base { 0 } else { d[(s - code.base) as usize] };
        d[i] = 1 + g(a, &d).max(g(b, &d)); st.depth = st.depth.max(d[i]);
    }
    assert!(st.depth < 60, "правила слишком глубокие для курсора");
    vm.segs.push(Box::new(code));
    for (fid, info) in cp.lazies.drain(..) { vm.fns[fid as usize].lazy = true; vm.host.lazy.insert(fid, info); }
}

// выполнить верхний уровень скрипта: его var и function становятся свойствами window, видимыми другим скриптам
fn exec_script(vm: &mut VM, pfid: u32, top: &[(String, u32)]) -> Option<String> {
    let nslots = vm.fns[pfid as usize].nslots as usize;
    let sid = vm.scripts.len() as u32;
    let frame = Rc::new(Frame { s: UnsafeCell::new(vec![V::U; nslots]), up: None, this: vm.global.clone() });
    vm.scripts.push(frame.clone());
    let g = vm.global.clone();
    for (name, slot) in top {
        if name.starts_with(' ') { continue; }
        let k = vm.ks(name);
        let old = if let V::O(o) = &g { o.borrow().props.at(k).map(|(_, v)| v.clone()) } else { None };
        let cur = match old { Some(V::Acc(a)) => match a.0 { V::Nat(Nat::GSlot(s2, i2)) => vm.slot_get(s2, i2), _ => V::U }, Some(v) => v, None => V::U };
        unsafe { (&mut *frame.s.get())[*slot as usize] = cur; }
        let acc = V::Acc(Rc::new((V::Nat(Nat::GSlot(sid, *slot)), V::Nat(Nat::GSlotSet(sid, *slot)))));
        if let V::O(o) = &g { let mut ob = o.borrow_mut(); match ob.props.at_mut(k) { Some(e) => e.1 = acc, None => ob.props.push((k, acc)) } }
    }
    let sl = unsafe { (*frame.s.get()).as_mut_ptr() };
    vm.run(pfid, sl, None, &g, Some(&frame));
    vm.exc.take().map(|e| { let m = vm.to_str(&e); vm.last_exc = Some(e); m.to_string() })
}

fn new_vm() -> VM {
    let objp = new_o(&V::N, Kind::Plain);
    let mk = |k: Kind| new_o(&objp, k);
    let errs0 = mk(Kind::Plain);
    let pr = Protos { object: objp.clone(), function: mk(Kind::Fn(Nat::Noop)), array: mk(Kind::Plain), string: mk(Kind::Prim(V::S("".into()))), number: mk(Kind::Prim(V::F(0.0))),
        boolean: mk(Kind::Prim(V::B(false))), bigint: mk(Kind::Plain), regexp: mk(Kind::Plain), symbol: mk(Kind::Plain), map: mk(Kind::Plain), set: mk(Kind::Plain), iter: mk(Kind::Plain), date: mk(Kind::Plain), promise: mk(Kind::Plain), genp: mk(Kind::Plain),
        errs: { let mut v = vec![errs0.clone()]; for _ in 1..7 { v.push(new_o(&errs0, Kind::Plain)); } v }, typed: Vec::new() };
    let global = mk(Kind::Plain);
    let mut vm = VM { segs: Vec::new(), fns: Vec::new(), consts: Vec::new(), gcache: Vec::new(), scripts: Vec::new(), keys: Vec::new(), key_id: FxHashMap::default(), k_length: 0,
        st: Vec::with_capacity(1 << 21), out: String::new(), steps: 0, exc: None, pool: Vec::new(), re_lit: Vec::new(),
        pr, kk: KK::default(), global, arr_props: FxHashMap::default(), arr_props_gc: 1024, n_setters: 0, new_target: false, rng: 0x2545F4914F6CDD1D, sym_n: 0, lp: Loop::default(), cur_data: None, host: Host::default(), last_exc: None, dbg_key: 0, dbg_fn: Vec::new(), dbg_on: std::env::var("JSVM_TRACE").is_ok(), nat_names: Default::default(), ylds: Vec::new(), gen_bypass: false, gen_ret: None, costacks: Vec::new(), genstacks: Vec::new(), tpl: FxHashMap::default(), cur_nt: V::U, stk_lo: { let p = 0u8; (&p as *const u8 as usize).saturating_sub(STACK_MAIN - (32 << 20)) }, scache: None };
    let _ = vm.steps;
    vm.k_length = vm.ks("length");
    vm.kk = KK { message: vm.ks("message"), name: vm.ks("name"), prototype: vm.ks("prototype"), constructor: vm.ks("constructor"), tostring: vm.ks("toString"), valueof: vm.ks("valueOf"),
        iter: vm.ks("\u{1}Symbol.iterator"), next: vm.ks("next"), value: vm.ks("value"), done: vm.ks("done"), get: vm.ks("get"), set: vm.ks("set"), enumerable: vm.ks("enumerable"),
        configurable: vm.ks("configurable"), writable: vm.ks("writable"), tojson: vm.ks("toJSON"), tostringtag: vm.ks("\u{1}Symbol.toStringTag"), proto: vm.ks("__proto__") };
    vm.setup();
    vm
}

fn js_files(dir: &str) -> Vec<std::path::PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x == "js")).collect();
    files.sort(); files
}

fn run() {
    let args: Vec<String> = std::env::args().collect();
    let flag = |f: &str| args.iter().any(|a| a == f);
    let opt = |f: &str| args.iter().position(|a| a == f).map(|i| args[i + 1].clone());
    let plain = flag("--plain"); let nofuse = flag("--nofuse");
    let reps: usize = opt("--reps").map_or(1, |x| x.parse().unwrap());
    let mut vm = new_vm();
    let mut cp = Comp::default();
    let mut st = Stat::default();

    // режим страницы: скрипты по порядку, каждый переводится, когда до него дошла очередь, и сразу выполняется
    if let Some(dir) = opt("--page") {
        let t0 = Instant::now(); let (mut ok, mut fail, mut bytes) = (0, 0, 0usize);
        for f in js_files(&dir) {
            let src = std::fs::read_to_string(&f).unwrap(); bytes += src.len();
            let name = f.file_name().unwrap().to_string_lossy().to_string();
            let Some(tree) = parse_tree(&src) else { eprintln!("{} :: не разобрался", name); fail += 1; continue };
            let tc = Instant::now();
            let (pfid, top) = load_script(&mut vm, &mut cp, &tree, plain, nofuse, &mut st);
            let tl = tc.elapsed().as_secs_f64() * 1000.0; let tr = Instant::now();
            let r = exec_script(&mut vm, pfid, &top);
            let te = tr.elapsed().as_secs_f64() * 1000.0;
            match r { None => { ok += 1; eprintln!("{} {} :: перевод {:.0} мс, выполнение {:.0} мс", name, src.len(), tl, te) }
                Some(m) => { fail += 1; eprintln!("{} {} :: перевод {:.0} мс, выполнение {:.0} мс, исключение: {}", name, src.len(), tl, te, m) } }
        }
        let n = vm.event_loop();
        print!("{}", vm.out);
        eprintln!("страница: скриптов без ошибок {}, с ошибкой {}, исходник {} байт, всего {:.0} мс; задач из очереди {}", ok, fail, bytes, t0.elapsed().as_secs_f64() * 1000.0, n);
        eprintln!("размер: поток+правила {:.2} МБ, таблица команд {:.2} МБ", st.comp_bytes as f64 / 1e6, st.ins_bytes as f64 / 1e6);
        return;
    }

    // режим загрузки страницы: HTML разбирается в дерево, скрипты выполняются по ходу разбора, как в Chrome
    // --load <папка>: записанная копия; --open <адрес>: живая страница из сети
    let src_page = opt("--load").map(|d| (d, false)).or_else(|| opt("--open").map(|u| (u, true)));
    if let Some((dir, live)) = src_page {
        let t0 = Instant::now();
        if args.iter().any(|a| a == "--serve") { PROG_T0.get_or_init(Instant::now); PROG_ON.store(true, std::sync::atomic::Ordering::Relaxed); }
        let (html, page_url) = if live {
            let Some(r) = net::get(&dir) else { eprintln!("страница не открылась: нет сети или адрес неверный"); std::process::exit(2) };
            if r.status >= 400 { eprintln!("сервер ответил {}", r.status); }
            vm.host.live = true;
            (r.text(), r.url.clone())
        } else {
            let html = std::fs::read_to_string(format!("{}/page.html", dir)).expect("нет page.html");
            let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{}/meta.json", dir)).unwrap()).unwrap();
            let page_url = opt("--url").unwrap_or_else(|| meta[0]["url"].as_str().unwrap_or("about:blank").to_string());
            for m in meta.as_array().unwrap() {
                let u = m["url"].as_str().unwrap_or(""); if u == page_url || !u.starts_with("http") { continue; }
                vm.host.files.insert(u.split('#').next().unwrap().to_string(), std::path::PathBuf::from(format!("{}/{:03}.js", dir, m["f"].as_u64().unwrap())));
            }
            (html, page_url)
        };
        let tn = t0.elapsed().as_secs_f64() * 1000.0;
        if live { eprintln!("страница скачана: {} байт за {:.0} мс", html.len(), tn); }
        prog("page", html.len(), 0);
        vm.host.comp = Some(Box::new(std::mem::take(&mut cp)));
        let g = vm.global.clone();
        let h = new_o(&vm.pr.object, Kind::Plain);
        for (k, n) in [("parse", Nat::HostParse), ("exec", Nat::HostExec), ("fetch", Nat::HostFetch), ("fetchAsync", Nat::HostFetchAsync), ("construct", Nat::HostConstruct), ("setProto", Nat::HostSetProto)] { let kk = vm.ks(k); vm.set_prop(&h, kk, V::Nat(n)); }
        let (vw, vh) = opt("--viewport").and_then(|v| { let (a, b) = v.split_once('x')?; Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?)) }).unwrap_or((1100.0, 713.0));
        for (k, x) in [("vw", vw), ("vh", vh), ("dpr", 1.0)] { let kk = vm.ks(k); vm.set_prop(&h, kk, V::F(x)); }
        let kh = vm.ks("__host"); vm.set_prop(&g, kh, h.clone());
        let ke = vm.ks("eval"); vm.set_prop(&g, ke, V::Nat(Nat::Eval));
        if let Err(m) = vm.run_source(include_str!("../jsvm_dom.js"), "prelude", false) { eprintln!("объекты браузера не поднялись: {}", m); print!("{}", vm.out); std::process::exit(1); }
        let tp = t0.elapsed().as_secs_f64() * 1000.0;
        prog("prelude", 0, 0);
        let kl = vm.ks("load"); let f = vm.get_prop(&h, kl);
        vm.st.push(V::S(html.as_str().into())); vm.st.push(V::S(page_url.as_str().into()));
        vm.invoke(f, h.clone(), 2);
        if let Some(e) = vm.exc.take() { eprintln!("загрузка оборвалась: {}", vm.to_str(&e)); }
        let tl = t0.elapsed().as_secs_f64() * 1000.0;
        vm.lp.net_wait = 5000.0;
        let n = vm.event_loop();
        // --after file.js: свой код после загрузки (проверки состояния страницы)
        if let Some(p) = opt("--after") { if let Err(m) = vm.run_source(&std::fs::read_to_string(&p).unwrap(), "after", false) { eprintln!("--after: {}", m); } vm.event_loop(); }
        if args.iter().any(|a| a == "--serve") { serve(&mut vm, &h); return; }
        let kr = vm.ks("report"); let f = vm.get_prop(&h, kr);
        let rep = vm.invoke(f, h.clone(), 0);
        let kj = vm.ks("JSON"); let js = vm.get_prop(&g, kj);
        let ks = vm.ks("stringify"); let fs = vm.get_prop(&js, ks);
        vm.st.push(rep); vm.st.push(V::N); vm.st.push(V::F(1.0));
        let txt = vm.invoke(fs, js, 3); let txt = vm.to_str(&txt).to_string();
        print!("{}", vm.out);
        if let Some(p) = opt("--report") { std::fs::write(p, &txt).unwrap(); }
        eprintln!("страница: объекты браузера {:.0} мс, разбор и скрипты {:.0} мс, всего {:.0} мс; скриптов без ошибок {}, с ошибкой {}; задач из очереди {}; исходник {} байт, перевод {:.0} мс, выполнение {:.0} мс, сеть {:.0} мс за {} запросов",
            tp, tl - tp, t0.elapsed().as_secs_f64() * 1000.0, vm.host.ok, vm.host.failed.len(), n, vm.host.src_bytes, vm.host.t_compile, vm.host.t_exec, vm.host.t_fetch, vm.host.n_fetch);
        eprintln!("  перевод по шагам, мс: разбор {} · в JSON {} · из JSON {} · команды {} · сжатие {}", PT[0].load(std::sync::atomic::Ordering::Relaxed) / 1000, PT[1].load(std::sync::atomic::Ordering::Relaxed) / 1000, PT[2].load(std::sync::atomic::Ordering::Relaxed) / 1000, PT[3].load(std::sync::atomic::Ordering::Relaxed) / 1000, PT[4].load(std::sync::atomic::Ordering::Relaxed) / 1000);
        for f in &vm.host.failed { eprintln!("  ошибка: {}", f.chars().take(200).collect::<String>()); }
        return;
    }

    let prog = &args[1];
    let psrc = std::fs::read_to_string(prog).unwrap();
    let lz = std::env::var("JSVM_LAZY").map_or(false, |v| v == "1");
    if lz { vm.host.lazy_thr = 1; cp.cur_src = Some(Rc::from(psrc.as_str())); cp.cur_shift = 0; }
    let v = parse_tree_opt(&psrc, if lz { 1 } else { 0 }, false).expect("программа не разобралась");
    let (pfid, top) = load_script(&mut vm, &mut cp, &v, plain, nofuse, &mut st);
    assert!(cp.bad.is_empty() && cp.unsup.is_empty(), "в программе есть неподдержанное: {:?} {:?}", cp.bad, cp.unsup);
    let (mut src_bytes, mut yt_nodes, mut yt_files) = (0usize, 0usize, 0usize);
    if let Some(dir) = opt("--with") {
        for f in js_files(&dir) {
            let src = std::fs::read_to_string(&f).unwrap();
            if let Some(v) = parse_tree(&src) { src_bytes += src.len(); yt_nodes += count_nodes(&v); yt_files += 1; load_script(&mut vm, &mut cp, &v, plain, nofuse, &mut st); }
        }
    }
    if let Some(p) = opt("--regex-dump") { std::fs::write(p, cp.regexes.join("\n")).unwrap(); }
    if lz { vm.host.comp = Some(Box::new(std::mem::take(&mut cp))); }
    let mut best = f64::MAX;
    for _ in 0..reps {
        vm.out.clear();
        let t0 = Instant::now();
        if let Some(m) = exec_script(&mut vm, pfid, &top) { print!("{}", vm.out); eprintln!("необработанное исключение: {}", m); std::process::exit(1); }
        vm.event_loop();
        best = best.min(t0.elapsed().as_secs_f64() * 1000.0);
    }
    print!("{}", vm.out);
    eprintln!("ms {:.1}  ({}; команд программы {}, всего команд {}, видов команд {}, правил {}, глубина {}, байт без сжатия {}, сжато {})",
        best, if plain { "без сжатия" } else { "из сжатого" }, st.prog_ins, st.all_ins, st.kinds, st.rules, st.depth, st.plain_bytes, st.comp_bytes);
    let str_bytes: usize = cp.strs.iter().map(|s| s.len() + 1).sum::<usize>() + cp.consts.iter().map(|k| match k { K::F(_) | K::Big(_) => 8, K::S(s) => s.len() + 1 }).sum::<usize>();
    eprintln!("размер: поток+правила {:.2} МБ, таблица команд {:.2} МБ, строки и числа {:.2} МБ, итого {:.2} МБ",
        st.comp_bytes as f64 / 1e6, st.ins_bytes as f64 / 1e6, str_bytes as f64 / 1e6, (st.comp_bytes + st.ins_bytes + str_bytes) as f64 / 1e6);
    if yt_files > 0 {
        let bad: usize = cp.bad_nodes;
        let mut b: Vec<_> = cp.bad.iter().collect(); b.sort_by(|x, y| y.1.cmp(x.1));
        eprintln!("YouTube: файлов {}, исходник {} байт, узлов {}, не переведено узлов {} ({:.1}%), чаще всего: {:?}",
            yt_files, src_bytes, yt_nodes, bad, 100.0 * bad as f64 / yt_nodes.max(1) as f64, &b[..b.len().min(12)]);
        let mut u: Vec<_> = cp.unsup.iter().collect(); u.sort_by(|x, y| y.1.cmp(x.1));
        eprintln!("переведено, но исполнитель ещё не умеет: {} мест: {:?}", cp.unsup_nodes, &u[..u.len().min(15)]);
    }
}

// --serve: страница остаётся живой для окна браузера. В stdout кадры «FRAME <байт>\n<json>\n», из stdin команды:
// click <jid> <x> <y> | scroll <y> | tick <мс> | quit
fn serve(vm: &mut VM, h: &V) {
    use std::io::{BufRead, Write};
    let stdout = std::io::stdout();
    let mut last = 0u64;
    let mut emit = |vm: &mut VM, force: bool| {
        if !vm.out.is_empty() { eprint!("{}", vm.out); vm.out.clear(); }
        let k = vm.ks("frame"); let f = vm.get_prop(h, k);
        let r = vm.invoke(f, h.clone(), 0);
        if let Some(e) = vm.exc.take() { eprintln!("кадр не собран: {}", vm.to_str(&e)); return; }
        let txt = vm.to_str(&r).to_string();
        use std::hash::{Hash, Hasher}; let mut hs = std::collections::hash_map::DefaultHasher::new(); txt.hash(&mut hs); let hv = hs.finish();
        if !force && hv == last { return; }
        last = hv;
        let mut o = stdout.lock(); let _ = write!(o, "FRAME {}\n{}\n", txt.len(), txt); let _ = o.flush();
    };
    prog("frame", 0, 0);
    emit(vm, true);
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let p: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| p.get(i).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
        let (call, argv, run_ms): (&str, Vec<V>, f64) = match p.first().copied() {
            Some("click") => ("click", vec![V::F(num(1)), V::F(num(2)), V::F(num(3))], 1500.0),
            Some("hover") => ("hover", vec![V::F(num(1)), V::F(num(2)), V::F(num(3))], 100.0),
            Some("scroll") => ("scrollTo", vec![V::F(num(1))], 300.0),
            Some("tick") => ("", vec![], num(1).max(16.0)),
            Some("type") => ("type", vec![V::S(line.splitn(2, ' ').nth(1).unwrap_or("").into())], 300.0),
            Some("key") => ("key", vec![V::S(p.get(1).copied().unwrap_or("").into())], 1500.0),
            Some("eval") => ("eval", vec![V::S(line.splitn(2, ' ').nth(1).unwrap_or("").into())], 16.0),
            Some("quit") | None => break,
            _ => continue,
        };
        if !call.is_empty() {
            let k = vm.ks(call); let f = vm.get_prop(h, k);
            let n = argv.len(); for a in argv { vm.st.push(a); }
            let r = vm.invoke(f, h.clone(), n);
            if let Some(e) = vm.exc.take() { eprintln!("{}: {}", call, vm.to_str(&e)); } else if call == "click" || call == "eval" { eprintln!("{}: {}", if call == "click" { "щелчок" } else { "eval" }, vm.to_str(&r)); }
        }
        vm.lp.limit = vm.lp.clock + run_ms;
        // после щелчка и клавиши страница обычно что-то запрашивает: подождать ответ, чтобы кадр был уже с ним
        vm.lp.net_wait = if call == "click" || call == "key" { 1500.0 } else { 0.0 };
        vm.event_loop();
        vm.lp.clock = vm.lp.clock.max(vm.lp.limit);
        emit(vm, call == "click" || call == "key");
        let mut o = std::io::stdout().lock(); let _ = o.write_all(b"DONE\n"); let _ = o.flush();
    }
}
