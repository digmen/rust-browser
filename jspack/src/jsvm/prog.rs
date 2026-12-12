// Отладочные замеры загрузки: строки «PROG <этап> …» для полосы в окне и «MEM …» при PROG_DBG=1,
// суммарное время по шагам перевода (PT).
use super::*;

pub(super) static PROG_DBG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
// --serve: этапы загрузки для полосы в окне браузера: «PROG <этап> <a> <b> <мс от старта движка>»
pub(super) static PROG_ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) static PROG_T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
pub(super) fn prog(stage: &str, a: usize, b: usize) {
    if !PROG_ON.load(std::sync::atomic::Ordering::Relaxed) { return; }
    let ms = PROG_T0.get_or_init(Instant::now).elapsed().as_millis();
    use std::io::Write; let mut o = std::io::stdout().lock(); let _ = writeln!(o, "PROG {stage} {a} {b} {ms}"); let _ = o.flush();
    if *PROG_DBG.get_or_init(|| std::env::var("PROG_DBG").is_ok()) { eprintln!("MEM {stage} {a} {b} {ms}ms: {}", mem_line()); }
}
pub(super) static PT: [std::sync::atomic::AtomicU64; 6] = [const { std::sync::atomic::AtomicU64::new(0) }; 6];
pub(super) fn pt_add(i: usize, t: Instant) { PT[i].fetch_add(t.elapsed().as_micros() as u64, std::sync::atomic::Ordering::Relaxed); }

// Отладка памяти (PROG_DBG=1): из чего состоит дерево разбора — узлы по типам и по глубине вложенности функций.
pub(super) fn dump_tree_stats(v: &Value, json_len: usize) {
    eprintln!("MEM parse: дерево Value построено: {}", mem_line());
    // из чего состоит дерево: число узлов по типам (только для отладки)
    fn walk(v: &Value, c: &mut std::collections::HashMap<String, usize>, n: &mut usize) {
        match v {
            Value::Object(m) => { *n += 1; if let Some(Value::String(t)) = m.get("type") { *c.entry(t.to_string()).or_default() += 1; } for x in m.values() { walk(x, c, n); } }
            Value::Array(a) => { for x in a { walk(x, c, n); } }
            _ => {}
        }
    }
    let (mut c, mut n) = (std::collections::HashMap::new(), 0usize); walk(v, &mut c, &mut n);
    let mut cv: Vec<_> = c.into_iter().collect(); cv.sort_by(|a, b| b.1.cmp(&a.1));
    eprintln!("MEM parse: узлов {} ({} байт JSON на узел); топ: {:?}", n, json_len / n.max(1), &cv[..cv.len().min(12)]);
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
    let (mut h, mut stubs, mut fns) = ([0usize; 8], 0usize, 0usize); walk2(v, 0, &mut h, &mut stubs, &mut fns);
    eprintln!("MEM parse: узлы по глубине функций {:?}; функций {}, из них заглушек {}", h, fns, stubs);
}
