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
