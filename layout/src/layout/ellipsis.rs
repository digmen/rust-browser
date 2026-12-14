//! `text-overflow: ellipsis`: строки, вылезшие за правый край блока с `overflow: hidden`, обрезаются и заканчиваются «…».

use super::*;

const DOTS: &str = "…";

impl<'a> L<'a> {
    /// Применяется после раскладки: блоки уже стоят на местах, текстовые куски имеют координаты.
    pub(super) fn apply_ellipsis(&mut self) {
        let st = self.st;
        for n in 0..self.dom.len() {
            if !st[n].ellipsis || !st[n].overflow_hidden {
                continue;
            }
            let Some(r) = self.rects[n] else { continue };
            let (_, _, p, b) = self.edges(n, r.w);
            let limit = r.x + r.w - p[1] - b[1];
            // куски текста, лежащие внутри этого блока
            let mine: Vec<usize> = (0..self.texts.len()).filter(|&i| self.inside(self.texts[i].node, n)).collect();
            let mut cut: Vec<usize> = vec![];
            // строки различаем по верхней границе
            let mut lines: Vec<(f32, Vec<usize>)> = vec![];
            for i in mine {
                let y = self.texts[i].y;
                match lines.iter_mut().find(|(ly, _)| (*ly - y).abs() < 0.5) {
                    Some((_, v)) => v.push(i),
                    None => lines.push((y, vec![i])),
                }
            }
            for (_, mut idx) in lines {
                idx.sort_by(|&a, &b| self.texts[a].x.total_cmp(&self.texts[b].x));
                if idx.iter().all(|&i| self.texts[i].x + self.texts[i].w <= limit + 0.01) {
                    continue;
                }
                let budget = |me: &Self, i: usize| {
                    let s = &me.st[me.texts[i].node];
                    limit - me.fonts.width_face(DOTS, s.font_size, s.face())
                };
                let mut done = false;
                for &i in &idx {
                    if done {
                        cut.push(i);
                        continue;
                    }
                    let s = &st[self.texts[i].node];
                    let (x, w) = (self.texts[i].x, self.texts[i].w);
                    if x + w <= budget(self, i) {
                        continue;
                    }
                    // самый длинный префикс, после которого ещё помещается «…»
                    let room = budget(self, i) - x;
                    let mut text = String::new();
                    for ch in self.texts[i].text.chars() {
                        let mut t = text.clone();
                        t.push(ch);
                        if self.fonts.width_face(&t, s.font_size, s.face()) > room {
                            break;
                        }
                        text = t;
                    }
                    let text = text.trim_end().to_string() + DOTS;
                    self.texts[i].w = self.fonts.width_face(&text, s.font_size, s.face());
                    self.texts[i].text = text;
                    done = true;
                }
            }
            if !cut.is_empty() {
                let mut k = 0;
                self.texts.retain(|_| {
                    k += 1;
                    !cut.contains(&(k - 1))
                });
            }
        }
    }

    /// `n` — потомок `anc` (или он сам).
    fn inside(&self, mut n: usize, anc: usize) -> bool {
        loop {
            if n == anc {
                return true;
            }
            let p = self.dom[n].parent;
            if p >= n {
                return false;
            }
            n = p;
        }
    }
}
