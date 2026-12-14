//! Текст внутри элементов формы: строка ввода (значение или подсказка) и выбранный пункт закрытого списка.

use super::decor::Env;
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
        let t = if d.attr("data-focus").is_some() { t + "|" } else { t };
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
                r: Rect { x: r.x + pl, y: r.y + ((r.h - lh) / 2.0).max(0.0), w: (r.w - pl * 2.0).max(0.0), h: lh },
                t,
                fs: s.font_size,
                bold: false,
                italic: false,
                mono: false,
                c,
                a: alpha[i],
                clip: inter(clip[i], r),
                fixed: fixed[i],
            },
        ));
    }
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
                r: Rect { x: r.x + pl, y: r.y + ((r.h - lh) / 2.0).max(0.0), w: (r.w - pl - SELECT_ARROW).max(0.0), h: lh },
                t,
                fs: s.font_size,
                bold: false,
                italic: false,
                mono: false,
                c: s.color,
                a: alpha[i],
                clip: inter(clip[i], r),
                fixed: fixed[i],
            },
        ));
    }
}
