//! Сцена: из раскладки и стилей собирает список коробок и текстов по слоям (что и в каком порядке рисовать).

use super::image::Img;
use crate::layout::{Fonts, Rect, L, SELECT_ARROW};
use crate::style::xform::{mul, Mat};
use crate::style::{Pos, Style};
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
    pub c: [u8; 4],
    pub a: f32,
    pub clip: Rect,
    pub fixed: bool,
}
pub struct Scene {
    pub items: Vec<(i32, usize, Item)>,
    pub texts: Vec<(i32, usize, Txt)>,
    pub h: f32,
    pub canvas: u32,
    pub hits: Vec<(i32, usize, Rect, bool, Rect)>,
}

/// `<input type=submit|button|reset>`: рисуется как кнопка, надпись по центру.
fn is_button_input(d: &crate::html::Node) -> bool {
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
    let env = css::Env { vw, vh, dpr };
    let sheet = cache.get(p, &env);
    build_with(p, fonts, vw, vh, dpr, sheet)
}

/// Вторая половина: дерево + готовая таблица стилей → сцена (каскад, раскладка, рисование).
pub fn build_with(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32, sheet: &css::Sheet) -> Scene {
    let t0 = Instant::now();
    if let Ok(path) = std::env::var("SNAP_SAVE") {
        let _ = std::fs::write(path, crate::snapshot::to_html(p));
    }
    let env = css::Env { vw, vh, dpr };
    let dom_full = style::with_pseudo(&p.dom, sheet);
    let t_ps = t0.elapsed();
    let dom: &[crate::html::Node] = &dom_full;
    let st: Vec<Style> = style::compute_all(dom, sheet, &env);
    let t_st = t0.elapsed();
    let mut l = L::new(dom, &st, fonts, vw, vh);
    l.base = p.url.clone();
    l.run();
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
    for i in 0..n {
        let par = dom[i].parent;
        let (pa, pc, pf, pl) =
            if par == i || i == 0 { (1.0, big, false, 0) } else { (alpha[par], clip[par], fixed[par], layer[par]) };
        let s = &st[i];
        alpha[i] = pa * if dom[i].is_el() { s.opacity } else { 1.0 };
        fixed[i] = pf || (dom[i].is_el() && s.position == Pos::Fixed);
        layer[i] = if dom[i].is_el() && s.position != Pos::Static && s.z != 0 {
            s.z
        } else if dom[i].is_el() && s.position == Pos::Fixed {
            pl.max(1)
        } else {
            pl
        };
        clip[i] = pc;
        xf[i] = if par == i || i == 0 { None } else { xf[par] };
        let Some(r) = l.rects[i] else { continue };
        if let (Some(x), true) = (&s.xform, dom[i].is_el()) {
            let own = mul(&[1.0, 0.0, 0.0, 1.0, r.x, r.y], &mul(&x.matrix(r.w, r.h), &[1.0, 0.0, 0.0, 1.0, -r.x, -r.y]));
            xf[i] = Some(xf[i].map_or(own, |p| mul(&p, &own)));
        }
        if !fixed[i] {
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
        } else {
            None
        };
        let mark = control_mark(&dom[i]);
        if s.bg[3] == 0
            && s.bg_grad.is_none()
            && s.border.iter().all(|&b| b == 0.0)
            && !ph
            && svg.is_none()
            && s.shadows.is_empty()
            && mark.is_none()
        {
            continue;
        }
        let src = if dom[i].tag == "img" && ph {
            dom[i].attr("src").and_then(|u| super::resolve(&p.url, u))
        } else {
            None
        };
        order.push((layer[i], pos[i]));
        items.push((
            layer[i],
            owner,
            Item {
                r,
                bg: s.bg,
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
            },
        ));
    }
    let mut texts = vec![];
    for (k, t) in l.texts.iter().enumerate() {
        let s = &st[t.node];
        if !s.visible || s.color[3] == 0 {
            continue;
        }
        let p = dom[t.node].parent;
        let tr = xform_text(&xf[p], Rect { x: t.x, y: t.y, w: t.w, h: t.h }, s.font_size);
        texts.push((
            layer[p],
            k,
            Txt {
                r: tr.0,
                t: t.text.clone(),
                fs: tr.1,
                bold: s.bold,
                c: s.color,
                a: alpha[p] * s.color[3] as f32 / 255.0,
                clip: clip[p],
                fixed: fixed[p],
            },
        ));
    }
    // строка ввода: набранный текст или серая подсказка (placeholder)
    for i in 0..n {
        let d = &dom[i];
        if !(d.tag == "input" || d.tag == "textarea") || !st[i].visible {
            continue;
        }
        if matches!(
            d.attr("type").unwrap_or("text"),
            "checkbox" | "radio" | "range" | "hidden" | "image" | "file" | "color"
        ) && !is_button_input(d)
        {
            continue;
        }
        let Some(r) = l.rects[i] else { continue };
        let s = &st[i];
        let (t, c) = match d.attr("value").filter(|v| !v.is_empty()) {
            Some(v) => (v.to_string(), s.color),
            None if is_button_input(d) => (
                if d.attr("type") == Some("reset") { "Reset" } else if d.attr("type") == Some("submit") { "Submit" } else { "" }
                    .to_string(),
                s.color,
            ),
            None => (d.attr("placeholder").unwrap_or("").to_string(), [117, 117, 117, 255]),
        };
        let t = if d.attr("data-focus").is_some() { t + "|" } else { t };
        if t.is_empty() || r.w < 8.0 {
            continue;
        }
        let lh = s.lh();
        let mut pl = if s.border[3] > 0.0 { s.border[3] } else { 0.0 } + 4.0;
        if is_button_input(d) {
            // надпись кнопки стоит по центру
            pl = ((r.w - fonts.width(&t, s.font_size, false)) / 2.0).max(0.0);
        }
        texts.push((
            layer[i],
            l.texts.len() + i,
            Txt {
                r: Rect { x: r.x + pl, y: r.y + ((r.h - lh) / 2.0).max(0.0), w: (r.w - pl * 2.0).max(0.0), h: lh },
                t,
                fs: s.font_size,
                bold: false,
                c,
                a: alpha[i],
                clip: inter(clip[i], r),
                fixed: fixed[i],
            },
        ));
    }
    // надпись закрытого списка: выбранный пункт слева от стрелки
    for i in 0..n {
        if dom[i].tag != "select" || !st[i].visible {
            continue;
        }
        let (Some(r), t) = (l.rects[i], crate::html::select_label(dom, i)) else { continue };
        if t.is_empty() {
            continue;
        }
        let s = &st[i];
        let lh = s.lh();
        let pl = s.border[3] + 4.0;
        texts.push((
            layer[i],
            l.texts.len() + n + i,
            Txt {
                r: Rect { x: r.x + pl, y: r.y + ((r.h - lh) / 2.0).max(0.0), w: (r.w - pl - SELECT_ARROW).max(0.0), h: lh },
                t,
                fs: s.font_size,
                bold: false,
                c: s.color,
                a: alpha[i],
                clip: inter(clip[i], r),
                fixed: fixed[i],
            },
        ));
    }
    // линии text-decoration и маркеры списков
    {
        let env = super::decor::Env { layer: &layer, alpha: &alpha, clip: &clip, fixed: &fixed };
        let mut d = super::decor::Decor::default();
        super::decor::lines(dom, &st, &l, &env, &mut d);
        super::decor::markers(dom, &st, &l, fonts, &env, l.texts.len() + 2 * n, &mut d);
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
    texts.sort_by_key(|x| (x.0, x.1));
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
        eprintln!("  фазы: псевдо {:.1} каскад {:.1} раскладка {:.1} сцена {:.1} мс", t_ps.as_secs_f64()*1e3, (t_st-t_ps).as_secs_f64()*1e3, (t_l-t_st).as_secs_f64()*1e3, (t0.elapsed()-t_l).as_secs_f64()*1e3);
    }
    Scene { items, texts, h, canvas: root_bg, hits }
}

impl Scene {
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
