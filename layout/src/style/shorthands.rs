//! Сокращённые свойства (margin, border, background, flex, …) раскрываются в обычные пары имя/значение.

use super::values::parse_color;

fn four(v: &str) -> [String; 4] {
    let p: Vec<&str> = crate::css::split_top(v, b' ').into_iter().map(str::trim).filter(|s| !s.is_empty()).collect();
    let g = |i: usize| p.get(i).copied().unwrap_or("0").to_string();
    match p.len() {
        1 => [g(0), g(0), g(0), g(0)],
        2 => [g(0), g(1), g(0), g(1)],
        3 => [g(0), g(1), g(2), g(1)],
        _ => [g(0), g(1), g(2), g(3)],
    }
}
pub(super) const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];

pub(super) fn border_width_of(v: &str) -> Option<String> {
    for t in v.split_ascii_whitespace() {
        let t0 = t.to_ascii_lowercase();
        if t0 == "none" || t0 == "hidden" {
            return Some("0".into());
        }
        if matches!(t0.as_str(), "thin") {
            return Some("1px".into());
        }
        if matches!(t0.as_str(), "medium") {
            return Some("3px".into());
        }
        if matches!(t0.as_str(), "thick") {
            return Some("5px".into());
        }
        if t0.starts_with(|c: char| c.is_ascii_digit() || c == '.') || t0.starts_with("calc(") {
            return Some(t.to_string());
        }
    }
    None
}
fn border_color_of(v: &str) -> Option<String> {
    v.split_ascii_whitespace().find(|t| parse_color(t, [0; 4]).is_some()).map(String::from)
}
fn border_style_of(v: &str) -> Option<String> {
    v.split_ascii_whitespace()
        .find(|t| {
            matches!(
                *t,
                "solid" | "dashed" | "dotted" | "double" | "groove" | "ridge" | "inset" | "outset" | "none" | "hidden"
            )
        })
        .map(String::from)
}

pub fn expand(name: &str, v: &str, out: &mut Vec<(String, String)>) {
    let mut put = |k: String, x: String| out.push((k, x));
    match name {
        "margin" | "padding" => {
            let f = four(v);
            for i in 0..4 {
                put(format!("{}-{}", name, SIDES[i]), f[i].clone());
            }
        }
        "inset" => {
            let f = four(v);
            for i in 0..4 {
                put(SIDES[i].to_string(), f[i].clone());
            }
        }
        "margin-inline" | "padding-inline" | "margin-block" | "padding-block" => {
            let base = &name[..name.find('-').unwrap()];
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            let (a, b) =
                (p.first().copied().unwrap_or("0"), p.get(1).copied().unwrap_or(p.first().copied().unwrap_or("0")));
            let (s1, s2) = if name.ends_with("inline") { ("left", "right") } else { ("top", "bottom") };
            put(format!("{}-{}", base, s1), a.into());
            put(format!("{}-{}", base, s2), b.into());
        }
        "margin-inline-start" | "padding-inline-start" => {
            put(format!("{}-left", &name[..name.find('-').unwrap()]), v.into())
        }
        "margin-inline-end" | "padding-inline-end" => {
            put(format!("{}-right", &name[..name.find('-').unwrap()]), v.into())
        }
        "margin-block-start" | "padding-block-start" => {
            put(format!("{}-top", &name[..name.find('-').unwrap()]), v.into())
        }
        "margin-block-end" | "padding-block-end" => {
            put(format!("{}-bottom", &name[..name.find('-').unwrap()]), v.into())
        }
        "inset-inline-start" => put("left".into(), v.into()),
        "inset-inline-end" => put("right".into(), v.into()),
        "inset-block-start" => put("top".into(), v.into()),
        "inset-block-end" => put("bottom".into(), v.into()),
        "inset-inline" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("left".into(), p[0].into());
            put("right".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "inset-block" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("top".into(), p[0].into());
            put("bottom".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "inline-size" => put("width".into(), v.into()),
        "block-size" => put("height".into(), v.into()),
        "min-inline-size" => put("min-width".into(), v.into()),
        "max-inline-size" => put("max-width".into(), v.into()),
        "min-block-size" => put("min-height".into(), v.into()),
        "max-block-size" => put("max-height".into(), v.into()),
        "border-width" => {
            let f = four(v);
            for i in 0..4 {
                put(format!("border-{}-width", SIDES[i]), f[i].clone());
            }
        }
        "border-style" => {
            let f = four(v);
            for i in 0..4 {
                put(format!("border-{}-style", SIDES[i]), f[i].clone());
            }
        }
        "border-color" => {
            let f = four(v);
            for i in 0..4 {
                put(format!("border-{}-color", SIDES[i]), f[i].clone());
            }
        }
        "border"
        | "border-top"
        | "border-right"
        | "border-bottom"
        | "border-left"
        | "border-inline"
        | "border-block"
        | "border-inline-start"
        | "border-inline-end"
        | "border-block-start"
        | "border-block-end" => {
            let sides: Vec<&str> = match name {
                "border" => SIDES.to_vec(),
                "border-inline" => vec!["left", "right"],
                "border-block" => vec!["top", "bottom"],
                "border-inline-start" => vec!["left"],
                "border-inline-end" => vec!["right"],
                "border-block-start" => vec!["top"],
                "border-block-end" => vec!["bottom"],
                n => vec![&n[7..]],
            };
            let w = border_width_of(v).unwrap_or_else(|| "3px".into());
            let st = border_style_of(v).unwrap_or_else(|| "none".into());
            let c = border_color_of(v).unwrap_or_else(|| "currentcolor".into());
            for s in sides {
                put(format!("border-{}-width", s), w.clone());
                put(format!("border-{}-style", s), st.clone());
                put(format!("border-{}-color", s), c.clone());
            }
        }
        "text-decoration" => {
            let lines: Vec<&str> = v
                .split_ascii_whitespace()
                .filter(|t| matches!(*t, "none" | "underline" | "overline" | "line-through"))
                .collect();
            put("text-decoration-line".into(), if lines.is_empty() { "none".into() } else { lines.join(" ") });
        }
        "list-style" => {
            if let Some(t) = v.split_ascii_whitespace().find(|t| super::compute::list_type(t).is_some()) {
                put("list-style-type".into(), t.into());
            }
        }
        "flex" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            let (g, s, b) = match p.as_slice() {
                ["none"] => ("0", "0", "auto"),
                ["auto"] => ("1", "1", "auto"),
                ["initial"] => ("0", "1", "auto"),
                [x] if x.parse::<f32>().is_ok() => (*x, "1", "0%"),
                [x] => ("1", "1", *x),
                [x, y] if y.parse::<f32>().is_ok() => (*x, *y, "0%"),
                [x, y] => (*x, "1", *y),
                [x, y, z, ..] => (*x, *y, *z),
                [] => ("0", "1", "auto"),
            };
            put("flex-grow".into(), g.into());
            put("flex-shrink".into(), s.into());
            put("flex-basis".into(), b.into());
        }
        "flex-flow" => {
            for t in v.split_ascii_whitespace() {
                if t.contains("wrap") {
                    put("flex-wrap".into(), t.into())
                } else {
                    put("flex-direction".into(), t.into())
                }
            }
        }
        "columns" => {
            // «columns: 3», «columns: 15em», «columns: 15em 3»: число без единицы — количество, остальное — ширина
            for t in v.split_ascii_whitespace() {
                if t.parse::<u32>().is_ok() {
                    put("column-count".into(), t.into())
                } else if t != "auto" {
                    put("column-width".into(), t.into())
                }
            }
        }
        "gap" | "grid-gap" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("row-gap".into(), p.first().unwrap_or(&"0").to_string());
            put("column-gap".into(), p.get(1).or(p.first()).unwrap_or(&"0").to_string());
        }
        "grid-row-gap" => put("row-gap".into(), v.into()),
        "grid-column-gap" => put("column-gap".into(), v.into()),
        "place-items" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("align-items".into(), p[0].into());
            put("justify-items".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "place-content" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("align-content".into(), p[0].into());
            put("justify-content".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "place-self" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("align-self".into(), p[0].into());
            put("justify-self".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "overflow" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            put("overflow-x".into(), p[0].into());
            put("overflow-y".into(), p.get(1).unwrap_or(&p[0]).to_string());
        }
        "background" => {
            let c = crate::css::split_top(v, b' ')
                .into_iter()
                .rev()
                .find(|t| parse_color(t, [0; 4]).is_some())
                .unwrap_or("transparent");
            put("background-color".into(), c.trim().into());
            if let Some(g) = crate::css::split_top(v, b' ').into_iter().find(|t| t.contains("gradient(")) {
                put("background-image".into(), g.trim().into());
            }
            // позиция, повтор и размер: размер идёт после `/` (как `center / cover` или `center/cover`)
            let mut pos: Vec<&str> = vec![];
            let mut size_next = false;
            for t in crate::css::split_top(v, b' ').into_iter().filter(|t| !t.is_empty()) {
                if t == "/" {
                    size_next = true;
                } else if t.starts_with("url(") {
                    put("background-image".into(), t.trim().into());
                } else if size_next {
                    put("background-size".into(), t.trim().into());
                    size_next = false;
                } else if let Some((place, sz)) = t.split_once('/') {
                    if place.is_empty() {
                        // `/cover` без пробела перед слешем
                        put("background-size".into(), sz.trim().into());
                    } else {
                        pos.push(place);
                        put("background-size".into(), sz.trim().into());
                    }
                } else if matches!(t, "left" | "right" | "top" | "bottom" | "center") {
                    pos.push(t);
                } else if matches!(t, "repeat" | "repeat-x" | "repeat-y" | "no-repeat" | "space" | "round") {
                    put("background-repeat".into(), t.into());
                } else if matches!(t, "cover" | "contain") {
                    put("background-size".into(), t.into());
                }
            }
            if !pos.is_empty() {
                put("background-position".into(), pos.join(" "));
            }
        }
        "border-radius" => put("border-radius".into(), v.split('/').next().unwrap_or("0").trim().into()),
        "font" if matches!(v.trim(), "inherit" | "initial" | "unset" | "revert") => {
            // ключевое слово на всё сокращение: font: inherit берёт у родителя и размер, и вес, и семейство, и интерлиньяж
            for n in ["font-style", "font-weight", "font-size", "line-height", "font-family"] {
                put(n.into(), v.trim().into());
            }
        }
        "font" => {
            let p: Vec<&str> = v.split_ascii_whitespace().collect();
            for (i, t) in p.iter().enumerate() {
                if matches!(
                    *t,
                    "bold" | "bolder" | "500" | "600" | "700" | "800" | "900" | "normal" | "400" | "300" | "lighter"
                ) && i + 1 < p.len()
                {
                    put("font-weight".into(), t.to_string());
                }
                if t.starts_with(|c: char| c.is_ascii_digit() || c == '.' || c == 'v') && !t.parse::<f32>().is_ok()
                    || t.starts_with("calc")
                    || t.starts_with("var")
                {
                    let (sz, lh) = match t.split_once('/') {
                        Some((a, b)) => (a, Some(b)),
                        None => (*t, None),
                    };
                    put("font-size".into(), sz.into());
                    put("line-height".into(), lh.unwrap_or("normal").into());
                    // всё после размера — список семейств (font: 16px/20px Arial, «Trebuchet MS», sans-serif)
                    let at = v.find(*t).map_or(v.len(), |i| i + t.len());
                    let fam = v[at..].trim();
                    if !fam.is_empty() {
                        put("font-family".into(), fam.to_string());
                    }
                    break;
                }
            }
        }
        "-webkit-box-orient" => put("-webkit-box-orient".into(), v.into()),
        _ => put(name.to_string(), v.to_string()),
    }
}
