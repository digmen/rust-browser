//! Таблицы: общие колонки на всю таблицу, colspan и rowspan, промежутки между ячейками (border-spacing),
//! выравнивание ячеек по вертикали. Строки и ячейки берутся по display (table-row, table-cell).
//! Ячейка с rowspan занимает свои колонки в нескольких строках: следующие строки её обходят,
//! а её высота делится на эти строки (если не хватает — добирает последнюю строку).

use super::*;

/// Ячейка сетки: узел, первая колонка, число колонок (colspan), число строк (rowspan).
type TCell = (usize, usize, usize, usize);

/// Сетка таблицы: строки (узлы tr), группы строк (узел thead/tbody/tfoot, первая строка, число строк),
/// в каждой строке ячейки, число колонок.
type TGrid = (Vec<usize>, Vec<(usize, usize, usize)>, Vec<Vec<TCell>>, usize);

/// Ячейка с rowspan: её высота и выравнивание решаются на последней из её строк.
struct TSpan {
    c: usize,
    last: usize,
    top: f32,
    x: f32,
    w: f32,
    h: f32,
    rs: usize,
    re: usize,
    ts: usize,
    te: usize,
    valign: u8,
}

impl<'a> L<'a> {
    /// Строки таблицы: строки прямо в таблице и внутри thead/tbody/tfoot.
    fn table_grid(&self, n: usize) -> TGrid {
        let mut trs = vec![];
        let mut groups = vec![];
        for k in self.kids(n) {
            if !self.dom[k].is_el() {
                continue;
            }
            if self.st[k].display == Disp::TableRow {
                trs.push(k);
            } else if matches!(self.dom[k].tag.as_str(), "thead" | "tbody" | "tfoot") {
                let first = trs.len();
                for r in self.kids(k) {
                    if self.dom[r].is_el() && self.st[r].display == Disp::TableRow {
                        trs.push(r);
                    }
                }
                if trs.len() > first {
                    groups.push((k, first, trs.len() - first));
                }
            }
        }
        let mut cells = vec![];
        let mut ncols = 0;
        // busy[c] — сколько ещё строк колонка c занята ячейкой с rowspan из верхних строк
        let mut busy: Vec<usize> = vec![];
        for &r in &trs {
            let mut row = vec![];
            let mut col = 0;
            for c in self.kids(r) {
                if self.dom[c].is_el() && self.st[c].display == Disp::TableCell {
                    while busy.get(col).map_or(false, |&b| b > 0) {
                        col += 1;
                    }
                    let span = self.dom[c]
                        .attr("colspan")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(1)
                        .clamp(1, 1000);
                    let rspan = self.dom[c]
                        .attr("rowspan")
                        .and_then(|v| v.trim().parse::<usize>().ok())
                        .unwrap_or(1)
                        .clamp(1, 1000);
                    if busy.len() < col + span {
                        busy.resize(col + span, 0);
                    }
                    for b in &mut busy[col..col + span] {
                        *b = rspan;
                    }
                    row.push((c, col, span, rspan));
                    col += span;
                }
            }
            ncols = ncols.max(col);
            for b in busy.iter_mut() {
                *b = b.saturating_sub(1);
            }
            cells.push(row);
        }
        (trs, groups, cells, ncols)
    }

    /// Промежуток между ячейками: border-spacing (по умолчанию 2px), при border-collapse его нет.
    fn table_spacing(&self, n: usize) -> f32 {
        let s = &self.st[n];
        if s.collapse {
            0.0
        } else {
            s.spacing.unwrap_or(2.0)
        }
    }

    /// Нижняя и верхняя границы ширины каждой колонки по всем ячейкам.
    fn col_bounds(&mut self, cells: &[Vec<TCell>], ncols: usize, sp: f32, cw: Option<f32>) -> (Vec<f32>, Vec<f32>) {
        let mut lo = vec![0.0f32; ncols];
        let mut hi = vec![0.0f32; ncols];
        for row in cells {
            for &(c, col, span, _) in row {
                let pref = self.spec_w(c, cw).unwrap_or(0.0);
                let mn = self.intrinsic(c, false).max(pref);
                let mx = self.intrinsic(c, true).max(mn);
                if span == 1 {
                    lo[col] = lo[col].max(mn);
                    hi[col] = hi[col].max(mx);
                } else {
                    // ячейка на несколько колонок: их сумма вместе с промежутками должна ее вместить
                    let gaps = sp * (span - 1) as f32;
                    let need = mn - gaps - lo[col..col + span].iter().sum::<f32>();
                    if need > 0.0 {
                        for x in lo[col..col + span].iter_mut() {
                            *x += need / span as f32;
                        }
                    }
                    let need = mx - gaps - hi[col..col + span].iter().sum::<f32>();
                    if need > 0.0 {
                        for x in hi[col..col + span].iter_mut() {
                            *x += need / span as f32;
                        }
                    }
                }
            }
        }
        (lo, hi)
    }

    /// Ширина таблицы без её собственных полей: сумма колонок и промежутков.
    pub(super) fn table_intrinsic(&mut self, n: usize, maxc: bool) -> f32 {
        let sp = self.table_spacing(n);
        let (_, _, cells, ncols) = self.table_grid(n);
        if ncols == 0 {
            return 0.0;
        }
        let (lo, hi) = self.col_bounds(&cells, ncols, sp, None);
        let cols = if maxc { hi } else { lo };
        cols.iter().sum::<f32>() + sp * (ncols + 1) as f32
    }

    /// Вертикальное положение ячейки: своё vertical-align, иначе у строки; по умолчанию по центру.
    fn valign_of(&self, cell: usize, tr: usize) -> u8 {
        if self.st[cell].valign != 0 {
            self.st[cell].valign
        } else {
            self.st[tr].valign
        }
    }

    /// Сдвиг по вертикали только тех узлов, что разложены одной ячейкой (диапазоны placed и texts).
    fn shift_cell(&mut self, rs: usize, re: usize, ts: usize, te: usize, dy: f32) {
        for i in rs..re {
            let k = self.placed[i];
            if let Some(r) = &mut self.rects[k] {
                r.y += dy;
            }
        }
        for t in &mut self.texts[ts..te] {
            t.y += dy;
        }
    }

    /// Раскладка таблицы: колонки общие для всех строк, высота строки — по самой высокой ячейке.
    /// Возвращает высоту содержимого таблицы (без её полей).
    pub(super) fn table(&mut self, n: usize, cx: f32, cy: f32, cw: f32, ch: Option<f32>) -> f32 {
        let sp = self.table_spacing(n);
        let (trs, groups, cells, ncols) = self.table_grid(n);
        let mut y = cy;
        // подпись стоит над таблицей, во всю её ширину
        let caps: Vec<usize> =
            self.kids(n).into_iter().filter(|&k| self.dom[k].is_el() && self.dom[k].tag == "caption").collect();
        if let Some(&cap) = caps.first() {
            y += self.layout(cap, cx, y, cw, None, cw, ch);
        }
        if trs.is_empty() {
            return (y - cy).max(0.0);
        }
        y += sp;
        let (lo, hi) = self.col_bounds(&cells, ncols, sp, Some(cw));
        let avail = (cw - sp * (ncols + 1) as f32).max(0.0);
        let sl: f32 = lo.iter().sum();
        let sh: f32 = hi.iter().sum();
        let widths: Vec<f32> = if avail <= sl {
            lo.clone()
        } else if avail >= sh {
            // лишнее место делится пропорционально максимальным ширинам колонок
            let extra = avail - sh;
            hi.iter()
                .map(|&h| {
                    let share = if sh > 0.0 { extra * h / sh } else { extra / ncols as f32 };
                    h + share
                })
                .collect()
        } else {
            let t = (avail - sl) / (sh - sl);
            lo.iter().zip(hi.iter()).map(|(&a, &b)| a + (b - a) * t).collect()
        };
        let mut xs = Vec::with_capacity(ncols);
        let mut acc = sp;
        for &w in &widths {
            xs.push(acc);
            acc += w + sp;
        }
        let total = acc;
        let mut spans: Vec<TSpan> = vec![];
        // верх каждой группы строк; сама группа (thead/tbody/tfoot) кладётся в раскладку раньше строк, чтобы её фон был под ними
        let mut gtop = vec![0.0f32; groups.len()];
        for (ri, &tr) in trs.iter().enumerate() {
            for (gi, &(g, first, _)) in groups.iter().enumerate() {
                if first == ri {
                    gtop[gi] = y;
                    if !self.measure {
                        self.placed.push(g);
                    }
                }
            }
            let mut boxes = vec![];
            // высота строки не меньше height у tr (пустые строки-распорки, style="height:5px")
            let mut rowh = self.spec_h(tr, cw, ch).unwrap_or(0.0);
            for &(c, col, span, rspan) in &cells[ri] {
                let x = cx + xs[col];
                let w: f32 = widths[col..col + span].iter().sum::<f32>() + sp * (span - 1) as f32;
                let (rs, ts) = (self.placed.len(), self.texts.len());
                let h = self.layout(c, x, y, w, None, cw, ch);
                let (re, te) = (self.placed.len(), self.texts.len());
                if rspan > 1 {
                    // ячейка тянется на несколько строк: высоту и выравнивание решим на её последней строке
                    let last = (ri + rspan - 1).min(trs.len() - 1);
                    let valign = self.valign_of(c, tr);
                    spans.push(TSpan { c, last, top: y, x, w, h, rs, re, ts, te, valign });
                } else {
                    rowh = rowh.max(h);
                    boxes.push((c, rs, re, ts, te, x, w, h, self.valign_of(c, tr)));
                }
            }
            // если ячейки с rowspan, что кончаются в этой строке, не влезают в свои строки, строка растёт
            for s in spans.iter().filter(|s| s.last == ri) {
                let have = y + rowh - s.top;
                if s.h > have {
                    rowh += s.h - have;
                }
            }
            for (c, rs, re, ts, te, x, w, h, va) in boxes {
                let dy = match va {
                    1 | 4 => 0.0,
                    3 => rowh - h,
                    _ => (rowh - h) / 2.0,
                };
                if dy > 0.0 {
                    self.shift_cell(rs, re, ts, te, dy);
                }
                if !self.measure {
                    self.rects[c] = Some(Rect { x, y, w, h: rowh });
                }
            }
            // rowspan, которые закончились в этой строке: высота на все их строки, выравнивание внутри
            let (fin, rest): (Vec<TSpan>, Vec<TSpan>) = spans.drain(..).partition(|s| s.last == ri);
            spans = rest;
            for s in fin {
                let span_h = y + rowh - s.top;
                let dy = match s.valign {
                    1 | 4 => 0.0,
                    3 => span_h - s.h,
                    _ => (span_h - s.h) / 2.0,
                };
                if dy > 0.0 {
                    self.shift_cell(s.rs, s.re, s.ts, s.te, dy);
                }
                if !self.measure {
                    self.rects[s.c] = Some(Rect { x: s.x, y: s.top, w: s.w, h: span_h });
                }
            }
            if !self.measure {
                self.rects[tr] = Some(Rect { x: cx, y, w: total, h: rowh });
                self.placed.push(tr);
            }
            y += rowh + sp;
            // группа закончилась этой строкой: её прямоугольник — от первой её строки до низа последней
            for (gi, &(g, first, cnt)) in groups.iter().enumerate() {
                if first + cnt == ri + 1 && !self.measure {
                    let h = (y - sp - gtop[gi]).max(0.0);
                    self.rects[g] = Some(Rect { x: cx, y: gtop[gi], w: total, h });
                }
            }
        }
        (y - cy).max(0.0)
    }
}
