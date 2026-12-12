//! Flex-контейнеры.

use super::*;

impl<'a> L<'a> {
    pub(super) fn flex(&mut self, n: usize, cx: f32, cy: f32, cw: f32, ch: Option<f32>) -> f32 {
        let st = self.st;
        let s = &st[n];
        let row = !s.column;
        let mut items: Vec<usize> = vec![];
        for k in self.kids(n) {
            if self.blank(k) {
                continue;
            }
            if !self.is_text(k) && st[k].out_of_flow() {
                self.push_abs(k, cx, cy);
                continue;
            }
            items.push(k);
        }
        items.sort_by_key(|&k| if self.is_text(k) { 0 } else { st[k].order });
        let gm = if row { s.gap_col.or0(cw) } else { s.gap_row.resolve(ch).unwrap_or(0.0) };
        let gc = if row { s.gap_row.resolve(ch).unwrap_or(0.0) } else { s.gap_col.or0(cw) };
        let avail = if row { Some(cw) } else { ch };
        struct It {
            k: usize,
            m: [f32; 4],
            ma: [bool; 4],
            basis: f32,
            min: f32,
            max: f32,
            main: f32,
            cross: f32,
            frozen: bool,
            text: bool,
        }
        let mut its: Vec<It> = vec![];
        for &k in &items {
            let text = self.is_text(k);
            let (m, ma, ..) = self.edges(k, cw);
            let ks = &st[k];
            let stretch = (if ks.align_self == 255 { s.align_items } else { ks.align_self }) == 0;
            let cross_w = |me: &mut Self| -> f32 {
                if text {
                    me.fit(k, cw)
                } else if let Some(w) = me.spec_w(k, Some(cw)) {
                    w
                } else if stretch && !ma[1] && !ma[3] {
                    me.clamp_w(k, cw - m[1] - m[3], Some(cw))
                } else {
                    let f = me.fit(k, cw - m[1] - m[3]);
                    me.clamp_w(k, f, Some(cw))
                }
            };
            let basis = if text {
                None
            } else {
                match &ks.basis {
                    Val::Auto => {
                        if row {
                            self.spec_w(k, Some(cw))
                        } else {
                            self.spec_h(k, cw, ch)
                        }
                    }
                    Val::Content => None,
                    b => b.resolve(avail).map(|v| if row { self.bw(k, v, cw) } else { self.bh(k, v, cw) }),
                }
            };
            let basis = match basis {
                Some(b) => b,
                None => {
                    if row {
                        if text {
                            self.text_widths(k).1
                        } else if self.replaced(k) {
                            let (iw, ih) = self.replaced_size(k, None);
                            let w = match (ks.height.resolve(ch), iw > 0.0 && ih > 0.0) {
                                (Some(h), true) => self.bh(k, h, cw) * iw / ih,
                                _ => iw,
                            };
                            self.bw(k, w, cw)
                        } else {
                            self.intrinsic(k, true)
                        }
                    } else {
                        let w = cross_w(self);
                        if text {
                            self.text_h(k, w)
                        } else {
                            self.measure(k, w, None, cw, ch)
                        }
                    }
                }
            };
            let (min, max) = if text {
                (if row { self.text_widths(k).0 } else { 0.0 }, f32::INFINITY)
            } else if row {
                let mn = match ks.min_w.resolve(Some(cw)) {
                    Some(v) => self.bw(k, v, cw),
                    None => {
                        if ks.overflow_hidden || !ks.min_w.is_auto() {
                            0.0
                        } else {
                            let c = self.intrinsic(k, false);
                            match self.spec_w(k, Some(cw)) {
                                Some(sw) => c.min(sw),
                                None => c,
                            }
                        }
                    }
                };
                (mn, ks.max_w.resolve(Some(cw)).map(|v| self.bw(k, v, cw)).unwrap_or(f32::INFINITY))
            } else {
                let mn = match ks.min_h.resolve(ch) {
                    Some(v) => self.bh(k, v, cw),
                    None => {
                        if ks.overflow_hidden || !ks.min_h.is_auto() {
                            0.0
                        } else {
                            let w = cross_w(self);
                            let c = self.measure(k, w, None, cw, None);
                            match self.spec_h(k, cw, ch) {
                                Some(sh) => c.min(sh),
                                None => c,
                            }
                        }
                    }
                };
                (mn, ks.max_h.resolve(ch).map(|v| self.bh(k, v, cw)).unwrap_or(f32::INFINITY))
            };
            its.push(It {
                k,
                m,
                ma,
                basis,
                min,
                max: max.max(min),
                main: basis.max(min).min(max.max(min)),
                cross: 0.0,
                frozen: false,
                text,
            });
        }
        let mm = |it: &It| if row { it.m[1] + it.m[3] } else { it.m[0] + it.m[2] };
        // строки
        let mut lines: Vec<(usize, usize)> = vec![];
        if s.wrap && avail.is_some() {
            let a = avail.unwrap();
            let (mut st0, mut acc) = (0, 0.0);
            for i in 0..its.len() {
                let w = its[i].main + mm(&its[i]);
                if i > st0 && acc + gm + w > a + 0.01 {
                    lines.push((st0, i));
                    st0 = i;
                    acc = w;
                } else {
                    acc += if i > st0 { gm + w } else { w };
                }
            }
            if st0 < its.len() || its.is_empty() {
                lines.push((st0, its.len()));
            }
        } else {
            lines.push((0, its.len()));
        }
        // гибкие размеры
        if let Some(a) = avail {
            for &(l0, l1) in &lines {
                let line = &mut its[l0..l1];
                let gaps = gm * (line.len().max(1) - 1) as f32;
                let hyp: f32 = line.iter().map(|it| it.main + mm(it)).sum::<f32>() + gaps;
                let grow = hyp < a;
                for it in line.iter_mut() {
                    let f = if grow { st[it.k].grow } else { st[it.k].shrink };
                    let f = if it.text {
                        if grow {
                            0.0
                        } else {
                            1.0
                        }
                    } else {
                        f
                    };
                    it.frozen = f == 0.0 || (grow && it.basis > it.main) || (!grow && it.basis < it.main);
                    if !it.frozen {
                        it.main = it.basis;
                    }
                }
                for _ in 0..12 {
                    if line.iter().all(|it| it.frozen) {
                        break;
                    }
                    let used: f32 =
                        line.iter().map(|it| (if it.frozen { it.main } else { it.basis }) + mm(it)).sum::<f32>() + gaps;
                    let mut free = a - used;
                    let fac = |it: &It| {
                        if it.text {
                            if grow {
                                0.0
                            } else {
                                it.basis
                            }
                        } else if grow {
                            st[it.k].grow
                        } else {
                            st[it.k].shrink * it.basis
                        }
                    };
                    let total: f32 = line.iter().filter(|it| !it.frozen).map(|it| fac(it)).sum();
                    if grow {
                        let gsum: f32 = line.iter().filter(|it| !it.frozen).map(|it| fac(it)).sum();
                        if gsum < 1.0 {
                            free *= gsum.max(0.0);
                        }
                    }
                    let mut viol = 0.0;
                    let mut tgt: Vec<(usize, f32, f32)> = vec![];
                    for (i, it) in line.iter().enumerate() {
                        if it.frozen {
                            continue;
                        }
                        let t = if total > 0.0 { it.basis + free * fac(it) / total } else { it.basis };
                        let c = t.max(it.min).min(it.max);
                        viol += c - t;
                        tgt.push((i, t, c));
                    }
                    for &(i, t, c) in &tgt {
                        let it = &mut line[i];
                        it.main = c;
                        if viol.abs() < 0.01 || (viol > 0.0 && c > t) || (viol < 0.0 && c < t) {
                            it.frozen = true;
                        }
                    }
                }
            }
        }
        // поперечные размеры
        let mut line_cross: Vec<f32> = vec![];
        for &(l0, l1) in &lines {
            let mut lc = 0.0f32;
            for i in l0..l1 {
                let k = its[i].k;
                let m = its[i].m;
                let c = if its[i].text {
                    if row {
                        self.text_h(k, its[i].main)
                    } else {
                        self.fit(k, cw)
                    }
                } else if row {
                    self.measure(k, its[i].main, None, cw, ch)
                } else {
                    let stretch = (if st[k].align_self == 255 { s.align_items } else { st[k].align_self }) == 0;
                    if let Some(w) = self.spec_w(k, Some(cw)) {
                        w
                    } else if stretch && !its[i].ma[1] && !its[i].ma[3] {
                        self.clamp_w(k, cw - m[1] - m[3], Some(cw))
                    } else {
                        let f = self.fit(k, cw - m[1] - m[3]);
                        self.clamp_w(k, f, Some(cw))
                    }
                };
                its[i].cross = c;
                lc = lc.max(c + if row { m[0] + m[2] } else { m[1] + m[3] });
            }
            line_cross.push(lc);
        }
        let cross_avail = if row { ch } else { Some(cw) };
        if lines.len() == 1 {
            if let Some(c) = cross_avail {
                line_cross[0] = c;
            }
        }
        // расстановка
        let mut cpos = 0.0f32;
        let mut main_used_max = 0.0f32;
        for (li, &(l0, l1)) in lines.iter().enumerate() {
            let lc = line_cross[li];
            let cnt = l1 - l0;
            let used: f32 = its[l0..l1].iter().map(|it| it.main + mm(it)).sum::<f32>() + gm * (cnt.max(1) - 1) as f32;
            main_used_max = main_used_max.max(used);
            let total = avail.unwrap_or(used);
            let mut free = total - used;
            let autos: usize =
                its[l0..l1]
                    .iter()
                    .map(|it| {
                        if row {
                            it.ma[1] as usize + it.ma[3] as usize
                        } else {
                            it.ma[0] as usize + it.ma[2] as usize
                        }
                    })
                    .sum();
            let per_auto = if autos > 0 && free > 0.0 {
                let v = free / autos as f32;
                free = 0.0;
                v
            } else {
                0.0
            };
            let (mut pos, between) = match s.justify {
                2 => (free, 0.0),
                3 => (free / 2.0, 0.0),
                4 if free > 0.0 && cnt > 1 => (0.0, free / (cnt - 1) as f32),
                5 if free > 0.0 => (free / cnt as f32 / 2.0, free / cnt as f32),
                6 if free > 0.0 => (free / (cnt + 1) as f32, free / (cnt + 1) as f32),
                _ => (0.0, 0.0),
            };
            for i in l0..l1 {
                let k = its[i].k;
                let m = its[i].m;
                let ma = its[i].ma;
                let (mb, me) = if row {
                    (m[3] + if ma[3] { per_auto } else { 0.0 }, m[1] + if ma[1] { per_auto } else { 0.0 })
                } else {
                    (m[0] + if ma[0] { per_auto } else { 0.0 }, m[2] + if ma[2] { per_auto } else { 0.0 })
                };
                let main_pos = pos + mb;
                let mainv = its[i].main;
                pos += mb + mainv + me + gm + between;
                let al = if self.is_text(k) {
                    s.align_items
                } else if st[k].align_self == 255 {
                    s.align_items
                } else {
                    st[k].align_self
                };
                let (cb_, ce) = if row { (m[0], m[2]) } else { (m[3], m[1]) };
                let (cab, cae) = if row { (ma[0], ma[2]) } else { (ma[3], ma[1]) };
                let mut cross = its[i].cross;
                let auto_cross = if row { st[k].height.is_auto() } else { st[k].width.is_auto() };
                if al == 0 && !cab && !cae && auto_cross && !its[i].text {
                    cross = if row {
                        self.clamp_h(k, lc - cb_ - ce, cw, ch)
                    } else {
                        self.clamp_w(k, lc - cb_ - ce, Some(cw))
                    };
                }
                let cfree = lc - cross - cb_ - ce;
                let coff = if cab && cae {
                    cb_ + cfree / 2.0
                } else if cab {
                    cb_ + cfree
                } else if cae {
                    cb_
                } else {
                    match al {
                        2 => lc - cross - ce,
                        3 => cb_ + cfree / 2.0,
                        _ => cb_,
                    }
                };
                let mut mp = main_pos;
                if s.reverse {
                    mp = total - main_pos - mainv;
                }
                let (x, y, w, hf) = if row {
                    (
                        cx + mp,
                        cy + cpos + coff,
                        mainv,
                        if al == 0 && auto_cross && !cab && !cae { Some(cross) } else { None },
                    )
                } else {
                    (cx + cpos + coff, cy + mp, cross, Some(mainv))
                };
                if its[i].text {
                    if !self.measure {
                        self.inline_run(n, &[k], x, y, w, 0);
                    }
                } else {
                    self.layout(k, x, y, w, hf, cw, ch);
                }
            }
            cpos += lc + gc;
        }
        if row {
            line_cross.iter().sum::<f32>() + gc * (lines.len().max(1) - 1) as f32
        } else {
            ch.unwrap_or(main_used_max)
        }
    }
}
