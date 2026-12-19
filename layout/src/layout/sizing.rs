//! Размеры: поля и рамки, min/max, замещаемые элементы, внутренние (min/max-content) ширины.

use super::*;

/// Состояние строки при подсчёте ширины: что-то уже стоит в строке / перед следующим словом нужен пробел.
#[derive(Default)]
pub(super) struct RunState {
    started: bool,
    space: bool,
}

/// Ширина зоны со стрелкой справа в выпадающем списке.
pub(crate) const SELECT_ARROW: f32 = 20.0;

impl<'a> L<'a> {
    pub(super) fn edges(&self, n: usize, cbw: f32) -> ([f32; 4], [bool; 4], [f32; 4], [f32; 4]) {
        let s = &self.st[n];
        if self.is_text(n) {
            return ([0.0; 4], [false; 4], [0.0; 4], [0.0; 4]);
        }
        let mut m = [0.0; 4];
        let mut ma = [false; 4];
        let mut p = [0.0; 4];
        for i in 0..4 {
            ma[i] = s.margin[i].is_auto();
            m[i] = s.margin[i].or0(cbw);
            p[i] = s.padding[i].or0(cbw).max(0.0);
        }
        (m, ma, p, s.border)
    }

    pub(super) fn pbh(&self, n: usize, cbw: f32) -> f32 {
        let (_, _, p, b) = self.edges(n, cbw);
        p[1] + p[3] + b[1] + b[3]
    }

    pub(super) fn pbv(&self, n: usize, cbw: f32) -> f32 {
        let (_, _, p, b) = self.edges(n, cbw);
        p[0] + p[2] + b[0] + b[2]
    }

    // при box-sizing: border-box коробка не меньше своих отступов и рамок (height: 0 + padding-top: 56% = пропорция)
    pub(super) fn bw(&self, n: usize, v: f32, cbw: f32) -> f32 {
        if self.st[n].border_box {
            v.max(self.pbh(n, cbw))
        } else {
            v + self.pbh(n, cbw)
        }
    }

    pub(super) fn bh(&self, n: usize, v: f32, cbw: f32) -> f32 {
        if self.st[n].border_box {
            v.max(self.pbv(n, cbw))
        } else {
            v + self.pbv(n, cbw)
        }
    }

    pub(super) fn clamp_w(&self, n: usize, mut w: f32, cbw: Option<f32>) -> f32 {
        let s = &self.st[n];
        let c = cbw.unwrap_or(0.0);
        if let Some(mx) = s.max_w.resolve(cbw) {
            w = w.min(self.bw(n, mx, c));
        }
        if let Some(mn) = s.min_w.resolve(cbw) {
            w = w.max(self.bw(n, mn, c));
        }
        w.max(self.pbh(n, c))
    }

    pub(super) fn clamp_h(&self, n: usize, mut h: f32, cbw: f32, cbh: Option<f32>) -> f32 {
        let s = &self.st[n];
        if let Some(mx) = s.max_h.resolve(cbh) {
            h = h.min(self.bh(n, mx, cbw));
        }
        if let Some(mn) = s.min_h.resolve(cbh) {
            h = h.max(self.bh(n, mn, cbw));
        }
        h.max(self.pbv(n, cbw))
    }

    pub(super) fn spec_w(&self, n: usize, cbw: Option<f32>) -> Option<f32> {
        if self.is_text(n) {
            return None;
        }
        let v = self.st[n].width.resolve(cbw)?;
        Some(self.clamp_w(n, self.bw(n, v, cbw.unwrap_or(0.0)), cbw))
    }

    pub(super) fn spec_h(&self, n: usize, cbw: f32, cbh: Option<f32>) -> Option<f32> {
        if self.is_text(n) {
            return None;
        }
        let v = self.st[n].height.resolve(cbh)?;
        Some(self.clamp_h(n, self.bh(n, v, cbw), cbw, cbh))
    }

    pub(super) fn replaced_size(&self, n: usize, cw: Option<f32>) -> (f32, f32) {
        let nd = &self.dom[n];
        let num = |a: &str| nd.attr(a).and_then(|v| v.trim().trim_end_matches("px").parse::<f32>().ok());
        let fs = self.st[n].font_size;
        // высота строки поля: line-height (normal — по метрикам шрифта, как в Chrome)
        let lh = self.st[n].lh();
        match nd.tag.as_str() {
            "svg" => {
                let vb = nd.attr("viewbox").and_then(|v| {
                    let p: Vec<f32> =
                        v.split(|c: char| c == ',' || c.is_whitespace()).filter_map(|x| x.parse().ok()).collect();
                    if p.len() == 4 && p[2] > 0.0 && p[3] > 0.0 {
                        Some((p[2], p[3]))
                    } else {
                        None
                    }
                });
                match (num("width"), num("height"), vb) {
                    (Some(w), Some(h), _) => (w, h),
                    (Some(w), None, Some((a, b))) => (w, w * b / a),
                    (None, Some(h), Some((a, b))) => (h * a / b, h),
                    (None, None, Some((a, b))) => {
                        let w = cw.unwrap_or(300.0);
                        (w, w * b / a)
                    }
                    (w, h, _) => (w.unwrap_or(300.0), h.unwrap_or(150.0)),
                }
            }
            "img" => {
                // собственный размер картинки известен для data: и локальных файлов; размеры из атрибутов главнее
                let nat = nd
                    .attr("src")
                    .and_then(|u| crate::paint::resolve(&self.base, u))
                    .and_then(|u| crate::paint::natural_size(&u))
                    .map(|(w, h)| (w as f32, h as f32));
                match (num("width"), num("height"), nat) {
                    (Some(w), Some(h), _) => (w, h),
                    (Some(w), None, Some((a, b))) => (w, w * b / a),
                    (None, Some(h), Some((a, b))) => (h * a / b, h),
                    (Some(w), None, None) => (w, 0.0),
                    (None, Some(h), None) => (0.0, h),
                    (None, None, Some(n)) => n,
                    _ => (0.0, 0.0),
                }
            }
            "video" | "iframe" | "canvas" | "embed" | "object" => {
                (num("width").unwrap_or(300.0), num("height").unwrap_or(150.0))
            }
            "input" => match nd.attr("type").unwrap_or("text") {
                "checkbox" | "radio" => (13.0, 13.0),
                "range" => (129.0, 16.0),
                _ => (fs * 10.875, lh),
            },
            "textarea" => (fs * 13.5, fs * 2.3),
            // ширина по самому длинному пункту плюс поле слева и место под стрелку справа
            "select" => {
                let widest = crate::html::select_items(self.dom, n)
                    .iter()
                    .map(|(t, _)| self.fonts.width(t, fs, false))
                    .fold(0.0f32, f32::max);
                (widest + SELECT_ARROW + 4.0, lh + 2.0)
            }
            _ => (0.0, 0.0),
        }
    }

    pub(super) fn text_widths(&self, n: usize) -> (f32, f32) {
        let s = &self.st[n];
        let shown = super::inline::transform_text(&self.dom[n].text, s.text_transform);
        let sp = self.fonts.width_ls(" ", s.font_size, s.face(), s.letter_spacing);
        let words: Vec<&str> = shown.split_whitespace().collect();
        if words.is_empty() {
            return (0.0, 0.0);
        }
        let ws: Vec<f32> = words.iter().map(|w| self.fonts.width_ls(w, s.font_size, s.face(), s.letter_spacing)).collect();
        let total = ws.iter().sum::<f32>() + sp * (ws.len() as f32 - 1.0);
        let min = if s.nowrap { total } else { ws.iter().cloned().fold(0.0, f32::max) };
        (min, total)
    }

    /// Ширина inline-узла в строке. `run` помнит, началась ли уже строка и стоит ли перед нами пробел:
    /// пробел на границе текстов (`<b>a</b> b`) занимает место, а в начале и конце строки схлопывается.
    pub(super) fn inline_intrinsic(&mut self, k: usize, maxc: bool, run: &mut RunState) -> f32 {
        if self.is_text(k) {
            let (mn, mx) = self.text_widths(k);
            if !maxc {
                return mn;
            }
            let s = &self.st[k];
            let sp = self.fonts.width_face(" ", s.font_size, s.face());
            let t = &self.dom[k].text;
            if mx == 0.0 {
                // только пробелы
                run.space |= run.started && !t.is_empty() && !s.pre;
                return 0.0;
            }
            let lead = t.starts_with(char::is_whitespace);
            let w = mx + if (lead || run.space) && run.started { sp } else { 0.0 };
            run.started = true;
            run.space = t.ends_with(char::is_whitespace);
            return w;
        }
        let st = self.st;
        let s = &st[k];
        if s.display == Disp::Inline && !self.replaced(k) {
            let (m, _, p, b) = self.edges(k, 0.0);
            let extra = m[1] + m[3] + p[1] + p[3] + b[1] + b[3];
            let mut acc = 0.0f32;
            for c in self.kids(k) {
                if st.get(c).map_or(false, |x| x.out_of_flow()) && !self.is_text(c) {
                    continue;
                }
                let w = self.inline_intrinsic(c, maxc, run);
                if maxc {
                    acc += w
                } else {
                    acc = acc.max(w)
                }
            }
            return acc + if maxc { extra } else { 0.0 };
        }
        let (m, ..) = self.edges(k, 0.0);
        self.intrinsic(k, maxc) + m[1] + m[3]
    }

    pub fn intrinsic(&mut self, n: usize, maxc: bool) -> f32 {
        if let Some(&v) = self.icache.get(&(n, maxc)) {
            return v;
        }
        let st = self.st;
        let s = &st[n];
        let r = if let (Val::Px(w), false) = (&s.width, self.is_text(n)) {
            let shrink = !maxc && matches!(s.max_w, Val::Pct(_)) && self.replaced(n);
            self.clamp_w(n, self.bw(n, *w, 0.0), if shrink { Some(0.0) } else { None })
        } else if self.replaced(n) {
            let (w, _) = self.replaced_size(n, None);
            // картинка с max-width в процентах сжимаема: её минимальный вклад в ширину нулевой
            let shrink = !maxc && matches!(s.max_w, Val::Pct(_));
            self.clamp_w(n, self.bw(n, w, 0.0), if shrink { Some(0.0) } else { None })
        } else {
            let kids = self.kids(n);
            let mut best = 0.0f32;
            if s.display == Disp::Table && !self.anon_table(n) {
                best = self.table_intrinsic(n, maxc);
            } else if matches!(s.display, Disp::Flex | Disp::InlineFlex) && !s.column {
                let gap = s.gap_col.resolve(None).unwrap_or(0.0);
                let mut sum = 0.0f32;
                let mut cnt = 0;
                for k in kids {
                    if self.blank(k) || (!self.is_text(k) && st[k].out_of_flow()) {
                        continue;
                    }
                    let (m, ..) = self.edges(k, 0.0);
                    let w = self.intrinsic(k, maxc) + m[1] + m[3];
                    cnt += 1;
                    if maxc || !s.wrap {
                        sum += w
                    } else {
                        best = best.max(w)
                    }
                }
                if maxc || !s.wrap {
                    best = sum + gap * (cnt.max(1) - 1) as f32;
                }
            } else if matches!(s.display, Disp::Grid | Disp::InlineGrid)
                && s.grid.as_ref().map_or(0, |g| g.cols.len()) > 1
            {
                // сетка с несколькими колонками: ширина = сумма колонок, каждая по самому широкому элементу в ней
                // (элементы сетки блочные: их ширина из CSS учитывается, а строчные span без width терялись)
                let ncol = s.grid.as_ref().map_or(1, |g| g.cols.len());
                let gap = s.gap_col.resolve(None).unwrap_or(0.0);
                let mut cols = vec![0.0f32; ncol];
                let mut i = 0usize;
                for k in kids {
                    if self.blank(k) || (!self.is_text(k) && st[k].out_of_flow()) {
                        continue;
                    }
                    let (m, ..) = self.edges(k, 0.0);
                    let w = self.intrinsic(k, maxc) + m[1] + m[3];
                    cols[i % ncol] = cols[i % ncol].max(w);
                    i += 1;
                }
                best = cols.iter().sum::<f32>() + gap * (ncol - 1) as f32;
            } else {
                let mut run = 0.0f32;
                let mut rs = RunState::default();
                for k in kids {
                    if !self.is_text(k) && st[k].out_of_flow() {
                        continue;
                    }
                    if !self.is_text(k) && self.dom[k].tag == "br" {
                        // принудительный перенос: самая длинная строка, а не сумма строк
                        best = best.max(run);
                        run = 0.0;
                        rs = RunState::default();
                        continue;
                    }
                    if self.inline_level(k) {
                        let w = self.inline_intrinsic(k, maxc, &mut rs);
                        if maxc {
                            run += w
                        } else {
                            best = best.max(w)
                        }
                    } else {
                        best = best.max(run);
                        run = 0.0;
                        rs = RunState::default();
                        let (m, ..) = self.edges(k, 0.0);
                        best = best.max(self.intrinsic(k, maxc) + m[1] + m[3]);
                    }
                }
                best = best.max(run);
            }
            if self.is_text(n) {
                best = if maxc { self.text_widths(n).1 } else { self.text_widths(n).0 };
                best
            } else {
                self.clamp_w(n, best + self.pbh(n, 0.0), None)
            }
        };
        self.icache.insert((n, maxc), r);
        r
    }

    pub(super) fn fit(&mut self, n: usize, avail: f32) -> f32 {
        let mn = self.intrinsic(n, false);
        let mx = self.intrinsic(n, true);
        mx.min(mn.max(avail))
    }
}
