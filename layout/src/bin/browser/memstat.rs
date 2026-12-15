//! Счётчики памяти для диагностики (RB_MEMSTAT=1). Без флага: счётчик выключен, поведение не меняется.
//! Что даёт: живые байты, которые запросил код (счётчик обёртки над системным аллокатором), по фазам
//! (метки из layout::memtrace), размеры основных структур и число их штук. Вывод — поле "memstat" в --report-json.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Mutex;

pub struct Counting;

static ON: AtomicBool = AtomicBool::new(false);
static LIVE: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);

#[inline]
fn add(n: isize) {
    let now = LIVE.fetch_add(n, Ordering::Relaxed) + n;
    PEAK.fetch_max(now, Ordering::Relaxed);
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if ON.load(Ordering::Relaxed) {
            add(l.size() as isize);
        }
        System.alloc(l)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if ON.load(Ordering::Relaxed) {
            add(-(l.size() as isize));
        }
        System.dealloc(p, l)
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        if ON.load(Ordering::Relaxed) {
            add(new as isize - l.size() as isize);
        }
        System.realloc(p, l, new)
    }
}

/// (метка, живые МБ в этот момент, пик МБ с прошлой метки)
static PHASES: Mutex<Vec<(&'static str, f64, f64)>> = Mutex::new(Vec::new());

fn mb(b: isize) -> f64 {
    (b as f64 / 1048576.0 * 100.0).round() / 100.0
}

fn hook(label: &'static str) {
    let live = LIVE.load(Ordering::Relaxed);
    let peak = PEAK.swap(live, Ordering::Relaxed);
    if let Ok(mut v) = PHASES.lock() {
        v.push((label, mb(live), mb(peak)));
    }
}

/// Включает счётчик, если задан RB_MEMSTAT (вызывать в начале main).
pub fn init() {
    if std::env::var_os("RB_MEMSTAT").is_some() {
        ON.store(true, Ordering::Relaxed);
        layout::memtrace::set_hook(hook);
    }
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Метка фазы из кода браузера (то же, что layout::memtrace::mark, но сразу).
pub fn mark(label: &'static str) {
    if on() {
        hook(label);
    }
}

/// Раздел отчёта: фазы, размеры структур и число их штук для страницы.
pub fn section(page: &layout::Page) -> serde_json::Value {
    use serde_json::json;
    let phases: Vec<_> = PHASES.lock().map(|v| v.clone()).unwrap_or_default();
    let ph: Vec<_> =
        phases.iter().map(|(l, live, pk)| json!({"фаза": l, "живые_МБ": live, "пик_с_прошлой_МБ": pk})).collect();
    let dom = &page.dom;
    let text_b: usize = dom
        .iter()
        .map(|n| {
            n.tag.len()
                + n.text.len()
                + n.id.len()
                + n.attrs.iter().map(|(a, b)| a.len() + b.len()).sum::<usize>()
                + n.classes.iter().map(|c| c.len()).sum::<usize>()
        })
        .sum();
    let css_b: usize = page.list.iter().map(|(_, f)| std::fs::metadata(f).map(|m| m.len() as usize).unwrap_or(0)).sum();
    let env = layout::css::Env { vw: 1280.0, vh: 800.0, dpr: 1.0 };
    let (sheet, ncss) = layout::sheet(page, &env);
    let decl_n: usize = sheet.rules.iter().map(|r| r.decls.len()).sum();
    let decl_b: usize =
        sheet.rules.iter().map(|r| r.decls.iter().map(|d| d.name.len() + d.value.len()).sum::<usize>()).sum();
    let sel_n: usize = sheet.rules.iter().map(|r| r.sel.parts.iter().map(|p| p.len()).sum::<usize>()).sum();
    json!({
        "фазы": ph,
        "живые_сейчас_МБ": mb(LIVE.load(Ordering::Relaxed)),
        "пик_всего_МБ": mb(PEAK.load(Ordering::Relaxed)),
        "размеры_структур_байт": {
            "Node": std::mem::size_of::<layout::html::Node>(),
            "Style": std::mem::size_of::<layout::style::Style>(),
            "Rule": std::mem::size_of::<layout::css::Rule>(),
            "Decl": std::mem::size_of::<layout::css::Decl>(),
            "Item": std::mem::size_of::<layout::paint::Item>()
        },
        "дом": {"узлов": dom.len(), "байт_строк_узлов": text_b},
        "css": {"файлов_css": page.list.len(), "байт_файлов_css_на_диске": css_b, "байт_текста_css_разобранного": ncss,
                "правил": sheet.rules.len(), "объявлений": decl_n, "байт_имён_и_значений": decl_b, "частей_селекторов": sel_n,
                "правил_font_face": sheet.font_faces.len()}
    })
}
