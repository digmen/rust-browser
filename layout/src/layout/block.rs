//! Блочный поток: ширина блока и укладка детей друг под другом.

use super::*;

impl<'a> L<'a> {
    pub(super) fn block_w(&mut self, k: usize, cw: f32) -> (f32, f32) {
        let (m, ma, ..) = self.edges(k, cw);
        let st = self.st;
        let s = &st[k];
        let w = if let Some(w) = self.spec_w(k, Some(cw)) {
            w
        } else if self.replaced(k) {
            let (iw, ih) = self.replaced_size(k, Some(cw));
            let w = match (s.height.resolve(None), iw > 0.0 && ih > 0.0) {
                (Some(h), true) => h * iw / ih,
                _ => iw,
            };
            self.clamp_w(k, self.bw(k, w, cw), Some(cw))
        } else if s.float != 0 || s.display == Disp::Table || self.dom[k].tag == "table" {
            self.fit(k, cw - m[1] - m[3])
        } else {
            self.clamp_w(k, cw - m[1] - m[3], Some(cw))
        };
        let ml = if ma[1] && ma[3] {
            ((cw - w) / 2.0).max(0.0)
        } else if ma[3] && !ma[1] {
            cw - w - m[1]
        } else if s.float == 0 && !ma[1] && w + m[1] + m[3] < cw && {
            let p = self.dom[k].parent;
            p != k && st[p].text_align == 3
        } {
            // родитель с text-align: -webkit-center (тег <center>) ставит узкий блок посередине
            (m[3] + (cw - w - m[1] - m[3]) / 2.0).max(m[3])
        } else {
            m[3]
        };
        (w, ml)
    }

    /// Образует ли блок свой контекст форматирования: тогда поля детей с его полями не схлопываются.
    fn bfc(&self, k: usize) -> bool {
        let s = &self.st[k];
        let parent_flex = {
            let p = self.dom[k].parent;
            p != k && matches!(self.st[p].display, Disp::Flex | Disp::InlineFlex | Disp::Grid | Disp::InlineGrid)
        };
        s.float != 0
            || s.out_of_flow()
            || s.display != Disp::Block
            || s.overflow_hidden
            || parent_flex
            || self.dom[k].tag == "html"
            || self.replaced(k)
    }

    fn zero_px(v: &Val) -> bool {
        v.resolve(Some(1000.0)) == Some(0.0)
    }

    /// Верхнее поле блока схлопывается с полем его первого ребёнка (нет верхней рамки и отступа).
    fn collapses_top(&self, k: usize) -> bool {
        let s = &self.st[k];
        !self.bfc(k) && s.border[0] == 0.0 && Self::zero_px(&s.padding[0])
    }

    /// Нижнее поле схлопывается с полем последнего ребёнка (нет нижней рамки, отступа и заданной высоты).
    fn collapses_bottom(&self, k: usize) -> bool {
        let s = &self.st[k];
        !self.bfc(k)
            && s.border[2] == 0.0
            && Self::zero_px(&s.padding[2])
            && s.height.is_auto()
            && s.min_h.resolve(Some(0.0)).unwrap_or(0.0) == 0.0
    }

    /// Первый (last = false) или последний ребёнок в потоке, если это блок; строчное содержимое и плавающие не считаются.
    fn edge_block(&self, k: usize, last: bool) -> Option<usize> {
        let kids: Vec<usize> = self
            .kids(k)
            .into_iter()
            .filter(|&c| !self.blank(c) && !(self.st[c].out_of_flow() && !self.is_text(c)))
            .filter(|&c| self.is_text(c) || self.st[c].float == 0)
            .collect();
        let c = if last { kids.last() } else { kids.first() }.copied()?;
        (!self.inline_level(c)).then_some(c)
    }

    /// Дети, чьи верхние поля выходят через верх блока: все пустые блоки в начале и первый непустой за ними.
    fn top_chain(&self, k: usize) -> Vec<usize> {
        let mut out = vec![];
        for c in self.kids(k) {
            if self.blank(c) || (!self.is_text(c) && (self.st[c].out_of_flow() || self.st[c].float != 0)) {
                continue;
            }
            if self.inline_level(c) {
                break;
            }
            out.push(c);
            if !self.self_collapsing(c) {
                break;
            }
        }
        out
    }

    /// Блок пуст: ни высоты, ни рамки, ни отступа, ни содержимого. Его верхнее и нижнее поля схлопываются друг с другом.
    fn self_collapsing(&self, k: usize) -> bool {
        let s = &self.st[k];
        !self.bfc(k)
            && s.height.is_auto()
            && s.min_h.resolve(Some(0.0)).unwrap_or(0.0) == 0.0
            && s.border[0] == 0.0
            && s.border[2] == 0.0
            && Self::zero_px(&s.padding[0])
            && Self::zero_px(&s.padding[2])
            && self.kids(k).iter().all(|&c| self.blank(c) || (self.st[c].out_of_flow() && !self.is_text(c)))
    }

    /// Итоговое верхнее поле блока вместе с полем первого ребёнка, которое «вышло» наружу.
    pub(super) fn margin_top(&self, k: usize, cw: f32) -> f32 {
        let own = self.edges(k, cw).0;
        if self.self_collapsing(k) {
            return col(own[0], own[2]);
        }
        if !self.collapses_top(k) {
            return own[0];
        }
        self.top_chain(k).into_iter().fold(own[0], |m, c| col(m, self.margin_top(c, cw)))
    }

    /// Итоговое нижнее поле блока вместе с полем последнего ребёнка.
    pub(super) fn margin_bottom(&self, k: usize, cw: f32) -> f32 {
        let own = self.edges(k, cw).0;
        if self.self_collapsing(k) {
            return col(own[0], own[2]);
        }
        match self.collapses_bottom(k).then(|| self.edge_block(k, true)).flatten() {
            Some(c) => col(own[2], self.margin_bottom(c, cw)),
            None => own[2],
        }
    }

    pub(super) fn flow(&mut self, n: usize, cx: f32, cy: f32, cw: f32, ch: Option<f32>) -> f32 {
        let st = self.st;
        let s = &st[n];
        let clamp = if s.line_clamp > 0 { s.line_clamp } else { 0 };
        let kids = self.kids(n);
        let mut y = cy;
        let mut pend = 0.0f32;
        let mut run: Vec<usize> = vec![];
        // поле первого ребёнка уже учтено в поле самого блока (схлопнулось наружу)
        let mut first_out = self.collapses_top(n);
        let bottom_out = self.collapses_bottom(n) && self.edge_block(n, true).is_some();
        // плавающие: ширина и нижняя граница слева и справа; текст и блоки рядом сужаются
        let (mut lw, mut lb, mut rw, mut rb) = (0.0f32, f32::MIN, 0.0f32, f32::MIN);
        macro_rules! eff {
            ($y:expr) => {{
                let l = if $y < lb { lw } else { 0.0 };
                let r = if $y < rb { rw } else { 0.0 };
                (cx + l, (cw - l - r).max(20.0))
            }};
        }
        for k in kids {
            if !self.is_text(k) && st[k].out_of_flow() {
                self.push_abs(k, cx, y + pend.max(0.0));
                continue;
            }
            if self.inline_level(k) {
                run.push(k);
                continue;
            }
            if !run.is_empty() {
                let (ex, ew) = eff!(y + pend.max(0.0));
                self.run_ch = ch;
                let h = self.inline_run(n, &run, ex, y + pend.max(0.0), ew, clamp);
                if h > 0.0 {
                    y += pend.max(0.0) + h;
                    pend = 0.0;
                    first_out = false;
                }
                run.clear();
            }
            let (m, ..) = self.edges(k, cw);
            if st[k].float != 0 && st[k].display != Disp::None {
                let top = y + pend.max(0.0);
                let (ex, ew) = eff!(top);
                let (w, _) = self.block_w(k, ew);
                let w = w.min(ew);
                let total = w + m[1] + m[3];
                let ra = rw_active(rw, rb, top);
                let x = if st[k].float == 1 { ex + m[3] } else { cx + cw - ra - total + m[3] };
                let h = self.layout(k, x, top + m[0], w, None, ew, ch);
                let bottom = top + m[0] + h + m[2];
                if st[k].float == 1 {
                    lw = (if top < lb { lw } else { 0.0 }) + total;
                    lb = bottom;
                } else {
                    rw = ra + total;
                    rb = bottom;
                }
                continue;
            }
            let mt = if first_out { 0.0 } else { self.margin_top(k, cw) };
            // пустой блок в начале не отменяет выхода поля следующего за ним
            first_out = first_out && self.self_collapsing(k);
            let (ex, ew) = eff!(y + col(pend, mt));
            let top = y + col(pend, mt);
            let (w, ml) = self.block_w(k, ew);
            let h = self.layout(k, ex + ml, top, w, None, ew, ch);
            if self.self_collapsing(k) {
                // пустой блок: его поля слились в одно и слились с соседними, в потоке места он не занимает
                pend = col(pend, mt);
            } else {
                y = top + h;
                pend = self.margin_bottom(k, cw);
            }
        }
        if !run.is_empty() {
            let (ex, ew) = eff!(y + pend.max(0.0));
            self.run_ch = ch;
            let h = self.inline_run(n, &run, ex, y + pend.max(0.0), ew, clamp);
            if h > 0.0 {
                y += pend.max(0.0) + h;
                pend = 0.0;
            }
        }
        // нижнее поле последнего ребёнка, схлопнувшееся с полем самого блока, в его высоту не входит
        let end = (y + if bottom_out { 0.0 } else { pend.max(0.0) }).max(lb).max(rb);
        (end - cy).max(0.0)
    }
}
