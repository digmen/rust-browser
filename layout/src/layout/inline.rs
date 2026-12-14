//! Строчная раскладка: нарезка на слова и атомы, перенос строк, выравнивание.

use super::*;

/// Текст с учётом `text-transform` (0 — как есть, 1 — ЗАГЛАВНЫЕ, 2 — строчные, 3 — Каждое Слово С Заглавной).
pub(super) fn transform_text(t: &str, mode: u8) -> String {
    match mode {
        1 => t.to_uppercase(),
        2 => t.to_lowercase(),
        3 => {
            let mut out = String::with_capacity(t.len());
            let mut start = true;
            for c in t.chars() {
                if start && c.is_alphabetic() {
                    out.extend(c.to_uppercase());
                } else {
                    out.push(c);
                }
                start = c.is_whitespace() || c == '-' || c == '(';
            }
            out
        }
        _ => t.to_string(),
    }
}

impl<'a> L<'a> {
    pub(super) fn collect_inline(&mut self, k: usize, cw: f32, out: &mut Vec<Pc>) {
        let st = self.st;
        if self.is_text(k) {
            let s = &st[k];
            let shown = transform_text(&self.dom[k].text, s.text_transform);
            let t: &String = &shown;
            let sp = self.fonts.width_face(" ", s.font_size, s.face());
            let push_space = |out: &mut Vec<Pc>| {
                if !matches!(out.last(), Some(Pc::Space { .. }) | None | Some(Pc::Br)) {
                    out.push(Pc::Space { w: sp });
                }
            };
            if s.pre {
                for (i, line) in t.split('\n').enumerate() {
                    if i > 0 {
                        out.push(Pc::Br);
                    }
                    if !line.is_empty() {
                        out.push(Pc::Word {
                            t: line.to_string(),
                            w: self.fonts.width_face(line, s.font_size, s.face()),
                            node: k,
                        });
                    }
                }
                return;
            }
            if s.nowrap {
                let joined = t.split_whitespace().collect::<Vec<_>>().join(" ");
                if t.starts_with(char::is_whitespace) {
                    push_space(out);
                }
                let nonempty = !joined.is_empty();
                if nonempty {
                    out.push(Pc::Word { w: self.fonts.width_face(&joined, s.font_size, s.face()), t: joined, node: k });
                }
                if t.ends_with(char::is_whitespace) && nonempty {
                    push_space(out);
                }
                return;
            }
            if t.starts_with(char::is_whitespace) {
                push_space(out);
            }
            let mut first = true;
            for wd in t.split_whitespace() {
                if !first {
                    push_space(out);
                }
                first = false;
                out.push(Pc::Word { t: wd.to_string(), w: self.fonts.width_face(wd, s.font_size, s.face()), node: k });
            }
            if t.ends_with(char::is_whitespace) && !first {
                push_space(out);
            }
            return;
        }
        let s = &st[k];
        if s.out_of_flow() {
            self.push_abs(k, 0.0, 0.0);
            return;
        }
        if self.dom[k].tag == "br" {
            out.push(Pc::Br);
            return;
        }
        if s.display == Disp::Inline && !self.replaced(k) {
            let (m, _, p, b) = self.edges(k, cw);
            out.push(Pc::Open(k, m[3] + b[3] + p[3]));
            for c in self.kids(k) {
                self.collect_inline(c, cw, out);
            }
            out.push(Pc::Close(k, m[1] + b[1] + p[1]));
            return;
        }
        let (m, ..) = self.edges(k, cw);
        let w = if let Some(w) = self.spec_w(k, Some(cw)) {
            w
        } else if self.replaced(k) {
            let (iw, ih) = self.replaced_size(k, Some(cw));
            let w = match (s.height.resolve(self.run_ch), iw > 0.0 && ih > 0.0) {
                (Some(h), true) => h * iw / ih,
                _ => iw,
            };
            self.clamp_w(k, self.bw(k, w, cw), Some(cw))
        } else {
            let f = self.fit(k, cw - m[1] - m[3]);
            self.clamp_w(k, f, Some(cw))
        };
        let rch = self.run_ch;
        let h = self.measure(k, w, None, cw, rch);
        self.run_ch = rch;
        out.push(Pc::Atom { node: k, w, h, m });
    }

    pub(super) fn inline_run(&mut self, blk: usize, items: &[usize], cx: f32, cy: f32, cw: f32, clamp: u32) -> f32 {
        let rch = self.run_ch;
        let st = self.st;
        let mut pcs = vec![];
        for &k in items {
            self.collect_inline(k, cw, &mut pcs);
        }
        if !pcs.iter().any(|p| matches!(p, Pc::Word { .. } | Pc::Atom { .. } | Pc::Br)) {
            // пустые строчные элементы: точка без размера
            if !self.measure {
                for p in &pcs {
                    if let Pc::Open(k, _) = p {
                        self.rects[*k] = Some(Rect { x: cx, y: cy, w: 0.0, h: 0.0 });
                        self.placed.push(*k);
                    }
                }
            }
            return 0.0;
        }
        let strut = st[blk].lh();
        let pw = |p: &Pc| match p {
            Pc::Word { w, .. } | Pc::Space { w } => *w,
            Pc::Atom { w, m, .. } => w + m[1] + m[3],
            Pc::Open(_, e) | Pc::Close(_, e) => *e,
            Pc::Br => 0.0,
        };
        // разбивка на строки: (начало, конец, ширина)
        let mut lines: Vec<(usize, usize, f32)> = vec![];
        let (mut start, mut x) = (0usize, 0.0f32);
        let nowrap = st[blk].nowrap;
        let mut i = 0;
        while i < pcs.len() {
            let mut w = pw(&pcs[i]);
            match &pcs[i] {
                Pc::Br => {
                    lines.push((start, i + 1, x));
                    start = i + 1;
                    x = 0.0;
                    i += 1;
                    continue;
                }
                Pc::Space { .. } if x == 0.0 => {
                    i += 1;
                    continue;
                }
                _ => {}
            }
            let breakable = !nowrap && matches!(pcs[i], Pc::Word { .. } | Pc::Atom { .. });
            let mut split = false;
            if breakable && x > 0.0 && x + w > cw + 0.01 {
                // break-all: сначала заполняем остаток строки началом слова
                if let Some(w2) = self.split_word(&mut pcs, i, cw - x, false) {
                    w = w2;
                    split = true;
                } else {
                    let mut lw = x;
                    if let Some(Pc::Space { w: sw }) =
                        pcs[..i].iter().rev().find(|p| !matches!(p, Pc::Open(..) | Pc::Close(..)))
                    {
                        lw -= sw;
                    }
                    lines.push((start, i, lw));
                    start = i;
                    x = 0.0;
                }
            }
            // слово шире целой строки: рвём, если разрешено
            if breakable && !split && x == 0.0 && w > cw + 0.01 {
                if let Some(w2) = self.split_word(&mut pcs, i, cw, true) {
                    w = w2;
                }
            }
            x += w;
            i += 1;
        }
        if start < pcs.len() {
            let mut lw = x;
            if let Some(Pc::Space { w: sw }) = pcs.last() {
                lw -= sw;
            }
            lines.push((start, pcs.len(), lw));
        }
        if clamp > 0 && lines.len() > clamp as usize {
            lines.truncate(clamp as usize);
        }
        let mut y = cy;
        let mut total = 0.0;
        let mut boxes: HashMap<usize, (f32, f32, f32, f32)> = HashMap::new();
        let mut open: Vec<usize> = vec![];
        let align = st[blk].text_align;
        for &(a, b, lw) in &lines {
            let mut lh = strut;
            for p in &pcs[a..b] {
                match p {
                    Pc::Word { node, .. } => lh = lh.max(st[*node].lh()),
                    Pc::Atom { h, m, .. } => lh = lh.max(h + m[0] + m[2]),
                    _ => {}
                }
            }
            let mut x = cx
                + match align {
                    1 | 3 => ((cw - lw) / 2.0).max(0.0),
                    2 => (cw - lw).max(0.0),
                    _ => 0.0,
                };
            // text-align: justify — растягиваем межсловные пробелы, кроме последней строки и строки с переносом
            let gap = if align == 4 && b > a && b < pcs.len() && !matches!(pcs[b - 1], Pc::Br) {
                let is_word = |p: &Pc| matches!(p, Pc::Word { .. } | Pc::Atom { .. });
                match (pcs[a..b].iter().position(is_word), pcs[a..b].iter().rposition(is_word)) {
                    (Some(f), Some(l)) if l > f => {
                        let n = pcs[a + f..a + l].iter().filter(|p| matches!(p, Pc::Space { .. })).count();
                        if n > 0 { ((cw - lw) / n as f32).max(0.0) } else { 0.0 }
                    }
                    _ => 0.0,
                }
            } else {
                0.0
            };
            let mut at_start = true;
            for p in &pcs[a..b] {
                match p {
                    Pc::Space { w } => {
                        if at_start {
                            continue;
                        }
                        x += w + gap;
                    }
                    Pc::Word { t, w, node } => {
                        at_start = false;
                        let th = st[*node].lh();
                        let ty = y + (lh - th) / 2.0;
                        if !self.measure {
                            self.texts.push(TextFrag { node: *node, x, y: ty, w: *w, h: th, text: t.clone() });
                        }
                        for &o in &open {
                            let e = boxes.entry(o).or_insert((x, ty, x + w, ty + th));
                            e.0 = e.0.min(x);
                            e.1 = e.1.min(ty);
                            e.2 = e.2.max(x + w);
                            e.3 = e.3.max(ty + th);
                        }
                        x += w;
                    }
                    Pc::Atom { node, w, h, m } => {
                        at_start = false;
                        let ay = y + lh - h - m[2];
                        if !self.measure {
                            self.layout(*node, x + m[3], ay, *w, None, cw, rch);
                            self.run_ch = rch;
                        }
                        for &o in &open {
                            let e = boxes.entry(o).or_insert((x, ay, x + w, ay + h));
                            e.0 = e.0.min(x);
                            e.1 = e.1.min(ay);
                            e.2 = e.2.max(x + w + m[1] + m[3]);
                            e.3 = e.3.max(ay + h);
                        }
                        x += w + m[1] + m[3];
                    }
                    Pc::Open(k, e) => {
                        open.push(*k);
                        boxes.entry(*k).or_insert((x, y, x, y + st[*k].lh().min(lh)));
                        x += e;
                    }
                    Pc::Close(k, e) => {
                        x += e;
                        if let Some(e2) = boxes.get_mut(k) {
                            e2.2 = e2.2.max(x);
                        }
                        open.retain(|o| o != k);
                    }
                    Pc::Br => {}
                }
            }
            y += lh;
            total += lh;
        }
        if !self.measure {
            for (k, (x0, y0, x1, y1)) in boxes {
                self.rects[k] = Some(Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 });
                self.placed.push(k);
            }
        }
        total
    }

    /// Режет слово `pcs[i]`: слева остаётся начало шириной не больше `room`, остаток встаёт следующим элементом.
    /// `wide` — слово уже стоит в начале строки, но шире неё (тогда годится `overflow-wrap`, не только `break-all`).
    /// Возвращает ширину оставшегося начала или `None`, если резать нельзя или нечем.
    fn split_word(&self, pcs: &mut Vec<Pc>, i: usize, room: f32, wide: bool) -> Option<f32> {
        let Pc::Word { t, node, .. } = &pcs[i] else { return None };
        let s = &self.st[*node];
        if !(s.break_all || (wide && s.break_word)) || s.pre {
            return None;
        }
        let chars: Vec<(usize, char)> = t.char_indices().collect();
        let width = |n: usize| {
            let end = chars.get(n).map_or(t.len(), |c| c.0);
            self.fonts.width_face(&t[..end], s.font_size, s.face())
        };
        // наибольшее число букв, помещающихся в `room` (бинарный поиск по ширине начала)
        let (mut lo, mut hi) = (0usize, chars.len());
        while lo < hi {
            let mid = (lo + hi + 1) / 2;
            if width(mid) <= room + 0.01 {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        // в начале строки надо оставить хотя бы одну букву, иначе зацикливаемся
        let n = if wide { lo.max(1) } else { lo };
        if n == 0 || n >= chars.len() {
            return None;
        }
        let at = chars[n].0;
        let (head, tail) = (t[..at].to_string(), t[at..].to_string());
        let (hw, tw) = (width(n), self.fonts.width_face(&tail, s.font_size, s.face()));
        let node = *node;
        pcs[i] = Pc::Word { t: head, w: hw, node };
        pcs.insert(i + 1, Pc::Word { t: tail, w: tw, node });
        Some(hw)
    }

    pub(super) fn text_h(&mut self, k: usize, w: f32) -> f32 {
        let old = self.measure;
        self.measure = true;
        let p = self.dom[k].parent;
        let h = self.inline_run(p, &[k], 0.0, 0.0, w, 0);
        self.measure = old;
        h
    }
}
