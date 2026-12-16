//! Украшения текста: линии `text-decoration` и маркеры списков. Рисуются обычными коробками и текстом.

use super::scene::{Item, Txt};
use crate::html::Node;
use crate::layout::{Fonts, Rect, L};
use crate::style::*;

/// Слои, прозрачность, обрезка и фиксация каждого узла (то, что `build_with` уже посчитал).
pub(super) struct Env<'a> {
    pub layer: &'a [i32],
    pub alpha: &'a [f32],
    pub clip: &'a [Rect],
    pub fixed: &'a [bool],
}

/// Что добавить в сцену: коробки (слой, узел, коробка) и тексты (слой, ключ порядка, текст).
#[derive(Default)]
pub(super) struct Decor {
    pub items: Vec<(i32, usize, Item)>,
    pub texts: Vec<(i32, usize, Txt)>,
}

pub(super) fn flat(r: Rect, bg: [u8; 4], b: f32, env: &Env, node: usize) -> Item {
    Item {
        outline: None,
        r,
        bg: if b > 0.0 { [0; 4] } else { bg },
        bc: if b > 0.0 { bg } else { [0; 4] },
        bcs: [if b > 0.0 { bg } else { [0; 4] }; 4],
        b: [b; 4],
        rad: [0.0; 4],
        a: env.alpha[node],
        clip: env.clip[node],
        fixed: env.fixed[node],
        ph: false,
        src: None,
        svg: None,
        shadows: vec![],
        grad: None,
        mark: None,
        m: None,
        place: None,
    }
}

/// Подчёркивание, надчёркивание и зачёркивание: одна линия на отрезок текста одного узла в одной строке.
pub(super) fn lines(dom: &[Node], st: &[Style], l: &L, env: &Env, out: &mut Decor) {
    let mut k = 0;
    while k < l.texts.len() {
        let t = &l.texts[k];
        let s = &st[t.node];
        let mut end = k;
        let mut right = t.x + t.w;
        while end + 1 < l.texts.len() && l.texts[end + 1].node == t.node && l.texts[end + 1].y == t.y {
            end += 1;
            right = l.texts[end].x + l.texts[end].w;
        }
        let at = k;
        k = end + 1;
        if s.deco == 0 || !s.visible || s.color[3] == 0 {
            continue;
        }
        let p = dom[t.node].parent;
        let fs = s.font_size;
        // толщина и положение линий — как в Chrome (замерено на Arial 10–48px)
        let thick = (fs / 10.0).floor().max(1.0);
        let base = s.baseline_for_paint(t.y, t.h);
        let asc = s.ascent_descent().0;
        let text_top = base - asc;
        let mut put = |top: f32| {
            let r = Rect { x: l.texts[at].x, y: top, w: right - l.texts[at].x, h: thick };
            out.items.push((env.layer[p], t.node, flat(r, s.color, 0.0, env, p)));
        };
        if s.deco & 1 != 0 {
            put(base + (fs / 20.0).ceil().max(1.0));
        }
        if s.deco & 2 != 0 {
            put(text_top - thick);
        }
        if s.deco & 4 != 0 {
            put(text_top + (2.0 * asc / 3.0 - fs / 20.0).round());
        }
    }
}

/// Число прописью маркера: `1.`, `a.`, `IV.`.
fn label(kind: u8, n: i64) -> String {
    let alpha = |upper: bool| {
        let mut v = n.max(1) - 1;
        let mut s = vec![];
        loop {
            s.push((if upper { b'A' } else { b'a' } + (v % 26) as u8) as char);
            v = v / 26 - 1;
            if v < 0 {
                break;
            }
        }
        s.iter().rev().collect::<String>()
    };
    let roman = |upper: bool| {
        let mut v = n.clamp(1, 3999);
        let mut s = String::new();
        for (x, r) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
            while v >= x {
                s.push_str(r);
                v -= x;
            }
        }
        if upper { s.to_uppercase() } else { s }
    };
    let body = match kind {
        LIST_LOWER_ALPHA => alpha(false),
        LIST_UPPER_ALPHA => alpha(true),
        LIST_LOWER_ROMAN => roman(false),
        LIST_UPPER_ROMAN => roman(true),
        _ => n.to_string(),
    };
    format!("{body}. ")
}

/// Номер пункта: `start` списка плюс число пунктов перед ним (`value` пункта сбрасывает счёт).
fn ordinal(dom: &[Node], li: usize) -> i64 {
    let par = dom[li].parent;
    let start = dom[par].attr("start").and_then(|v| v.trim().parse::<i64>().ok());
    let mut n = start.unwrap_or(1);
    for &k in &dom[par].kids {
        if dom[k].tag != "li" {
            continue;
        }
        if let Some(v) = dom[k].attr("value").and_then(|v| v.trim().parse::<i64>().ok()) {
            n = v;
        }
        if k == li {
            return n;
        }
        n += 1;
    }
    n
}

/// Маркеры пунктов `li` (вынесены наружу, слева от коробки): кружок, квадрат или номер.
pub(super) fn markers(dom: &[Node], st: &[Style], l: &L, fonts: &Fonts, env: &Env, base_key: usize, out: &mut Decor) {
    // первая строка каждого пункта: самый ранний текст, у которого ближайший пункт-предок — этот пункт
    let mut first: std::collections::HashMap<usize, (f32, f32, usize)> = std::collections::HashMap::new();
    for t in &l.texts {
        let mut a = dom[t.node].parent;
        loop {
            if dom[a].tag == "li" {
                first.entry(a).or_insert((t.y, t.h, t.node));
                break;
            }
            if dom[a].parent == a {
                break;
            }
            a = dom[a].parent;
        }
    }
    for (i, d) in dom.iter().enumerate() {
        let s = &st[i];
        if d.tag != "li" || s.list == LIST_NONE || !s.visible || s.color[3] == 0 {
            continue;
        }
        let Some(r) = l.rects[i] else { continue };
        let fs = s.font_size;
        // строка пункта: первый текст, а в пустом пункте — где он стоял бы
        let (ly, lhh, base) = match first.get(&i) {
            Some(&(y, h, node)) => (y, h, st[node].baseline_for_paint(y, h)),
            None => (r.y + s.border[0], s.lh(), (r.y + s.border[0] + s.above_below().0).round()),
        };
        match s.list {
            LIST_DISC | LIST_CIRCLE | LIST_SQUARE => {
                // размеры и место пули — как в Chrome: всё считается от ascent шрифта
                let asc = s.ascent_descent().0;
                let off = (asc * 2.0 / 3.0).floor();
                let bw = ((off + 1.0) / 2.0).floor();
                let top = base - asc + (3.0 * (asc - off) / 2.0).floor();
                let rect = Rect { x: r.x - 7.0 - off, y: top, w: bw, h: bw };
                let mut it = flat(rect, s.color, if s.list == LIST_CIRCLE { 1.0 } else { 0.0 }, env, i);
                if s.list != LIST_SQUARE {
                    it.rad = [bw / 2.0; 4];
                }
                out.items.push((env.layer[i], i, it));
            }
            kind => {
                let t = label(kind, ordinal(dom, i));
                let w = fonts.width_face(&t, fs, s.face());
                out.texts.push((
                    env.layer[i],
                    base_key + i,
                    Txt {
                        ls: 0.0,
                        r: Rect { x: r.x - w, y: ly, w, h: lhh },
                        t,
                        fs,
                        bold: s.bold,
                        italic: s.italic,
                        mono: s.mono,
                        fam: s.fam,
                        c: s.color,
                        a: env.alpha[i] * s.color[3] as f32 / 255.0,
                        clip: env.clip[i],
                        fixed: env.fixed[i],
                    },
                ));
            }
        }
    }
}
