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

/// Арабские буквы: (код, [изолированная, конечная, начальная, срединная], соединяется ли с следующей).
/// Формы из Arabic Presentation Forms-B (U+FE70–U+FEFF). Буквы, которые не соединяются назад, имеют одинаковые формы.
const ARABIC: &[(u32, [u32; 4], bool)] = &[
    (0x621, [0xFE80, 0xFE80, 0xFE80, 0xFE80], false),
    (0x622, [0xFE81, 0xFE82, 0xFE81, 0xFE82], false),
    (0x623, [0xFE83, 0xFE84, 0xFE83, 0xFE84], false),
    (0x624, [0xFE85, 0xFE86, 0xFE85, 0xFE86], false),
    (0x625, [0xFE87, 0xFE88, 0xFE87, 0xFE88], false),
    (0x626, [0xFE89, 0xFE8A, 0xFE8B, 0xFE8C], true),
    (0x627, [0xFE8D, 0xFE8E, 0xFE8D, 0xFE8E], false),
    (0x628, [0xFE8F, 0xFE90, 0xFE91, 0xFE92], true),
    (0x629, [0xFE93, 0xFE94, 0xFE93, 0xFE94], false),
    (0x62A, [0xFE95, 0xFE96, 0xFE97, 0xFE98], true),
    (0x62B, [0xFE99, 0xFE9A, 0xFE9B, 0xFE9C], true),
    (0x62C, [0xFE9D, 0xFE9E, 0xFE9F, 0xFEA0], true),
    (0x62D, [0xFEA1, 0xFEA2, 0xFEA3, 0xFEA4], true),
    (0x62E, [0xFEA5, 0xFEA6, 0xFEA7, 0xFEA8], true),
    (0x62F, [0xFEA9, 0xFEAA, 0xFEA9, 0xFEAA], false),
    (0x630, [0xFEAB, 0xFEAC, 0xFEAB, 0xFEAC], false),
    (0x631, [0xFEAD, 0xFEAE, 0xFEAD, 0xFEAE], false),
    (0x632, [0xFEAF, 0xFEB0, 0xFEAF, 0xFEB0], false),
    (0x633, [0xFEB1, 0xFEB2, 0xFEB3, 0xFEB4], true),
    (0x634, [0xFEB5, 0xFEB6, 0xFEB7, 0xFEB8], true),
    (0x635, [0xFEB9, 0xFEBA, 0xFEBB, 0xFEBC], true),
    (0x636, [0xFEBD, 0xFEBE, 0xFEBF, 0xFEC0], true),
    (0x637, [0xFEC1, 0xFEC2, 0xFEC3, 0xFEC4], true),
    (0x638, [0xFEC5, 0xFEC6, 0xFEC7, 0xFEC8], true),
    (0x639, [0xFEC9, 0xFECA, 0xFECB, 0xFECC], true),
    (0x63A, [0xFECD, 0xFECE, 0xFECF, 0xFED0], true),
    (0x640, [0x640, 0x640, 0x640, 0x640], true),
    (0x641, [0xFED1, 0xFED2, 0xFED3, 0xFED4], true),
    (0x642, [0xFED5, 0xFED6, 0xFED7, 0xFED8], true),
    (0x643, [0xFED9, 0xFEDA, 0xFEDB, 0xFEDC], true),
    (0x644, [0xFEDD, 0xFEDE, 0xFEDF, 0xFEE0], true),
    (0x645, [0xFEE1, 0xFEE2, 0xFEE3, 0xFEE4], true),
    (0x646, [0xFEE5, 0xFEE6, 0xFEE7, 0xFEE8], true),
    (0x647, [0xFEE9, 0xFEEA, 0xFEEB, 0xFEEC], true),
    (0x648, [0xFEED, 0xFEEE, 0xFEED, 0xFEEE], false),
    (0x649, [0xFEEF, 0xFEF0, 0xFEEF, 0xFEF0], false),
    (0x64A, [0xFEF1, 0xFEF2, 0xFEF3, 0xFEF4], true),
];

/// Буква из таблицы (хамза не соединяется ни с чем).
fn ar_entry(c: char) -> Option<&'static (u32, [u32; 4], bool)> {
    ARABIC.iter().find(|e| e.0 == c as u32)
}

/// Символ справа-налево: арабские блоки и их формы (цифры Арабско-Индийские — нет).
pub(super) fn is_rtl(c: char) -> bool {
    matches!(c as u32, 0x590..=0x5FF | 0x600..=0x6FF | 0x750..=0x77F | 0x7C0..=0x85F | 0xFB1D..=0xFB4F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
        && !matches!(c as u32, 0x660..=0x669 | 0x6F0..=0x6F9)
}

/// Буква соединяется с предыдущей или следующей (хамза — нет).
fn joins(c: char) -> bool {
    c != '\u{621}' && ar_entry(c).is_some()
}

/// Арабская строка без пробелов: контекстные формы (изолированная, конечная, начальная, срединная),
/// лям-алеф как лигатура. Результат — в логическом порядке.
fn shape_run(run: &[char]) -> Vec<char> {
    let n = run.len();
    let mut out = Vec::with_capacity(n);
    let mut i = 0;
    while i < n {
        let c = run[i];
        let Some(e) = ar_entry(c) else {
            out.push(c);
            i += 1;
            continue;
        };
        let prev = i > 0 && joins(c) && ar_entry(run[i - 1]).is_some_and(|p| p.2);
        if c == '\u{644}' && i + 1 < n {
            let lig = match run[i + 1] as u32 {
                0x622 => Some((0xFEF5u32, 0xFEF6u32)),
                0x623 => Some((0xFEF7, 0xFEF8)),
                0x625 => Some((0xFEF9, 0xFEFA)),
                0x627 => Some((0xFEFB, 0xFEFC)),
                _ => None,
            };
            if let Some((iso, fin)) = lig {
                out.push(char::from_u32(if prev { fin } else { iso }).unwrap_or(c));
                i += 2;
                continue;
            }
        }
        let next = e.2 && i + 1 < n && joins(run[i + 1]);
        let form = match (prev, next) {
            (false, false) => 0,
            (true, false) => 1,
            (false, true) => 2,
            (true, true) => 3,
        };
        out.push(char::from_u32(e.1[form]).unwrap_or(c));
        i += 1;
    }
    out
}

/// Скобки зеркалятся, когда стоят внутри строки справа-налево.
fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        _ => c,
    }
}

/// Слово с арабскими и ивритскими буквами → визуальный порядок слева направо. Куски переставляются, только если
/// абзац справа налево (`base_rtl`): в абзаце слева направо куски идут в логическом порядке, а справа-налево
/// кусок пишется задом наперёд от логического; латиница, цифры и знаки остаются как есть.
fn shape_word(w: &[char], base_rtl: bool) -> Vec<char> {
    let mut runs: Vec<(bool, Vec<char>)> = vec![];
    for &c in w {
        let r = is_rtl(c);
        if let Some((k, v)) = runs.last_mut() {
            if *k == r {
                v.push(c);
                continue;
            }
        }
        runs.push((r, vec![c]));
    }
    let mut out = Vec::with_capacity(w.len());
    let order: Vec<&(bool, Vec<char>)> = if base_rtl { runs.iter().rev().collect() } else { runs.iter().collect() };
    for (rtl, run) in order {
        if *rtl {
            let mut s = shape_run(run);
            s.reverse();
            out.extend(s);
        } else if base_rtl && run.len() == 1 {
            out.push(mirror(run[0]));
        } else {
            out.extend(run.iter().copied());
        }
    }
    out
}

fn push_word(word: &mut Vec<char>, out: &mut String, base_rtl: bool) {
    if word.iter().any(|&c| is_rtl(c)) {
        out.extend(shape_word(&word[..], base_rtl));
    } else {
        out.extend(word.iter());
    }
    word.clear();
}

/// Арабский и ивритский текст: буквы соединяются и каждое слово пишется в визуальном порядке (пробелы не трогаем).
/// Направление абзаца — по первой букве текста: справа налево, если она арабская или ивритская.
pub(super) fn shape_arabic(t: &str) -> String {
    if !t.chars().any(is_rtl) {
        return t.to_string();
    }
    let base_rtl = t.chars().find(|c| c.is_alphabetic()).is_some_and(is_rtl);
    let mut out = String::with_capacity(t.len());
    let mut word: Vec<char> = Vec::new();
    for c in t.chars() {
        if c.is_whitespace() {
            push_word(&mut word, &mut out, base_rtl);
            out.push(c);
        } else {
            word.push(c);
        }
    }
    push_word(&mut word, &mut out, base_rtl);
    out
}

/// Содержимое строчного бокса (content area) по метрикам шрифта: как в Chrome, а не по метрикам семейства окна.
/// Для шрифта по умолчанию (Helvetica/Times-правило, см. `Style::lh`) подъём берётся с той же поправкой +15%,
/// что и для line-height: normal, поэтому сумма подъёма и спуска совпадает с нормальной высотой строки.
fn content_area(s: &Style) -> (f32, f32) {
    if s.fam == crate::layout::FAM_DEFAULT && s.helv {
        let fs = s.font_size;
        let d = (fs * 0.230).round();
        let h = (fs * 0.770).round() + d;
        return ((fs * 0.770).round() + (h * 0.15 + 0.5).floor(), d);
    }
    s.ascent_descent()
}

/// Строка справа налево: первая буква абзаца арабская.
fn para_rtl(pcs: &[Pc]) -> bool {
    for p in pcs {
        if let Pc::Word { t, .. } = p {
            if let Some(c) = t.chars().find(|c| c.is_alphabetic()) {
                return is_rtl(c);
            }
        }
    }
    false
}

impl<'a> L<'a> {
    pub(super) fn collect_inline(&mut self, k: usize, cw: f32, out: &mut Vec<Pc>) {
        let st = self.st;
        if self.is_text(k) {
            let s = &st[k];
            let shown = shape_arabic(&transform_text(&self.dom[k].text, s.text_transform));
            let t: &String = &shown;
            let sp = self.fonts.width_ls(" ", s.font_size, s.face(), s.letter_spacing);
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
                            w: self.fonts.width_ls(line, s.font_size, s.face(), s.letter_spacing),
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
                    out.push(Pc::Word { w: self.fonts.width_ls(&joined, s.font_size, s.face(), s.letter_spacing), t: joined, node: k });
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
                out.push(Pc::Word { t: wd.to_string(), w: self.fonts.width_ls(wd, s.font_size, s.face(), s.letter_spacing), node: k });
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

    /// Строки текста на высоте cy в блоке шириной cw; `fl` — плавающие, каждая строка сужается по своей высоте.
    pub(super) fn inline_run(
        &mut self,
        blk: usize,
        items: &[usize],
        cx: f32,
        cy: f32,
        cw: f32,
        clamp: u32,
        fl: &[super::block::Flo],
    ) -> f32 {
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
        let pw = |p: &Pc| match p {
            Pc::Word { w, .. } | Pc::Space { w } => *w,
            Pc::Atom { w, m, .. } => w + m[1] + m[3],
            Pc::Open(_, e) | Pc::Close(_, e) => *e,
            Pc::Br => 0.0,
        };
        // разбивка на строки: (начало, конец, ширина)
        // (начало, конец, ширина, сдвиг слева от плавающих, доступная ширина)
        let mut lines: Vec<(usize, usize, f32, f32, f32)> = vec![];
        let strut = st[blk].lh();
        let span = |n: usize| {
            let (l, r) = super::block::float_span(fl, cy + n as f32 * strut, cx, cw);
            (l - cx, (r - l).max(20.0))
        };
        let (mut start, mut x) = (0usize, 0.0f32);
        let (mut off, mut cwl) = span(0);
        let nowrap = st[blk].nowrap;
        let mut i = 0;
        while i < pcs.len() {
            let mut w = pw(&pcs[i]);
            match &pcs[i] {
                Pc::Br => {
                    lines.push((start, i + 1, x, off, cwl));
                    (off, cwl) = span(lines.len());
                    start = i + 1;
                    x = 0.0;
                    i += 1;
                    continue;
                }
                // пробел в начале строки не занимает места (перед ним могут стоять только открывающие поля элементов)
                Pc::Space { .. }
                    if pcs[start..i].iter().all(|q| matches!(q, Pc::Open(..) | Pc::Close(..) | Pc::Space { .. })) =>
                {
                    i += 1;
                    continue;
                }
                _ => {}
            }
            let breakable = !nowrap && matches!(pcs[i], Pc::Word { .. } | Pc::Atom { .. });
            let mut split = false;
            if breakable && x > 0.0 && x + w > cwl + 0.01 {
                // break-all: сначала заполняем остаток строки началом слова
                if let Some(w2) = self.split_word(&mut pcs, i, cwl - x, false) {
                    w = w2;
                    split = true;
                } else {
                    let mut lw = x;
                    if let Some(Pc::Space { w: sw }) =
                        pcs[..i].iter().rev().find(|p| !matches!(p, Pc::Open(..) | Pc::Close(..)))
                    {
                        lw -= sw;
                    }
                    lines.push((start, i, lw, off, cwl));
                    (off, cwl) = span(lines.len());
                    start = i;
                    x = 0.0;
                }
            }
            // слово шире целой строки: рвём, если разрешено
            if breakable && !split && x == 0.0 && w > cwl + 0.01 {
                if let Some(w2) = self.split_word(&mut pcs, i, cwl, true) {
                    w = w2;
                }
            }
            x += w;
            i += 1;
        }
        if start < pcs.len() {
            let mut lw = x;
            // пробелы в конце строки не учитываются, даже если за ними стоят закрывающие поля элемента
            if let Some(Pc::Space { w: sw }) =
                pcs[start..].iter().rev().find(|q| !matches!(q, Pc::Open(..) | Pc::Close(..)))
            {
                lw -= sw;
            }
            lines.push((start, pcs.len(), lw, off, cwl));
        }
        if clamp > 0 && lines.len() > clamp as usize {
            lines.truncate(clamp as usize);
        }
        // арабский абзац: порядок слов в строке справа налево (концевой перенос строки не трогаем)
        let rtl = para_rtl(&pcs);
        if rtl {
            for &(a, b, ..) in &lines {
                let end = if b > a && matches!(pcs[b - 1], Pc::Br) { b - 1 } else { b };
                pcs[a..end].reverse();
                for p in &mut pcs[a..end] {
                    *p = match std::mem::replace(p, Pc::Br) {
                        Pc::Open(k, w) => Pc::Close(k, w),
                        Pc::Close(k, w) => Pc::Open(k, w),
                        o => o,
                    };
                }
            }
        }
        let mut y = cy;
        let mut total = 0.0;
        let mut boxes: HashMap<usize, (f32, f32, f32, f32)> = HashMap::new();
        let mut open: Vec<usize> = vec![];
        let align = st[blk].text_align;
        for &(a, b, lw, off, aw) in &lines {
            // строка по базовой линии: strut блока и слова дают подъём над линией и спуск под ней
            let (mut up, mut down) = st[blk].above_below();
            let mut atom_h = 0.0f32;
            for p in &pcs[a..b] {
                match p {
                    Pc::Word { node, .. } => {
                        let (u, d) = st[*node].above_below();
                        up = up.max(u);
                        down = down.max(d);
                    }
                    Pc::Atom { h, m, .. } => atom_h = atom_h.max(h + m[0] + m[2]),
                    _ => {}
                }
            }
            let lh = (up + down).max(atom_h);
            let base = y + up;
            let mut x = cx
                + off
                + match align {
                    1 | 3 => ((aw - lw) / 2.0).max(0.0),
                    2 => (aw - lw).max(0.0),
                    0 if rtl => (aw - lw).max(0.0),
                    _ => 0.0,
                };
            // text-align: justify — растягиваем межсловные пробелы, кроме последней строки и строки с переносом
            let gap = if align == 4 && b > a && b < pcs.len() && !matches!(pcs[b - 1], Pc::Br) {
                let is_word = |p: &Pc| matches!(p, Pc::Word { .. } | Pc::Atom { .. });
                match (pcs[a..b].iter().position(is_word), pcs[a..b].iter().rposition(is_word)) {
                    (Some(f), Some(l)) if l > f => {
                        let n = pcs[a + f..a + l].iter().filter(|p| matches!(p, Pc::Space { .. })).count();
                        if n > 0 { ((aw - lw) / n as f32).max(0.0) } else { 0.0 }
                    }
                    _ => 0.0,
                }
            } else {
                0.0
            };
            let mut at_start = true;
            for (j, p) in pcs[a..b].iter().enumerate() {
                match p {
                    Pc::Space { w } => {
                        // пробел в начале и в конце строки не рисуется и не занимает места
                        if at_start
                            || pcs[a + j + 1..b].iter().all(|q| matches!(q, Pc::Open(..) | Pc::Close(..) | Pc::Br))
                        {
                            continue;
                        }
                        x += w + gap;
                    }
                    Pc::Word { t, w, node } => {
                        at_start = false;
                        let th = st[*node].lh();
                        let ty = st[*node].paint_top_for_baseline(base);
                        let (ca, cd) = content_area(&st[*node]);
                        if !self.measure {
                            self.texts.push(TextFrag { node: *node, x, y: ty, w: *w, h: th, text: t.clone() });
                        }
                        for &o in &open {
                            let e = boxes.entry(o).or_insert((x, base - ca, x + w, base + cd));
                            e.0 = e.0.min(x);
                            e.1 = e.1.min(base - ca);
                            e.2 = e.2.max(x + w);
                            e.3 = e.3.max(base + cd);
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
                        let (ca, cd) = content_area(&st[*k]);
                        boxes.entry(*k).or_insert((x, base - ca, x, base + cd));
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
                // строчный бокс = содержимое + вертикальные поля и рамка (фон и getBoundingClientRect в Chrome их включают)
                let (_, _, p, b) = self.edges(k, cw);
                let (y0, y1) = (y0 - p[0] - b[0], y1 + p[2] + b[2]);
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
        let h = self.inline_run(p, &[k], 0.0, 0.0, w, 0, &[]);
        self.measure = old;
        h
    }
}
