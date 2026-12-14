//! CSS grid: колонки и ряды по шаблону, авторазмещение элементов, размеры дорожек по содержимому.
//!
//! Порядок упрощённый: сначала элементы получают ячейки (`place`), затем размеры колонок
//! (`size_tracks` по ширине), затем размеры рядов (по высоте элементов при уже известной ширине),
//! затем каждый элемент раскладывается в свою область. Не умеем: именованные линии и области,
//! `grid-auto-flow: column/dense`, `justify-items`, выравнивание дорожек кроме start/center/end.

use super::*;
use crate::style::{Place, Sz, Track, TrackItem};

/// Элемент сетки с ячейкой: ряд, колонка и сколько дорожек занимает.
#[derive(Clone, Copy)]
struct Cell {
    k: usize,
    r: usize,
    c: usize,
    rs: usize,
    cs: usize,
}

/// Вклад элемента в дорожки, которые он занимает: (первая дорожка, сколько их, min-content, max-content).
type Contribution = (usize, usize, f32, f32);

/// Раскрывает `repeat(auto-fill|auto-fit, …)` в обычные дорожки для ширины `avail`.
/// Возвращает дорожки и границы повтора `auto-fit` (его пустые экземпляры потом схлопываются).
fn expand_tracks(items: &[TrackItem], avail: Option<f32>, gap: f32) -> (Vec<Track>, Option<(usize, usize)>) {
    let a = avail.unwrap_or(0.0);
    // размер, известный заранее: для minmax(80px, 1fr) это 80
    let fixed = |t: &Track| -> f32 {
        let one = |z: Sz| match z {
            Sz::Px(x) => Some(x),
            Sz::Pct(p) => Some(a * p / 100.0),
            _ => None,
        };
        match (one(t.min), one(t.max)) {
            (Some(x), Some(y)) => x.max(y),
            (Some(x), None) | (None, Some(x)) => x,
            _ => 0.0,
        }
    };
    let others: Vec<&Track> =
        items.iter().filter_map(|i| if let TrackItem::One(t) = i { Some(t) } else { None }).collect();
    let other_sum: f32 = others.iter().map(|t| fixed(t)).sum();
    let mut out = vec![];
    let mut fit_range = None;
    for it in items {
        match it {
            TrackItem::One(t) => out.push(*t),
            TrackItem::Auto { fit, tracks } => {
                let list_sum: f32 = tracks.iter().map(|t| fixed(t)).sum();
                let unit = list_sum + gap * tracks.len() as f32;
                let n = match avail {
                    // сколько повторов умещается: other + k·list + gap·(число дорожек − 1) ≤ avail
                    Some(av) if unit > 0.0 => {
                        let free = av + gap - other_sum - gap * others.len() as f32;
                        (free / unit).floor().max(1.0) as usize
                    }
                    _ => 1,
                };
                let start = out.len();
                for _ in 0..n.min(1000) {
                    out.extend(tracks.iter().copied());
                }
                if *fit {
                    fit_range = Some((start, out.len()));
                }
            }
        }
    }
    (out, fit_range)
}

/// Размеры дорожек по одной оси.
/// `avail` — сколько места есть (`None`: высота не задана, ряды берут то, что просит содержимое).
fn size_tracks(tracks: &[Track], contrib: &[Contribution], avail: Option<f32>, gap: f32) -> Vec<f32> {
    let n = tracks.len();
    let base_of = |z: Sz| match z {
        Sz::Px(x) => x,
        Sz::Pct(p) => avail.map_or(0.0, |a| a * p / 100.0),
        _ => 0.0,
    };
    let mut base: Vec<f32> = tracks.iter().map(|t| base_of(t.min)).collect();
    // предел роста: у дорожек по содержимому набирается из элементов, у остальных задан сразу
    let mut limit: Vec<f32> = tracks
        .iter()
        .map(|t| match t.max {
            Sz::Px(_) | Sz::Pct(_) => base_of(t.max),
            _ => 0.0,
        })
        .collect();
    let flex: Vec<f32> = tracks.iter().map(|t| if let Sz::Fr(f) = t.max { f.max(0.0) } else { 0.0 }).collect();
    let by_content = |z: Sz| matches!(z, Sz::Auto | Sz::MinContent | Sz::MaxContent);
    // элементы в одну дорожку
    for &(s, _, mn, mx) in contrib.iter().filter(|c| c.1 == 1 && c.0 < n) {
        let t = &tracks[s];
        match t.min {
            Sz::Auto | Sz::MinContent => base[s] = base[s].max(mn),
            Sz::MaxContent => base[s] = base[s].max(mx),
            _ => {}
        }
        match t.max {
            Sz::Auto | Sz::MaxContent => limit[s] = limit[s].max(mx),
            Sz::MinContent => limit[s] = limit[s].max(mn),
            _ => {}
        }
    }
    // элементы на несколько дорожек: недостающее делим поровну между дорожками по содержимому
    for &(s, span, mn, mx) in contrib.iter().filter(|c| c.1 > 1 && c.0 < n) {
        let range = s..(s + span).min(n);
        let growable: Vec<usize> = range.clone().filter(|&i| by_content(tracks[i].min) || flex[i] > 0.0).collect();
        if growable.is_empty() {
            continue;
        }
        let gaps = gap * (range.len().max(1) - 1) as f32;
        let have: f32 = range.clone().map(|i| base[i]).sum::<f32>() + gaps;
        if mn > have {
            let add = (mn - have) / growable.len() as f32;
            for &i in &growable {
                base[i] += add;
            }
        }
        let have: f32 = range.clone().map(|i| limit[i].max(base[i])).sum::<f32>() + gaps;
        if mx > have {
            let targets: Vec<usize> = growable.iter().copied().filter(|&i| by_content(tracks[i].max)).collect();
            for &i in &targets {
                limit[i] = limit[i].max(base[i]) + (mx - have) / targets.len() as f32;
            }
        }
    }
    for i in 0..n {
        limit[i] = limit[i].max(base[i]);
    }
    let gaps = gap * (n.max(1) - 1) as f32;
    let flex_sum: f32 = flex.iter().sum();
    let mut size = base.clone();
    match avail {
        Some(a) => {
            // «раздать»: свободное место поровну дорожкам, у которых есть куда расти
            let mut free = a - size.iter().sum::<f32>() - gaps;
            for _ in 0..n + 1 {
                let grow: Vec<usize> = (0..n).filter(|&i| flex[i] == 0.0 && size[i] < limit[i] - 0.001).collect();
                if free <= 0.001 || grow.is_empty() {
                    break;
                }
                let share = free / grow.len() as f32;
                for i in grow {
                    let d = share.min(limit[i] - size[i]);
                    size[i] += d;
                    free -= d;
                }
            }
            if flex_sum > 0.0 {
                // гибкие дорожки делят остаток пропорционально долям; те, кому тесно, становятся фиксированными
                let mut fixed: Vec<bool> = flex.iter().map(|&f| f == 0.0).collect();
                let mut fr = 0.0;
                for _ in 0..n + 1 {
                    let used: f32 = (0..n).filter(|&i| fixed[i]).map(|i| size[i]).sum::<f32>() + gaps;
                    let sum: f32 = (0..n).filter(|&i| !fixed[i]).map(|i| flex[i]).sum();
                    if sum <= 0.0 {
                        break;
                    }
                    fr = ((a - used) / sum.max(1.0)).max(0.0);
                    let mut changed = false;
                    for i in 0..n {
                        if !fixed[i] && base[i] > fr * flex[i] {
                            fixed[i] = true;
                            size[i] = base[i];
                            changed = true;
                        }
                    }
                    if !changed {
                        break;
                    }
                }
                for i in 0..n {
                    if !fixed[i] {
                        size[i] = fr * flex[i];
                    }
                }
            } else {
                // нет гибких дорожек: auto-дорожки растягиваются на весь остаток
                let free = a - size.iter().sum::<f32>() - gaps;
                let autos: Vec<usize> = (0..n).filter(|&i| tracks[i].max == Sz::Auto).collect();
                if free > 0.001 && !autos.is_empty() {
                    for &i in &autos {
                        size[i] += free / autos.len() as f32;
                    }
                }
            }
        }
        None => {
            // места не задано: дорожки по содержимому берут предел, гибкие — по самому «большому» элементу
            for i in 0..n {
                if flex[i] == 0.0 {
                    size[i] = limit[i];
                }
            }
            if flex_sum > 0.0 {
                let fr = (0..n).filter(|&i| flex[i] > 0.0).map(|i| base[i] / flex[i]).fold(0.0, f32::max);
                for i in 0..n {
                    if flex[i] > 0.0 {
                        size[i] = base[i].max(fr * flex[i]);
                    }
                }
            }
        }
    }
    size
}

/// Расставляет элементы по ячейкам: сначала с заданным положением, остальные — по порядку, по строкам.
/// Возвращает ячейки и число колонок/рядов, которые понадобились.
fn place(items: &[(usize, Place, Place)], ncols: usize, nrows: usize) -> (Vec<Cell>, usize, usize) {
    let mut cols = ncols.max(1);
    let mut grid: Vec<Vec<bool>> = vec![vec![false; cols]; nrows.max(1)];
    let mut cells: Vec<Option<Cell>> = vec![None; items.len()];
    let free = |g: &Vec<Vec<bool>>, r: usize, c: usize, rs: usize, cs: usize| -> bool {
        (r..r + rs).all(|y| (c..c + cs).all(|x| g.get(y).map_or(true, |row| !row.get(x).copied().unwrap_or(false))))
    };
    let mark = |g: &mut Vec<Vec<bool>>, cols: &mut usize, r: usize, c: usize, rs: usize, cs: usize| {
        *cols = (*cols).max(c + cs);
        for row in g.iter_mut() {
            row.resize(*cols, false);
        }
        while g.len() < r + rs {
            g.push(vec![false; *cols]);
        }
        for row in g.iter_mut().skip(r).take(rs) {
            for cell in row.iter_mut().skip(c).take(cs) {
                *cell = true;
            }
        }
    };
    // 1) оба положения заданы
    for (i, &(k, col, row)) in items.iter().enumerate() {
        if col.start > 0 && row.start > 0 {
            let (c, r, cs, rs) = (col.start as usize - 1, row.start as usize - 1, col.span as usize, row.span as usize);
            mark(&mut grid, &mut cols, r, c, rs, cs);
            cells[i] = Some(Cell { k, r, c, rs, cs });
        }
    }
    // 2) остальные по порядку: курсор идёт вперёд и не возвращается (sparse)
    let (mut cr, mut cc) = (0usize, 0usize);
    for (i, &(k, col, row)) in items.iter().enumerate() {
        if cells[i].is_some() {
            continue;
        }
        let (cs, rs) = (col.span as usize, row.span as usize);
        let (r, c) = if row.start > 0 {
            // ряд задан, колонку ищем
            let r = row.start as usize - 1;
            let mut c = 0;
            while !free(&grid, r, c, rs, cs) {
                c += 1;
            }
            (r, c)
        } else if col.start > 0 {
            // колонка задана, ряд ищем вниз от курсора
            let c = col.start as usize - 1;
            let mut r = if c < cc { cr + 1 } else { cr };
            while !free(&grid, r, c, rs, cs) {
                r += 1;
            }
            (r, c)
        } else {
            let (mut r, mut c) = (cr, cc);
            loop {
                if c + cs > cols && c > 0 {
                    r += 1;
                    c = 0;
                    continue;
                }
                if free(&grid, r, c, rs, cs) {
                    break;
                }
                c += 1;
            }
            (r, c)
        };
        mark(&mut grid, &mut cols, r, c, rs, cs);
        cr = r;
        cc = c + cs;
        cells[i] = Some(Cell { k, r, c, rs, cs });
    }
    (cells.into_iter().flatten().collect(), cols, grid.len())
}

impl<'a> L<'a> {
    pub(super) fn grid(&mut self, n: usize, cx: f32, cy: f32, cw: f32, ch: Option<f32>) -> f32 {
        let st = self.st;
        let s = &st[n];
        let def = s.grid.clone().unwrap_or_default();
        let (gap_c, gap_r) = (s.gap_col.or0(cw), s.gap_row.resolve(ch).unwrap_or(0.0));
        let mut items: Vec<(usize, Place, Place)> = vec![];
        for k in self.kids(n) {
            if self.is_text(k) {
                continue; // текст прямо в сетке (анонимные элементы) пока не раскладываем
            }
            if st[k].out_of_flow() {
                self.push_abs(k, cx, cy);
                continue;
            }
            items.push((k, st[k].grid_col, st[k].grid_row));
        }
        items.sort_by_key(|&(k, ..)| st[k].order);
        // дорожки и ячейки
        let (mut cols, fit_cols) = expand_tracks(&def.cols, Some(cw), gap_c);
        let (mut rows, _) = expand_tracks(&def.rows, ch, gap_r);
        let (cells, ncols, nrows) = place(&items, cols.len(), rows.len());
        let implicit = |list: &[Track], i: usize| -> Track {
            if list.is_empty() {
                Track { min: Sz::Auto, max: Sz::Auto }
            } else {
                list[i % list.len()]
            }
        };
        let (c0, r0) = (cols.len(), rows.len());
        for i in c0..ncols {
            cols.push(implicit(&def.auto_cols, i - c0));
        }
        for i in r0..nrows {
            rows.push(implicit(&def.auto_rows, i - r0));
        }
        if cells.is_empty() {
            return 0.0;
        }
        // auto-fit: пустые колонки сворачиваются в ноль вместе с промежутками
        let mut collapsed = vec![false; cols.len()];
        if let Some((a, b)) = fit_cols {
            for i in a..b.min(cols.len()) {
                if !cells.iter().any(|c| c.c <= i && i < c.c + c.cs) {
                    collapsed[i] = true;
                }
            }
        }
        // колонки: ширина элементов по содержимому
        let mut contrib: Vec<Contribution> = vec![];
        for c in &cells {
            let k = c.k;
            let (m, ..) = self.edges(k, cw);
            let mw = m[1] + m[3];
            let (mn, mx) = match self.spec_w(k, Some(cw)) {
                Some(w) => (w + mw, w + mw),
                None => {
                    // обрезающий элемент (overflow: hidden) не тянет дорожку по минимуму, как и во флексе
                    let mn = if st[k].overflow_hidden && st[k].min_w.is_auto() {
                        mw
                    } else {
                        self.intrinsic(k, false) + mw
                    };
                    (mn, self.intrinsic(k, true) + mw)
                }
            };
            contrib.push((c.c, c.cs, mn, mx));
        }
        // свёрнутые дорожки в расчёт не идут: считаем по оставшимся и переносим номера
        let live_cols: Vec<usize> = (0..cols.len()).filter(|&i| !collapsed[i]).collect();
        let live_tracks: Vec<Track> = live_cols.iter().map(|&i| cols[i]).collect();
        let remap: Vec<usize> =
            (0..=cols.len()).map(|i| live_cols.iter().position(|&j| j >= i).unwrap_or(live_cols.len())).collect();
        let live_contrib: Vec<Contribution> = contrib
            .iter()
            .map(|&(s, span, mn, mx)| {
                let (a, b) = (remap[s], remap[(s + span).min(cols.len())]);
                (a, b.saturating_sub(a).max(1), mn, mx)
            })
            .collect();
        let live_w = size_tracks(&live_tracks, &live_contrib, Some(cw), gap_c);
        let mut col_w = vec![0.0f32; cols.len()];
        for (i, &j) in live_cols.iter().enumerate() {
            col_w[j] = live_w[i];
        }
        let mut col_x = vec![0.0f32; cols.len() + 1];
        let mut acc = 0.0;
        for i in 0..cols.len() {
            col_x[i] = acc;
            if !collapsed[i] {
                acc += col_w[i] + gap_c;
            }
        }
        let area_w = |c: &Cell| -> f32 {
            let live: Vec<usize> = (c.c..c.c + c.cs).filter(|&i| !collapsed[i]).collect();
            live.iter().map(|&i| col_w[i]).sum::<f32>() + gap_c * live.len().saturating_sub(1) as f32
        };
        // ряды: высота элементов при уже известной ширине области
        let mut rcontrib: Vec<Contribution> = vec![];
        for c in &cells {
            let (m, ..) = self.edges(c.k, cw);
            let w = self.item_width(c.k, area_w(c), cw, m);
            let h = self.measure(c.k, w, None, cw, None) + m[0] + m[2];
            rcontrib.push((c.r, c.rs, h, h));
        }
        let row_h = size_tracks(&rows, &rcontrib, ch, gap_r);
        let mut row_y = vec![0.0f32; rows.len() + 1];
        for i in 0..rows.len() {
            row_y[i + 1] = row_y[i] + row_h[i] + gap_r;
        }
        let total_cols = (acc - gap_c).max(0.0);
        let shift_x = match s.justify {
            2 => (cw - total_cols).max(0.0),
            3 => ((cw - total_cols) / 2.0).max(0.0),
            _ => 0.0,
        };
        // раскладываем каждый элемент в свою область
        let mut order = cells.clone();
        order.sort_by_key(|c| (c.r, c.c));
        for c in &order {
            let k = c.k;
            let (m, ma, ..) = self.edges(k, cw);
            let ah: f32 = (c.r..c.r + c.rs).map(|i| row_h[i]).sum::<f32>() + gap_r * (c.rs.max(1) - 1) as f32;
            let w = self.item_width(k, area_w(c), cw, m);
            let al = if st[k].align_self == 255 { s.align_items } else { st[k].align_self };
            let stretch_h = al == 0 && st[k].height.is_auto() && !ma[0] && !ma[2];
            let hf = if stretch_h { Some(self.clamp_h(k, ah - m[0] - m[2], cw, ch)) } else { None };
            let h = hf.unwrap_or_else(|| self.measure(k, w, None, cw, ch));
            let free = ah - h - m[0] - m[2];
            let dy = match al {
                2 => free,
                3 => free / 2.0,
                _ => 0.0,
            };
            let x = cx + shift_x + col_x[c.c] + m[3];
            let y = cy + row_y[c.r] + m[0] + dy.max(0.0);
            self.layout(k, x, y, w, hf, cw, ch);
        }
        (row_y[rows.len()] - gap_r).max(0.0)
    }

    /// Ширина рамки элемента сетки в области шириной `aw`: заданная или на всю область без полей.
    fn item_width(&mut self, k: usize, aw: f32, cw: f32, m: [f32; 4]) -> f32 {
        if let Some(w) = self.spec_w(k, Some(cw)) {
            return w;
        }
        if self.replaced(k) {
            let (iw, _) = self.replaced_size(k, Some(cw));
            if iw > 0.0 {
                return self.clamp_w(k, self.bw(k, iw, cw), Some(cw));
            }
        }
        self.clamp_w(k, (aw - m[1] - m[3]).max(0.0), Some(cw))
    }
}
