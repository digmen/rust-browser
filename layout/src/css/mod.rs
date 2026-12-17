//! CSS: таблица правил (`sheet`), @media (`media`), селекторы (`selector`) и проверка селектора на элементе (`matching`).
//!
//! Здесь общие типы: объявление, простой селектор, составной селектор, правило и окно (для @media).

mod bloom;
mod matching;
mod media;
mod selector;
mod sheet;

pub use bloom::Bloom;
pub use matching::Dom;
pub use media::media_ok;
pub use selector::parse_complex;
pub use sheet::{parse_decls, split_top, strip_comments};

use crate::html::Node;
use std::collections::HashMap;
use std::rc::Rc;

pub struct Decl {
    pub name: String,
    pub value: String,
    pub imp: bool,
}

#[derive(Debug, Clone)]
pub enum S {
    Tag(String),
    Id(String),
    Class(String),
    Attr(String, u8, String, bool), // имя, оператор (0 есть, = ~ | ^ $ *), значение, без учёта регистра
    Not(Vec<Complex>),
    Is(Vec<Complex>),
    Nth { a: i32, b: i32, last: bool, of_type: bool },
    /// :nth-child(An+B of S) и :nth-last-child(An+B of S)
    NthOf { a: i32, b: i32, last: bool, of: Vec<Complex> },
    /// :has(...): (ведущий комбинатор ' ', '>', '+', '~', аргумент)
    Has(Vec<(u8, Complex)>),
    /// :lang(x) — язык в нижнем регистре
    Lang(String),
    Empty,
    Root,
    Never,
    Link,
    Checked,
    Disabled,
    Enabled,
}
#[derive(Debug, Clone)]
pub struct Complex {
    pub parts: Vec<Vec<S>>,
    pub combs: Vec<u8>,
}

pub struct Rule {
    pub sel: Complex,
    pub spec: u32,
    pub order: u32,
    pub origin: u8,
    /// 0 — обычное правило; 1 — для `::before`; 2 — для `::after`
    pub pseudo: u8,
    pub decls: Rc<Vec<Decl>>,
    /// ключи (тег, id, класс), которые обязаны быть у предков элемента; для отсева по фильтру Блума
    pub anc: Box<[u64]>,
    /// ответ зависит только от самого элемента и его предков (нет соседей, :nth-*, :has, :empty)
    pub local: bool,
}

pub struct Env {
    pub vw: f32,
    pub vh: f32,
    pub dpr: f32,
}

/// Один адрес из `src` правила @font-face: файл и формат из `format(...)` (пусто, если не указан).
#[derive(Debug, Clone, PartialEq)]
pub struct FontSrc {
    pub url: String,
    pub format: String,
}

/// Правило @font-face: семейство (в нижнем регистре), адреса по порядку предпочтения, жирность и наклон.
#[derive(Debug, Clone, PartialEq)]
pub struct FontFace {
    pub family: String,
    pub src: Vec<FontSrc>,
    /// диапазон жирности из font-weight: для одного значения (от, до) совпадают
    pub weight: (u16, u16),
    pub italic: bool,
}

#[derive(Default)]
pub struct Sheet {
    pub rules: Vec<Rule>,
    /// все правила @font-face страницы в порядке документа (позже объявленное побеждает при совпадении)
    pub font_faces: Vec<FontFace>,
    pub by_id: HashMap<String, Vec<u32>>,
    pub by_class: HashMap<String, Vec<u32>>,
    pub by_tag: HashMap<String, Vec<u32>>,
    pub any: Vec<u32>,
    pub order: u32,
    pub skipped_pe: usize,
    pub bad_sel: usize,
    /// имена атрибутов, которые спрашивают селекторы
    pub sig_attrs: Vec<String>,
}
