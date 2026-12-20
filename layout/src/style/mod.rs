//! Стили: из правил css и дерева получить для каждого узла вычисленный `Style`.
//!
//! `values` — длины, calc(), цвета; `vars` — подстановка var(); `shorthands` — раскрытие margin/border/flex…;
//! `cascade` — какие объявления победили и наследование; `hints` — атрибуты html, действующие как стили;
//! `compute` — строки свойств → поля `Style`.

mod cache;
mod cascade;
mod compute;
pub mod effects;
mod gradient;
mod grid;
mod hints;
mod pseudo;
mod outline;
mod shadow;
pub mod xform;
mod shorthands;
mod values;
mod vars;

pub use cache::CascadeCache;
pub use cascade::{compute_all, style_page, INHERITED};
pub use gradient::{Dir, Gradient, RSize, Radial};
pub use grid::{GridDef, Place, Sz, Track, TrackItem};
pub use outline::Outline;
pub use shadow::Shadow;
pub use pseudo::expand as with_pseudo;
pub use shorthands::expand;
pub use values::{parse_color, parse_len, parse_num, Ctx};
pub use vars::subst;

use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Debug)]
pub enum Calc {
    Px(f32),
    Pct(f32),
    Num(f32),
    Add(Box<Calc>, Box<Calc>),
    Sub(Box<Calc>, Box<Calc>),
    Mul(Box<Calc>, Box<Calc>),
    Div(Box<Calc>, Box<Calc>),
    Min(Vec<Calc>),
    Max(Vec<Calc>),
    Clamp(Box<[Calc; 3]>),
}

impl Calc {
    pub fn eval(&self, base: Option<f32>) -> Option<f32> {
        Some(match self {
            Calc::Px(x) | Calc::Num(x) => *x,
            Calc::Pct(p) => base? * p / 100.0,
            Calc::Add(a, b) => a.eval(base)? + b.eval(base)?,
            Calc::Sub(a, b) => a.eval(base)? - b.eval(base)?,
            Calc::Mul(a, b) => a.eval(base)? * b.eval(base)?,
            Calc::Div(a, b) => {
                let d = b.eval(base)?;
                if d == 0.0 {
                    return None;
                }
                a.eval(base)? / d
            }
            Calc::Min(v) => {
                v.iter().map(|x| x.eval(base)).collect::<Option<Vec<_>>>()?.into_iter().fold(f32::INFINITY, f32::min)
            }
            Calc::Max(v) => v
                .iter()
                .map(|x| x.eval(base))
                .collect::<Option<Vec<_>>>()?
                .into_iter()
                .fold(f32::NEG_INFINITY, f32::max),
            Calc::Clamp(c) => {
                let (lo, v, hi) = (c[0].eval(base)?, c[1].eval(base)?, c[2].eval(base)?);
                v.min(hi).max(lo)
            }
        })
    }
    fn has_pct(&self) -> bool {
        match self {
            Calc::Pct(_) => true,
            Calc::Px(_) | Calc::Num(_) => false,
            Calc::Add(a, b) | Calc::Sub(a, b) | Calc::Mul(a, b) | Calc::Div(a, b) => a.has_pct() || b.has_pct(),
            Calc::Min(v) | Calc::Max(v) => v.iter().any(Calc::has_pct),
            Calc::Clamp(c) => c.iter().any(Calc::has_pct),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Val {
    Auto,
    None,
    Px(f32),
    Pct(f32),
    Calc(Rc<Calc>),
    Content,
}

impl Val {
    pub fn resolve(&self, base: Option<f32>) -> Option<f32> {
        match self {
            Val::Px(x) => Some(*x),
            Val::Pct(p) => base.map(|b| b * p / 100.0),
            Val::Calc(c) => c.eval(base),
            _ => None,
        }
    }
    pub fn or0(&self, base: f32) -> f32 {
        self.resolve(Some(base)).unwrap_or(0.0)
    }
    pub fn is_auto(&self) -> bool {
        matches!(self, Val::Auto | Val::Content)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Disp {
    None,
    Block,
    Inline,
    InlineBlock,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    Contents,
    WebkitBox,
    /// `display: table`: таблица с общими колонками (раскладка в layout/table.rs)
    Table,
    TableRow,
    TableCell,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pos {
    Static,
    Relative,
    Absolute,
    Fixed,
    Sticky,
}

/// Значение `line_height` для `normal` (отрицательное — множитель кегля; это число так не задают).
/// Отдельное значение, а не отрицательное число: `line-height: 1.149` тоже даёт -1.149 и не должно считаться `normal`.
pub const LH_NORMAL: f32 = -1.0e30;

/// Метрики `line-height: normal` в долях кегля: (ascent, descent, lineGap) из таблицы hhea файла системного шрифта.
/// Основной шрифт и Arial — как раньше; у остальных семейств свои (Verdana 1.215, Tahoma 1.207, Georgia 1.139…).
fn normal_metrics(fam: u8) -> (f32, f32, f32) {
    use crate::layout::{FAM_ARIAL, FAM_GEORGIA, FAM_MONO, FAM_SERIF, FAM_TAHOMA, FAM_TREBUCHET, FAM_VERDANA};
    const U: f32 = 2048.0;
    // веб-шрифт страницы: его собственные метрики (Chrome берёт их из файла, а не из Arial)
    if fam >= crate::fontreg::FIRST {
        if let Some(m) = crate::fontreg::metrics(fam) {
            return m;
        }
    }
    match fam {
        FAM_VERDANA => (2059.0 / U, 430.0 / U, 0.0),
        FAM_TAHOMA => (2049.0 / U, 423.0 / U, 0.0),
        FAM_GEORGIA => (1878.0 / U, 449.0 / U, 0.0),
        FAM_TREBUCHET => (1923.0 / U, 455.0 / U, 0.0),
        FAM_SERIF => (1825.0 / U, 443.0 / U, 87.0 / U),
        FAM_MONO => (1705.0 / U, 615.0 / U, 0.0),
        FAM_ARIAL => (1854.0 / U, 434.0 / U, 67.0 / U),
        // основной шрифт окна: Roboto (hhea 1900 / -500 из 2048, lineGap 0), как в Chrome
        _ => (1900.0 / U, 500.0 / U, 0.0),
    }
}

/// Виды маркера списка (`Style::list`).
pub const LIST_NONE: u8 = 0;
pub const LIST_DISC: u8 = 1;
pub const LIST_CIRCLE: u8 = 2;
pub const LIST_SQUARE: u8 = 3;
pub const LIST_DECIMAL: u8 = 4;
pub const LIST_LOWER_ALPHA: u8 = 5;
pub const LIST_UPPER_ALPHA: u8 = 6;
pub const LIST_LOWER_ROMAN: u8 = 7;
pub const LIST_UPPER_ROMAN: u8 = 8;

/// Размер плитки фона по одной оси: по картинке, px, доля коробки, `cover`, `contain`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BgSize {
    Auto,
    Px(f32),
    /// доля (0.5 = 50%) от области фона по этой оси
    Pct(f32),
    Cover,
    Contain,
}

/// Размер, место и повтор фонового рисунка. Место по каждой оси: (доля свободного места, сдвиг в px).
/// Повтор по осям: 0 — нет, 1 — плиткой, 2 — с промежутками (space), 3 — растянуто на целое число плиток (round).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BgPlace {
    pub w: BgSize,
    pub h: BgSize,
    pub x: (f32, f32),
    pub y: (f32, f32),
    pub rep: [u8; 2],
}

#[derive(Clone, Debug)]
pub struct Style {
    pub display: Disp,
    pub position: Pos,
    pub border_box: bool,
    pub width: Val,
    pub height: Val,
    pub min_w: Val,
    pub min_h: Val,
    pub max_w: Val,
    pub max_h: Val,
    pub margin: [Val; 4],
    pub padding: [Val; 4],
    pub border: [f32; 4],
    pub inset: [Val; 4],
    pub column: bool,
    pub reverse: bool,
    pub wrap: bool,
    /// `flex-wrap: wrap-reverse`: строки идут снизу вверх (в колонке — справа налево)
    pub wrap_rev: bool,
    pub grow: f32,
    pub shrink: f32,
    pub basis: Val,
    pub justify: u8,
    pub align_items: u8,
    /// `align-content` флекс-контейнера: 0 — normal/stretch, 1 start, 2 end, 3 center, 4 space-between, 5 space-around, 6 space-evenly
    pub align_content: u8,
    pub align_self: u8,
    pub gap_row: Val,
    pub gap_col: Val,
    /// `column-count` (0 — auto), `column-width` в px (0 — auto) и расстояние между колонками (`column-gap: normal` = 1em)
    pub col_count: u32,
    pub col_width: f32,
    pub mc_gap: f32,
    /// vertical-align ячейки: 0 — не задано (в таблице по центру), 1 top, 2 middle, 3 bottom, 4 baseline
    pub valign: u8,
    /// border-spacing таблицы в px; None — по умолчанию 2px
    pub spacing: Option<f32>,
    /// border-collapse: collapse — между ячейками нет промежутков
    pub collapse: bool,
    /// table-layout: fixed — ширины колонок из первой строки, содержимое их не меняет
    pub table_fixed: bool,
    pub order: i32,
    pub font_size: f32,
    pub line_height: f32,
    pub bold: bool,
    /// `font-style: italic | oblique` (наследуется)
    pub italic: bool,
    /// моноширинный шрифт: `font-family` с monospace/courier и т.п. (наследуется)
    pub mono: bool,
    /// системное семейство шрифта (`layout::FAM_*`), наследуется; 0 — основной шрифт
    pub fam: u8,
    /// семейство не задано или это `sans-serif`: Chrome на macOS берёт Times/Helvetica (а названный `Roboto` — сам Roboto)
    pub helv: bool,
    pub nowrap: bool,
    pub pre: bool,
    /// `word-break: break-all`: слово можно рвать в любом месте
    pub break_all: bool,
    /// `overflow-wrap: break-word | anywhere` (и `word-break: break-word`): слово, не влезающее в строку, рвётся
    pub break_word: bool,
    pub text_align: u8,
    /// `text-transform` (наследуется): 0 — нет, 1 — uppercase, 2 — lowercase, 3 — capitalize
    pub text_transform: u8,
    /// `letter-spacing` в px (наследуется, уже с учётом em): добавляется после каждой буквы
    pub letter_spacing: f32,
    /// линии `text-decoration` (биты: 1 — подчёркивание, 2 — надчёркивание, 4 — зачёркивание); передаются потомкам
    pub deco: u8,
    /// `list-style-type` (см. `ListType`), наследуется
    pub list: u8,
    pub overflow_hidden: bool,
    /// `overflow-y: auto | scroll | overlay`: блок прокручивается внутри себя (колесо над ним)
    pub scroll_y: bool,
    pub ellipsis: bool,
    pub visible: bool,
    pub color: [u8; 4],
    pub bg: [u8; 4],
    /// `background-image: url(…)`, который рисуется на всю коробку (cover, 100% или no-repeat); адрес как в css
    pub bg_url: Option<String>,
    /// размер и место `bg_url`, если он не на всю коробку; `None` — растянут по коробке
    pub bg_place: Option<BgPlace>,
    /// `mask-image: url(…)`: коробка закрашивается цветом фона только по форме этой картинки (значки)
    pub mask_url: Option<String>,
    /// цвет рамки по сторонам: верх, право, низ, лево
    pub border_colors: [[u8; 4]; 4],
    /// линейный или радиальный градиент поверх `bg`
    pub bg_grad: Option<Gradient>,
    pub radius: [f32; 4],
    pub aspect: Option<f32>,
    pub tr: Option<(Val, Val)>,
    pub line_clamp: u32,
    pub opacity: f32,
    pub filter: effects::Filter,
    pub clip_path: Option<effects::ClipShape>,
    pub shadows: Vec<Shadow>,
    /// контур `outline`; `None` — контура нет
    pub outline: Option<Outline>,
    pub xform: Option<Rc<xform::XForm>>,
    pub z: i32,
    pub float: u8,
    /// очистка: 1 — слева, 2 — справа, 3 — с обеих сторон, 0 — нет
    pub clear: u8,
    /// сетка контейнера (`display: grid`); `None` — шаблона нет, одна неявная колонка
    pub grid: Option<Rc<GridDef>>,
    /// положение элемента в сетке родителя
    pub grid_col: Place,
    pub grid_row: Place,
    pub custom: Rc<vars::VarScope>,
}

impl Style {
    /// Тот же ли это стиль (для сверки кэша с полным пересчётом).
    pub fn same(&self, o: &Style) -> bool {
        format!("{self:?}") == format!("{o:?}") && self.custom.same(&o.custom)
    }

    /// Номер лица шрифта (см. `layout::face_of`).
    pub fn face(&self) -> u8 {
        crate::layout::face_with(self.fam, crate::layout::face_of(self.bold, self.italic, self.mono))
    }

    pub fn initial() -> Style {
        let z = || [Val::Px(0.0), Val::Px(0.0), Val::Px(0.0), Val::Px(0.0)];
        Style {
            display: Disp::Inline,
            position: Pos::Static,
            border_box: false,
            width: Val::Auto,
            height: Val::Auto,
            min_w: Val::Auto,
            min_h: Val::Auto,
            max_w: Val::None,
            max_h: Val::None,
            margin: z(),
            padding: z(),
            border: [0.0; 4],
            inset: [Val::Auto, Val::Auto, Val::Auto, Val::Auto],
            column: false,
            reverse: false,
            wrap: false,
            wrap_rev: false,
            grow: 0.0,
            shrink: 1.0,
            basis: Val::Auto,
            justify: 0,
            align_items: 0,
            align_content: 0,
            align_self: 255,
            gap_row: Val::Px(0.0),
            gap_col: Val::Px(0.0),
            col_count: 0,
            col_width: 0.0,
            mc_gap: 0.0,
            valign: 0,
            spacing: None,
            collapse: false,
            table_fixed: false,
            order: 0,
            font_size: 16.0,
            line_height: LH_NORMAL,
            bold: false,
            italic: false,
            mono: false,
            fam: 0,
            helv: true,
            nowrap: false,
            pre: false,
            break_all: false,
            break_word: false,
            text_align: 0,
            bg_url: None,
            bg_place: None,
            mask_url: None,
            text_transform: 0,
            letter_spacing: 0.0,
            deco: 0,
            list: LIST_DISC,
            overflow_hidden: false,
            scroll_y: false,
            ellipsis: false,
            visible: true,
            color: [0, 0, 0, 255],
            bg: [0, 0, 0, 0],
            border_colors: [[0, 0, 0, 0]; 4],
            bg_grad: None,
            radius: [0.0; 4],
            aspect: None,
            tr: None,
            line_clamp: 0,
            opacity: 1.0,
            filter: effects::Filter::default(),
            clip_path: None,
            shadows: vec![],
            outline: None,
            xform: None,
            z: 0,
            float: 0,
            clear: 0,
            grid: None,
            grid_col: Place::default(),
            grid_row: Place::default(),
            custom: Rc::new(vars::VarScope::default()),
        }
    }
    /// высота строки в пикселях
    pub fn lh(&self) -> f32 {
        if self.line_height == LH_NORMAL {
            // line-height: normal = ascent + descent + lineGap шрифта семейства, каждое округляется, как в Chrome
            let fs = self.font_size;
            if self.core_adjust() {
                // шрифт по умолчанию и sans-serif Chrome на macOS меряет как Helvetica/Times: +15% к ascent
                // (правило Blink; сверено с Chrome на 8–64px, тот же результат у Courier). Базовая линия от этого не сдвигается.
                let h = (fs * 0.770).round() + (fs * 0.230).round();
                return h + (h * 0.15 + 0.5).floor();
            }
            let (a, d, g) = normal_metrics(self.fam);
            (fs * a).round() + (fs * d).round() + (fs * g).round()
        } else if self.line_height < 0.0 {
            -self.line_height * self.font_size
        } else {
            self.line_height
        }
    }
    /// Строки считаются по правилу Chrome для Helvetica/Times/Courier: основной шрифт с `helv` или такой системный шрифт.
    pub fn core_adjust(&self) -> bool {
        (self.fam == crate::layout::FAM_DEFAULT && self.helv) || crate::fontreg::old_core(self.fam)
    }
    /// Целые ascent и descent шрифта, как их округляет Chrome.
    pub fn ascent_descent(&self) -> (f32, f32) {
        let fs = self.font_size;
        if crate::fontreg::old_core(self.fam) {
            // настоящий Helvetica/Times/Courier: подъём с поправкой +15%, как в `lh`
            let d = (fs * 0.230).round();
            let h = (fs * 0.770).round() + d;
            return ((fs * 0.770).round() + (h * 0.15 + 0.5).floor(), d);
        }
        let (a, d, _) = normal_metrics(self.fam);
        ((fs * a).round(), (fs * d).round())
    }
    /// Подъём и спуск строчного блока относительно базовой линии: half-leading делится, как в Chrome (сторона над линией — floor).
    pub fn above_below(&self) -> (f32, f32) {
        let l = self.lh();
        let (a, d) = self.ascent_descent();
        let above = a + ((l - (a + d)) / 2.0).floor();
        (above, l - above)
    }
    /// `y` текста для отрисовки (высота `lh()`), при котором растеризатор ставит базовую линию в `base`.
    pub fn paint_top_for_baseline(&self, base: f32) -> f32 {
        let fs = self.font_size;
        let (a, d, _) = normal_metrics(self.fam);
        base - self.lh() / 2.0 - fs * (a - d) / 2.0
    }
    /// Базовая линия (целый пиксель) текста, нарисованного с `y` и высотой `h`: обратное к `paint_top_for_baseline`.
    pub fn baseline_for_paint(&self, y: f32, h: f32) -> f32 {
        let (a, d, _) = normal_metrics(self.fam);
        (y + h / 2.0 + self.font_size * (a - d) / 2.0).round()
    }
    pub fn out_of_flow(&self) -> bool {
        matches!(self.position, Pos::Absolute | Pos::Fixed)
    }
    pub fn positioned(&self) -> bool {
        self.position != Pos::Static
    }
}
