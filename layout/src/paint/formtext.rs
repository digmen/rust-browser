//! Текст внутри элементов формы: строка ввода (значение или подсказка) и выбранный пункт закрытого списка.

use super::decor::{flat, Decor, Env};
use super::scene::{inter, is_button_input, Txt};
use crate::html::Node;
use crate::layout::{Fonts, Rect, L, SELECT_ARROW};
use crate::style::Style;

/// Строка ввода: набранный текст или серая подсказка (placeholder).
pub(super) fn inputs(dom: &[Node], st: &[Style], l: &L, fonts: &Fonts, env: &Env, texts: &mut Vec<(i32, usize, Txt)>) {
    let n = dom.len();
    let (layer, alpha, clip, fixed) = (env.layer, env.alpha, env.clip, env.fixed);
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
        // при выделении каретка не рисуется: подложка выделения точная по тексту
        let no_selection = caret_pair(d.attr("data-caret")).map_or(true, |(a, f)| a == f);
        let t = if d.attr("data-focus").is_some() && !is_button_input(d) && no_selection {
            let has_value = d.attr("value").is_some_and(|v| !v.is_empty());
            caret_text(&t, d.attr("data-caret"), has_value)
        } else {
            t
        };
        if t.is_empty() || r.w < 8.0 {
            continue;
        }
        let lh = s.lh();
        // отступ слева: рамка + padding-left (у поиска Википедии он большой, под иконку лупы)
        let mut pl = s.border[3] + s.padding[3].or0(r.w);
        if is_button_input(d) {
            // надпись кнопки стоит по центру
            pl = ((r.w - fonts.width(&t, s.font_size, false)) / 2.0).max(0.0);
        }
        texts.push((
            layer[i],
            l.texts.len() + i,
            Txt {
                ls: 0.0,
                r: Rect { x: r.x + pl, y: r.y + ((r.h - lh) / 2.0).max(0.0), w: (r.w - pl * 2.0).max(0.0), h: lh },
                t,
                fs: s.font_size,
                bold: false,
                italic: false,
                mono: false,
                fam: 0,
                c,
                a: alpha[i],
                clip: inter(clip[i], r),
                fixed: fixed[i],
            },
        ));
    }
}

/// Позиция выделения из `data-caret` ("якорь фокус") в единицах UTF-16.
fn caret_pair(c: Option<&str>) -> Option<(usize, usize)> {
    let mut it = c?.split(' ').map(|x| x.parse::<usize>().ok());
    Some((it.next()??, it.next()??))
}

/// Байтовая позиция в строке по позиции в единицах UTF-16.
fn byte_at(t: &str, units: usize) -> usize {
    let mut u = 0;
    for (b, ch) in t.char_indices() {
        if u >= units {
            return b;
        }
        u += ch.len_utf16();
    }
    t.len()
}

/// Выделенный текст в поле с фокусом: светлая подложка за выбранными буквами.
pub(super) fn selection(dom: &[Node], st: &[Style], l: &L, fonts: &Fonts, env: &Env, out: &mut Decor) {
    for i in 0..dom.len() {
        let d = &dom[i];
        if !(d.tag == "input" || d.tag == "textarea") || !st[i].visible || d.attr("data-focus").is_none() || is_button_input(d) {
            continue;
        }
        let Some((a, f)) = caret_pair(d.attr("data-caret")) else { continue };
        let value = d.attr("value").unwrap_or("");
        let Some(r) = l.rects[i] else { continue };
        if a == f || value.is_empty() {
            continue;
        }
        let s = &st[i];
        let (lo, hi) = (byte_at(value, a.min(f)), byte_at(value, a.max(f)));
        let x0 = fonts.width(&value[..lo], s.font_size, false);
        let x1 = fonts.width(&value[..hi], s.font_size, false);
        let pl = if s.border[3] > 0.0 { s.border[3] } else { 0.0 } + 4.0;
        let lh = s.lh();
        let rect = Rect { x: r.x + pl + x0, y: r.y + ((r.h - lh) / 2.0).max(0.0), w: x1 - x0, h: lh };
        out.items.push((env.layer[i], i, flat(rect, [184, 215, 255, 255], 0.0, env, i)));
    }
}

/// Текст поля с кареткой `|`. Позиция из `data-caret` ("якорь фокус") — в единицах UTF-16, как в JS.
/// Пустое поле (показан placeholder) — каретка в начале.
fn caret_text(t: &str, caret: Option<&str>, has_value: bool) -> String {
    let pos = caret.and_then(|c| c.split(' ').nth(1)).and_then(|f| f.parse::<usize>().ok());
    let Some(pos) = pos.filter(|_| has_value) else {
        return if has_value { format!("{t}|") } else { format!("|{t}") };
    };
    let mut out = String::new();
    let (mut units, mut placed) = (0usize, false);
    for ch in t.chars() {
        if !placed && units >= pos {
            out.push('|');
            placed = true;
        }
        out.push(ch);
        units += ch.len_utf16();
    }
    if !placed {
        out.push('|');
    }
    out
}

/// Надпись закрытого списка: выбранный пункт слева от стрелки.
pub(super) fn selects(dom: &[Node], st: &[Style], l: &L, env: &Env, texts: &mut Vec<(i32, usize, Txt)>) {
    let n = dom.len();
    let (layer, alpha, clip, fixed) = (env.layer, env.alpha, env.clip, env.fixed);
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
                ls: 0.0,
                r: Rect { x: r.x + pl, y: r.y + ((r.h - lh) / 2.0).max(0.0), w: (r.w - pl - SELECT_ARROW).max(0.0), h: lh },
                t,
                fs: s.font_size,
                bold: false,
                italic: false,
                mono: false,
                fam: 0,
                c: s.color,
                a: alpha[i],
                clip: inter(clip[i], r),
                fixed: fixed[i],
            },
        ));
    }
}
