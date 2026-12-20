//! Раскладка: по дереву и стилям считает прямоугольник каждого узла и положение кусков текста.
//!
//! Здесь типы (`Rect`, `TextFrag`, `Fonts`, структура `L`) и точка входа `run`;
//! сами алгоритмы разложены по файлам, все они — методы `L`:
//! `sizing` (размеры), `block` (поток), `inline` (строки), `flex`, `abs` (absolute/fixed).

mod abs;
mod block;
mod columns;
mod ellipsis;
/// Кернинг пар букв, как у браузера: таблица GPOS (фича `kern`), если в ней пары нет — старая таблица `kern`.
/// Без кернинга слова шире, чем в Chrome, и сдвиг копится по строке. Значения кешируются по паре глифов.
pub(crate) mod kern {
    use ab_glyph::{Font, FontVec, GlyphId};
    use ttf_parser::gpos::{PairAdjustment, PositioningSubtable};
    use std::cell::RefCell;
    use std::collections::HashMap;
    use ttf_parser::{GlyphId as TGlyph, Tag};

    /// Тег письменности (script) для символа: кириллица, греческая, остальное — латиница.
    pub(crate) fn script_tag(ch: char) -> &'static [u8; 4] {
        match ch as u32 {
            0x0400..=0x04FF => b"cyrl",
            0x0370..=0x03FF => b"grek",
            _ => b"latn",
        }
    }

    /// Пара букв: адрес и длина данных шрифта, начало каталога таблиц (там их контрольные суммы), письменность,
    /// глифы. Одного адреса мало: освобождённый шрифт отдаёт его новому, а каталог у нового другой.
    type PairKey = (usize, usize, [u8; 32], [u8; 4], u16, u16);
    const PAIRS_MAX: usize = 20_000;
    thread_local! {
        /// Без кэша каждая пара букв заново разбирает весь файл шрифта (`Face::parse`).
        static PAIRS: RefCell<HashMap<PairKey, i32>> = RefCell::new(HashMap::new());
    }

    /// Кернинг пары `a`, `b` в единицах шрифта (отрицательный — буквы сближаются).
    pub(crate) fn kern_units(f: &FontVec, script: &[u8; 4], a: GlyphId, b: GlyphId) -> i32 {
        let data = f.as_slice();
        let mut head = [0u8; 32];
        if let Some(h) = data.get(12..44) {
            head.copy_from_slice(h);
        }
        let key: PairKey = (data.as_ptr() as usize, data.len(), head, *script, a.0, b.0);
        if let Some(v) = PAIRS.with(|c| c.borrow().get(&key).copied()) {
            return v;
        }
        let v = gpos_pair(data, script, a.0, b.0).unwrap_or_else(|| f.kern_unscaled(a, b) as i32);
        PAIRS.with(|c| {
            let mut c = c.borrow_mut();
            if c.len() >= PAIRS_MAX {
                c.clear();
            }
            c.insert(key, v);
        });
        v
    }

    /// Кернинг из GPOS, как у HarfBuzz: только lookup'и feature 'kern' из LangSys нужной письменности
    /// (иначе DFLT). В каждом lookup работает первая subtable, у которой покрыт первый глиф;
    /// если второй глиф в ней не найден — поправка 0. `None` — таблицы нет или пара не покрыта.
    fn gpos_pair(data: &[u8], script: &[u8; 4], a: u16, b: u16) -> Option<i32> {
        let face = ttf_parser::Face::parse(data, 0).ok()?;
        let table = face.tables().gpos.as_ref()?;
        let sc = table
            .scripts
            .find(Tag::from_bytes(script))
            .or_else(|| table.scripts.find(Tag::from_bytes(b"DFLT")))?;
        let ls = sc.default_language?;
        let mut total: Option<i32> = None;
        for i in 0..ls.feature_indices.len() {
            let Some(fi) = ls.feature_indices.get(i) else { continue };
            let Some(feature) = table.features.get(fi) else { continue };
            if feature.tag != Tag::from_bytes(b"kern") {
                continue;
            }
            for j in 0..feature.lookup_indices.len() {
                let Some(li) = feature.lookup_indices.get(j) else { continue };
                let Some(lookup) = table.lookups.get(li) else { continue };
                for si in 0..lookup.subtables.len() {
                    let Some(PositioningSubtable::Pair(p)) = lookup.subtables.get::<PositioningSubtable>(si) else {
                        continue;
                    };
                    if let Some(v) = pair_value(&p, a, b) {
                        total = Some(total.unwrap_or(0) + v);
                        break; // первая подходящая subtable в lookup
                    }
                }
            }
        }
        total
    }

    /// Поправка из одной subtable. `None` — первый глиф в ней не покрыт (идём к следующей subtable).
    /// `Some(0)` — покрыт, но пары нет: дальше в этом lookup не смотрим.
    fn pair_value(p: &PairAdjustment, a: u16, b: u16) -> Option<i32> {
        let (ga, gb) = (TGlyph(a), TGlyph(b));
        match p {
            PairAdjustment::Format1 { coverage, sets } => {
                let idx = coverage.get(ga)?;
                let v = sets.get(idx).and_then(|set| set.get(gb)).map(|r| r.0.x_advance as i32);
                Some(v.unwrap_or(0))
            }
            PairAdjustment::Format2 { coverage, classes, matrix } => {
                coverage.get(ga)?;
                let v = matrix.get((classes.0.get(ga), classes.1.get(gb)));
                Some(v.map(|r| r.0.x_advance as i32).unwrap_or(0))
            }
        }
    }
}
mod flex;
mod grid;
mod inline;
mod sizing;
mod table;
pub(crate) use sizing::SELECT_ARROW;

use crate::html::Node;
use crate::style::{Disp, Pos, Style, Val};
use ab_glyph::{Font, FontVec, GlyphId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, Default, Debug)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub struct TextFrag {
    pub node: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub text: String,
}

/// Лица шрифта по номеру (ключ кэша глифов и выбор начертания): обычный, полужирный, курсив, моно, моно полужирный.
pub const F_REG: u8 = 0;
pub const F_BOLD: u8 = 1;
pub const F_ITALIC: u8 = 2;
pub const F_MONO: u8 = 3;
pub const F_MONO_BOLD: u8 = 4;
/// запасной шрифт для символов, которых нет в основном (арабский, китайский, …)
pub const F_FALLBACK: u8 = 5;
/// жирный курсив
pub const F_BOLD_ITALIC: u8 = 6;
/// цветные эмодзи (таблица sbix); в кэше глифов ключ этого лица хранит RGBA, а не покрытие
pub const F_EMOJI: u8 = 7;

/// Семейство шрифта: в старших битах номера лица (см. `face_with`). 0 — основной шрифт (Roboto или Arial).
pub const FAM_DEFAULT: u8 = 0;
pub const FAM_MONO: u8 = 1;
pub const FAM_SERIF: u8 = 2;
pub const FAM_ARIAL: u8 = 3;
pub const FAM_VERDANA: u8 = 4;
pub const FAM_TAHOMA: u8 = 5;
pub const FAM_GEORGIA: u8 = 6;
pub const FAM_TREBUCHET: u8 = 7;
const FAM_COUNT: usize = 8;

const SUPP: &str = "/System/Library/Fonts/Supplemental/";
const SYS_FALLBACK: &str = "/System/Library/Fonts/Supplemental/Arial Unicode.ttf";
const SYS_ITALIC: &str = "/System/Library/Fonts/Supplemental/Arial Italic.ttf";
const SYS_MONO: &str = "/System/Library/Fonts/Supplemental/Courier New.ttf";
const SYS_MONO_BOLD: &str = "/System/Library/Fonts/Supplemental/Courier New Bold.ttf";
const SYS_BOLD_ITALIC: &str = "/System/Library/Fonts/Supplemental/Arial Bold Italic.ttf";

/// Файлы системных семейств (есть на macOS в /System/Library/Fonts/Supplemental): обычный, полужирный,
/// курсив, полужирный курсив. Пустая строка — такого начертания нет, берётся основной шрифт.
const FAM_FILES: [[&str; 4]; FAM_COUNT] = [
    ["", "", "", ""],
    ["Courier New.ttf", "Courier New Bold.ttf", "Courier New Italic.ttf", "Courier New Bold Italic.ttf"],
    ["Times New Roman.ttf", "Times New Roman Bold.ttf", "Times New Roman Italic.ttf", "Times New Roman Bold Italic.ttf"],
    ["Arial.ttf", "Arial Bold.ttf", "Arial Italic.ttf", "Arial Bold Italic.ttf"],
    ["Verdana.ttf", "Verdana Bold.ttf", "Verdana Italic.ttf", "Verdana Bold Italic.ttf"],
    ["Tahoma.ttf", "Tahoma Bold.ttf", "", ""],
    ["Georgia.ttf", "Georgia Bold.ttf", "Georgia Italic.ttf", "Georgia Bold Italic.ttf"],
    ["Trebuchet MS.ttf", "Trebuchet MS Bold.ttf", "Trebuchet MS Italic.ttf", "Trebuchet MS Bold Italic.ttf"],
];

/// Дополнительные лица. Нет файла — None, и вместо него берётся обычный или полужирный.
#[derive(Default)]
pub struct Extra {
    pub italic: Option<FontVec>,
    pub mono: Option<FontVec>,
    pub mono_bold: Option<FontVec>,
    pub fallback: Option<FontVec>,
    /// лица системных семейств, читаются с диска при первом нужде: индекс = семейство * 4 + начертание
    fams: Vec<OnceLock<Option<FontVec>>>,
    pub bold_italic: Option<FontVec>,
    pub emoji: Option<crate::paint::emoji::Emoji>,
}

fn sys_font(p: &str) -> Option<FontVec> {
    FontVec::try_from_vec(std::fs::read(p).ok()?).ok()
}

impl Extra {
    pub fn load() -> Extra {
        Extra {
            italic: sys_font(SYS_ITALIC),
            mono: sys_font(SYS_MONO),
            mono_bold: sys_font(SYS_MONO_BOLD),
            fallback: sys_font(SYS_FALLBACK),
            fams: (0..FAM_COUNT * 4).map(|_| OnceLock::new()).collect(),
            bold_italic: sys_font(SYS_BOLD_ITALIC),
            emoji: crate::paint::emoji::Emoji::load(crate::paint::emoji::SYS_EMOJI),
        }
    }
    /// Лицо системного семейства `fam` в начертании `k` (0 обычный, 1 полужирный, 2 курсив, 3 полужирный курсив).
    /// Файла нет или семейство основное — None.
    pub fn family(&self, fam: u8, k: usize) -> Option<&FontVec> {
        if fam >= crate::fontreg::FIRST {
            return crate::fontreg::get(fam, k);
        }
        let slot = self.fams.get(fam as usize * 4 + k)?;
        let path = FAM_FILES.get(fam as usize)?[k];
        slot.get_or_init(|| if path.is_empty() { None } else { sys_font(&format!("{SUPP}{path}")) }).as_ref()
    }
}

/// Номер лица по стилю текста (без семейства).
pub fn face_of(bold: bool, italic: bool, mono: bool) -> u8 {
    match (mono, bold, italic) {
        (true, true, _) => F_MONO_BOLD,
        (true, false, _) => F_MONO,
        (false, true, true) => F_BOLD_ITALIC,
        (false, _, true) => F_ITALIC,
        (false, true, false) => F_BOLD,
        _ => F_REG,
    }
}

/// Номер лица с семейством: старшие биты — семейство (`FAM_*`), младшие — начертание из `face_of`.
pub fn face_with(fam: u8, face: u8) -> u8 {
    (fam << 3) | (face & 7)
}

/// Начертание семейства (0…3) для номера лица: см. `Extra::family`.
fn face_slot(base: u8) -> usize {
    match base {
        F_BOLD | F_MONO_BOLD => 1,
        F_ITALIC => 2,
        F_BOLD_ITALIC => 3,
        _ => 0,
    }
}

/// Номер лица, который реально нарисуется: если у семейства нет файла этого начертания, берётся основной шрифт.
/// Так кэш глифов и ширин не хранит запасные буквы под именем ещё не загруженного веб-шрифта.
pub fn resolve_face(x: &Extra, face: u8) -> u8 {
    let (fam, base) = (face >> 3, face & 7);
    if fam == FAM_DEFAULT || x.family(fam, face_slot(base)).is_some() {
        face
    } else {
        base
    }
}

/// Основной шрифт для номера лица. Семейство задано и есть его файл — берём его; иначе обычный, полужирный, курсив.
pub fn face_font<'a>(x: &'a Extra, reg: &'a FontVec, bold: &'a FontVec, face: u8) -> &'a FontVec {
    fn or_else<'b>(o: &'b Option<FontVec>, d: &'b FontVec) -> &'b FontVec {
        o.as_ref().unwrap_or(d)
    }
    let (fam, base) = (face >> 3, face & 7);
    if fam != FAM_DEFAULT {
        if let Some(f) = x.family(fam, face_slot(base)) {
            return f;
        }
    }
    match base {
        F_BOLD => bold,
        F_ITALIC => or_else(&x.italic, reg),
        F_BOLD_ITALIC => or_else(&x.bold_italic, bold),
        F_MONO => or_else(&x.mono, reg),
        F_MONO_BOLD => or_else(&x.mono_bold, or_else(&x.mono, bold)),
        _ => reg,
    }
}

/// Шрифт для символа: основной, а если в нём нет символа — запасной (если он есть и знает символ).
pub fn glyph_font<'a>(x: &'a Extra, main: &'a FontVec, ch: char) -> (&'a FontVec, u8, bool) {
    if main.glyph_id(ch).0 == 0 {
        if let Some(fb) = x.fallback.as_ref() {
            if fb.glyph_id(ch).0 != 0 {
                return (fb, F_FALLBACK, true);
            }
        }
    }
    (main, 0, false)
}

pub struct Fonts {
    reg: FontVec,
    bold: FontVec,
    /// курсив, моноширинный и запасной шрифт (читаются с диска вместе с обычным)
    pub extra: Extra,
    adv: RefCell<HashMap<(char, u8), f32>>,
}

impl Fonts {
    pub fn load() -> Fonts {
        Fonts::from_files(
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
        )
    }
    pub fn from_files(reg: &str, bold: &str) -> Fonts {
        let load = |p: &str| FontVec::try_from_vec(std::fs::read(p).expect("нет шрифта")).unwrap();
        Fonts { reg: load(reg), bold: load(bold), extra: Extra::load(), adv: RefCell::new(HashMap::new()) }
    }
    /// Основные шрифты из готовых байтов (вшитые в бинарник, без чтения файлов). Битый шрифт — Err.
    pub fn from_bytes(reg: &[u8], bold: &[u8]) -> Result<Fonts, String> {
        let load = |b: &[u8]| FontVec::try_from_vec(b.to_vec()).map_err(|_| "шрифт повреждён".to_string());
        Ok(Fonts { reg: load(reg)?, bold: load(bold)?, extra: Extra::load(), adv: RefCell::new(HashMap::new()) })
    }
    /// Ширина строки в обычном (bold = false) или полужирном начертании.
    pub fn width(&self, t: &str, fs: f32, bold: bool) -> f32 {
        self.width_face(t, fs, if bold { F_BOLD } else { F_REG })
    }
    /// Ширина строки в нужном лице (см. `face_of`), с учётом запасного шрифта.
    pub fn width_face(&self, t: &str, fs: f32, face: u8) -> f32 {
        let face = resolve_face(&self.extra, face);
        let main = face_font(&self.extra, &self.reg, &self.bold, face);
        let upm = main.units_per_em().unwrap_or(2048.0);
        // трекинг SF добавляется к каждому глифу основного шрифта
        let trk = crate::fontreg::tracking_em(main, fs);
        let mut c = self.adv.borrow_mut();
        let mut w = 0.0;
        // предыдущая буква в основном шрифте: кернинг между двумя такими буквами (как в рисовании)
        let mut prev: Option<GlyphId> = None;
        for g in t.graphemes(true) {
            let mut it = g.chars();
            match (it.next(), it.next()) {
                (Some(ch), None) => {
                    w += *c.entry((ch, face)).or_insert_with(|| self.advance(ch, face));
                    if trk != 0.0 && !crate::paint::emoji::is_zero_width(ch) && main.glyph_id(ch).0 != 0 {
                        w += trk;
                    }
                    let gid = main.glyph_id(ch);
                    if let (Some(p), true) = (prev, gid.0 != 0) {
                        w += kern::kern_units(main, &kern::script_tag(ch), p, gid) as f32 / upm;
                    }
                    prev = (gid.0 != 0).then_some(gid);
                }
                _ => {
                    w += self.cluster_advance(g, face);
                    prev = None;
                }
            }
        }
        w * fs
    }
    /// Ширина с `letter-spacing` (ls в px): после каждой буквы, включая последнюю, как в Chrome.
    pub fn width_ls(&self, t: &str, fs: f32, face: u8, ls: f32) -> f32 {
        self.width_face(t, fs, face) + ls * t.chars().count() as f32
    }
    /// Ширина кластера из нескольких символов (em): цветной глиф целиком (флаг, клавиша, оттенок), иначе сумма символов.
    fn cluster_advance(&self, g: &str, face: u8) -> f32 {
        if let Some(e) = self.extra.emoji.as_ref() {
            if let Some(a) = e.cluster_advance_em(g) {
                return a;
            }
        }
        g.chars().map(|ch| self.advance(ch, face)).sum()
    }
    fn advance(&self, ch: char, face: u8) -> f32 {
        if crate::paint::emoji::is_zero_width(ch) {
            return 0.0;
        }
        let main = face_font(&self.extra, &self.reg, &self.bold, face);
        if let Some(e) = self.extra.emoji.as_ref() {
            if crate::paint::emoji::wanted(ch, main.glyph_id(ch).0 != 0) {
                if let Some(a) = e.advance_em(ch) {
                    return a;
                }
            }
        }
        let (f, _, _) = glyph_font(&self.extra, main, ch);
        let upm = f.units_per_em().unwrap_or(2048.0);
        f.h_advance_unscaled(f.glyph_id(ch)) / upm
    }
}

pub struct L<'a> {
    pub dom: &'a [Node],
    pub st: &'a [Style],
    pub fonts: &'a Fonts,
    pub vw: f32,
    pub vh: f32,
    /// Адрес страницы: от него считаются относительные адреса картинок.
    pub base: String,
    pub rects: Vec<Option<Rect>>,
    pub texts: Vec<TextFrag>,
    placed: Vec<usize>,
    measure: bool,
    mcache: HashMap<(usize, u32, u32, u32, u32), f32>,
    icache: HashMap<(usize, bool), f32>,
    abs: Vec<Vec<(usize, f32, f32)>>,
    fixed: Vec<(usize, f32, f32)>,
    pub layouts: usize,
    // таблица: итоговая ширина содержимого (колонки и промежутки) и высота содержимого последней раскладки (с полями)
    table_w: f32,
    last_lh: f32,
    // высота содержимого блока, внутри которого идёт строка: для height: 100% у строчных блоков (картинок)
    run_ch: Option<f32>,
    // плавающие, вышедшие из последнего разложенного блока без собственного контекста
    esc: Vec<block::Flo>,
    // плавающие родителя, которые обходят строки внутри обычного блока (сам блок не сужается)
    inh: Vec<block::Flo>,
}

enum Pc {
    Word { t: String, w: f32, node: usize },
    Space { w: f32 },
    Atom { node: usize, w: f32, h: f32, m: [f32; 4] },
    Open(usize, f32),
    Close(usize, f32),
    Br,
}

fn col(a: f32, b: f32) -> f32 {
    if a >= 0.0 && b >= 0.0 {
        a.max(b)
    } else if a < 0.0 && b < 0.0 {
        a.min(b)
    } else {
        a + b
    }
}

const REPLACED: &[&str] =
    &["img", "svg", "video", "iframe", "canvas", "embed", "object", "input", "textarea", "select", "audio", "math"];

impl<'a> L<'a> {
    pub fn new(dom: &'a [Node], st: &'a [Style], fonts: &'a Fonts, vw: f32, vh: f32) -> L<'a> {
        L {
            dom,
            st,
            fonts,
            vw,
            vh,
            base: String::new(),
            rects: vec![None; dom.len()],
            texts: vec![],
            placed: vec![],
            measure: false,
            mcache: HashMap::new(),
            icache: HashMap::new(),
            abs: vec![],
            fixed: vec![],
            layouts: 0,
            table_w: 0.0,
            last_lh: 0.0,
            run_ch: None,
            esc: vec![],
            inh: vec![],
        }
    }

    pub fn run(&mut self) {
        let Some(html) = (0..self.dom.len()).find(|&i| self.dom[i].tag == "html") else { return };
        self.abs.push(vec![]);
        let (vw, vh) = (self.vw, self.vh);
        let st = self.st;
        let w = self.spec_w(html, Some(vw)).unwrap_or(vw - st[html].margin[1].or0(vw) - st[html].margin[3].or0(vw));
        self.layout(html, st[html].margin[3].or0(vw), st[html].margin[0].or0(vw), w, None, vw, Some(vh));
        let items = self.abs.pop().unwrap();
        self.layout_abs(items, Rect { x: 0.0, y: 0.0, w: vw, h: vh });
        while !self.fixed.is_empty() {
            let items = std::mem::take(&mut self.fixed);
            self.layout_abs(items, Rect { x: 0.0, y: 0.0, w: vw, h: vh });
        }
        self.apply_sticky();
        self.apply_ellipsis();
        crate::svg::place_children(self.dom, self.st, &mut self.rects);
    }

    fn is_text(&self, n: usize) -> bool {
        self.dom[n].tag == "#text"
    }

    fn replaced(&self, n: usize) -> bool {
        REPLACED.contains(&self.dom[n].tag.as_str())
    }

    fn kids(&self, n: usize) -> Vec<usize> {
        let mut v = vec![];
        self.collect(n, &mut v);
        v
    }

    fn collect(&self, n: usize, v: &mut Vec<usize>) {
        for &k in &self.dom[n].kids {
            let nd = &self.dom[k];
            if nd.tag == "#text" {
                v.push(k);
            } else if nd.is_el() {
                match self.st[k].display {
                    Disp::None => {}
                    Disp::Contents => self.collect(k, v),
                    _ => v.push(k),
                }
            }
        }
    }

    fn inline_level(&self, k: usize) -> bool {
        if self.is_text(k) {
            return true;
        }
        let s = &self.st[k];
        if s.out_of_flow() || s.float != 0 {
            return false;
        }
        match s.display {
            // строчный элемент с блочным потомком (<react-app>, <react-partial>, <a><div>…</div></a>)
            // сам становится блоком; иначе блок внутри строки мерится как атом по содержимому и сжимается
            Disp::Inline => self.replaced(k) || !self.has_block_kid(k),
            Disp::InlineBlock | Disp::InlineFlex | Disp::InlineGrid => true,
            _ => false,
        }
    }

    /// Есть ли у строчного элемента прямой потомок в потоке, который блочный (не строчный).
    fn has_block_kid(&self, k: usize) -> bool {
        self.kids(k).into_iter().any(|c| {
            !self.is_text(c) && !self.st[c].out_of_flow() && self.st[c].float == 0 && !self.inline_level(c)
        })
    }

    fn blank(&self, k: usize) -> bool {
        self.is_text(k) && !self.st[k].pre && self.dom[k].text.chars().all(char::is_whitespace)
    }

    fn measure(&mut self, n: usize, w: f32, hf: Option<f32>, cbw: f32, cbh: Option<f32>) -> f32 {
        let old = self.measure;
        self.measure = true;
        let h = self.layout(n, 0.0, 0.0, w, hf, cbw, cbh);
        self.measure = old;
        h
    }

    fn push_abs(&mut self, k: usize, x: f32, y: f32) {
        if self.measure {
            return;
        }
        if self.st[k].position == Pos::Fixed {
            self.fixed.push((k, x, y));
        } else if let Some(v) = self.abs.last_mut() {
            v.push((k, x, y));
        }
    }

    fn shift(&mut self, rs: usize, ts: usize, dx: f32, dy: f32) {
        self.shift_range(rs, self.placed.len(), ts, self.texts.len(), dx, dy);
    }

    /// Сдвигает только узлы `placed[rs..re]` и куски текста `texts[ts..te]` (одна ветка среди соседних).
    fn shift_range(&mut self, rs: usize, re: usize, ts: usize, te: usize, dx: f32, dy: f32) {
        if dx == 0.0 && dy == 0.0 {
            return;
        }
        for i in rs..re {
            let k = self.placed[i];
            if let Some(r) = &mut self.rects[k] {
                r.x += dx;
                r.y += dy;
            }
        }
        for t in &mut self.texts[ts..te] {
            t.x += dx;
            t.y += dy;
        }
    }

    /// Раскладывает n: левый верхний угол рамки (x, y), ширина рамки w. Возвращает высоту рамки.
    pub fn layout(&mut self, n: usize, x: f32, y: f32, w: f32, hf: Option<f32>, cbw: f32, cbh: Option<f32>) -> f32 {
        let key =
            (n, w.to_bits(), hf.map_or(u32::MAX, f32::to_bits), cbw.to_bits(), cbh.map_or(u32::MAX, f32::to_bits));
        let inh = std::mem::take(&mut self.inh);
        let cacheable = inh.is_empty();
        if self.measure && cacheable {
            if let Some(&h) = self.mcache.get(&key) {
                return h;
            }
        }
        self.layouts += 1;
        let st = self.st;
        let s = &st[n];
        let (rs, ts) = (self.placed.len(), self.texts.len());
        let (_, _, p, b) = self.edges(n, cbw);
        let pbv = p[0] + p[2] + b[0] + b[2];
        let cx = x + b[3] + p[3];
        let cy = y + b[0] + p[0];
        let cw = (w - b[1] - b[3] - p[1] - p[3]).max(0.0);
        let positioned = s.positioned() && !self.measure;
        if positioned {
            self.abs.push(vec![]);
        }
        let mut sh = hf.or_else(|| self.spec_h(n, cbw, cbh));
        if sh.is_none() {
            if let Some(a) = s.aspect {
                if s.height.is_auto() {
                    sh = Some(self.clamp_h(n, if s.border_box { w / a } else { cw / a + pbv }, cbw, cbh));
                }
            }
        }
        let ch = sh.map(|h| (h - pbv).max(0.0));
        let content_h = if self.replaced(n) {
            let (iw, ih) = self.replaced_size(n, Some(cbw));
            // поля ввода и списки не сохраняют пропорции: их высота от ширины не зависит
            let control = matches!(self.dom[n].tag.as_str(), "input" | "select" | "textarea");
            if iw > 0.0 && ih > 0.0 && !control {
                cw * ih / iw
            } else {
                ih
            }
        } else {
            match s.display {
                Disp::Flex | Disp::InlineFlex => self.flex(n, cx, cy, cw, ch),
                Disp::Grid | Disp::InlineGrid => self.grid(n, cx, cy, cw, ch),
                Disp::Table if self.anon_table(n) => {
                    // display: table без строк и ячеек (figure, div): содержимое лежит в одной безымянной ячейке
                    self.table_w = cw;
                    self.flow(n, cx, cy, cw, ch)
                }
                Disp::Table => self.table(n, cx, cy, cw, ch),
                Disp::Block if self.multicol_on(n) => self.multicol(n, cx, cy, cw, ch),
                _ => {
                    self.inh = inh;
                    self.flow(n, cx, cy, cw, ch)
                }
            }
        };
        let mut h = sh.unwrap_or(content_h + pbv);
        if hf.is_none() {
            h = self.clamp_h(n, h, cbw, cbh);
        }
        // таблица не уже своего содержимого: колонки с заданной шириной не сжимаются, рамка растёт
        let mut w = w;
        if s.display == Disp::Table {
            w = w.max(self.table_w + (w - cw));
        }
        self.last_lh = content_h + pbv;
        if !self.measure {
            self.rects[n] = Some(Rect { x, y, w, h });
            self.placed.push(n);
        }
        if positioned {
            let items = self.abs.pop().unwrap();
            self.layout_abs(items, Rect { x: x + b[3], y: y + b[0], w: w - b[1] - b[3], h: h - b[0] - b[2] });
        }
        if let (Some((tx, ty)), false) = (&s.tr, self.measure) {
            let (dx, dy) = (tx.resolve(Some(w)).unwrap_or(0.0), ty.resolve(Some(h)).unwrap_or(0.0));
            if dx != 0.0 || dy != 0.0 {
                self.shift(rs, ts, dx, dy);
            }
        }
        if s.position == Pos::Relative && !self.measure {
            let dx = s.inset[3].resolve(Some(cbw)).or_else(|| s.inset[1].resolve(Some(cbw)).map(|r| -r)).unwrap_or(0.0);
            let dy = s.inset[0].resolve(cbh).or_else(|| s.inset[2].resolve(cbh).map(|r| -r)).unwrap_or(0.0);
            self.shift(rs, ts, dx, dy);
        }
        if self.measure && cacheable {
            self.mcache.insert(key, h);
        }
        h
    }
}
