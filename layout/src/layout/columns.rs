//! Колонки CSS (`column-count`, `column-width`, `column-gap`): блоки-дети делятся по колонкам поровну по высоте.
//!
//! Упрощения: ребёнка не режем, он целиком в одной колонке (как при `break-inside: avoid`);
//! строчное содержимое прямо в контейнере раскладывается в одну колонку.

use super::*;

/// Ребёнок, уже разложенный по ширине колонки (в нулевой колонке), и то, что от него нужно для сдвига.
struct Unit {
    rs: usize,
    re: usize,
    ts: usize,
    te: usize,
    h: f32,
    mt: f32,
    mb: f32,
}

impl<'a> L<'a> {
    /// Контейнер колонок: задано `column-count` или `column-width`.
    pub(super) fn multicol_on(&self, k: usize) -> bool {
        let s = &self.st[k];
        s.display == Disp::Block && (s.col_count > 0 || s.col_width > 0.0) && !self.is_text(k)
    }

    /// Сколько колонок и какой они ширины при ширине содержимого `cw`.
    fn col_geometry(&self, k: usize, cw: f32) -> (u32, f32) {
        let s = &self.st[k];
        let gap = s.mc_gap;
        let mut cnt = if s.col_count > 0 { s.col_count } else { u32::MAX };
        if s.col_width > 0.0 {
            cnt = cnt.min((((cw + gap) / (s.col_width + gap)).floor() as u32).max(1));
        }
        let cnt = cnt.clamp(1, 64);
        (cnt, ((cw - gap * (cnt - 1) as f32) / cnt as f32).max(0.0))
    }

    pub(super) fn multicol(&mut self, n: usize, cx: f32, cy: f32, cw: f32, ch: Option<f32>) -> f32 {
        let st = self.st;
        let gap = st[n].mc_gap;
        let (cnt, colw) = self.col_geometry(n, cw);
        let kids: Vec<usize> = self.kids(n).into_iter().filter(|&k| !self.blank(k)).collect();
        let simple = kids.iter().all(|&k| !self.is_text(k) && !self.inline_level(k) && !st[k].out_of_flow());
        if cnt == 1 || !simple {
            return self.flow(n, cx, cy, cw, ch);
        }
        // каждый ребёнок раскладывается по ширине колонки в нулевой колонке, дальше сдвигается на своё место
        let mut us: Vec<Unit> = vec![];
        for &k in &kids {
            if st[k].display == Disp::None {
                continue;
            }
            let (rs, ts) = (self.placed.len(), self.texts.len());
            let (w, ml) = self.block_w(k, colw);
            self.esc.clear();
            let h = self.layout(k, cx + ml, cy, w, None, colw, ch);
            let (mt, mb) = (self.margin_top(k, colw), self.margin_bottom(k, colw));
            us.push(Unit { rs, re: self.placed.len(), ts, te: self.texts.len(), h, mt, mb });
        }
        if us.is_empty() {
            return 0.0;
        }
        // высота первого элемента колонки; верхнее поле сохраняется только у самого первого (на разрыве оно обрезается)
        let add = |us: &[Unit], i: usize, first: bool| -> f32 {
            if first {
                us[i].h + if i == 0 { us[i].mt } else { 0.0 }
            } else {
                col(us[i - 1].mb, us[i].mt) + us[i].h
            }
        };
        // жадная раскладка при высоте колонки hh: границы колонок (индексы первых элементов)
        let pack = |hh: f32| -> Vec<usize> {
            let mut starts = vec![0usize];
            let mut cur = add(&us, 0, true);
            for i in 1..us.len() {
                let a = add(&us, i, false);
                if cur + a > hh + 0.001 {
                    starts.push(i);
                    cur = add(&us, i, true);
                } else {
                    cur += a;
                }
            }
            starts
        };
        // высота колонки, как у Chrome: сначала поровну от всей высоты в одну колонку (вместе с нижним полем последнего),
        // если так не помещается — наименьшая высота, при которой всё влезает в cnt колонок
        let single: f32 = (0..us.len()).map(|i| add(&us, i, i == 0)).sum::<f32>() + us[us.len() - 1].mb;
        let tallest = (0..us.len()).map(|i| add(&us, i, true)).fold(0.0f32, f32::max);
        let mut lo = (single / cnt as f32).max(tallest);
        let mut hi = single.max(lo);
        if pack(lo).len() as u32 <= cnt {
            hi = lo;
        } else {
            for _ in 0..48 {
                let mid = (lo + hi) / 2.0;
                if pack(mid).len() as u32 <= cnt {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
        }
        let starts = pack(hi);
        for (c, &s0) in starts.iter().enumerate() {
            let e0 = starts.get(c + 1).copied().unwrap_or(us.len());
            let dx = c as f32 * (colw + gap);
            let mut y = 0.0f32;
            for i in s0..e0 {
                y += add(&us, i, i == s0) - us[i].h;
                let u = &us[i];
                self.shift_range(u.rs, u.re, u.ts, u.te, dx, y);
                y += u.h;
            }
        }
        self.esc = vec![];
        hi
    }
}
