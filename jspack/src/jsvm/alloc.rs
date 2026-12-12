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
