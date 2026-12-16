//! Группы композитинга: элемент с прозрачностью, filter, clip-path или обрезкой скруглением рисуется на
//! отдельном холсте размером с коробку, затем целиком накладывается на холст родителя (как в браузере).
//! Альфа содержимого берётся из двух проходов: на чёрном и на белом фоне.

use super::cover::{blend, put};
use super::image::Images;
use super::raster::{Canvas, Glyphs};
use super::scene::{Group, Scene, NO_GROUP};
use crate::layout::{face_font, resolve_face, Extra};
use crate::style::effects::ClipShape;
use ab_glyph::FontVec;

/// Суммарный объём временных холстов групп и глубина вложенности; сверх них дети рисуются прямо в родителя.
const MAX_BYTES: usize = 64 << 20;
const MAX_DEPTH: usize = 6;

#[derive(Clone, Copy)]
enum Op {
    I(usize),
    T(usize),
}

struct Ctx<'a, 'b> {
    sc: &'a Scene,
    scroll: f32,
    fr: &'a FontVec,
    fb: &'a FontVec,
    ex: &'a Extra,
    imgs: &'a Images,
    cache: &'b mut Glyphs,
    nb: usize,
    ng: usize,
    /// байт во временных холстах сейчас
    used: usize,
    depth: usize,
    /// внутри прохода filter: вложенные filter-группы не удваиваем
    in_filter: bool,
}

/// Порядок отрисовки как в `paint_with`: по слоям, внутри слоя сначала коробки, потом текст.
fn merged_ops(sc: &Scene) -> Vec<Op> {
    let mut out = vec![];
    let (mut ii, mut ti) = (0, 0);
    while ii < sc.items.len() || ti < sc.texts.len() {
        let li = sc.items.get(ii).map_or(i32::MAX, |x| x.0);
        let lt = sc.texts.get(ti).map_or(i32::MAX, |x| x.0);
        let layer = li.min(lt);
        while ii < sc.items.len() && sc.items[ii].0 == layer {
            out.push(Op::I(ii));
            ii += 1;
        }
        while ti < sc.texts.len() && sc.texts[ti].0 == layer {
            out.push(Op::T(ti));
            ti += 1;
        }
    }
    out
}

fn group_of(sc: &Scene, op: Op) -> usize {
    match op {
        Op::I(k) => sc.igrp[k],
        Op::T(k) => sc.tgrp[k],
    }
}

/// Что рисовать в области: сам элемент или вложенную группу (на месте её первого элемента).
#[derive(Clone, Copy)]
enum Entry {
    Op(Op),
    Child(usize),
}

/// Списки для каждой группы (номер + 1) и корня (0): один проход по элементам, без перебора всех на каждую группу.
fn lists(sc: &Scene) -> Vec<Vec<Entry>> {
    let at = |g: usize| if g == NO_GROUP { 0 } else { g + 1 };
    let mut out = vec![vec![]; sc.groups.len() + 1];
    let mut seen = vec![false; sc.groups.len()];
    for op in merged_ops(sc) {
        let g = group_of(sc, op);
        let mut c = g;
        while c != NO_GROUP && !seen[c] {
            seen[c] = true;
            let p = sc.groups[c].parent;
            out[at(p)].push(Entry::Child(c));
            c = p;
        }
        out[at(g)].push(Entry::Op(op));
    }
    out
}

/// Нарисовать элементы области `scope` на `cv`; `org` — экранная позиция начала холста (css-пиксели).
fn run(cv: &mut Canvas, cx: &mut Ctx, ls: &[Vec<Entry>], scope: usize, org: (f32, f32)) {
    for &e in &ls[if scope == NO_GROUP { 0 } else { scope + 1 }] {
        match e {
            Entry::Child(c) => render_group(cv, cx, ls, c, org),
            Entry::Op(Op::I(k)) => draw_item_at(cv, cx, k, org),
            Entry::Op(Op::T(k)) => draw_text_at(cv, cx, k, org),
        }
    }
}

/// Только скругление (без прозрачности, filter и clip-path): содержимое рисуется прямо в родителя с обычной
/// прямоугольной обрезкой, а в четырёх углах подложка возвращается по маске. Холст на всю коробку не нужен,
/// и тень самой коробки не обрезается.
fn round_corners(cv: &mut Canvas, cx: &mut Ctx, ls: &[Vec<Entry>], grp: &Group, g: usize, rad: [f32; 4], org: (f32, f32)) {
    let sc = cv.sc;
    let dy = if grp.fixed { 0.0 } else { cx.scroll };
    let r = grp.r;
    let m = r.w.min(r.h) / 2.0;
    let px = |x: f32| (x - org.0) * sc;
    let py = |y: f32| (y - dy - org.1) * sc;
    // середина коробки делит углы, чтобы один пиксель не поправить дважды
    let (mx, my) = (px(r.x + r.w / 2.0).round() as i32, py(r.y + r.h / 2.0).round() as i32);
    let mut saved: Vec<(usize, i32, i32, u32)> = vec![];
    for (k, v) in rad.iter().enumerate() {
        let v = v.max(0.0).min(m);
        if v <= 0.0 {
            continue;
        }
        let right = k == 1 || k == 2;
        let bottom = k >= 2;
        let x = if right { r.x + r.w - v } else { r.x };
        let y = if bottom { r.y + r.h - v } else { r.y };
        let (mut x0, mut x1) = (px(x).floor() as i32, px(x + v).ceil() as i32);
        let (mut y0, mut y1) = (py(y).floor() as i32, py(y + v).ceil() as i32);
        if right {
            x0 = x0.max(mx);
        } else {
            x1 = x1.min(mx);
        }
        if bottom {
            y0 = y0.max(my);
        } else {
            y1 = y1.min(my);
        }
        for qy in y0.max(0)..y1.min(cv.h) {
            for qx in x0.max(0)..x1.min(cv.w) {
                let di = (qy * cv.w + qx) as usize;
                saved.push((di, qx, qy, cv.buf[di]));
            }
        }
    }
    run(cv, cx, ls, g, org);
    for (di, qx, qy, under) in saved {
        let m = coverage(grp, org.0, org.1, sc, qx as usize, qy as usize, dy);
        if m < 1.0 {
            cv.buf[di] = blend(cv.buf[di], under, 1.0 - m);
        }
    }
}

fn draw_item_at(cv: &mut Canvas, cx: &mut Ctx, k: usize, org: (f32, f32)) {
    let sc = cx.sc;
    let it = &sc.items[k].2;
    cx.nb += 1;
    let dy = if it.fixed { 0.0 } else { cx.scroll } + org.1;
    if let Some(m) = &it.m {
        cv.draw_transformed(it, &[m[0], m[1], m[2], m[3], m[4] - org.0, m[5] - dy]);
        return;
    }
    if org.0 == 0.0 {
        cv.draw_item(it, dy, cx.imgs);
        return;
    }
    let mut s = it.clone();
    s.r.x -= org.0;
    s.clip.x -= org.0;
    cv.draw_item(&s, dy, cx.imgs);
}

fn draw_text_at(cv: &mut Canvas, cx: &mut Ctx, k: usize, org: (f32, f32)) {
    let sc = cx.sc;
    let t = &sc.texts[k].2;
    let dy = if t.fixed { 0.0 } else { cx.scroll } + org.1;
    let mut s;
    let t = if org.0 == 0.0 {
        t
    } else {
        s = t.clone();
        s.r.x -= org.0;
        s.clip.x -= org.0;
        &s
    };
    let face = resolve_face(cx.ex, super::text::face_key(t));
    let main = face_font(cx.ex, cx.fr, cx.fb, face);
    cx.ng += cv.text_ex(t, dy, main, cx.ex.fallback.as_ref(), cx.ex.emoji.as_ref(), face, cx.cache);
}

/// Покрытие пикселя (px, py) холста группы маской clip-path/скругления, 0..1. (ox, oy) — экранная позиция холста.
fn coverage(g: &Group, ox: f32, oy: f32, sc: f32, px: usize, py: usize, dy: f32) -> f32 {
    let step = 1.0 / sc;
    let x = ox + px as f32 / sc;
    let y = oy + py as f32 / sc + dy;
    let probe = |fx: f32, fy: f32| inside(g, x + fx * step, y + fy * step);
    if g.clip.is_none() {
        let r = g.r;
        if x + step < r.x || x > r.x + r.w || y + step < r.y || y > r.y + r.h {
            return 0.0;
        }
        // пиксель целиком внутри коробки и вне квадратов углов
        if let Some(rad) = &g.round {
            let m = r.w.min(r.h) / 2.0;
            let [tl, tr, br, bl] = rad.map(|v| v.max(0.0).min(m));
            let (x1, y1, rx, ry) = (x + step, y + step, r.x + r.w, r.y + r.h);
            let corner = (x < r.x + tl && y < r.y + tl)
                || (x1 > rx - tr && y < r.y + tr)
                || (x1 > rx - br && y1 > ry - br)
                || (x < r.x + bl && y1 > ry - bl);
            if x >= r.x && y >= r.y && x1 <= rx && y1 <= ry && !corner {
                return 1.0;
            }
        }
    }
    // почти весь пиксель внутри: без 16 проб
    if probe(0.0, 0.0) && probe(1.0, 0.0) && probe(0.0, 1.0) && probe(1.0, 1.0) && probe(0.5, 0.5) {
        return 1.0;
    }
    let mut hit = 0;
    for sj in 0..4 {
        for si in 0..4 {
            if probe((si as f32 + 0.5) / 4.0, (sj as f32 + 0.5) / 4.0) {
                hit += 1;
            }
        }
    }
    hit as f32 / 16.0
}

/// Нарисовать группу `g` на холст `cv`.
/// Без filter: дети рисуются один раз поверх копии подложки, затем подложка смешивается с копией по
/// opacity × маска (то же, что композитинг группы). С blur/grayscale: два прохода (чёрный и белый фон).
fn render_group(cv: &mut Canvas, cx: &mut Ctx, ls: &[Vec<Entry>], g: usize, org: (f32, f32)) {
    let grp = cx.sc.groups[g].clone();
    if grp.opacity <= 0.0 {
        return;
    }
    let sc = cv.sc;
    let dy = if grp.fixed { 0.0 } else { cx.scroll };
    let fpass = (grp.filter.blur > 0.0 || grp.filter.gray > 0.0) && !cx.in_filter;
    let margin = if fpass && grp.filter.blur > 0.0 { 3.0 * grp.filter.blur } else { 0.0 };
    if let Some(rad) = grp.round {
        if grp.clip.is_none() && !fpass && grp.opacity >= 1.0 {
            round_corners(cv, cx, ls, &grp, g, rad, org);
            return;
        }
    }
    let e = grp.ext;
    let (mut x0, mut x1) = (e.x - margin, e.x + e.w + margin);
    let (mut y0, mut y1) = (e.y - margin, e.y + e.h + margin);
    if grp.round.is_some() {
        // содержимое скруглённого overflow обрезано рамкой: холст не шире неё
        let r = grp.r;
        x0 = x0.max(r.x - margin);
        x1 = x1.min(r.x + r.w + margin);
        y0 = y0.max(r.y - margin);
        y1 = y1.min(r.y + r.h + margin);
    }
    // границы холста в пикселях родительского холста, обрезанные по нему
    let gx0 = ((x0 - org.0) * sc).floor().max(0.0) as i32;
    let gy0 = ((y0 - dy - org.1) * sc).floor().max(0.0) as i32;
    let gx1 = (((x1 - org.0) * sc).ceil() as i32).min(cv.w);
    let gy1 = (((y1 - dy - org.1) * sc).ceil() as i32).min(cv.h);
    if gx1 <= gx0 || gy1 <= gy0 {
        return;
    }
    let (gw, gh) = ((gx1 - gx0) as usize, (gy1 - gy0) as usize);
    let child = (org.0 + gx0 as f32 / sc, org.1 + gy0 as f32 / sc);
    let need = gw * gh * if fpass { 24 } else { 4 };
    if cx.depth >= MAX_DEPTH || cx.used + need > MAX_BYTES {
        // лимит: дети рисуются прямо в родителя (без прозрачности группы)
        run(cv, cx, ls, g, org);
        return;
    }
    cx.used += need;
    cx.depth += 1;
    let masked = grp.clip.is_some() || grp.round.is_some();
    if fpass {
        render_filtered(cv, cx, ls, &grp, g, child, (gx0, gy0, gw, gh), dy, masked);
    } else {
        let w = cv.w as usize;
        let base = gy0 as usize * w + gx0 as usize;
        // подложка: копия пикселей родителя под холстом группы
        let mut buf = vec![0u32; gw * gh];
        for y in 0..gh {
            let src = base + y * w;
            buf[y * gw..(y + 1) * gw].copy_from_slice(&cv.buf[src..src + gw]);
        }
        {
            let mut c = Canvas { buf: &mut buf[..], w: gw as i32, h: gh as i32, sc };
            run(&mut c, cx, ls, g, child);
        }
        for py in 0..gh {
            for px in 0..gw {
                let m = if masked { coverage(&grp, child.0, child.1, sc, px, py, dy) } else { 1.0 };
                let a = grp.opacity * m;
                if a <= 0.0 {
                    continue;
                }
                let di = base + py * w + px;
                cv.buf[di] = blend(cv.buf[di], buf[py * gw + px], a);
            }
        }
    }
    cx.depth -= 1;
    cx.used -= need;
}

/// Группа с blur/grayscale: содержимое на чёрном и белом фоне, из них альфа и цвет, потом фильтры и наложение.
#[allow(clippy::too_many_arguments)]
fn render_filtered(
    cv: &mut Canvas,
    cx: &mut Ctx,
    ls: &[Vec<Entry>],
    grp: &Group,
    g: usize,
    child: (f32, f32),
    area: (i32, i32, usize, usize),
    dy: f32,
    masked: bool,
) {
    let (gx0, gy0, gw, gh) = area;
    let sc = cv.sc;
    let prev = cx.in_filter;
    cx.in_filter = true;
    let mut p0 = vec![0u32; gw * gh];
    let mut p1 = vec![0xffffffu32; gw * gh];
    {
        let mut c = Canvas { buf: &mut p0[..], w: gw as i32, h: gh as i32, sc };
        run(&mut c, cx, ls, g, child);
    }
    {
        let mut c = Canvas { buf: &mut p1[..], w: gw as i32, h: gh as i32, sc };
        run(&mut c, cx, ls, g, child);
    }
    cx.in_filter = prev;
    // цвет и альфа: на чёрном p0 = a·C, на белом p1 = a·C + (1 − a)·255
    let n = gw * gh;
    let mut col = vec![[0f32; 4]; n];
    for k in 0..n {
        let (a, b) = (p0[k], p1[k]);
        let sum = |v: u32| (((v >> 16) & 255) + ((v >> 8) & 255) + (v & 255)) as i32;
        let alpha = (1.0 - (sum(b) - sum(a)) as f32 / 765.0).clamp(0.0, 1.0);
        if alpha <= 0.0 {
            continue;
        }
        let ch = |v: u32, sh: u32| (((v >> sh) & 255) as f32 / alpha).min(255.0);
        col[k] = [ch(a, 16), ch(a, 8), ch(a, 0), alpha];
    }
    drop(p0);
    drop(p1);
    if grp.filter.gray > 0.0 {
        for c in col.iter_mut() {
            let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            for v in c.iter_mut().take(3) {
                *v += (l - *v) * grp.filter.gray;
            }
        }
    }
    if grp.filter.blur > 0.0 {
        blur(&mut col, gw, gh, grp.filter.blur * sc);
    }
    for py in 0..gh {
        for px in 0..gw {
            let c = col[py * gw + px];
            if c[3] <= 0.0 {
                continue;
            }
            let m = if masked { coverage(grp, child.0, child.1, sc, px, py, dy) } else { 1.0 };
            let a = (c[3] * m * grp.opacity).min(1.0);
            if a <= 0.0 {
                continue;
            }
            let rgb = ((c[0].round() as u32) << 16) | ((c[1].round() as u32) << 8) | c[2].round() as u32;
            let di = ((gy0 + py as i32) * cv.w + gx0 + px as i32) as usize;
            put(&mut cv.buf[di], rgb, a);
        }
    }
}

/// Точка (координаты сцены) внутри маски группы: clip-path и скругление по рамке.
fn inside(g: &Group, x: f32, y: f32) -> bool {
    let r = g.r;
    if let Some(sh) = &g.clip {
        if !in_shape(sh, x - r.x, y - r.y, r.w, r.h) {
            return false;
        }
    }
    if let Some(rad) = &g.round {
        if !in_round(x - r.x, y - r.y, r.w, r.h, rad) {
            return false;
        }
    }
    true
}

/// Внутри скругления прямоугольника w×h; радиусы: левый-верхний, правый-верхний, правый-нижний, левый-нижний.
fn in_round(x: f32, y: f32, w: f32, h: f32, rad: &[f32; 4]) -> bool {
    if x < 0.0 || y < 0.0 || x > w || y > h {
        return false;
    }
    let m = w.min(h) / 2.0;
    let k = |v: f32| v.max(0.0).min(m);
    let (tl, tr, br, bl) = (k(rad[0]), k(rad[1]), k(rad[2]), k(rad[3]));
    let circle = |rr: f32, cx: f32, cy: f32| (x - cx) * (x - cx) + (y - cy) * (y - cy) <= rr * rr;
    if x < tl && y < tl {
        return circle(tl, tl, tl);
    }
    if x > w - tr && y < tr {
        return circle(tr, w - tr, tr);
    }
    if x > w - br && y > h - br {
        return circle(br, w - br, h - br);
    }
    if x < bl && y > h - bl {
        return circle(bl, bl, h - bl);
    }
    true
}

/// Внутри фигуры clip-path; (x, y) — относительно границы коробки w×h.
fn in_shape(sh: &ClipShape, x: f32, y: f32, w: f32, h: f32) -> bool {
    match sh {
        ClipShape::Inset { t, r, b, l, rad } => {
            let (x0, y0, x1, y1) = (l.at(w), t.at(h), w - r.at(w), h - b.at(h));
            if x < x0 || x > x1 || y < y0 || y > y1 {
                return false;
            }
            let rr = rad.at(w.min(h));
            in_round(x - x0, y - y0, x1 - x0, y1 - y0, &[rr; 4])
        }
        ClipShape::Circle { r, cx, cy } => {
            let (ox, oy) = (cx.at(w), cy.at(h));
            let rv = match r {
                Some(v) => v.at(((w * w + h * h) / 2.0).sqrt()),
                None => ox.min(w - ox).min(oy).min(h - oy),
            };
            let (dx, dy) = (x - ox, y - oy);
            dx * dx + dy * dy <= rv * rv
        }
        ClipShape::Ellipse { rx, ry, cx, cy } => {
            let (ox, oy) = (cx.at(w), cy.at(h));
            let rxv = match rx {
                Some(v) => v.at(w),
                None => ox.min(w - ox),
            };
            let ryv = match ry {
                Some(v) => v.at(h),
                None => oy.min(h - oy),
            };
            if rxv <= 0.0 || ryv <= 0.0 {
                return false;
            }
            let (dx, dy) = ((x - ox) / rxv, (y - oy) / ryv);
            dx * dx + dy * dy <= 1.0
        }
        ClipShape::Polygon(p) => {
            let n = p.len();
            if n < 3 {
                return false;
            }
            let at = |k: usize| (p[k].0.at(w), p[k].1.at(h));
            let mut ins = false;
            let mut j = n - 1;
            for i in 0..n {
                let (xi, yi) = at(i);
                let (xj, yj) = at(j);
                if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                    ins = !ins;
                }
                j = i;
            }
            ins
        }
    }
}

/// Размытие по premultiplied-цвету, два разделимых прохода (сигма в пикселях холста). От 2 пикселей — три
/// усреднения «коробкой» подряд, как разрешает спецификация feGaussianBlur: время не зависит от радиуса.
/// Меньше — ядро Гаусса напрямую.
fn blur(col: &mut [[f32; 4]], w: usize, h: usize, sigma: f32) {
    if sigma < 0.3 {
        return;
    }
    let mut a: Vec<[f32; 4]> = col.iter().map(|c| [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]).collect();
    let mut b = vec![[0f32; 4]; w * h];
    if sigma < 2.0 {
        let r = (sigma * 3.0).ceil() as usize;
        let mut k: Vec<f32> = (0..=2 * r)
            .map(|i| {
                let x = i as f32 - r as f32;
                (-x * x / (2.0 * sigma * sigma)).exp()
            })
            .collect();
        let sum: f32 = k.iter().sum();
        k.iter_mut().for_each(|v| *v /= sum);
        conv(&a, &mut b, w, h, &k, true);
        conv(&b, &mut a, w, h, &k, false);
    } else {
        // ширина «коробки» по спецификации; при чётной — два прохода со сдвигом в полпикселя и третий шире на 1
        let d = (sigma * 3.0 * (2.0 * std::f32::consts::PI).sqrt() / 4.0 + 0.5).floor() as usize;
        let m = d / 2;
        let passes = if d % 2 == 1 { [(m, m); 3] } else { [(m, m - 1), (m - 1, m), (m, m)] };
        for horiz in [true, false] {
            for (l, r) in passes {
                box_pass(&a, &mut b, w, h, l, r, horiz);
                std::mem::swap(&mut a, &mut b);
            }
        }
    }
    for (c, p) in col.iter_mut().zip(a) {
        if p[3] > 1.0 / 512.0 {
            c[0] = (p[0] / p[3]).clamp(0.0, 255.0);
            c[1] = (p[1] / p[3]).clamp(0.0, 255.0);
            c[2] = (p[2] / p[3]).clamp(0.0, 255.0);
            c[3] = p[3].min(1.0);
        } else {
            *c = [0.0; 4];
        }
    }
}

/// Среднее по окну [i − l, i + r] вдоль строк (`horiz`) или столбцов скользящей суммой; за краем — прозрачность.
#[allow(clippy::too_many_arguments)]
fn box_pass(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, h: usize, l: usize, r: usize, horiz: bool) {
    let (lines, n, step, line_step) = if horiz { (h, w, 1, w) } else { (w, h, w, 1) };
    if n == 0 {
        return;
    }
    let k = 1.0 / (l + r + 1) as f32;
    for line in 0..lines {
        let base = line * line_step;
        let mut s = [0f32; 4];
        for i in 0..=r.min(n - 1) {
            for c in 0..4 {
                s[c] += src[base + i * step][c];
            }
        }
        for i in 0..n {
            dst[base + i * step] = s.map(|v| v * k);
            if i + r + 1 < n {
                for c in 0..4 {
                    s[c] += src[base + (i + r + 1) * step][c];
                }
            }
            if i >= l {
                for c in 0..4 {
                    s[c] -= src[base + (i - l) * step][c];
                }
            }
        }
    }
}

/// Свёртка с ядром `k` (нечётной длины) вдоль строк (`horiz`) или столбцов; за краем — прозрачность.
fn conv(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, h: usize, k: &[f32], horiz: bool) {
    let r = (k.len() / 2) as isize;
    for y in 0..h {
        for x in 0..w {
            let mut s = [0f32; 4];
            for (j, kv) in k.iter().enumerate() {
                let d = j as isize - r;
                let (xx, yy) = if horiz { (x as isize + d, y as isize) } else { (x as isize, y as isize + d) };
                if xx < 0 || yy < 0 || xx >= w as isize || yy >= h as isize {
                    continue;
                }
                let p = src[yy as usize * w + xx as usize];
                for c in 0..4 {
                    s[c] += p[c] * kv;
                }
            }
            dst[y * w + x] = s;
        }
    }
}

/// Нарисовать сцену: корневой холст, группы выкладываются в порядке слоёв.
pub fn paint_grouped(
    cv: &mut Canvas,
    sc: &Scene,
    scroll: f32,
    fr: &FontVec,
    fb: &FontVec,
    ex: &Extra,
    cache: &mut Glyphs,
    imgs: &Images,
) -> (usize, usize) {
    let ls = lists(sc);
    let mut cx = Ctx { sc, scroll, fr, fb, ex, imgs, cache, nb: 0, ng: 0, used: 0, depth: 0, in_filter: false };
    run(cv, &mut cx, &ls, NO_GROUP, (0.0, 0.0));
    (cx.nb, cx.ng)
}
