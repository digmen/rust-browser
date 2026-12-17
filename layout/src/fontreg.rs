//! Реестр веб-шрифтов страницы (@font-face): имя семейства → номер семейства (с `FIRST`) и загруженные лица.
//! Лица живут до конца работы программы: каждый файл загружается один раз, поэтому их не освобождаем.
//! Адреса, которые ещё не скачаны, стоят в очереди `take_pending`; скачивает их окно в фоне.
//! Пока лица нет, семейство пропускается и текст рисуется следующим в `font-family` (как в браузере).
use ab_glyph::{Font, FontVec};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// Первый номер семейства веб-шрифта; системные семейства имеют номера 0…7 (см. `layout::FAM_*`).
pub const FIRST: u8 = 8;
/// Больше семейств на страницу не регистрируем: номер помещается в старшие биты лица (u8).
const MAX_FAMILIES: usize = 24;

#[derive(Default)]
struct Reg {
    /// имена семейств в нижнем регистре; номер = FIRST + индекс
    names: Vec<String>,
    /// (семейство, начертание) уже поставлено в очередь — второй раз не качаем
    claimed: HashSet<(u8, usize)>,
    /// адреса, которые окно ещё должно скачать: (семейство, начертание, адрес)
    pending: Vec<(u8, usize, String)>,
    loaded: HashMap<(u8, usize), &'static FontVec>,
    /// метрики обычного лица (ascent, descent, lineGap) в долях кегля: нужны для line-height: normal
    metrics: HashMap<u8, (f32, f32, f32)>,
}

fn reg() -> MutexGuard<'static, Reg> {
    static R: OnceLock<Mutex<Reg>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Reg::default())).lock().unwrap_or_else(|e| e.into_inner())
}

static GEN: AtomicU64 = AtomicU64::new(0);

/// Меняется, когда меняется ответ `id_of` или `metrics`: появилось семейство или загрузилось лицо.
pub fn generation() -> u64 {
    GEN.load(Ordering::Relaxed)
}

/// Номер семейства по имени в нижнем регистре, если хотя бы одно его лицо уже загружено.
pub fn id_of(name: &str) -> Option<u8> {
    let r = reg();
    let i = r.names.iter().position(|n| n == name)?;
    let fam = FIRST + i as u8;
    r.loaded.keys().any(|k| k.0 == fam).then_some(fam)
}

/// Объявление лица из @font-face: семейство (нижний регистр), нижняя граница жирности, курсив, адрес файла.
/// Начертание, для которого адрес уже поставлен, не заменяется (первое объявление побеждает).
pub fn declare(family: &str, weight_min: u16, italic: bool, url: &str) {
    let mut r = reg();
    let i = match r.names.iter().position(|n| n == family) {
        Some(i) => i,
        None => {
            if r.names.len() >= MAX_FAMILIES {
                return;
            }
            r.names.push(family.to_string());
            GEN.fetch_add(1, Ordering::Relaxed);
            r.names.len() - 1
        }
    };
    let fam = FIRST + i as u8;
    let k = (weight_min >= 600) as usize + 2 * italic as usize;
    if r.claimed.insert((fam, k)) {
        r.pending.push((fam, k, url.to_string()));
    }
}

/// Адреса, которые нужно скачать (и очередь очищается).
pub fn take_pending() -> Vec<(u8, usize, String)> {
    std::mem::take(&mut reg().pending)
}

/// Положить загруженное лицо. Файл остаётся в памяти навсегда.
pub fn put(fam: u8, k: usize, font: FontVec) {
    let upm = font.units_per_em().unwrap_or(1000.0).max(1.0);
    let m = (font.ascent_unscaled() / upm, -font.descent_unscaled() / upm, font.line_gap_unscaled() / upm);
    let f: &'static FontVec = Box::leak(Box::new(font));
    let mut r = reg();
    r.loaded.insert((fam, k), f);
    GEN.fetch_add(1, Ordering::Relaxed);
    if k == 0 {
        r.metrics.insert(fam, m);
    }
}

/// Метрики `line-height: normal` (ascent, descent, lineGap в долях кегля) обычного лица веб-шрифта, если оно загружено.
pub fn metrics(fam: u8) -> Option<(f32, f32, f32)> {
    reg().metrics.get(&fam).copied()
}

/// Загруженное лицо семейства веб-шрифта в начертании `k` (0 обычный, 1 полужирный, 2 курсив, 3 полужирный курсив).
pub fn get(fam: u8, k: usize) -> Option<&'static FontVec> {
    reg().loaded.get(&(fam, k)).copied()
}
