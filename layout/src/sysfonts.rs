//! Каталог системных шрифтов: все файлы шрифтов macOS, найденные по имени семейства из таблицы `name`.
//! Так `font-family: Helvetica` или `"Avenir Next"` находит шрифт сам, без списка «семейство → файл».
//! Файлы читаются через mmap: при обходе читаются только заголовки, а не сами шрифты (их сотни мегабайт).
//! Переменные шрифты (SF, `SFNS.ttf`) берутся целиком: жирность выбирается значением оси `wght` при загрузке лица.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Одно начертание в файле (в `.ttc` файл содержит несколько).
#[derive(Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub index: u32,
    pub weight: u16,
    pub italic: bool,
    /// переменный шрифт с осью жирности: подходит под любую жирность
    pub var: bool,
}

/// Файлы четырёх начертаний семейства: обычный, полужирный, курсив, полужирный курсив.
/// Третье поле — жирность, которую нужно выставить на оси `wght` (только у переменных шрифтов).
pub type Slots = [Option<(PathBuf, u32, Option<f32>)>; 4];

fn dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = ["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "/Library/Fonts"]
        .iter()
        .map(PathBuf::from)
        .collect();
    if let Some(h) = std::env::var_os("HOME") {
        v.push(PathBuf::from(h).join("Library/Fonts"));
    }
    v
}

/// Имена семейства одного лица: «Семейство» (id 1) и «Типографское семейство» (id 16), в нижнем регистре.
fn names_of(face: &ttf_parser::Face) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for n in face.names() {
        if n.name_id == 1 || n.name_id == 16 {
            // Unicode-имя; у старых шрифтов Apple (Helvetica, Times, Menlo) имя только в таблице Mac (MacRoman):
            // для ASCII-имён MacRoman совпадает с ASCII, остальные пропускаем
            let s = if n.is_unicode() {
                n.to_string()
            } else if n.platform_id == ttf_parser::PlatformId::Macintosh && n.encoding_id == 0 && n.name.is_ascii() {
                Some(String::from_utf8_lossy(n.name).into_owned())
            } else {
                None
            };
            if let Some(s) = s {
                let s = s.trim().to_lowercase();
                if !s.is_empty() && !out.contains(&s) {
                    out.push(s);
                }
            }
        }
    }
    out
}

fn scan() -> HashMap<String, Vec<Entry>> {
    let mut map: HashMap<String, Vec<Entry>> = HashMap::new();
    for d in dirs() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut files: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        files.sort();
        for p in files {
            let ext = p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase());
            if !matches!(ext.as_deref(), Some("ttf" | "otf" | "ttc" | "otc")) {
                continue;
            }
            let Ok(f) = std::fs::File::open(&p) else { continue };
            // SAFETY: файл шрифта не меняется, пока он отображён; ошибка чтения страницы здесь невозможна для обычного файла
            let Ok(m) = (unsafe { memmap2::Mmap::map(&f) }) else { continue };
            let n = ttf_parser::fonts_in_collection(&m).unwrap_or(1);
            for i in 0..n {
                let Ok(face) = ttf_parser::Face::parse(&m, i) else { continue };
                let var = face.variation_axes().into_iter().any(|a| a.tag == ttf_parser::Tag::from_bytes(b"wght"));
                let e = Entry { path: p.clone(), index: i, weight: face.weight().to_number(), italic: face.is_italic(), var };
                for name in names_of(&face) {
                    map.entry(name).or_default().push(e.clone());
                }
            }
        }
    }
    map
}

fn catalog() -> &'static HashMap<String, Vec<Entry>> {
    static C: OnceLock<HashMap<String, Vec<Entry>>> = OnceLock::new();
    C.get_or_init(scan)
}

/// В системе вообще есть шрифты (macOS); на других системах каталог пуст и работают вшитые таблицы.
pub fn available() -> bool {
    !catalog().is_empty()
}

/// Ближайшее по жирности начертание нужного наклона.
fn nearest(es: &[Entry], italic: bool, want: u16) -> Option<&Entry> {
    es.iter().filter(|e| e.italic == italic).min_by_key(|e| if e.var { 0 } else { (e.weight as i32 - want as i32).abs() })
}

/// Файлы начертаний семейства `name` (нижний регистр). None — такого семейства в системе нет.
/// Нет жирного — берётся обычный, нет курсива — прямой: так семейство не теряется целиком.
pub fn pick(name: &str) -> Option<Slots> {
    let es = catalog().get(name)?;
    let reg = nearest(es, false, 400).or_else(|| nearest(es, true, 400))?;
    let bold = nearest(es, false, 700).filter(|e| e.var || e.weight >= 600);
    let ital = nearest(es, true, 400).filter(|e| e.var || e.weight < 600);
    let bi = nearest(es, true, 700).filter(|e| e.var || e.weight >= 600);
    // жирность по оси: 400 для обычного, 700 для полужирного
    let at = |e: Option<&Entry>, d: &Entry, w: f32| {
        let e = e.unwrap_or(d);
        Some((e.path.clone(), e.index, e.var.then_some(w)))
    };
    let b = bold.unwrap_or(reg);
    Some([at(Some(reg), reg, 400.0), at(Some(b), reg, 700.0), at(ital, reg, 400.0), at(bi.or(bold), b, 700.0)])
}
