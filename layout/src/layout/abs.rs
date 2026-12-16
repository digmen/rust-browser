//! Абсолютное и фиксированное позиционирование.

use super::*;

impl<'a> L<'a> {
    /// `position: sticky` при прокрутке в нуле: блок сдвигается внутри ближайшего прокручиваемого предка
    /// (или окна), но не выходит за свой содержащий блок. Вызывается после раскладки всего документа.
    pub(super) fn apply_sticky(&mut self) {
        let st = self.st;
        let dom = self.dom;
        let placed = self.placed.clone();
        for &k in &placed {
            let s = &st[k];
            if s.position != Pos::Sticky {
                continue;
            }
            let Some(n) = self.rects[k] else { continue };
            let parent = dom[k].parent;
            if parent == k {
                continue;
            }
            let Some(pr) = self.rects[parent] else { continue };
            // ближайший прокручиваемый предок (overflow не visible)
            let mut sc = None;
            let mut a = parent;
            loop {
                if st[a].overflow_hidden {
                    sc = Some(a);
                    break;
                }
                let p = dom[a].parent;
                if p == a {
                    break;
                }
                a = p;
            }
            let sp = match sc {
                Some(a) => {
                    let Some(r) = self.rects[a] else { continue };
                    let (_, _, _, b) = self.edges(a, r.w);
                    [r.x + b[3], r.y + b[0], r.x + r.w - b[1], r.y + r.h - b[2]]
                }
                None => [0.0, 0.0, self.vw, self.vh],
            };
            let (_, _, pd, pb) = self.edges(parent, pr.w);
            let cb = [pr.x + pb[3] + pd[3], pr.y + pb[0] + pd[0], pr.x + pr.w - pb[1] - pd[1], pr.y + pr.h - pb[2] - pd[2]];
            let (sw, sh) = (sp[2] - sp[0], sp[3] - sp[1]);
            let dy = sticky_axis(n.y, n.h, sp[1], sp[3], s.inset[0].resolve(Some(sh)), s.inset[2].resolve(Some(sh)), cb[1], cb[3]);
            let dx = sticky_axis(n.x, n.w, sp[0], sp[2], s.inset[3].resolve(Some(sw)), s.inset[1].resolve(Some(sw)), cb[0], cb[2]);
            if dx == 0.0 && dy == 0.0 {
                continue;
            }
            // сдвигаем весь поддерев блока (его рамки и текст)
            let in_sub = |mut j: usize| loop {
                if j == k {
                    return true;
                }
                let p = dom[j].parent;
                if p == j {
                    return false;
                }
                j = p;
            };
            for &j in &placed {
                if in_sub(j) {
                    if let Some(r) = &mut self.rects[j] {
                        r.x += dx;
                        r.y += dy;
                    }
                }
            }
            for t in self.texts.iter_mut() {
                if in_sub(t.node) {
                    t.x += dx;
                    t.y += dy;
                }
            }
        }
    }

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

/// Смещение липкого блока по одной оси: прижимает к границе прокрутки, не выходя за содержащий блок.
fn sticky_axis(pos: f32, size: f32, lo: f32, hi: f32, start: Option<f32>, end: Option<f32>, cb0: f32, cb1: f32) -> f32 {
    if let Some(t) = start {
        let lim = lo + t;
        if pos < lim {
            return (lim - pos).min(cb1 - pos - size).max(0.0);
        }
        return 0.0;
    }
    if let Some(b) = end {
        let lim = hi - b - size;
        if pos > lim {
            return (lim - pos).max(cb0 - pos);
        }
    }
    0.0
}
