//! Сцена: из раскладки и стилей собирает список коробок и текстов по слоям (что и в каком порядке рисовать).

use super::image::Img;
use crate::layout::{Fonts, Rect, L};
use crate::style::xform::{mul, Mat};
use crate::style::effects::{ClipShape, Filter};
use crate::style::{Pos, Style};
use std::collections::HashMap;
use crate::{css, style, Page};
use std::time::Instant;

/// Текст под преобразованием: переносим левый верхний угол и масштабируем кегль (поворот текста пока не рисуем).
fn xform_text(m: &Option<Mat>, r: Rect, fs: f32) -> (Rect, f32) {
    let Some(m) = m else { return (r, fs) };
    let (x, y) = crate::style::xform::apply(m, r.x, r.y);
    let k = (m[0] * m[3] - m[1] * m[2]).abs().sqrt();
    (Rect { x, y, w: r.w * k, h: r.h * k }, fs * k)
}

#[derive(Clone)]
pub struct Item {
    pub r: Rect,
    pub bg: [u8; 4],
    /// цвет рамки: у первой видимой стороны (для отладки); цвета по сторонам — в `bcs`
    pub bc: [u8; 4],
    /// цвета рамки по сторонам: верх, право, низ, лево
    pub bcs: [[u8; 4]; 4],
    pub b: [f32; 4],
    pub rad: [f32; 4],
    pub a: f32,
    pub clip: Rect,
    pub fixed: bool,
    pub ph: bool,
    pub src: Option<String>,
    pub svg: Option<std::sync::Arc<Img>>,
    pub shadows: Vec<crate::style::Shadow>,
    /// линейный градиент поверх фона
    pub grad: Option<crate::style::Gradient>,
    /// значок элемента формы (галочка, точка, стрелка списка)
    pub mark: Option<Mark>,
    /// Преобразование (scale/rotate) в координатах страницы; `None` — коробка стоит как есть.
    pub m: Option<Mat>,
    /// размер и место картинки фона (`src` из фона); `None` — картинка на всю коробку
    pub place: Option<crate::style::BgPlace>,
    /// контур (`outline`), рисуется снаружи рамки
    pub outline: Option<crate::style::Outline>,
}
/// Значок элемента формы, который рисуется поверх его коробки.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Checkbox(bool),
    Radio(bool),
    Arrow,
}

impl Item {
    /// Цвет первой стороны рамки, которую видно (есть толщина и цвет не прозрачный).
    pub fn visible_border_color(&self) -> Option<[u8; 4]> {
        (0..4).find(|&i| self.b[i] > 0.0 && self.bcs[i][3] > 0).map(|i| self.bcs[i])
    }
}

#[derive(Clone)]
pub struct Txt {
    pub r: Rect,
    pub t: String,
    pub fs: f32,
    pub bold: bool,
    /// курсив и моноширинный шрифт (см. `layout::face_of`)
    pub italic: bool,
    pub mono: bool,
    /// системное семейство шрифта (`layout::FAM_*`)
    pub fam: u8,
    pub c: [u8; 4],
    pub a: f32,
    pub clip: Rect,
    pub fixed: bool,
    /// `letter-spacing` в px (после каждой буквы)
    pub ls: f32,
}
/// Блок с прокруткой (`overflow-y: auto | scroll`) на сцене: коробка (координаты страницы, а для `fixed` — окна),
/// предел прокрутки и прокрутка, с которой построена сцена.
#[derive(Clone, Copy)]
pub struct Scroller {
    pub node: usize,
    pub r: Rect,
    pub fixed: bool,
    pub max: f32,
    pub scroll: f32,
}

/// Вид, с которым строится сцена: прокрутка страницы и прокрутка каждого блока с прокруткой (узел → смещение).
/// Сцена не знает про окно: при прокрутке блока или прилипшего элемента её нужно построить заново.
#[derive(Clone, Default)]
pub struct View {
    pub scroll: f32,
    pub boxes: HashMap<usize, f32>,
}

const NO_SCROLLER: usize = usize::MAX;
/// нет группы композитинга
pub const NO_GROUP: usize = usize::MAX;

/// Группа композитинга: элемент с прозрачностью, filter, clip-path или обрезкой скруглением рисуется отдельно
/// и накладывается на родителя целиком. `r` — рамка коробки, `ext` — объединение всего содержимого группы.
#[derive(Clone, Debug)]
pub struct Group {
    pub parent: usize,
    pub r: Rect,
    pub ext: Rect,
    pub fixed: bool,
    pub opacity: f32,
    pub filter: Filter,
    pub clip: Option<ClipShape>,
    /// скругление углов [левый-верхний, правый-верхний, правый-нижний, левый-нижний] для overflow с radius
    pub round: Option<[f32; 4]>,
}

fn join(a: Rect, b: Rect) -> Rect {
    let x0 = a.x.min(b.x);
    let y0 = a.y.min(b.y);
    let x1 = (a.x + a.w).max(b.x + b.w);
    let y1 = (a.y + a.h).max(b.y + b.h);
    Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/// `top` прилипшего элемента в пикселях (`None` — `auto` или проценты: прилипания нет).
fn sticky_top(s: &Style) -> Option<f32> {
    match s.inset[0] {
        crate::style::Val::Px(v) => Some(v),
        _ => None,
    }
}

/// Нижняя граница содержимого каждого блока с прокруткой (в координатах раскладки): максимум по потомкам и тексту.
fn content_bottoms(dom: &[crate::html::Node], st: &[Style], l: &L) -> Vec<f32> {
    let mut bot = vec![f32::MIN; dom.len()];
    if !(0..dom.len()).any(|i| dom[i].is_el() && st[i].scroll_y) {
        return bot;
    }
    let mut add = |from: usize, b: f32| {
        let mut j = from;
        while j != 0 {
            let par = dom[j].parent;
            if par == j {
                break;
            }
            j = par;
            if dom[j].is_el() && st[j].scroll_y && b > bot[j] {
                bot[j] = b;
            }
        }
    };
    for i in 0..dom.len() {
        if let Some(r) = l.rects[i] {
            add(i, r.y + r.h);
        }
    }
    for t in &l.texts {
        add(t.node, t.y + t.h);
    }
    bot
}

/// Сведения об узле для геометрии в скриптах (мост раскладки): коробка на странице и то из каскада,
/// без чего нельзя посчитать offset*, client* и scroll*.
#[derive(Clone, Copy, Default)]
pub struct GeoNode {
    /// коробка по рамке; None — раскладка коробки не дала
    pub rect: Option<Rect>,
    /// рамки: верх, право, низ, лево
    pub border: [f32; 4],
    /// отступы снизу и справа в px (проценты не считаются)
    pub pad_end: [f32; 2],
    /// биты GEO_*
    pub flags: u8,
}
/// строчный незамещаемый элемент: clientWidth и clientHeight у него 0
pub const GEO_INLINE: u8 = 1;
/// position не static
pub const GEO_POSITIONED: u8 = 2;
/// сам position: fixed или лежит внутри такого: от прокрутки страницы не сдвигается
pub const GEO_IN_FIXED: u8 = 4;
/// сам position: fixed
pub const GEO_FIXED: u8 = 8;
/// display: none у себя или у предка
pub const GEO_NONE: u8 = 16;
/// visibility: hidden
pub const GEO_HIDDEN: u8 = 32;
/// display: contents
pub const GEO_CONTENTS: u8 = 64;
/// коробки нет
pub const GEO_NOBOX: u8 = 128;

pub struct Scene {
    /// по номеру узла страницы (псевдоэлементы — в хвосте)
    pub geo: Vec<GeoNode>,
    pub items: Vec<(i32, usize, Item)>,
    pub texts: Vec<(i32, usize, Txt)>,
    pub h: f32,
    pub canvas: u32,
    pub hits: Vec<(i32, usize, Rect, bool, Rect)>,
    /// элементы с id или name (даже нулевого размера): узел и его верх на странице, для якорей #раздел
    pub ids: Vec<(usize, f32)>,
    /// блоки с прокруткой, самые внутренние — с меньшей площадью (для колеса)
    pub scrollers: Vec<Scroller>,
    /// есть прилипший элемент, зависящий от прокрутки страницы: при её смене сцену надо строить заново
    pub sticky: bool,
    /// группы композитинга (порядок — обхода дерева)
    pub groups: Vec<Group>,
    /// группа каждой коробки (по порядку items) и каждого текста (по порядку texts)
    pub igrp: Vec<usize>,
    pub tgrp: Vec<usize>,
}

/// `<input type=submit|button|reset>`: рисуется как кнопка, надпись по центру.
pub(super) fn is_button_input(d: &crate::html::Node) -> bool {
    d.tag == "input" && matches!(d.attr("type"), Some("submit" | "button" | "reset"))
}

/// Значок для флажка, радиокнопки и списка.
fn control_mark(d: &crate::html::Node) -> Option<Mark> {
    match (d.tag.as_str(), d.attr("type")) {
        ("input", Some("checkbox")) => Some(Mark::Checkbox(d.attr("checked").is_some())),
        ("input", Some("radio")) => Some(Mark::Radio(d.attr("checked").is_some())),
        ("select", _) => Some(Mark::Arrow),
        _ => None,
    }
}

pub fn rgb(c: [u8; 4]) -> u32 {
    (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32
}
pub fn inter(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    Rect { x, y, w: ((a.x + a.w).min(b.x + b.w) - x).max(0.0), h: ((a.y + a.h).min(b.y + b.h) - y).max(0.0) }
}

/// Место каждого узла в обходе дерева сверху вниз: так же идёт порядок рисования. У псевдоэлементов индекс
/// стоит в хвосте списка узлов, а в обходе они встают первым и последним ребёнком породившего элемента.
fn tree_order(dom: &[crate::html::Node]) -> Vec<usize> {
    let mut pos = vec![0usize; dom.len()];
    let mut stack = vec![0usize];
    let mut k = 0;
    while let Some(i) = stack.pop() {
        pos[i] = k;
        k += 1;
        stack.extend(dom[i].kids.iter().rev().copied());
    }
    pos
}

/// Сцена страницы; таблица стилей каждый раз разбирается заново.
pub fn build(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32) -> Scene {
    let env = css::Env { vw, vh, dpr };
    let (sheet, _) = crate::sheet(p, &env);
    build_with(p, fonts, vw, vh, dpr, &sheet)
}

/// Сцена страницы с кэшем стилей: css разбирается только когда он или размер окна изменился.
pub fn build_cached(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32, cache: &mut crate::StyleCache) -> Scene {
    build_cached_view(p, fonts, vw, vh, dpr, cache, &View::default())
}

/// Вторая половина: дерево + готовая таблица стилей → сцена (каскад, раскладка, рисование).
pub fn build_with(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32, sheet: &css::Sheet) -> Scene {
    build_view(p, fonts, vw, vh, dpr, sheet, &View::default())
}

/// Сцена страницы с видом (см. `View`): таблица стилей разбирается заново, как в `build`.
pub fn build_view_page(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32, view: &View) -> Scene {
    let env = css::Env { vw, vh, dpr };
    let (sheet, _) = crate::sheet(p, &env);
    build_view(p, fonts, vw, vh, dpr, &sheet, view)
}

/// Сцена с прокруткой страницы и блоков (см. `View`); с кэшем стилей.
pub fn build_cached_view(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32, cache: &mut crate::StyleCache, view: &View) -> Scene {
    let env = css::Env { vw, vh, dpr };
    let (sheet, cascade) = cache.both(p, &env);
    build_view_cascade(p, fonts, vw, vh, dpr, sheet, view, cascade)
}

/// Только геометрия для запроса размеров (мост геометрии): каскад, раскладка и коробки узлов. Рисование
/// (картинки и маски, текст, линии, группы композитинга, порядок слоёв) не собирается, поэтому поля сцены,
/// кроме `geo`, пустые. Прокрутки нет (вид по умолчанию), `geo` совпадает с `build_cached` при том же виде.
/// Таблица стилей передаётся готовой (из кэша), разбор css здесь не повторяется.
pub fn build_geo(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32, sheet: &css::Sheet) -> Scene {
    geo_scene(p, fonts, vw, vh, dpr, sheet, &mut style::CascadeCache::new())
}

/// `build_geo` с кэшем стилей: между запросами заново считается только изменившееся.
pub fn build_geo_cached(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32, cache: &mut crate::StyleCache) -> Scene {
    let env = css::Env { vw, vh, dpr };
    let (sheet, cascade) = cache.both(p, &env);
    geo_scene(p, fonts, vw, vh, dpr, sheet, cascade)
}

fn geo_scene(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32, sheet: &css::Sheet, cache: &mut style::CascadeCache) -> Scene {
    let t0 = Instant::now();
    let env = css::Env { vw, vh, dpr };
    let (dom_full, st) = style::style_page(&p.dom, sheet, &env, cache);
    let dom: &[crate::html::Node] = &dom_full;
    let t_st = t0.elapsed();
    let mut l = L::new(dom, &st, fonts, vw, vh);
    l.base = p.url.clone();
    l.run();
    let n = dom.len();
    // те же правила, что в `build_view`, без цвета, слоёв, обрезки, прокрутки и преобразований
    let mut fixed = vec![false; n];
    let mut sh = vec![0.0f32; n];
    let mut cs = vec![0.0f32; n];
    let mut sa = vec![NO_SCROLLER; n];
    let mut geo = vec![GeoNode::default(); n];
    for i in 0..n {
        let par = dom[i].parent;
        let root = par == i || i == 0;
        let s = &st[i];
        fixed[i] = (!root && fixed[par]) || (dom[i].is_el() && s.position == Pos::Fixed);
        sa[i] = if root {
            NO_SCROLLER
        } else if dom[par].is_el() && st[par].scroll_y {
            par
        } else {
            sa[par]
        };
        let inh = if root || (fixed[i] && !fixed[par]) { 0.0 } else { cs[par] };
        sh[i] = inh;
        if dom[i].is_el() {
            let replaced = matches!(
                dom[i].tag.as_str(),
                "img" | "input" | "textarea" | "select" | "video" | "canvas" | "iframe" | "svg" | "object" | "embed"
            );
            let none = s.display == style::Disp::None || (!root && geo[par].flags & GEO_NONE != 0);
            let mut f = GEO_NOBOX;
            for (on, bit) in [
                (s.display == style::Disp::Inline && !replaced, GEO_INLINE),
                (s.position != Pos::Static, GEO_POSITIONED),
                (fixed[i], GEO_IN_FIXED),
                (s.position == Pos::Fixed, GEO_FIXED),
                (none, GEO_NONE),
                (!s.visible, GEO_HIDDEN),
                (s.display == style::Disp::Contents, GEO_CONTENTS),
            ] {
                if on {
                    f |= bit;
                }
            }
            let pad = |k: usize| s.padding[k].resolve(Some(0.0)).unwrap_or(0.0);
            geo[i] = GeoNode { rect: None, border: s.border, pad_end: [pad(2), pad(1)], flags: f };
        }
        let Some(r0) = l.rects[i] else {
            cs[i] = sh[i];
            continue;
        };
        if !fixed[i] && dom[i].is_el() && s.position == Pos::Sticky {
            if let Some(top) = sticky_top(s) {
                // вид по умолчанию: прокрутка страницы 0
                let anc = if sa[i] != NO_SCROLLER { l.rects[sa[i]].map(|a| a.y + sh[sa[i]]) } else { None };
                let want_top = anc.unwrap_or(0.0) + top;
                let pb = if root { f32::MAX } else { l.rects[par].map_or(f32::MAX, |q| q.y + sh[par] + q.h) };
                let y0 = r0.y + inh;
                let stick = (want_top - y0).max(0.0).min((pb - r0.h - y0).max(0.0));
                sh[i] = inh + stick;
            }
        }
        let r = Rect { y: r0.y + sh[i], ..r0 };
        if dom[i].is_el() && geo[i].flags & (GEO_NONE | GEO_CONTENTS) == 0 {
            geo[i].rect = Some(r);
            geo[i].flags &= !GEO_NOBOX;
        }
        // без прокрутки блоков сдвиг детей равен сдвигу самого узла
        cs[i] = sh[i];
    }
    if std::env::var_os("GEO_TRACE").is_some() {
        let t_all = t0.elapsed();
        eprintln!(
            "GEO_TRACE каскад {:.1} мс, раскладка и коробки {:.1} мс, узлов {n}, стилей заново {}, из кэша {}",
            t_st.as_secs_f64() * 1e3,
            (t_all - t_st).as_secs_f64() * 1e3,
            cache.computed,
            cache.reused
        );
    }
    Scene {
        geo,
        items: vec![],
        texts: vec![],
        h: vh,
        canvas: 0xffffff,
        hits: vec![],
        ids: vec![],
        scrollers: vec![],
        sticky: false,
        groups: vec![],
        igrp: vec![],
        tgrp: vec![],
    }
}

/// То же, что `build_with`, но с видом страницы: прокрутка влияет на блоки с overflow и на прилипание.
pub fn build_view(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32, sheet: &css::Sheet, view: &View) -> Scene {
    build_view_cascade(p, fonts, vw, vh, dpr, sheet, view, &mut style::CascadeCache::new())
}

#[allow(clippy::too_many_arguments)]
fn build_view_cascade(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32, sheet: &css::Sheet, view: &View, cache: &mut style::CascadeCache) -> Scene {
    let t0 = Instant::now();
    if let Ok(path) = std::env::var("SNAP_SAVE") {
        let _ = std::fs::write(path, crate::snapshot::to_html(p));
    }
    let env = css::Env { vw, vh, dpr };
    let (dom_full, st) = style::style_page(&p.dom, sheet, &env, cache);
    let dom: &[crate::html::Node] = &dom_full;
    crate::memtrace::mark("сцена: стили вычислены");
    let t_st = t0.elapsed();
    let mut l = L::new(dom, &st, fonts, vw, vh);
    l.base = p.url.clone();
    l.run();
    crate::memtrace::mark("сцена: раскладка");
    let t_l = t0.elapsed();
    let n = dom.len();
    let big = Rect { x: -1e6, y: -1e6, w: 2e6, h: 2e6 };
    // для каждого узла: прозрачность, обрезка, «закреплён», слой
    let mut alpha = vec![1.0f32; n];
    let mut clip = vec![big; n];
    let mut fixed = vec![false; n];
    let mut layer = vec![0i32; n];
    // матрица преобразования узла в координатах страницы (scale/rotate предков и его собственные)
    let mut xf: Vec<Option<Mat>> = vec![None; n];
    let mut items = vec![];
    // порядок рисования — по обходу дерева, а не по индексу узла
    let pos = tree_order(dom);
    let mut order: Vec<(i32, usize)> = vec![];
    let mut h = vh;
    let mut hits = vec![];
    let mut geo = vec![GeoNode::default(); n];
    let mut ids = vec![];
    // прокрутка блоков: предел по нижней границе содержимого (раскладка), текущая прокрутка
    let bot = content_bottoms(dom, &st, &l);
    let mut scr = vec![0.0f32; n];
    let mut smax = vec![0.0f32; n];
    for c in 0..n {
        if !(dom[c].is_el() && st[c].scroll_y) {
            continue;
        }
        let Some(r) = l.rects[c] else { continue };
        smax[c] = (bot[c] - (r.y + r.h)).max(0.0);
        scr[c] = view.boxes.get(&c).copied().unwrap_or(0.0).clamp(0.0, smax[c]);
    }
    let mut scrollers: Vec<Scroller> = vec![];
    // sh — сдвиг коробки узла по вертикали, cs — сдвиг его детей; sa — ближайший предок с прокруткой
    let mut sh = vec![0.0f32; n];
    let mut cs = vec![0.0f32; n];
    let mut sa = vec![NO_SCROLLER; n];
    let mut sticky = false;
    let mut node_grp = vec![NO_GROUP; n];
    let mut groups: Vec<Group> = vec![];
    let mut tg: Vec<usize> = vec![];
    for i in 0..n {
        let par = dom[i].parent;
        let (pa, pc, pf, pl) =
            if par == i || i == 0 { (1.0, big, false, 0) } else { (alpha[par], clip[par], fixed[par], layer[par]) };
        let s = &st[i];
        // прозрачность не множится по дереву: её применяет группа композитинга целиком
        alpha[i] = pa;
        fixed[i] = pf || (dom[i].is_el() && s.position == Pos::Fixed);
        layer[i] = if dom[i].is_el() && s.position != Pos::Static && s.z != 0 {
            // z-index внутри уже поднятого предка остаётся в его слое (порядок по дереву): иначе
            // фон формы с z-index 12 закрывал бы поле ввода внутри неё с z-index 1 (поиск на DuckDuckGo)
            if pl != 0 {
                pl
            } else {
                s.z
            }
        } else if dom[i].is_el() && s.position == Pos::Fixed {
            pl.max(1)
        } else {
            pl
        };
        clip[i] = pc;
        xf[i] = if par == i || i == 0 { None } else { xf[par] };
        // сдвиг от предков: прокрутка блока с overflow и прилипание; фиксированные узлы страницу не сдвигает
        let root = par == i || i == 0;
        let inh = if root || (fixed[i] && !fixed[par]) { 0.0 } else { cs[par] };
        sa[i] = if root {
            NO_SCROLLER
        } else if dom[par].is_el() && st[par].scroll_y {
            par
        } else {
            sa[par]
        };
        sh[i] = inh;
        cs[i] = inh;
        if dom[i].is_el() {
            let replaced = matches!(
                dom[i].tag.as_str(),
                "img" | "input" | "textarea" | "select" | "video" | "canvas" | "iframe" | "svg" | "object" | "embed"
            );
            let none = s.display == style::Disp::None || (!root && geo[par].flags & GEO_NONE != 0);
            let mut f = GEO_NOBOX;
            for (on, bit) in [
                (s.display == style::Disp::Inline && !replaced, GEO_INLINE),
                (s.position != Pos::Static, GEO_POSITIONED),
                (fixed[i], GEO_IN_FIXED),
                (s.position == Pos::Fixed, GEO_FIXED),
                (none, GEO_NONE),
                (!s.visible, GEO_HIDDEN),
                (s.display == style::Disp::Contents, GEO_CONTENTS),
            ] {
                if on {
                    f |= bit;
                }
            }
            let pad = |k: usize| s.padding[k].resolve(Some(0.0)).unwrap_or(0.0);
            geo[i] = GeoNode { rect: None, border: s.border, pad_end: [pad(2), pad(1)], flags: f };
        }
        let Some(r0) = l.rects[i] else { continue };
        if !fixed[i] && dom[i].is_el() && s.position == Pos::Sticky {
            if let Some(top) = sticky_top(s) {
                // верх не выше порога (верх предка с прокруткой или прокрутка страницы + top), низ не ниже родителя
                let anc = if sa[i] != NO_SCROLLER { l.rects[sa[i]].map(|a| a.y + sh[sa[i]]) } else { None };
                let want_top = anc.unwrap_or(view.scroll) + top;
                let pb = if root { f32::MAX } else { l.rects[par].map_or(f32::MAX, |q| q.y + sh[par] + q.h) };
                let y0 = r0.y + inh;
                let stick = (want_top - y0).max(0.0).min((pb - r0.h - y0).max(0.0));
                sh[i] = inh + stick;
                if sa[i] == NO_SCROLLER {
                    sticky = true;
                }
            }
        }
        let r = Rect { y: r0.y + sh[i], ..r0 };
        // группа композитинга: прозрачность, filter, clip-path и обрезка скруглением
        let gparent = if root { NO_GROUP } else { node_grp[par] };
        let rounded = dom[i].is_el()
            && s.overflow_hidden
            && !matches!(dom[i].tag.as_str(), "html" | "body")
            && s.radius.iter().any(|&v| v != 0.0);
        if dom[i].is_el() && (s.opacity < 1.0 || s.filter != Filter::default() || s.clip_path.is_some() || rounded) {
            node_grp[i] = groups.len();
            groups.push(Group {
                parent: gparent,
                r,
                ext: r,
                fixed: fixed[i],
                opacity: s.opacity,
                filter: s.filter,
                clip: s.clip_path.clone(),
                round: rounded.then(|| s.radius.map(|v| if v < 0.0 { -v * r.w.min(r.h) } else { v })),
            });
        } else {
            node_grp[i] = gparent;
        }
        let mut g = node_grp[i];
        while g != NO_GROUP {
            groups[g].ext = join(groups[g].ext, r);
            g = groups[g].parent;
        }
        if dom[i].is_el() && geo[i].flags & (GEO_NONE | GEO_CONTENTS) == 0 {
            geo[i].rect = Some(r);
            geo[i].flags &= !GEO_NOBOX;
        }
        cs[i] = sh[i] - if dom[i].is_el() && s.scroll_y { scr[i] } else { 0.0 };
        if dom[i].is_el() && s.scroll_y {
            scrollers.push(Scroller { node: i, r, fixed: fixed[i], max: smax[i], scroll: scr[i] });
        }
        if dom[i].is_el() && (dom[i].attr("id").is_some() || dom[i].attr("name").is_some()) {
            ids.push((i, r.y));
        }
        if let (Some(x), true) = (&s.xform, dom[i].is_el()) {
            let own = mul(&[1.0, 0.0, 0.0, 1.0, r.x, r.y], &mul(&x.matrix(r.w, r.h), &[1.0, 0.0, 0.0, 1.0, -r.x, -r.y]));
            xf[i] = Some(xf[i].map_or(own, |p| mul(&p, &own)));
        }
        if !fixed[i] && sa[i] == NO_SCROLLER {
            h = h.max(r.y + r.h);
        }
        // overflow корня (html, body) относится к окну и содержимое не обрезает
        if dom[i].is_el() && s.overflow_hidden && !matches!(dom[i].tag.as_str(), "html" | "body") {
            clip[i] = inter(pc, r);
        }
        // псевдоэлемент для окна — часть породившего элемента
        let owner = if dom[i].pseudo != 0 { dom[i].parent } else { i };
        if dom[i].is_el() && s.visible && r.w > 0.0 && r.h > 0.0 {
            hits.push((layer[i], owner, r, fixed[i], pc));
        }
        if !dom[i].is_el() || !s.visible {
            continue;
        }
        let ph = matches!(dom[i].tag.as_str(), "img" | "video" | "canvas" | "iframe") && r.w > 4.0 && r.h > 4.0;
        // встроенный svg (значки): рисуем его фигуры в картинку размером с коробку
        let svg = if dom[i].tag == "svg" && r.w >= 1.0 && r.h >= 1.0 && r.w * r.h < 400_000.0 {
            crate::svg::collect(dom, &st, i).map(|g| {
                std::sync::Arc::new(crate::svg::raster(&g, (r.w * dpr).round() as u32, (r.h * dpr).round() as u32))
            })
        } else if let (Some(m), true) = (&s.mask_url, r.w >= 1.0 && r.h >= 1.0 && r.w * r.h < 400_000.0) {
            super::image::mask_icon(&p.url, m, s.bg, (r.w * dpr).round() as u32, (r.h * dpr).round() as u32)
        } else {
            None
        };
        // у значка-маски фон — это цвет значка, а не заливка коробки
        let bg = if s.mask_url.is_some() { [0; 4] } else { s.bg };
        let mark = control_mark(&dom[i]);
        if bg[3] == 0
            && s.bg_grad.is_none()
            && s.border.iter().all(|&b| b == 0.0)
            && !ph
            && svg.is_none()
            && s.bg_url.is_none()
            && s.shadows.is_empty()
            && s.outline.is_none()
            && mark.is_none()
        {
            continue;
        }
        let src = if dom[i].tag == "img" && ph {
            dom[i].attr("src").and_then(|u| super::resolve(&p.url, u))
        } else {
            s.bg_url.as_ref().filter(|_| s.mask_url.is_none()).and_then(|u| super::resolve(&p.url, u))
        };
        order.push((layer[i], pos[i]));
        items.push((
            layer[i],
            owner,
            Item {
                r,
                bg,
                bc: (0..4).find(|&k| s.border[k] > 0.0).map_or([0; 4], |k| s.border_colors[k]),
                bcs: s.border_colors,
                b: s.border,
                rad: s.radius.map(|v| if v < 0.0 { -v * r.w.min(r.h) } else { v }),
                a: alpha[i],
                clip: pc,
                fixed: fixed[i],
                ph,
                src,
                svg,
                shadows: s.shadows.clone(),
                grad: s.bg_grad.clone(),
                mark,
                m: xf[i],
                place: if dom[i].tag == "img" { None } else { s.bg_place },
                outline: s.outline,
            },
        ));
    }
    // сдвинутые коробки и тексты: формы, линии и маркеры берут их из раскладки
    for i in 0..n {
        if let Some(q) = l.rects[i] {
            l.rects[i] = Some(Rect { y: q.y + sh[i], ..q });
        }
    }
    for t in l.texts.iter_mut() {
        t.y += cs[dom[t.node].parent];
    }
    let mut texts = vec![];
    for (k, t) in l.texts.iter().enumerate() {
        let s = &st[t.node];
        if !s.visible || s.color[3] == 0 {
            continue;
        }
        let p = dom[t.node].parent;
        let tr = xform_text(&xf[p], Rect { x: t.x, y: t.y, w: t.w, h: t.h }, s.font_size);
        tg.push(node_grp[p]);
        texts.push((
            layer[p],
            k,
            Txt {
                ls: s.letter_spacing,
                r: tr.0,
                t: t.text.clone(),
                fs: tr.1,
                bold: s.bold,
                italic: s.italic,
                mono: s.mono,
                fam: s.fam,
                c: s.color,
                a: alpha[p] * s.color[3] as f32 / 255.0,
                clip: clip[p],
                fixed: fixed[p],
            },
        ));
    }
    let env = super::decor::Env { layer: &layer, alpha: &alpha, clip: &clip, fixed: &fixed };
    super::formtext::inputs(dom, &st, &l, fonts, &env, &mut texts);
    super::formtext::selects(dom, &st, &l, &env, &mut texts);
    // линии text-decoration и маркеры списков
    {
        let mut d = super::decor::Decor::default();
        super::decor::lines(dom, &st, &l, &env, &mut d);
        super::decor::markers(dom, &st, &l, fonts, &env, l.texts.len() + 2 * n, &mut d);
        super::formtext::selection(dom, &st, &l, fonts, &env, &mut d);
        for (ly, node, it) in d.items {
            order.push((ly, pos[node]));
            items.push((ly, node, it));
        }
        texts.extend(d.texts);
    }
    let mut idx: Vec<usize> = (0..items.len()).collect();
    idx.sort_by_key(|&k| (order[k], k));
    let mut taken: Vec<Option<_>> = items.into_iter().map(Some).collect();
    let items: Vec<_> = idx.into_iter().map(|k| taken[k].take().unwrap()).collect();
    let igrp: Vec<usize> = items.iter().map(|x| node_grp.get(x.1).copied().unwrap_or(NO_GROUP)).collect();
    // текст формы и маркеры без своей группы: группа NO_GROUP
    tg.resize(texts.len(), NO_GROUP);
    let mut tp: Vec<(usize, (i32, usize, Txt))> = tg.into_iter().zip(texts).collect();
    tp.sort_by_key(|x| (x.1 .0, x.1 .1));
    let tgrp: Vec<usize> = tp.iter().map(|x| x.0).collect();
    let texts: Vec<(i32, usize, Txt)> = tp.into_iter().map(|x| x.1).collect();
    let root_bg = ["html", "body", "ytd-app"]
        .iter()
        .filter_map(|t| dom.iter().position(|d| d.tag == *t))
        .map(|i| st[i].bg)
        .find(|c| c[3] > 0)
        .map(rgb)
        .unwrap_or(0xffffff);
    eprintln!(
        "сцена {:.0}×{:.0}: коробок {} текстов {} за {:.0} мс",
        vw,
        h,
        items.len(),
        texts.len(),
        t0.elapsed().as_secs_f64() * 1000.0
    );
    hits.sort_by_key(|x| (x.0, x.1));
    if std::env::var("SCENE_DBG").is_ok() {
        eprintln!("  фазы: стили {:.1} раскладка {:.1} сцена {:.1} мс", t_st.as_secs_f64()*1e3, (t_l-t_st).as_secs_f64()*1e3, (t0.elapsed()-t_l).as_secs_f64()*1e3);
    }
    crate::memtrace::mark("сцена: коробки и текст готовы");
    Scene { geo, items, texts, h, canvas: root_bg, hits, ids, scrollers, sticky, groups, igrp, tgrp }
}

impl Scene {
    /// Колесо над блоком с прокруткой: самый внутренний блок под точкой (x, y — в окне страницы), который может
    /// сдвинуться на `d`. Возвращает узел и его новую прокрутку; `None` — колесо идёт странице.
    pub fn wheel(&self, x: f32, y: f32, scroll: f32, d: f32) -> Option<(usize, f32)> {
        let mut c: Vec<&Scroller> = self
            .scrollers
            .iter()
            .filter(|s| s.max > 0.0 && px_in(&s.r, x, if s.fixed { y } else { y + scroll }))
            .collect();
        c.sort_by(|a, b| (a.r.w * a.r.h).total_cmp(&(b.r.w * b.r.h)));
        c.into_iter().find_map(|s| {
            let next = (s.scroll + d).clamp(0.0, s.max);
            (next != s.scroll).then_some((s.node, next))
        })
    }

    /// Узел под точкой окна (x, y в css-пикселях окна): верхний слой, затем самый поздний в документе.
    pub fn hit(&self, x: f32, y: f32, scroll: f32) -> Option<usize> {
        self.hits
            .iter()
            .rev()
            .find(|(_, _, r, fixed, c)| {
                let py = if *fixed { y } else { y + scroll };
                px_in(r, x, py) && px_in(c, x, py)
            })
            .map(|h| h.1)
    }
}
fn px_in(r: &Rect, x: f32, y: f32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}
