//! Вычисленный стиль: строки свойств (после каскада) → поля `Style`.

use super::shorthands::{border_width_of, SIDES};
use super::grid::{self, GridDef, Place};
use super::values::{parse_color, parse_len, parse_num, Ctx};
use super::vars::VarScope;
use super::*;
use crate::css::Env;
use crate::html::Node;
use crate::layout::FAM_MONO;
use std::collections::HashMap;
use std::rc::Rc;

/// Первый цвет внутри градиента: `radial-gradient(circle, #fff 0%, ...)` → `#fff`.
fn first_color(g: &str, cur: [u8; 4]) -> Option<[u8; 4]> {
    let open = g.find('(')?;
    let inner = &g[open + 1..g.rfind(')')?];
    crate::css::split_top(inner, b',').into_iter().find_map(|part| {
        let tok = crate::css::split_top(part.trim(), b' ').into_iter().next()?;
        parse_color(tok, cur)
    })
}

/// Вид маркера по ключевому слову `list-style-type`; незнакомое слово — `None`.
pub(super) fn list_type(v: &str) -> Option<u8> {
    use super::*;
    Some(match v {
        "none" => LIST_NONE,
        "disc" => LIST_DISC,
        "circle" => LIST_CIRCLE,
        "square" => LIST_SQUARE,
        "decimal" | "decimal-leading-zero" => LIST_DECIMAL,
        "lower-alpha" | "lower-latin" => LIST_LOWER_ALPHA,
        "upper-alpha" | "upper-latin" => LIST_UPPER_ALPHA,
        "lower-roman" => LIST_LOWER_ROMAN,
        "upper-roman" => LIST_UPPER_ROMAN,
        _ => return None,
    })
}

/// Адрес из первого `url(…)` значения css (в кавычках или без).
fn css_url(v: &str) -> Option<String> {
    let rest = v[v.find("url(")? + 4..].trim_start();
    let u = match rest.chars().next()? {
        q @ ('"' | '\'') => rest[1..].split(q).next()?,
        _ => rest.split(')').next()?,
    };
    let u = u.trim();
    (!u.is_empty()).then(|| u.to_string())
}

/// Системное семейство по одному имени из `font-family` (без кавычек, любой регистр); None — такого не знаем.
fn family_of(name: &str) -> Option<u8> {
    use crate::layout::{FAM_ARIAL, FAM_DEFAULT, FAM_GEORGIA, FAM_MONO, FAM_SERIF, FAM_TAHOMA, FAM_TREBUCHET, FAM_VERDANA};
    let n = name.trim().trim_matches(['\'', '"']).trim().to_ascii_lowercase();
    // веб-шрифт страницы (@font-face) важнее системного имени; пока он не загружен, семейство пропускаем
    if let Some(id) = crate::fontreg::id_of(&n) {
        return Some(id);
    }
    // системные шрифты ищем по имени в каталоге (macOS); общие имена — как у Chrome на macOS (замер 20.12.2026):
    // sans-serif = Helvetica, serif = Times, monospace = Menlo. Нет такого шрифта — семейство пропускается, как в браузере.
    if crate::sysfonts::available() {
        let real = match n.as_str() {
            // шрифт окна (Roboto) остаётся вшитым основным; системный шрифт Apple (SF) берётся из системы,
            // нет его — вшитый основной
            "roboto" => return Some(FAM_DEFAULT),
            "system-ui" | "-apple-system" | "blinkmacsystemfont" | "ui-sans-serif" => {
                return crate::fontreg::system(".sf ns").or(Some(FAM_DEFAULT));
            }
            "sans-serif" => "helvetica",
            "serif" | "ui-serif" => "times",
            "monospace" | "ui-monospace" => "menlo",
            x => x,
        };
        return crate::fontreg::system(real);
    }
    Some(match n.as_str() {
        "sans-serif" | "system-ui" | "-apple-system" | "blinkmacsystemfont" | "ui-sans-serif" | "roboto" => FAM_DEFAULT,
        "monospace" | "ui-monospace" | "courier new" | "courier" | "menlo" | "consolas" | "monaco" | "lucida console" => FAM_MONO,
        "serif" | "ui-serif" | "times new roman" | "times" => FAM_SERIF,
        "arial" | "helvetica" | "helvetica neue" => FAM_ARIAL,
        "verdana" => FAM_VERDANA,
        "tahoma" => FAM_TAHOMA,
        "georgia" => FAM_GEORGIA,
        "trebuchet ms" | "trebuchet" => FAM_TREBUCHET,
        _ => return None,
    })
}

fn kw(map: &HashMap<String, String>, k: &str) -> Option<String> {
    map.get(k).map(|s| s.trim().to_ascii_lowercase())
}

/// Размер, место и повтор фонового рисунка из `background-size`, `background-position`, `background-repeat`.
fn bg_place(map: &HashMap<String, String>, fs: f32) -> BgPlace {
    let len = |t: &str| -> Option<f32> {
        if let Some(v) = t.strip_suffix("px") {
            v.parse::<f32>().ok()
        } else {
            t.strip_suffix("em").and_then(|v| v.parse::<f32>().ok()).map(|v| v * fs)
        }
    };
    let size = kw(map, "background-size").unwrap_or_default();
    let sized = |t: Option<&str>| -> BgSize {
        match t {
            None | Some("auto") => BgSize::Auto,
            Some("cover") => BgSize::Cover,
            Some("contain") => BgSize::Contain,
            Some(t) => match t.strip_suffix('%').and_then(|p| p.parse::<f32>().ok()) {
                Some(p) => BgSize::Pct(p / 100.0),
                None => len(t).map_or(BgSize::Auto, BgSize::Px),
            },
        }
    };
    let sz: Vec<&str> = size.split_ascii_whitespace().collect();
    let w = sized(sz.first().copied());
    let h = sized(sz.get(1).copied());
    let pos = kw(map, "background-position").unwrap_or_default();
    let toks: Vec<&str> = pos.split_ascii_whitespace().collect();
    // ось: (доля свободного места, сдвиг в px)
    let axis = |t: &str| -> (f32, f32) {
        match t {
            "left" | "top" => (0.0, 0.0),
            "center" => (0.5, 0.0),
            "right" | "bottom" => (1.0, 0.0),
            _ => match t.strip_suffix('%').and_then(|p| p.parse::<f32>().ok()) {
                Some(p) => (p / 100.0, 0.0),
                None => (0.0, len(t).unwrap_or(0.0)),
            },
        }
    };
    let (hx, vy): (&str, &str) = match toks.as_slice() {
        [] => ("left", "top"),
        [a] if matches!(*a, "top" | "bottom") => ("center", *a),
        [a] => (*a, "center"),
        [a, b, ..] if matches!(*a, "top" | "bottom") || matches!(*b, "left" | "right") => (*b, *a),
        [a, b, ..] => (*a, *b),
    };
    // повтор: по одному слову на ось; `repeat-x` и `repeat-y` — пара со вторым `no-repeat`
    let rep = kw(map, "background-repeat").unwrap_or_default();
    let mode = |t: &str| -> Option<u8> {
        match t {
            "repeat" => Some(1),
            "no-repeat" => Some(0),
            "space" => Some(2),
            "round" => Some(3),
            _ => None,
        }
    };
    let rt: Vec<&str> = rep.split_ascii_whitespace().collect();
    let rep = match rt.as_slice() {
        ["repeat-x"] => [1, 0],
        ["repeat-y"] => [0, 1],
        [a] => mode(*a).map_or([1, 1], |m| [m, m]),
        [a, b, ..] => [mode(*a).unwrap_or(1), mode(*b).unwrap_or(1)],
        _ => [1, 1],
    };
    BgPlace { w, h, x: axis(hx), y: axis(vy), rep }
}

/// Свойства сетки: шаблон контейнера и положение элемента.
fn grid_props(map: &HashMap<String, String>, parent: &Style, s: &mut Style, c: &Ctx) {
    let get = |k: &str| map.get(k).map(|v| v.trim()).filter(|v| !v.is_empty());
    if matches!(s.display, Disp::Grid | Disp::InlineGrid) {
        let def = GridDef {
            cols: get("grid-template-columns").map(|v| grid::parse_tracks(v, c)).unwrap_or_default(),
            rows: get("grid-template-rows").map(|v| grid::parse_tracks(v, c)).unwrap_or_default(),
            auto_rows: get("grid-auto-rows").map(|v| grid::parse_plain_tracks(v, c)).unwrap_or_default(),
            auto_cols: get("grid-auto-columns").map(|v| grid::parse_plain_tracks(v, c)).unwrap_or_default(),
            areas: get("grid-template-areas").map(grid::parse_areas).unwrap_or_default(),
            col_names: get("grid-template-columns").map(|v| grid::parse_line_names(v, c)).unwrap_or_default(),
            row_names: get("grid-template-rows").map(|v| grid::parse_line_names(v, c)).unwrap_or_default(),
        };
        s.grid = Some(Rc::new(def));
    }
    // grid-area: «ряд-начало / колонка-начало / ряд-конец / колонка-конец»
    let area: Vec<&str> = get("grid-area").map(|v| v.split('/').map(str::trim).collect()).unwrap_or_default();
    // сокращение (`grid-column: a / b`, `grid-column: имя`) задаёт обе стороны, отдельные `-start` / `-end` их переопределяют
    let axis = |whole: &str, start: &str, end: &str, area_pair: Option<(&str, &str)>, names: &std::collections::BTreeMap<String, Vec<u32>>| -> Place {
        let (mut a, mut b) = match (get(whole), area_pair) {
            (Some(v), _) => match v.split_once('/') {
                Some((x, y)) => (x.trim().to_string(), y.trim().to_string()),
                None if names.contains_key(&format!("{v}-start")) => (format!("{v}-start"), format!("{v}-end")),
                None => (v.to_string(), "auto".to_string()),
            },
            (None, Some((x, y))) => (x.to_string(), y.to_string()),
            (None, None) => ("auto".to_string(), "auto".to_string()),
        };
        if let Some(v) = get(start) {
            a = v.to_string();
        }
        if let Some(v) = get(end) {
            b = v.to_string();
        }
        grid::parse_place(&format!("{} / {}", grid::resolve_line(&a, names, true), grid::resolve_line(&b, names, false)))
    };
    let no_names: std::collections::BTreeMap<String, Vec<u32>> = std::collections::BTreeMap::new();
    let col_names = parent.grid.as_ref().map_or(&no_names, |g| &g.col_names);
    let row_names = parent.grid.as_ref().map_or(&no_names, |g| &g.row_names);
    // grid-area: имя — область из grid-template-areas родителя
    let named = match area.as_slice() {
        [name] if !name.chars().next().map_or(true, |ch| ch.is_ascii_digit() || ch == '-') && *name != "auto" && !name.starts_with("span") => {
            parent.grid.as_ref().and_then(|g| g.areas.get(*name)).copied()
        }
        _ => None,
    };
    let (rp, cp) = match area.len() {
        _ if named.is_some() => (None, None),
        4 => (Some((area[0], area[2])), Some((area[1], area[3]))),
        2 => (Some((area[0], "auto")), Some((area[1], "auto"))),
        _ => (None, None),
    };
    s.grid_col = axis("grid-column", "grid-column-start", "grid-column-end", cp, col_names);
    s.grid_row = axis("grid-row", "grid-row-start", "grid-row-end", rp, row_names);
    if let Some((rows, cols)) = named {
        if get("grid-column").is_none() && get("grid-column-start").is_none() {
            s.grid_col = cols;
        }
        if get("grid-row").is_none() && get("grid-row-start").is_none() {
            s.grid_row = rows;
        }
    }
}

pub(super) fn compute(
    map: &HashMap<String, String>,
    parent: &Style,
    custom: Rc<VarScope>,
    env: &Env,
    nd: &Node,
) -> Style {
    let mut s = Style::initial();
    s.custom = custom;
    let c = text_props(map, parent, &mut s, env, nd);
    layout_props(map, parent, &mut s, &c);
    paint_props(map, &mut s, &c);
    // линии text-decoration не переходят в inline-block, обтекаемые и вынутые из потока блоки
    let detached = matches!(s.display, Disp::InlineBlock | Disp::InlineFlex)
        || s.float != 0
        || matches!(s.position, Pos::Absolute | Pos::Fixed);
    if detached && !map.contains_key("text-decoration-line") {
        s.deco = 0;
    }
    s
}

thread_local! { static ROOT_FS: std::cell::RefCell<f32> = std::cell::RefCell::new(16.0); }

/// Размер шрифта корня (для `rem`) текущего прохода.
pub(super) fn root_fs() -> f32 {
    ROOT_FS.with(|r| *r.borrow())
}
pub(super) fn set_root_fs(v: f32) {
    ROOT_FS.with(|r| *r.borrow_mut() = v);
}


/// Свойства текста: шрифт, цвет, перенос, выравнивание, линии и маркеры. Возвращает контекст единиц для остальных групп.
fn text_props(map: &HashMap<String, String>, parent: &Style, s: &mut Style, env: &Env, nd: &Node) -> Ctx {
    // наследуемые
    s.font_size = parent.font_size;
    s.line_height = parent.line_height;
    s.bold = parent.bold;
    s.italic = parent.italic;
    s.mono = parent.mono;
    s.fam = parent.fam;
    s.helv = parent.helv;
    s.color = parent.color;
    s.nowrap = parent.nowrap;
    s.pre = parent.pre;
    s.visible = parent.visible;
    // таблица внутри <center> не наследует центрирование текста (как в режиме совместимости у Chrome)
    s.text_align = if nd.tag == "table" && parent.text_align == 3 { 0 } else { parent.text_align };
    s.text_transform = parent.text_transform;
    s.letter_spacing = parent.letter_spacing;
    s.deco = parent.deco;
    s.list = parent.list;
    let pc = Ctx { fs: parent.font_size, rem: ROOT_FS.with(|r| *r.borrow()), vw: env.vw, vh: env.vh };
    // моноширинный шрифт без явного размера: 13px, как в Chrome (только если размер пришёл «по умолчанию»)
    let mono_generic = kw(map, "font-family")
        .is_some_and(|v| v.split(',').next().unwrap_or("").trim().trim_matches(['\'', '"']) == "monospace");
    if mono_generic && !map.contains_key("font-size") && parent.font_size == 16.0 {
        s.font_size = 13.0;
    }
    if let Some(v) = kw(map, "font-size") {
        let f = match v.as_str() {
            "xx-small" => Some(9.0),
            "x-small" => Some(10.0),
            "small" => Some(13.0),
            "medium" => Some(16.0),
            "large" => Some(18.0),
            "x-large" => Some(24.0),
            "xx-large" => Some(32.0),
            "smaller" => Some(parent.font_size / 1.2),
            "larger" => Some(parent.font_size * 1.2),
            _ => parse_len(&v, &pc).and_then(|l| l.resolve(Some(parent.font_size))),
        };
        if let Some(f) = f {
            s.font_size = f.max(0.0);
        }
    }
    if nd.tag == "html" {
        ROOT_FS.with(|r| *r.borrow_mut() = s.font_size);
    }
    let c = Ctx { fs: s.font_size, rem: ROOT_FS.with(|r| *r.borrow()), vw: env.vw, vh: env.vh };
    if let Some(v) = kw(map, "line-height") {
        if v == "normal" {
            s.line_height = LH_NORMAL;
        } else if let Some(n) = v.parse::<f32>().ok() {
            s.line_height = -n;
        } else if let Some(l) = parse_len(&v, &c) {
            if let Some(x) = l.resolve(Some(s.font_size)) {
                s.line_height = x;
            }
        } else if let Some(n) = parse_num(&v, &c) {
            s.line_height = -n;
        }
    }
    if let Some(v) = kw(map, "font-weight") {
        s.bold = match v.as_str() {
            "bold" | "bolder" => true,
            "normal" | "lighter" => false,
            x => x.parse::<f32>().map(|w| w >= 500.0).unwrap_or(s.bold),
        };
    }
    if let Some(v) = kw(map, "font-style") {
        s.italic = match v.as_str() {
            "italic" | "oblique" => true,
            "normal" => false,
            _ => s.italic,
        };
    }
    if let Some(v) = kw(map, "font-family") {
        // берём первое известное семейство списка; неизвестные пропускаем (как браузер без веб-шрифта)
        if let Some((f, n)) = v.split(',').find_map(|n| family_of(n).map(|f| (f, n))) {
            s.fam = f;
            s.helv = n.trim().trim_matches(['\'', '"']).trim() == "sans-serif";
        }
        s.mono = s.fam == FAM_MONO;
    }
    // SF: оптический размер зависит от кегля (в том числе унаследованного семейства при новом font-size)
    s.fam = crate::fontreg::sized(s.fam, s.font_size);
    if let Some(v) = kw(map, "color") {
        if let Some(col) = parse_color(&v, parent.color) {
            s.color = col;
        }
    }
    if let Some(v) = kw(map, "white-space").or_else(|| kw(map, "text-wrap-mode")).or_else(|| kw(map, "text-wrap")) {
        match v.as_str() {
            "nowrap" => {
                s.nowrap = true;
                s.pre = false
            }
            "pre" => {
                s.nowrap = true;
                s.pre = true
            }
            "pre-wrap" | "break-spaces" => {
                s.nowrap = false;
                s.pre = true
            }
            "pre-line" | "normal" | "wrap" => {
                s.nowrap = false;
                s.pre = false
            }
            _ => {}
        }
    }
    let wb = kw(map, "word-break");
    s.break_all = wb.as_deref() == Some("break-all");
    s.break_word = wb.as_deref() == Some("break-word")
        || matches!(
            kw(map, "overflow-wrap").or_else(|| kw(map, "word-wrap")).as_deref(),
            Some("break-word" | "anywhere")
        );
    if let Some(v) = kw(map, "visibility") {
        s.visible = v == "visible";
    }
    if let Some(v) = kw(map, "letter-spacing") {
        let ctx = Ctx { fs: s.font_size, rem: ROOT_FS.with(|r| *r.borrow()), vw: env.vw, vh: env.vh };
        s.letter_spacing = if v == "normal" {
            0.0
        } else {
            parse_len(&v, &ctx).and_then(|l| l.resolve(Some(s.font_size))).unwrap_or(0.0)
        };
    }
    if let Some(v) = kw(map, "text-transform") {
        s.text_transform = match v.as_str() {
            "uppercase" => 1,
            "lowercase" => 2,
            "capitalize" => 3,
            _ => 0,
        };
    }
    if let Some(v) = kw(map, "text-align") {
        s.text_align = match v.as_str() {
            "center" => 1,
            // -webkit-center (тег <center>) ещё и центрирует узкие блоки-дети
            "-webkit-center" => 3,
            "right" | "end" | "-webkit-right" => 2,
            "justify" => 4,
            _ => 0,
        };
    }
    if let Some(v) = kw(map, "text-decoration-line") {
        s.deco = v.split_ascii_whitespace().fold(0, |m, t| {
            m | match t {
                "underline" => 1,
                "overline" => 2,
                "line-through" => 4,
                _ => 0,
            }
        });
    }
    if let Some(t) = kw(map, "list-style-type").as_deref().and_then(list_type) {
        s.list = t;
    }
    c
}

/// Свойства коробки: display, position, размеры, поля, рамки, flex, переполнение.
fn layout_props(map: &HashMap<String, String>, parent: &Style, s: &mut Style, c: &Ctx) {
    // ненаследуемые
    if let Some(v) = kw(map, "display") {
        let first = v.split_ascii_whitespace().collect::<Vec<_>>().join(" ");
        s.display = match first.as_str() {
            "none" => Disp::None,
            "block" | "list-item" | "flow-root" | "table-row-group" | "table-header-group"
            | "table-footer-group" | "table-caption" | "block flow" | "block flow-root" | "ruby" => Disp::Block,
            "table" | "block table" => Disp::Table,
            "inline" | "inline flow" => Disp::Inline,
            "inline-block" | "inline-table" | "inline flow-root" | "-webkit-inline-box" => Disp::InlineBlock,
            "flex" | "-webkit-flex" | "block flex" | "-ms-flexbox" => Disp::Flex,
            "inline-flex" | "-webkit-inline-flex" | "inline flex" => Disp::InlineFlex,
            "grid" | "block grid" => Disp::Grid,
            "inline-grid" | "inline grid" => Disp::InlineGrid,
            "contents" => Disp::Contents,
            "-webkit-box" => Disp::WebkitBox,
            "table-row" => Disp::TableRow,
            "table-cell" => Disp::TableCell,
            _ => Disp::Inline,
        };
    }
    if let Some(v) = kw(map, "position") {
        s.position = match v.as_str() {
            "relative" => Pos::Relative,
            "absolute" => Pos::Absolute,
            "fixed" => Pos::Fixed,
            "sticky" | "-webkit-sticky" => Pos::Sticky,
            _ => Pos::Static,
        };
    }
    match kw(map, "box-sizing").as_deref() {
        Some("border-box") => s.border_box = true,
        Some("inherit") => s.border_box = parent.border_box,
        _ => {}
    }
    if kw(map, "display").as_deref() == Some("inherit") {
        s.display = parent.display;
    }
    if kw(map, "position").as_deref() == Some("inherit") {
        s.position = parent.position;
    }
    let len = |k: &str, d: Val| map.get(k).and_then(|v| parse_len(v, &c)).unwrap_or(d);
    s.width =
        if kw(map, "width").as_deref() == Some("inherit") { parent.width.clone() } else { len("width", Val::Auto) };
    s.height =
        if kw(map, "height").as_deref() == Some("inherit") { parent.height.clone() } else { len("height", Val::Auto) };
    s.min_w = len("min-width", Val::Auto);
    s.min_h = len("min-height", Val::Auto);
    s.max_w = len("max-width", Val::None);
    s.max_h = len("max-height", Val::None);
    for i in 0..4 {
        s.margin[i] = len(&format!("margin-{}", SIDES[i]), Val::Px(0.0));
        s.padding[i] = len(&format!("padding-{}", SIDES[i]), Val::Px(0.0));
        s.inset[i] = len(SIDES[i], Val::Auto);
        let style = kw(map, &format!("border-{}-style", SIDES[i])).unwrap_or_else(|| "none".into());
        if style != "none" && style != "hidden" {
            s.border[i] = map
                .get(&format!("border-{}-width", SIDES[i]))
                .and_then(|v| border_width_of(v))
                .and_then(|v| parse_len(&v, &c))
                .and_then(|l| l.resolve(None))
                .unwrap_or(3.0)
                .max(0.0);
        }
        s.border_colors[i] = map
            .get(&format!("border-{}-color", SIDES[i]))
            .and_then(|v| parse_color(v, s.color))
            .unwrap_or(s.color);
    }
    if let Some(v) = kw(map, "flex-direction") {
        s.column = v.starts_with("column");
        s.reverse = v.ends_with("reverse");
    }
    if s.display == Disp::WebkitBox {
        if kw(map, "-webkit-box-orient").as_deref() == Some("vertical") {
            s.column = true;
        }
    }
    if let Some(v) = kw(map, "flex-wrap") {
        s.wrap = v.starts_with("wrap");
        s.wrap_rev = v == "wrap-reverse";
    }
    if let Some(v) = map.get("flex-grow").and_then(|v| parse_num(v, &c)) {
        s.grow = v.max(0.0);
    }
    if let Some(v) = map.get("flex-shrink").and_then(|v| parse_num(v, &c)) {
        s.shrink = v.max(0.0);
    }
    s.basis = match kw(map, "flex-basis").as_deref() {
        Some("content") => Val::Content,
        _ => len("flex-basis", Val::Auto),
    };
    let al = |v: Option<String>, d: u8| -> u8 {
        match v.as_deref().map(|x| x.trim_start_matches("safe ").trim_start_matches("unsafe ")) {
            Some("flex-start") | Some("start") | Some("self-start") | Some("left") => 1,
            Some("flex-end") | Some("end") | Some("self-end") | Some("right") => 2,
            Some("center") => 3,
            Some("space-between") => 4,
            Some("space-around") => 5,
            Some("space-evenly") => 6,
            Some("stretch") | Some("normal") => 0,
            Some("baseline") | Some("first baseline") | Some("last baseline") => 7,
            Some("auto") => 255,
            _ => d,
        }
    };
    s.justify = al(kw(map, "justify-content"), 0);
    s.align_items = al(kw(map, "align-items"), 0);
    s.align_content = al(kw(map, "align-content"), 0);
    s.align_self = al(kw(map, "align-self"), 255);
    s.gap_row = match kw(map, "row-gap").as_deref() {
        Some("normal") | None => Val::Px(0.0),
        Some(v) => parse_len(v, &c).unwrap_or(Val::Px(0.0)),
    };
    s.gap_col = match kw(map, "column-gap").as_deref() {
        Some("normal") | None => Val::Px(0.0),
        Some(v) => parse_len(v, &c).unwrap_or(Val::Px(0.0)),
    };
    s.col_count = kw(map, "column-count").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    s.col_width = match kw(map, "column-width").as_deref() {
        Some("auto") | None => 0.0,
        Some(v) => parse_len(v, c).and_then(|l| l.resolve(None)).unwrap_or(0.0).max(0.0),
    };
    s.mc_gap = match kw(map, "column-gap").as_deref() {
        Some("normal") | None => s.font_size,
        Some(v) => parse_len(v, c).and_then(|l| l.resolve(None)).unwrap_or(0.0).max(0.0),
    };
    s.valign = match kw(map, "vertical-align").as_deref() {
        Some("top") => 1,
        Some("middle") => 2,
        Some("bottom") => 3,
        Some("baseline") => 4,
        _ => 0,
    };
    s.spacing = kw(map, "border-spacing")
        .and_then(|v| v.split_whitespace().next().map(str::to_string))
        .and_then(|v| parse_len(&v, c))
        .and_then(|v| v.resolve(Some(0.0)));
    s.collapse = kw(map, "border-collapse").as_deref() == Some("collapse");
    s.table_fixed = kw(map, "table-layout").as_deref() == Some("fixed");
    grid_props(map, parent, s, c);
    s.order = map.get("order").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
}

/// Свойства рисования: фон, градиент, скругление, преобразования, пропорции, тени, слои, обтекание.
fn paint_props(map: &HashMap<String, String>, s: &mut Style, c: &Ctx) {
    s.overflow_hidden = ["overflow-x", "overflow-y"].iter().any(|k| {
        matches!(kw(map, k).as_deref(), Some("hidden") | Some("auto") | Some("scroll") | Some("clip") | Some("overlay"))
    });
    s.scroll_y = matches!(kw(map, "overflow-y").as_deref(), Some("auto") | Some("scroll") | Some("overlay"));
    s.ellipsis = kw(map, "text-overflow").map_or(false, |v| v.starts_with("ellipsis"));
    if let Some(v) = kw(map, "background-color") {
        if let Some(col) = parse_color(&v, s.color) {
            s.bg = col;
        }
    }
    // картинка фона: размер, место и повтор считаем при рисовании (см. paint/bgimg.rs)
    s.bg_url = map.get("background-image").and_then(|v| css_url(v));
    s.bg_place = s.bg_url.as_ref().map(|_| bg_place(map, s.font_size));
    s.mask_url = ["mask-image", "-webkit-mask-image", "mask", "-webkit-mask"]
        .iter()
        .find_map(|k| map.get(*k).and_then(|v| css_url(v)));
    if let Some(v) = map.get("background-image").filter(|g| g.contains("gradient(")) {
        s.bg_grad = super::gradient::parse(v, &c, s.color);
        // градиенты, которых мы не разбираем (конические, повторяющиеся): берём первый цвет, чтобы плашка не пропала
        if s.bg_grad.is_none() && s.bg[3] == 0 {
            if let Some(col) = first_color(v, s.color) {
                s.bg = col;
            }
        }
    }
    if let Some(v) = map.get("border-radius") {
        // 1–4 значения как у margin; проценты хранятся отрицательной долей (−0.5 = 50%), px считаются при рисовании
        let vs: Vec<f32> = v
            .split_ascii_whitespace()
            .filter_map(|t| {
                if let Some(p) = t.strip_suffix('%') {
                    p.parse::<f32>().ok().map(|n| -(n / 100.0))
                } else {
                    parse_len(t, &c).and_then(|l| l.resolve(None))
                }
            })
            .collect();
        s.radius = match vs.len() {
            1 => [vs[0]; 4],
            2 => [vs[0], vs[1], vs[0], vs[1]],
            3 => [vs[0], vs[1], vs[2], vs[1]],
            4 => [vs[0], vs[1], vs[2], vs[3]],
            _ => s.radius,
        };
    }
    // transform: только сдвиги translate / translateX / translateY (проценты — от своей коробки)
    // scale / rotate / matrix рисуются матрицей при отрисовке; тогда сдвиг раскладкой не делаем
    if let Some(xf) = map
        .get("transform")
        .and_then(|v| super::xform::parse(v, map.get("transform-origin").map(String::as_str), &c))
    {
        s.xform = Some(Rc::new(xf));
    } else if let Some(v) = map.get("transform") {
        let (mut x, mut y) = (Val::Px(0.0), Val::Px(0.0));
        let mut any = false;
        for part in v.split(')') {
            let part = part.trim();
            let Some((f, a)) = part.split_once('(') else { continue };
            let args: Vec<&str> = a.split(',').map(|t| t.trim()).collect();
            let pl = |t: &str| parse_len(t, &c).unwrap_or(Val::Px(0.0));
            match f.trim() {
                "translate" => {
                    x = pl(args[0]);
                    if let Some(b) = args.get(1) {
                        y = pl(b);
                    }
                    any = true;
                }
                "translateX" => {
                    x = pl(args[0]);
                    any = true;
                }
                "translateY" => {
                    y = pl(args[0]);
                    any = true;
                }
                "translate3d" => {
                    x = pl(args[0]);
                    if let Some(b) = args.get(1) {
                        y = pl(b);
                    }
                    any = true;
                }
                _ => {}
            }
        }
        if any {
            s.tr = Some((x, y));
        }
    }
    if let Some(v) = kw(map, "aspect-ratio") {
        let v = v.trim_start_matches("auto").trim();
        let r = if let Some((a, b)) = v.split_once('/') {
            parse_num(a, &c).zip(parse_num(b, &c)).map(|(a, b)| a / b)
        } else {
            parse_num(v, &c)
        };
        s.aspect = r.filter(|x| x.is_finite() && *x > 0.0);
    }
    if let Some(v) = map.get("-webkit-line-clamp").and_then(|v| v.trim().parse().ok()) {
        s.line_clamp = v;
    }
    if let Some(v) = map.get("opacity").and_then(|v| parse_num(v, &c)) {
        s.opacity = v;
    }
    if let Some(v) = map.get("filter") {
        s.filter = super::effects::parse_filter(v, &c);
    }
    if let Some(v) = map.get("clip-path") {
        s.clip_path = super::effects::parse_clip(v, &c);
    }
    if let Some(v) = map.get("box-shadow") {
        s.shadows = super::shadow::parse(v, &c, s.color);
    }
    if let Some(v) = map.get("outline") {
        s.outline = super::outline::parse(v, &c, s.color);
    }
    if let (Some(o), Some(v)) = (s.outline.as_mut(), map.get("outline-offset")) {
        o.offset = super::outline::offset(v, &c).unwrap_or(0.0);
    }
    if let Some(v) = map.get("z-index").and_then(|v| v.trim().parse().ok()) {
        s.z = v;
    }
    if let Some(v) = kw(map, "float") {
        s.float = match v.as_str() {
            "left" => 1,
            "right" => 2,
            _ => 0,
        };
    }
    if let Some(v) = kw(map, "clear") {
        s.clear = match v.as_str() {
            "left" => 1,
            "right" => 2,
            "both" => 3,
            _ => 0,
        };
    }
}