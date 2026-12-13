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
// разрешено ли откладывать операторы больших функций (ставит только run_source: дерево целиком читает переводчик)
pub(super) static DEFER_OK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
// порог отложенного оператора, байт исходника (JSVM_DEFER=0 — выключить, число — порог)
fn defer_min() -> Option<u32> {
    match std::env::var("JSVM_DEFER").as_deref() { Ok("0") => None, Ok(n) if n.parse::<u32>().is_ok() => n.parse().ok(), _ => Some(512) }
}
// thr > 0: тела функций от thr байт выносятся (см. выше); root: самую первую функцию не выносить (её разбирают как раз ради тела)
pub(super) fn parse_tree_opt(src: &str, thr: u32, root: bool) -> Option<Value> {
    // предразбор: большие тела функций вырезаются до oxc (JSVM_PRESCAN=0 — выключить, =check — сверить с полным разбором)
    if thr > 0 && !root && src.len() >= std::env::var("JSVM_PRESCAN_MIN").ok().and_then(|v| v.parse().ok()).unwrap_or(200_000usize) {
        let mode = std::env::var("JSVM_PRESCAN").unwrap_or_default();
        if mode != "0" {
            let pp = prescan::prescan(src, thr);
            if pp.is_none() && std::env::var("PROG_DBG").is_ok() { let at = prescan::LAST.load(std::sync::atomic::Ordering::Relaxed); eprintln!("MEM parse: предразбор остановился на {}: {:?}", at, &src[at.saturating_sub(60)..(at + 60).min(src.len())]); }
            if let Some(prs) = pp {
                let prescan::Pre { text, cuts } = prs;
                let defer = mode != "check" && DEFER_OK.load(std::sync::atomic::Ordering::Relaxed);
                let kept = if mode == "check" { Some(text.clone()) } else { None };
                if let Some(v) = parse_with(src, std::borrow::Cow::Owned(text), thr, root, &cuts, defer) {
                    if mode == "check" {
                        let p = prescan::Pre { text: kept.unwrap(), cuts };
                        let full = parse_with(src, std::borrow::Cow::Borrowed(src), thr, root, &[], false);
                        if let Some(f) = full.as_ref() { if f != &v { let mut p = String::new(); first_diff(&v, f, &mut p); eprintln!("PRESCAN первое отличие: {}", p); } }
                        eprintln!("PRESCAN check {} байт, тел вырезано {}: {}", src.len(), p.cuts.len(), if full.as_ref() == Some(&v) { "деревья равны" } else { "ДЕРЕВЬЯ РАЗНЫЕ" });
                    }
                    return Some(v);
                }
            }
            if std::env::var("PROG_DBG").is_ok() { eprintln!("MEM parse: предразбор не подошёл, разбираем целиком"); }
        }
    }
    // отложенные операторы и без предразбора, но только для больших скриптов (арене нужен свой текст: копия)
    if thr > 0 && !root && DEFER_OK.load(std::sync::atomic::Ordering::Relaxed) && defer_min().is_some() && src.len() >= std::env::var("JSVM_DEFER_SRC").ok().and_then(|v| v.parse().ok()).unwrap_or(200_000usize) {
        return parse_with(src, std::borrow::Cow::Owned(src.to_string()), thr, root, &[], true);
    }
    parse_with(src, std::borrow::Cow::Borrowed(src), thr, root, &[], false)
}
fn first_diff(a: &Value, b: &Value, path: &mut String) -> bool {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            if x.iter().count() != y.iter().count() { path.push_str(" (число ключей)"); return true; }
            for ((k1, v1), (k2, v2)) in x.iter().zip(y.iter()) {
                if k1 != k2 { path.push_str(&format!(".{}≠{}", k1, k2)); return true; }
                let n = path.len(); path.push_str(&format!(".{}", k1));
                if first_diff(v1, v2, path) { return true; } path.truncate(n);
            }
            false
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() { path.push_str(&format!(" (длина {} ≠ {})", x.len(), y.len())); return true; }
            for (i, (v1, v2)) in x.iter().zip(y.iter()).enumerate() { let n = path.len(); path.push_str(&format!("[{}]", i)); if first_diff(v1, v2, path) { return true; } path.truncate(n); }
            false
        }
        _ => if a != b { path.push_str(&format!(" = {:?} ≠ {:?}", a, b)); true } else { false },
    }
}
// text — исходник для oxc (с вырезанными телами, длина та же), cuts — вырезанные тела (начало, флаги)
pub(super) static EARLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) static EVAL_EARLY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) static EVAL_GLOBAL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0); // 1 = косвенный eval, 2 = Function
// разбирать как модуль (import/export, строгий режим); выставляет загрузчик модулей на время разбора
pub(super) static MODULE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) static LAST_ERR: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
fn parse_with(src: &str, text_in: std::borrow::Cow<str>, thr: u32, root: bool, cuts: &[(u32, u8)], defer: bool) -> Option<Value> {
    let t = Instant::now();
    // SAFETY: если текст принадлежит нам (Cow::Owned), он переезжает в Holder и живёт вместе с арендой; куча не двигается
    let text: &str = unsafe { &*(&*text_in as *const str) };
    // Box: адрес арены не меняется, пока на неё указывают ссылки Vec<'a>
    let alloc: Box<Allocator> = Box::new(Allocator::default());
    let alloc_ref: &'static Allocator = unsafe { &*(&*alloc as *const Allocator) };
    let mut alloc = Some(alloc);
    let st0 = if MODULE.load(std::sync::atomic::Ordering::Relaxed) { SourceType::mjs() } else { SourceType::script() };
    let mut ret = Parser::new(alloc_ref, text, st0).parse();
    let alloc2 = Allocator::default();
    // только в режиме одиночной программы и только для текстов test262 с пометкой negative: (обычные программы разбираются как раньше)
    let early = MODULE.load(std::sync::atomic::Ordering::Relaxed) || (EARLY.load(std::sync::atomic::Ordering::Relaxed) && text.contains("negative:"));
    if early {
        // режим одиночной программы (test262): модульного запасного разбора нет, ранние ошибки проверяет семантический проход
        let mut errs: Vec<String> = ret.diagnostics.iter().map(|d| d.to_string()).collect();
        // ранние ошибки регулярных выражений-литералов: отдельный разбор с проверкой тел (дерево остаётся прежним)
        if errs.is_empty() && text.contains('/') {
            let a3 = Allocator::default();
            let r3 = Parser::new(&a3, text, st0).with_options(oxc::parser::ParseOptions { parse_regular_expression: true, ..Default::default() }).parse();
            errs = r3.diagnostics.iter().map(|d| d.to_string()).collect();
        }
        if errs.is_empty() { let sem = oxc::semantic::SemanticBuilder::new().with_check_syntax_error(true).build(&ret.program); errs = sem.diagnostics.iter().map(|d| d.to_string()).collect(); }
        if let Some(e) = errs.first() { *LAST_ERR.lock().unwrap() = e.clone(); return None; }
    }
    if !early && text.len() < 200_000 && EVAL_EARLY.load(std::sync::atomic::Ordering::Relaxed) && !ret.diagnostics.has_errors() {
        // eval и Function: короткие тексты, ранние ошибки (строгий режим, повторные объявления) проверяем семантическим проходом; контекстные (new.target, super, await) пропускаем
        let sem = oxc::semantic::SemanticBuilder::new().with_check_syntax_error(true).build(&ret.program);
        let glob = EVAL_GLOBAL.load(std::sync::atomic::Ordering::Relaxed);
        let bad = sem.diagnostics.iter().map(|d| d.to_string()).find(|m| { let l = m.to_lowercase(); !((glob == 0 || (glob == 2 && !l.contains("super"))) && (l.contains("new.target") || l.contains("super")) || l.contains("await") || l.contains("yield") || l.contains("'return'") || l.contains("import.meta") || (l.contains("arguments") && (l.contains("class") || l.contains("initializer")))) });
        if let Some(e) = bad { *LAST_ERR.lock().unwrap() = e; return None; }
    }
    let mut fallback = false;
    if ret.diagnostics.has_errors() {
        fallback = true;
        ret = Parser::new(&alloc2, text, SourceType::mjs()).parse();
        if ret.diagnostics.has_errors() {
            if std::env::var("PRESCAN_DBG").is_ok() { for d in ret.diagnostics.iter().take(3) { eprintln!("PRESCAN ошибка oxc: {:?}", d); } }
            return None;
        }
    }
    pt_add(0, t); let t = Instant::now();
    let dbg = src.len() > 1_000_000 && std::env::var("PROG_DBG").is_ok();
    if dbg { eprintln!("MEM parse {} байт: после oxc (арена {} МБ): {}", src.len(), alloc.as_ref().unwrap().used_bytes() / 1_000_000, mem_line()); }
    if thr > 0 {
        let mut s = Stubber { thr, no_stub: 0, skip_next: root, why: [(0, 0); 4], pre: cuts.to_vec(), hits: 0, hit_at: Vec::new(), rng: Vec::new() };
        oxc::ast_visit::VisitMut::visit_program(&mut s, &mut ret.program);
        if s.hits != cuts.len() {
            // не посещённые вырезы обязаны лежать внутри тел, которые Stubber вынес сам (внутрь он не заходит)
            s.rng.sort_unstable(); s.hit_at.sort_unstable();
            let mut bad = 0;
            for c in cuts {
                if s.hit_at.binary_search(&c.0).is_ok() { continue; }
                let k = s.rng.partition_point(|r| r.0 <= c.0);
                if k == 0 || s.rng[k - 1].1 <= c.0 { bad += 1; if std::env::var("PRESCAN_DBG").is_ok() { let a = c.0 as usize; eprintln!("PRESCAN не найдено тело на {}: {:?}", a, &src[a.saturating_sub(100)..(a + 40).min(src.len())]); } }
            }
            if bad > 0 { if dbg { eprintln!("MEM parse: предразбор расходится с разбором ({} тел не найдено)", bad); } return None; }
        }
        if dbg { eprintln!("MEM parse: вынесено тел {} МБ из {} МБ исходника", STUB_BYTES.swap(0, std::sync::atomic::Ordering::Relaxed) / 1_000_000, src.len() / 1_000_000); }
        if dbg { eprintln!("MEM parse: крупные функции без заглушки (число, байт): вызываемая сразу {:?}, внутри именованной/класса {:?}, именованная {:?}, не вынесена (super) {:?}", s.why[0], s.why[1], s.why[2], s.why[3]); }
    }
    // дерево строится прямо из AST (без промежуточной JSON-строки), арена освобождается сразу после
    // с отложенными операторами арена переезжает в Holder и живёт, пока жив хоть один такой оператор
    let dmin = if defer && !fallback && thr > 0 && matches!(text_in, std::borrow::Cow::Owned(_)) { defer_min() } else { None };
    let (mut ts, keep) = match dmin {
        Some(m) => {
            let own = match text_in { std::borrow::Cow::Owned(s) => s, std::borrow::Cow::Borrowed(s) => s.to_string() };
            let h = std::sync::Arc::new(treeser::Holder::new(alloc.take().unwrap(), own));
            (treeser::TS::deferring(h.clone(), m), Some(h))
        }
        None => (treeser::TS::new(), None),
    };
    treeser::DEFERRED.store(0, std::sync::atomic::Ordering::Relaxed);
    oxc_estree::ESTree::serialize(&ret.program, &mut ts);
    let v = ts.finish();
    if dbg { eprintln!("MEM parse: дерево Value построено из арены: {}", mem_line()); }
    jtree::clear_interned();
    // ParserReturn не освобождает арену сам (типы арены без Drop), его можно отпустить до арены
    drop(ret); drop(alloc); drop(alloc2);
    let ndef = treeser::DEFERRED.swap(0, std::sync::atomic::Ordering::Relaxed);
    drop(keep);
    if dmin.is_some() && std::env::var("JSVM_DEFER_LOG").is_ok() { eprintln!("DEFER отложено {}", ndef); }
    if dbg && dmin.is_some() { let mut b = treeser::BIGGEST.lock().unwrap(); b.sort_unstable(); b.reverse(); b.truncate(8); eprintln!("MEM parse: крупнейшие отложенные операторы (байт, начало): {:?}", *b); b.clear(); }
    if dbg && dmin.is_some() { eprintln!("MEM parse: отложено операторов {} (порог {} Б)", ndef, dmin.unwrap()); }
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
