//! CSS grid: описание дорожек (`grid-template-columns/rows`, `grid-auto-rows`) и положения элемента (`grid-column/row`).

use super::values::{parse_len, Ctx};
use super::Val;

/// Размер дорожки: одна из границ в `minmax()`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sz {
    Px(f32),
    Pct(f32),
    /// доля свободного места (`1fr`)
    Fr(f32),
    Auto,
    MinContent,
    MaxContent,
}

/// Дорожка: `100px` = minmax(100px, 100px), `1fr` = minmax(auto, 1fr), `auto` = minmax(auto, auto).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    pub min: Sz,
    pub max: Sz,
}

/// Элемент списка дорожек: обычная или `repeat(auto-fill | auto-fit, …)`.
#[derive(Clone, Debug)]
pub enum TrackItem {
    One(Track),
    /// число повторов зависит от ширины контейнера; `fit` схлопывает пустые дорожки
    Auto { fit: bool, tracks: Vec<Track> },
}

/// Описание сетки контейнера.
#[derive(Clone, Debug, Default)]
pub struct GridDef {
    pub cols: Vec<TrackItem>,
    pub rows: Vec<TrackItem>,
    /// размеры неявных рядов (`grid-auto-rows`), по кругу
    pub auto_rows: Vec<Track>,
    pub auto_cols: Vec<Track>,
    /// `grid-template-areas`: имя области → (ряды, колонки)
    // BTreeMap, а не HashMap: проверка кэша стилей сравнивает отладочный вывод, порядок должен быть постоянным
    pub areas: std::collections::BTreeMap<String, (Place, Place)>,
    /// именованные линии колонок и рядов (`[content-start]`): имя → номера линий с 1
    pub col_names: std::collections::BTreeMap<String, Vec<u32>>,
    pub row_names: std::collections::BTreeMap<String, Vec<u32>>,
}

/// Положение по одной оси: `start` — номер линии с 1 (0 — не задан), `span` — сколько дорожек занимает.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub start: u32,
    pub span: u32,
}

impl Default for Place {
    fn default() -> Place {
        Place { start: 0, span: 1 }
    }
}

/// Режет по пробелам верхнего уровня (скобки и `[имена]` остаются целыми).
fn tokens(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (vec![], 0i32, None);
    for (i, ch) in s.char_indices() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            _ => {}
        }
        if ch.is_whitespace() && depth <= 0 {
            if let Some(st) = start.take() {
                out.push(&s[st..i]);
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(st) = start {
        out.push(&s[st..]);
    }
    out
}

fn parse_sz(t: &str, c: &Ctx) -> Option<Sz> {
    let t = t.trim().to_ascii_lowercase();
    match t.as_str() {
        "auto" => return Some(Sz::Auto),
        "min-content" => return Some(Sz::MinContent),
        "max-content" => return Some(Sz::MaxContent),
        _ => {}
    }
    if let Some(f) = t.strip_suffix("fr") {
        return f.trim().parse().ok().map(Sz::Fr);
    }
    match parse_len(&t, c)? {
        Val::Px(x) => Some(Sz::Px(x)),
        Val::Pct(p) => Some(Sz::Pct(p)),
        _ => None,
    }
}

fn parse_track(t: &str, c: &Ctx) -> Option<Track> {
    let low = t.trim().to_ascii_lowercase();
    if let Some(inner) = low.strip_prefix("minmax(").and_then(|x| x.strip_suffix(')')) {
        let (a, b) = inner.split_once(',')?;
        let (mut min, max) = (parse_sz(a, c)?, parse_sz(b, c)?);
        if matches!(min, Sz::Fr(_)) {
            min = Sz::Auto;
        }
        return Some(Track { min, max });
    }
    if let Some(inner) = low.strip_prefix("fit-content(").and_then(|x| x.strip_suffix(')')) {
        let _ = inner;
        return Some(Track { min: Sz::Auto, max: Sz::MaxContent });
    }
    Some(match parse_sz(&low, c)? {
        Sz::Fr(f) => Track { min: Sz::Auto, max: Sz::Fr(f) },
        Sz::MinContent => Track { min: Sz::MinContent, max: Sz::MinContent },
        Sz::MaxContent => Track { min: Sz::MaxContent, max: Sz::MaxContent },
        Sz::Auto => Track { min: Sz::Auto, max: Sz::Auto },
        x => Track { min: x, max: x },
    })
}

/// Список дорожек из `grid-template-columns` / `grid-template-rows`; `none` и непонятное дают пустой список.
pub fn parse_tracks(v: &str, c: &Ctx) -> Vec<TrackItem> {
    let mut out = vec![];
    for t in tokens(v.trim()) {
        if t.starts_with('[') {
            continue; // имена линий
        }
        let low = t.to_ascii_lowercase();
        if let Some(inner) = low.strip_prefix("repeat(").and_then(|x| x.strip_suffix(')')) {
            let Some((cnt, list)) = inner.split_once(',') else { continue };
            let tracks: Vec<Track> =
                tokens(list).into_iter().filter(|x| !x.starts_with('[')).filter_map(|x| parse_track(x, c)).collect();
            match cnt.trim() {
                "auto-fill" => out.push(TrackItem::Auto { fit: false, tracks }),
                "auto-fit" => out.push(TrackItem::Auto { fit: true, tracks }),
                n => {
                    for _ in 0..n.parse::<usize>().unwrap_or(1).min(1000) {
                        out.extend(tracks.iter().map(|&t| TrackItem::One(t)));
                    }
                }
            }
        } else if let Some(tr) = parse_track(t, c) {
            out.push(TrackItem::One(tr));
        }
    }
    out
}

/// `grid-template-areas: "шапка шапка" "меню текст"` → имя области → (ряды, колонки); точка — пустая ячейка.
pub fn parse_areas(v: &str) -> std::collections::BTreeMap<String, (Place, Place)> {
    let mut rows: Vec<Vec<String>> = vec![];
    for (i, seg) in v.replace('\'', "\"").split('"').enumerate() {
        if i % 2 == 1 {
            rows.push(seg.split_whitespace().map(str::to_string).collect());
        }
    }
    // [первый ряд, первая колонка, последний ряд, последняя колонка]
    let mut bounds: std::collections::HashMap<String, [u32; 4]> = std::collections::HashMap::new();
    for (ri, row) in rows.iter().enumerate() {
        for (ci, name) in row.iter().enumerate() {
            if name.starts_with('.') {
                continue;
            }
            let (r, c) = (ri as u32 + 1, ci as u32 + 1);
            let e = bounds.entry(name.clone()).or_insert([r, c, r, c]);
            e[0] = e[0].min(r);
            e[1] = e[1].min(c);
            e[2] = e[2].max(r);
            e[3] = e[3].max(c);
        }
    }
    bounds
        .into_iter()
        .map(|(k, e)| (k, (Place { start: e[0], span: e[2] - e[0] + 1 }, Place { start: e[1], span: e[3] - e[1] + 1 })))
        .collect()
}

/// Имена линий из `grid-template-columns/rows`: `[a] 1fr [b c] 1fr [d]` → a=1, b=2, c=2, d=3.
/// `repeat(N, …)` с числом разворачивается, `auto-fill/auto-fit` считаются один раз.
pub fn parse_line_names(v: &str, c: &Ctx) -> std::collections::BTreeMap<String, Vec<u32>> {
    let mut seq: Vec<String> = vec![];
    for t in tokens(v.trim()) {
        let low = t.to_ascii_lowercase();
        if let Some(inner) = low.strip_prefix("repeat(").and_then(|x| x.strip_suffix(')')) {
            let Some((cnt, list)) = inner.split_once(',') else { continue };
            let times = cnt.trim().parse::<usize>().unwrap_or(1).min(1000);
            for _ in 0..times {
                seq.extend(tokens(list).into_iter().map(str::to_string));
            }
        } else {
            seq.push(t.to_string());
        }
    }
    let mut names: std::collections::BTreeMap<String, Vec<u32>> = std::collections::BTreeMap::new();
    let mut line = 1u32;
    for t in &seq {
        if let Some(inner) = t.strip_prefix('[').and_then(|x| x.strip_suffix(']')) {
            for n in inner.split_whitespace() {
                names.entry(n.to_ascii_lowercase()).or_default().push(line);
            }
        } else if parse_track(t, c).is_some() {
            line += 1;
        }
    }
    names
}

/// Имя линии в `grid-column` / `grid-row` → её номер; число, `span n` и `auto` возвращаются как есть.
/// Неизвестное имя даёт `auto`. Для начала берётся первая линия с таким именем, для конца — последняя.
pub fn resolve_line(raw: &str, names: &std::collections::BTreeMap<String, Vec<u32>>, start: bool) -> String {
    let low = raw.trim().to_ascii_lowercase();
    if low.is_empty() || low == "auto" || low.starts_with("span") || low.parse::<i32>().is_ok() {
        return if low.is_empty() { "auto".into() } else { low };
    }
    match names.get(&low) {
        Some(v) if !v.is_empty() => {
            let n = if start { v[0] } else { v[v.len() - 1] };
            n.to_string()
        }
        _ => "auto".into(),
    }
}

/// Простой список дорожек без repeat — для `grid-auto-rows`.
pub fn parse_plain_tracks(v: &str, c: &Ctx) -> Vec<Track> {
    tokens(v.trim()).into_iter().filter_map(|t| parse_track(t, c)).collect()
}

/// Одна сторона положения: линия с номером или `span n`.
enum Line {
    Auto,
    At(i32),
    Span(u32),
}

fn parse_line(s: &str) -> Line {
    let s = s.trim().to_ascii_lowercase();
    if let Some(n) = s.strip_prefix("span") {
        return n.trim().parse().map(Line::Span).unwrap_or(Line::Span(1));
    }
    s.parse().map(Line::At).unwrap_or(Line::Auto)
}

/// `grid-column` / `grid-row`: `2`, `span 2`, `1 / 3`, `1 / span 2`, `auto`.
/// Отдельные `-start` / `-end` передаются как `"start / end"` через косую черту.
pub fn parse_place(v: &str) -> Place {
    let (a, b) = match v.split_once('/') {
        Some((a, b)) => (parse_line(a), parse_line(b)),
        None => (parse_line(v), Line::Auto),
    };
    match (a, b) {
        (Line::At(s), Line::At(e)) if s > 0 && e > 0 && s != e => {
            Place { start: s.min(e) as u32, span: s.abs_diff(e) }
        }
        (Line::At(s), Line::Span(n)) if s > 0 => Place { start: s as u32, span: n.max(1) },
        (Line::At(s), _) if s > 0 => Place { start: s as u32, span: 1 },
        (Line::Span(n), Line::At(e)) if e > 1 => {
            let n = n.max(1).min(e as u32 - 1);
            Place { start: e as u32 - n, span: n }
        }
        // только конец линии (`grid-column-end: 6`): одна дорожка перед ней
        (Line::Auto, Line::At(e)) if e > 1 => Place { start: e as u32 - 1, span: 1 },
        (Line::Span(n), _) => Place { start: 0, span: n.max(1) },
        (_, Line::Span(n)) => Place { start: 0, span: n.max(1) },
        _ => Place::default(),
    }
}
