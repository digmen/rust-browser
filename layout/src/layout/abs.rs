//! Абсолютное и фиксированное позиционирование.

use super::*;

impl<'a> L<'a> {
    pub(super) fn layout_abs(&mut self, items: Vec<(usize, f32, f32)>, cb: Rect) {
        let st = self.st;
        let mut seen = std::collections::HashSet::new();
        for &(k, sx, sy) in items.iter().rev() {
            if !seen.insert(k) {
                continue;
            }
            let s = &st[k];
            let (m, ma, ..) = self.edges(k, cb.w);
            let l = s.inset[3].resolve(Some(cb.w));
            let r = s.inset[1].resolve(Some(cb.w));
            let t = s.inset[0].resolve(Some(cb.h));
            let bt = s.inset[2].resolve(Some(cb.h));
            let w = if let Some(w) = self.spec_w(k, Some(cb.w)) {
                w
            } else if self.replaced(k) {
                let (iw, _) = self.replaced_size(k, Some(cb.w));
                self.clamp_w(k, self.bw(k, iw, cb.w), Some(cb.w))
            } else if let (Some(l), Some(r)) = (l, r) {
                self.clamp_w(k, cb.w - l - r - m[1] - m[3], Some(cb.w))
            } else {
                let avail = cb.w - l.unwrap_or(0.0) - r.unwrap_or(0.0) - m[1] - m[3];
                let f = self.fit(k, avail);
                self.clamp_w(k, f, Some(cb.w))
            };
            let x = match (l, r) {
                (Some(l), Some(r)) if ma[1] && ma[3] => cb.x + l + (cb.w - l - r - w) / 2.0,
                (Some(l), _) => cb.x + l + m[3],
                (None, Some(r)) => cb.x + cb.w - r - m[1] - w,
                _ => sx + m[3],
            };
            let hf = self.spec_h(k, cb.w, Some(cb.h)).or_else(|| match (t, bt) {
                (Some(t), Some(b)) if s.height.is_auto() && s.aspect.is_none() => {
                    Some(self.clamp_h(k, cb.h - t - b - m[0] - m[2], cb.w, Some(cb.h)))
                }
                _ => None,
            });
            let y0 = match t {
                Some(t) => cb.y + t + m[0],
                None => sy + m[0],
            };
            let (rs, ts) = (self.placed.len(), self.texts.len());
            let h = self.layout(k, x, y0, w, hf, cb.w, Some(cb.h));
            if t.is_none() {
                if let Some(b) = bt {
                    let y = cb.y + cb.h - b - m[2] - h;
                    self.shift(rs, ts, 0.0, y - y0);
                }
            } else if let (Some(tt), Some(b)) = (t, bt) {
                if ma[0] && ma[2] {
                    let y = cb.y + tt + (cb.h - tt - b - h) / 2.0;
                    self.shift(rs, ts, 0.0, y - y0);
                }
            }
        }
    }
}
