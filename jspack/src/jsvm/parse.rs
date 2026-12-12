// Разбор исходника: oxc → ESTree-JSON → компактное дерево jtree::Value.
use super::*;

// ---------- разбор (как в jsrun) ----------
// одиночные суррогаты \uD8xx в JSON: serde_json их не принимает, ставим перед ними метку U+F8FF (на 1 байт длиннее).
// Правка идёт на месте, с конца к началу, без второй копии строки (на больших скриптах копия стоила ~90 МБ пика).
pub(super) fn fix_surrogates(j: String) -> String {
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
pub(super) fn parse_tree(src: &str) -> Option<Value> { parse_tree_opt(src, 0, false) }
// thr > 0: тела функций от thr байт выносятся (см. выше); root: самую первую функцию не выносить (её разбирают как раз ради тела)
pub(super) fn parse_tree_opt(src: &str, thr: u32, root: bool) -> Option<Value> {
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
pub(super) fn unescape(s: &str) -> String {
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
