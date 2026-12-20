//! Реестр веб-шрифтов страницы (@font-face): имя семейства → номер семейства (с `FIRST`) и загруженные лица.
//! Лица живут до конца работы программы: каждый файл загружается один раз, поэтому их не освобождаем.
//! Адреса, которые ещё не скачаны, стоят в очереди `take_pending`; скачивает их окно в фоне.
//! Пока лица нет, семейство пропускается и текст рисуется следующим в `font-family` (как в браузере).
use ab_glyph::{Font, FontVec, VariableFont};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
    /// системные семейства: файлы четырёх начертаний (читаются при первом обращении), номер семейства → файлы
    sys: HashMap<u8, crate::sysfonts::Slots>,
    /// имена, которых нет в системе: второй раз не ищем
    missing: HashSet<String>,
    /// трекинг (таблица `trak`, SF): адрес лица → (размеры в px, добавка к каждому глифу в долях кегля)
    trak: HashMap<usize, (Vec<f32>, Vec<f32>)>,
}

impl Reg {
    /// Индекс в `names`: семейство веб-шрифта (`sys == false`) или системное (`sys == true`) с таким именем.
    fn find(&self, name: &str, sys: bool) -> Option<usize> {
        self.names.iter().enumerate().position(|(i, n)| n == name && self.sys.contains_key(&(FIRST + i as u8)) == sys)
    }
}

fn reg() -> MutexGuard<'static, Reg> {
    static R: OnceLock<Mutex<Reg>> = OnceLock::new();
    R.get_or_init(|| Mutex::new(Reg::default())).lock().unwrap_or_else(|e| e.into_inner())
}

/// Хотя бы у одного загруженного лица есть трекинг: иначе `tracking_em` сразу возвращает 0 без блокировки.
static HAS_TRAK: AtomicBool = AtomicBool::new(false);

/// Таблица `trak` лица: трек 0 (обычный), значения в единицах шрифта переводятся в доли кегля.
fn parse_trak(data: &[u8], index: u32) -> Option<(Vec<f32>, Vec<f32>)> {
    let raw = ttf_parser::RawFace::parse(data, index).ok()?;
    let t = raw.table(ttf_parser::Tag::from_bytes(b"trak"))?;
    let upm = ttf_parser::Face::parse(data, index).ok()?.units_per_em() as f32;
    let u16_at = |o: usize| t.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let u32_at = |o: usize| t.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]));
    let horiz = u16_at(6)? as usize;
    if horiz == 0 {
        return None;
    }
    let (n_tracks, n_sizes, size_off) = (u16_at(horiz)? as usize, u16_at(horiz + 2)? as usize, u32_at(horiz + 4)? as usize);
    let sizes: Vec<f32> = (0..n_sizes).map(|i| u32_at(size_off + 4 * i).map(|v| v as i32 as f32 / 65536.0)).collect::<Option<_>>()?;
    for k in 0..n_tracks {
        let e = horiz + 8 + 8 * k;
        if u32_at(e)? as i32 == 0 {
            let off = u16_at(e + 6)? as usize;
            let vals: Vec<f32> =
                (0..n_sizes).map(|i| u16_at(off + 2 * i).map(|v| v as i16 as f32 / upm)).collect::<Option<_>>()?;
            return Some((sizes, vals));
        }
    }
    None
}

/// Добавка к ширине каждого глифа от трекинга лица `f` при размере `size` px, в долях кегля (SF: плотнее на крупном
/// тексте, свободнее на мелком). 0, если у лица нет таблицы `trak`.
pub fn tracking_em(f: &FontVec, size: f32) -> f32 {
    if !HAS_TRAK.load(Ordering::Relaxed) {
        return 0.0;
    }
    let r = reg();
    let Some((sizes, vals)) = r.trak.get(&(f as *const FontVec as usize)) else { return 0.0 };
    if sizes.is_empty() {
        return 0.0;
    }
    if size <= sizes[0] {
        return vals[0];
    }
    for i in 1..sizes.len() {
        if size <= sizes[i] {
            let t = (size - sizes[i - 1]) / (sizes[i] - sizes[i - 1]);
            return vals[i - 1] + (vals[i] - vals[i - 1]) * t;
        }
    }
    vals[vals.len() - 1]
}

static GEN: AtomicU64 = AtomicU64::new(0);

/// Меняется, когда меняется ответ `id_of` или `metrics`: появилось семейство или загрузилось лицо.
pub fn generation() -> u64 {
    GEN.load(Ordering::Relaxed)
}

/// Номер семейства по имени в нижнем регистре, если хотя бы одно его лицо уже загружено.
pub fn id_of(name: &str) -> Option<u8> {
    let r = reg();
    let i = r.find(name, false)?;
    let fam = FIRST + i as u8;
    r.loaded.keys().any(|k| k.0 == fam).then_some(fam)
}

/// Объявление лица из @font-face: семейство (нижний регистр), нижняя граница жирности, курсив, адрес файла.
/// Начертание, для которого адрес уже поставлен, не заменяется (первое объявление побеждает).
pub fn declare(family: &str, weight_min: u16, italic: bool, url: &str) {
    let mut r = reg();
    let i = match r.find(family, false) {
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
    let mut r = reg();
    store(&mut r, fam, k, font);
    GEN.fetch_add(1, Ordering::Relaxed);
}

fn store(r: &mut Reg, fam: u8, k: usize, font: FontVec) -> &'static FontVec {
    let upm = font.units_per_em().unwrap_or(1000.0).max(1.0);
    let m = (font.ascent_unscaled() / upm, -font.descent_unscaled() / upm, font.line_gap_unscaled() / upm);
    let f: &'static FontVec = Box::leak(Box::new(font));
    r.loaded.insert((fam, k), f);
    if k == 0 {
        r.metrics.insert(fam, m);
    }
    f
}

/// Читает лицо системного семейства с диска. Не вышло — начертание убираем, чтобы не читать файл снова и снова.
fn load_system(r: &mut Reg, fam: u8, k: usize) -> Option<&'static FontVec> {
    let (path, index, wght) = r.sys.get(&fam)?.get(k)?.clone()?;
    let bytes = std::fs::read(&path).ok();
    let trak = bytes.as_deref().and_then(|b| parse_trak(b, index));
    match bytes.and_then(|b| FontVec::try_from_vec_and_index(b, index).ok()) {
        Some(mut font) => {
            if let Some(w) = wght {
                font.set_variation(b"wght", w);
                // оптический размер SF (ось opsz): для калибровки можно задать RB_SF_OPSZ
                let o = std::env::var("RB_SF_OPSZ").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(17.0);
                font.set_variation(b"opsz", o);
            }
            let f = store(r, fam, k, font);
            if let Some(t) = trak {
                r.trak.insert(f as *const FontVec as usize, t);
                HAS_TRAK.store(true, Ordering::Relaxed);
            }
            Some(f)
        }
        None => {
            if let Some(slots) = r.sys.get_mut(&fam) {
                slots[k] = None;
            }
            None
        }
    }
}

/// Номер семейства системного шрифта по имени (нижний регистр), найденного в каталоге системных шрифтов.
/// Веб-шрифт страницы с тем же именем, который ещё не загрузился, системным не подменяем: проверяется до вызова.
pub fn system(name: &str) -> Option<u8> {
    let mut r = reg();
    if let Some(i) = r.find(name, true) {
        return Some(FIRST + i as u8);
    }
    if r.missing.contains(name) {
        return None;
    }
    let slots = match crate::sysfonts::pick(name) {
        Some(s) if r.names.len() < MAX_FAMILIES => s,
        _ => {
            r.missing.insert(name.to_string());
            return None;
        }
    };
    r.names.push(name.to_string());
    let fam = FIRST + (r.names.len() - 1) as u8;
    r.sys.insert(fam, slots);
    // обычное лицо нужно сразу: из него берутся метрики строки (line-height: normal)
    if load_system(&mut r, fam, 0).is_none() {
        r.sys.remove(&fam);
        r.names.pop();
        r.missing.insert(name.to_string());
        return None;
    }
    Some(fam)
}

/// Имя семейства по номеру (нижний регистр): для правил, которые зависят от конкретного шрифта.
pub fn name_of(fam: u8) -> Option<String> {
    let i = fam.checked_sub(FIRST)? as usize;
    reg().names.get(i).cloned()
}

/// У семейства строки считаются по правилу Chrome для Helvetica, Times и Courier (+15% к подъёму).
pub fn old_core(fam: u8) -> bool {
    let r = reg();
    let Some(i) = fam.checked_sub(FIRST) else { return false };
    r.sys.contains_key(&fam) && matches!(r.names.get(i as usize).map(|s| s.as_str()), Some("helvetica" | "times" | "courier"))
}

/// Метрики `line-height: normal` (ascent, descent, lineGap в долях кегля) обычного лица веб-шрифта, если оно загружено.
pub fn metrics(fam: u8) -> Option<(f32, f32, f32)> {
    reg().metrics.get(&fam).copied()
}

/// Загруженное лицо семейства веб-шрифта в начертании `k` (0 обычный, 1 полужирный, 2 курсив, 3 полужирный курсив).
pub fn get(fam: u8, k: usize) -> Option<&'static FontVec> {
    let mut r = reg();
    if let Some(f) = r.loaded.get(&(fam, k)) {
        return Some(*f);
    }
    load_system(&mut r, fam, k)
}
