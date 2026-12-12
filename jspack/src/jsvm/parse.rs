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
        if dbg { eprintln!("MEM parse: вынесено тел {} МБ из {} МБ исходника", STUB_BYTES.swap(0, std::sync::atomic::Ordering::Relaxed) / 1_000_000, src.len() / 1_000_000); }
        if dbg { eprintln!("MEM parse: крупные функции без заглушки (число, байт): вызываемая сразу {:?}, внутри именованной/класса {:?}, именованная {:?}, не вынесена (super) {:?}", s.why[0], s.why[1], s.why[2], s.why[3]); }
    }
    // дерево строится прямо из AST (без промежуточной JSON-строки), арена освобождается сразу после
    let mut ts = treeser::TS::new();
    oxc_estree::ESTree::serialize(&ret.program, &mut ts);
    let v = ts.finish();
    if dbg { eprintln!("MEM parse: дерево Value построено из арены: {}", mem_line()); }
    jtree::clear_interned();
    drop(ret); drop(alloc); drop(alloc2);
    if dbg { eprintln!("MEM parse: после освобождения арены: {}", mem_line()); }
    pt_add(1, t); pt_add(2, Instant::now());
    if dbg { dump_tree_stats(&v, 0); }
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
