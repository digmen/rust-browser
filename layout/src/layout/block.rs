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
        } else if s.float != 0 || self.dom[k].tag == "table" {
            self.fit(k, cw - m[1] - m[3])
        } else {
            self.clamp_w(k, cw - m[1] - m[3], Some(cw))
        };
        let ml = if ma[1] && ma[3] {
            ((cw - w) / 2.0).max(0.0)
        } else if ma[3] && !ma[1] {
            cw - w - m[1]
        } else {
            m[3]
        };
        (w, ml)
    }

    pub(super) fn flow(&mut self, n: usize, cx: f32, cy: f32, cw: f32, ch: Option<f32>) -> f32 {
        let st = self.st;
        let s = &st[n];
        let clamp = if s.line_clamp > 0 { s.line_clamp } else { 0 };
        let kids = self.kids(n);
        let mut y = cy;
        let mut pend = 0.0f32;
        let mut run: Vec<usize> = vec![];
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
            let (ex, ew) = eff!(y + col(pend, m[0]));
            let top = y + col(pend, m[0]);
            let (w, ml) = self.block_w(k, ew);
            let h = self.layout(k, ex + ml, top, w, None, ew, ch);
            y = top + h;
            pend = m[2];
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
        let end = (y + pend.max(0.0)).max(lb).max(rb);
        (end - cy).max(0.0)
    }
}
