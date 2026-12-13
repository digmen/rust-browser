// Счётчик памяти: обёртка над mimalloc считает живые байты и их пик (замеры PROG_DBG=1).

// Аллокатор-счётчик: считает живые байты и их пик (нужно для замеров памяти, PROG_DBG=1)
pub(super) struct Counting;
pub(super) static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub(super) static PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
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
#[global_allocator] pub(super) static ALLOC: Counting = Counting;
unsafe extern "C" { fn mi_process_info(elapsed: *mut usize, user: *mut usize, sys: *mut usize, cur_rss: *mut usize, peak_rss: *mut usize, cur_commit: *mut usize, peak_commit: *mut usize, faults: *mut usize); }
// «живое МБ / пик живого МБ / RSS МБ / пик RSS МБ» одной строкой
pub(super) fn mem_line() -> String {
    use std::sync::atomic::Ordering::Relaxed;
    let mut z = [0usize; 8];
    unsafe { mi_process_info(&mut z[0], &mut z[1], &mut z[2], &mut z[3], &mut z[4], &mut z[5], &mut z[6], &mut z[7]); }
    format!("live {:.0} peak {:.0} rss {:.0} peak_rss {:.0} commit {:.0} foot {:.0}", LIVE.load(Relaxed) as f64 / 1e6, PEAK.load(Relaxed) as f64 / 1e6, z[3] as f64 / 1e6, z[4] as f64 / 1e6, z[5] as f64 / 1e6, footprint() as f64 / 1e6)
}
// строка «MEM <метка>: …» при PROG_DBG=1 (для tests/mem/run.sh)
pub(super) fn mem_dbg(tag: &str) { if *super::PROG_DBG.get_or_init(|| std::env::var("PROG_DBG").is_ok()) { eprintln!("MEM {}: {}", tag, mem_line()); } }

unsafe extern "C" { fn mi_collect(force: bool); }
// Вернуть операционной системе страницы, освобождённые после перевода большого скрипта (иначе RSS остаётся на уровне пика).
pub(super) fn trim_memory() { unsafe { mi_collect(true) } }

// Сколько памяти процесс держит сейчас (байт): на macOS phys_footprint (учитывает возвращённые ОС страницы, в отличие от resident_size), на Linux RSS из /proc.
#[cfg(target_os = "macos")]
pub(super) fn footprint() -> usize {
    unsafe extern "C" { static mach_task_self_: u32; fn task_info(t: u32, flavor: u32, info: *mut u64, cnt: *mut u32) -> i32; }
    let mut buf = [0u64; 128]; let mut cnt = 256u32;
    // TASK_VM_INFO = 22; phys_footprint лежит со смещения 144
    if unsafe { task_info(mach_task_self_, 22, buf.as_mut_ptr(), &mut cnt) } != 0 { return 0; }
    buf[18] as usize
}
#[cfg(not(target_os = "macos"))]
pub(super) fn footprint() -> usize {
    std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split_whitespace().nth(1).and_then(|x| x.parse::<usize>().ok())).map_or(0, |p| p * 4096)
}

// Диагностика (Linux, PROG_DBG): сколько физической памяти лежит в областях разного размера (стеки сопрограмм ~64 МБ, стеки значений ~4 МБ, прочее) и сколько из неё занято огромными страницами.
#[cfg(not(target_os = "macos"))]
pub(super) fn vma_report() -> String {
    let Ok(t) = std::fs::read_to_string("/proc/self/smaps") else { return String::new() };
    // классы: <1 МБ, 1–8 МБ, 8–128 МБ, больше
    let mut cnt = [0usize; 4]; let mut rss = [0usize; 4]; let mut huge = [0usize; 4]; let mut cur = 0usize;
    for l in t.lines() {
        let b = l.as_bytes();
        if b.first().map_or(false, |c| c.is_ascii_hexdigit()) && l.contains('-') && l.split_whitespace().next().map_or(false, |r| r.contains('-')) {
            let r = l.split_whitespace().next().unwrap(); let (a, e) = r.split_once('-').unwrap();
            let (a, e) = (usize::from_str_radix(a, 16).unwrap_or(0), usize::from_str_radix(e, 16).unwrap_or(0));
            let n = e.saturating_sub(a); cur = if n < 1 << 20 { 0 } else if n <= 8 << 20 { 1 } else if n <= 128 << 20 { 2 } else { 3 }; cnt[cur] += 1;
        } else if let Some(v) = l.strip_prefix("Rss:") { rss[cur] += v.trim().trim_end_matches(" kB").trim().parse::<usize>().unwrap_or(0); }
        else if let Some(v) = l.strip_prefix("AnonHugePages:") { huge[cur] += v.trim().trim_end_matches(" kB").trim().parse::<usize>().unwrap_or(0); }
    }
    let thp = std::fs::read_to_string("/sys/kernel/mm/transparent_hugepage/enabled").unwrap_or_default();
    format!("vma <1М: {} обл {} МБ (огромных {}); 1-8М: {} обл {} МБ (огромных {}); 8-128М: {} обл {} МБ (огромных {}); >128М: {} обл {} МБ (огромных {}); thp {}",
        cnt[0], rss[0] / 1024, huge[0] / 1024, cnt[1], rss[1] / 1024, huge[1] / 1024, cnt[2], rss[2] / 1024, huge[2] / 1024, cnt[3], rss[3] / 1024, huge[3] / 1024, thp.trim())
}
#[cfg(target_os = "macos")]
pub(super) fn vma_report() -> String { String::new() }

// Выключить огромные страницы (THP) для процесса: аллокатор получает память большими областями, и ядро отдаёт по 2 МБ физической памяти
// на первое же касание (замер CI: каждый запущенный генератор/async со стеком значений на 4 МБ держал 2 МБ вместо ~50 КБ).
#[cfg(target_os = "linux")]
pub(super) fn no_huge_pages() {
    unsafe extern "C" { fn prctl(option: i32, a2: u64, a3: u64, a4: u64, a5: u64) -> i32; }
    // PR_SET_THP_DISABLE = 41
    unsafe { prctl(41, 1, 0, 0, 0); }
}
#[cfg(not(target_os = "linux"))]
pub(super) fn no_huge_pages() {}
