// jspack: перевести настоящие скрипты страницы в свои команды (дерево программы),
// сжать словарём пар (Re-Pair) так, чтобы читать можно было прямо из сжатого,
// проверить, что всё восстанавливается без потерь, и посчитать вес.
use oxc::allocator::Allocator;
use oxc::parser::Parser;
use oxc::span::SourceType;
use rustc_hash::FxHashMap;
use serde_json::{Map, Number, Value};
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

const FUNCS: [&str; 3] = ["FunctionExpression", "FunctionDeclaration", "ArrowFunctionExpression"];

fn enc(v: &Value, t: &mut Tables, seq: &mut Vec<u32>, brk: &mut Vec<bool>, funcs: &mut usize) {
    let mut push = |sym: u32, b: bool, seq: &mut Vec<u32>, brk: &mut Vec<bool>| { seq.push(sym); brk.push(b); };
    match v {
        Value::Null => { let a = t.atom(Atom::Null); push(a, false, seq, brk) }
        Value::Bool(b) => { let a = t.atom(if *b { Atom::True } else { Atom::False }); push(a, false, seq, brk) }
        Value::Number(n) => { let i = t.n(n.to_string()); let a = t.atom(Atom::Num(i)); push(a, false, seq, brk) }
        Value::String(s) => { let i = t.s(s); let a = t.atom(Atom::Str(i)); push(a, false, seq, brk) }
        Value::Array(xs) => {
            let a = t.atom(Atom::Arr(xs.len() as u32)); push(a, false, seq, brk);
            for x in xs { enc(x, t, seq, brk, funcs); }
        }
        Value::Object(m) => {
            let ty = m.get("type").and_then(|x| x.as_str()).map(|s| s.to_string());
            let keys: Vec<String> = m.keys().filter(|k| !(ty.is_some() && *k == "type")).cloned().collect();
            let is_fn = ty.as_deref().map_or(false, |s| FUNCS.contains(&s));
            if is_fn { *funcs += 1; }
            let sh = t.shape((ty, keys.clone()));
            let a = t.atom(Atom::Shape(sh)); push(a, is_fn, seq, brk);
            for k in &keys { enc(&m[k], t, seq, brk, funcs); }
        }
    }
}

// Читает символы прямо из сжатого: правило разворачивается на стеке по мере чтения.
struct Walker<'a> { seq: &'a [u32], pos: usize, rules: &'a [(u32, u32)], base: u32, stack: Vec<u32> }
impl<'a> Walker<'a> {
    fn next(&mut self) -> u32 {
        loop {
            let s = match self.stack.pop() { Some(s) => s, None => { let s = self.seq[self.pos]; self.pos += 1; s } };
            if s >= self.base { let (a, b) = self.rules[(s - self.base) as usize]; self.stack.push(b); self.stack.push(a); } else { return s; }
        }
    }
}

fn dec(w: &mut Walker, t: &Tables) -> Value {
    match &t.atoms[w.next() as usize] {
        Atom::Null => Value::Null, Atom::True => Value::Bool(true), Atom::False => Value::Bool(false),
        Atom::Str(i) => Value::String(t.strs[*i as usize].clone()),
        Atom::Num(i) => Value::Number(t.nums[*i as usize].parse::<Number>().unwrap()),
        Atom::Arr(n) => Value::Array((0..*n).map(|_| dec(w, t)).collect()),
        Atom::Shape(i) => {
            let (ty, keys) = &t.shapes[*i as usize];
            let mut m = Map::new();
            if let Some(ty) = ty { m.insert("type".into(), Value::String(ty.clone())); }
            for k in keys { let v = dec(w, t); m.insert(k.clone(), v); }
            Value::Object(m)
        }
    }
}

// JS разрешает «одинокие» половинки UTF-16 в строках, JSON-библиотека — нет.
// Заменяем каждую \uD800..\uDFFF на метку из частной зоны Unicode + 4 hex (без потерь, проверка идёт через то же).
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

fn varint(x: u32) -> usize { match x { 0..=127 => 1, 128..=16383 => 2, 16384..=2097151 => 3, _ => 4 } }

// Вес в «исполнимой» раскладке: символы как varint, частые получают короткие номера.
fn layout_bytes(seq: &[u32], rules: &[(u32, u32)], nsyms: usize) -> (usize, usize) {
    let mut freq = vec![0u64; nsyms];
    for &s in seq { freq[s as usize] += 1; }
    for &(a, b) in rules { freq[a as usize] += 1; freq[b as usize] += 1; }
    let mut order: Vec<u32> = (0..nsyms as u32).collect();
    order.sort_by(|a, b| freq[*b as usize].cmp(&freq[*a as usize]));
    let mut rank = vec![0u32; nsyms];
    for (r, &s) in order.iter().enumerate() { rank[s as usize] = r as u32; }
    let sb: usize = seq.iter().map(|&s| varint(rank[s as usize])).sum();
    let rb: usize = rules.iter().map(|&(a, b)| varint(rank[a as usize]) + varint(rank[b as usize])).sum();
    (sb, rb)
}

fn mb(x: usize) -> f64 { x as f64 / 1048576.0 }

fn parse_json(src: &str) -> Result<(String, f64, f64), String> {
    let alloc = Allocator::default();
    let t0 = Instant::now();
    let ret = Parser::new(&alloc, src, SourceType::script()).parse();
    if ret.diagnostics.has_errors() {
        let alloc2 = Allocator::default();
        let r2 = Parser::new(&alloc2, src, SourceType::mjs()).parse();
        if r2.diagnostics.has_errors() { return Err(format!("{}", ret.diagnostics.errors().next().unwrap())); }
        let j = r2.program.to_estree_json(false, false);
        return Ok((fix_surrogates(j), t0.elapsed().as_secs_f64(), 0.0));
    }
    let tp = t0.elapsed().as_secs_f64();
    let t1 = Instant::now();
    let j = ret.program.to_estree_json(false, false);
    Ok((fix_surrogates(j), tp, t1.elapsed().as_secs_f64()))
}

fn from_json(j: &str) -> Value {
    use serde::Deserialize;
    let mut de = serde_json::Deserializer::from_str(j);
    de.disable_recursion_limit();
    Value::deserialize(&mut de).unwrap()
}

fn main() {
    // глубокие деревья: свой стек 4 ГБ (виртуальный, занимается по мере надобности)
    std::thread::Builder::new().stack_size(4 << 30).spawn(run).unwrap().join().unwrap();
}

fn run() {
    let dir = std::env::args().nth(1).expect("папка со скриптами");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.extension().map_or(false, |x| x == "js")).collect();
    files.sort();

    let mut t = Tables::default();
    let mut seq = Vec::new(); let mut brk = Vec::new();
    let (mut src_bytes, mut funcs, mut failed, mut ok_files) = (0usize, 0usize, Vec::new(), Vec::new());
    let (mut t_parse, mut t_json, mut t_enc) = (0.0, 0.0, 0.0);
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        match parse_json(&src) {
            Err(e) => failed.push(format!("{}: {}", f.file_name().unwrap().to_string_lossy(), e)),
            Ok((json, tp, tj)) => {
                t_parse += tp; t_json += tj;
                let t2 = Instant::now();
                let mut v: Value = from_json(&json);
                drop(json); strip(&mut v);
                let start = seq.len();
                enc(&v, &mut t, &mut seq, &mut brk, &mut funcs);
                brk[start] = true; // файл — тоже граница
                t_enc += t2.elapsed().as_secs_f64();
                src_bytes += src.len(); ok_files.push(f.clone());
            }
        }
    }
    let nterm = t.atoms.len() as u32;
    let tables_bytes: usize = t.strs.iter().map(|s| s.len() + varint(s.len() as u32)).sum::<usize>()
        + t.nums.iter().map(|s| s.len() + 1).sum::<usize>()
        + t.shapes.iter().map(|(ty, ks)| ty.as_ref().map_or(1, |s| s.len() + 1) + ks.iter().map(|k| k.len() + 1).sum::<usize>()).sum::<usize>()
        + t.atoms.len() * 4;
    let strs_bytes: usize = t.strs.iter().map(|s| s.len()).sum();
    {
        let mut v: Vec<usize> = t.strs.iter().map(|s| s.len()).collect(); v.sort_unstable_by(|a, b| b.cmp(a));
        let big: usize = v.iter().filter(|&&l| l >= 1000).sum(); let nbig = v.iter().filter(|&&l| l >= 1000).count();
        let short: usize = v.iter().filter(|&&l| l <= 3).sum();
        println!("строк разных {}: длинных (≥1 КБ) {} на {:.2} MB, коротких имён (≤3 симв.) {:.2} MB, самая длинная {:.2} MB",
            v.len(), nbig, mb(big), mb(short), mb(v[0]));
        let mut z = Vec::new(); for s in &t.strs { z.extend_from_slice(s.as_bytes()); z.push(0); }
        std::fs::write("/private/tmp/claude-501/s/867951551559/scratchpad/strs.bin", &z).unwrap();
    }
    let (raw_seq, _) = layout_bytes(&seq, &[], nterm as usize);
    println!("файлов переведено {} из {}, не перевелось {}", ok_files.len(), files.len(), failed.len());
    for e in &failed { println!("  ошибка: {}", &e[..e.len().min(160)]); }
    println!("исходный текст JS: {:.2} MB, функций: {}", mb(src_bytes), funcs);
    println!("время: разбор {:.2} с, промежуточный JSON {:.2} с, запись команд {:.2} с", t_parse, t_json, t_enc);
    println!("команды до сжатия: {} символов = {:.2} MB + таблицы {:.2} MB (из них строки {:.2} MB) = {:.2} MB",
        seq.len(), mb(raw_seq), mb(tables_bytes), mb(strs_bytes), mb(raw_seq + tables_bytes));

    // Re-Pair пачками: не склеиваем через начало функции, чтобы любую функцию можно было начать читать сразу.
    let t3 = Instant::now();
    let mut rules: Vec<(u32, u32)> = Vec::new();
    for _round in 0..200 {
        let mut cnt: FxHashMap<u64, u32> = FxHashMap::default();
        for i in 0..seq.len().saturating_sub(1) {
            if !brk[i + 1] { *cnt.entry(((seq[i] as u64) << 32) | seq[i + 1] as u64).or_insert(0) += 1; }
        }
        let mut best: Vec<(u64, u32)> = cnt.into_iter().filter(|&(_, c)| c >= 4).collect();
        if best.is_empty() { break; }
        best.sort_by(|a, b| b.1.cmp(&a.1));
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
        seq = ns; brk = nb;
    }
    let t_comp = t3.elapsed().as_secs_f64();
    let nsyms = nterm as usize + rules.len();
    let (sb, rb) = layout_bytes(&seq, &rules, nsyms);
    let total = sb + rb + tables_bytes;
    println!("сжатие словарём: {:.2} с, правил {}, осталось символов {}", t_comp, rules.len(), seq.len());
    println!("сжатые команды: поток {:.2} MB + правила {:.2} MB + таблицы {:.2} MB = {:.2} MB",
        mb(sb), mb(rb), mb(tables_bytes), mb(total));
    let starts = brk.iter().filter(|&&b| b).count();
    println!("точек входа (начала функций и файлов), откуда можно читать сразу: {}", starts);

    // Проверка без потерь: читаем прямо из сжатого и сравниваем с исходным деревом.
    let t4 = Instant::now();
    let mut w = Walker { seq: &seq, pos: 0, rules: &rules, base: nterm, stack: Vec::new() };
    let mut decoded = Vec::new();
    for _ in &ok_files { decoded.push(dec(&mut w, &t)); }
    let t_walk = t4.elapsed().as_secs_f64();
    let mut same = 0;
    for (f, d) in ok_files.iter().zip(decoded.iter()) {
        let src = std::fs::read_to_string(f).unwrap();
        let (json, _, _) = parse_json(&src).unwrap();
        let mut v: Value = from_json(&json); strip(&mut v);
        if &v == d { same += 1; } else { println!("  НЕ совпало: {}", f.display()); }
    }
    println!("чтение всего прямо из сжатого: {:.2} с; совпало байт в байт по дереву: {} из {}", t_walk, same, ok_files.len());
}
