//! Таблица стилей: разбор текста css в правила, индекс правил по id/class/tag.

use super::selector::parse_complex;
use super::*;

pub fn strip_comments(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find("/*") {
        o.push_str(&rest[..p]);
        match rest[p + 2..].find("*/") {
            Some(e) => rest = &rest[p + 2 + e + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    o.push_str(rest);
    o
}

impl Sheet {
    pub fn add_css(&mut self, src: &str, env: &Env, origin: u8) {
        let s = strip_comments(src);
        self.parse_rules(&s, env, origin);
    }

    fn parse_rules(&mut self, src: &str, env: &Env, origin: u8) {
        let b = src.as_bytes();
        let n = b.len();
        let mut i = 0;
        while i < n {
            let start = i;
            let mut j = i;
            let (mut paren, mut q) = (0i32, 0u8);
            while j < n {
                let c = b[j];
                if q != 0 {
                    if c == b'\\' {
                        j += 2;
                        continue;
                    }
                    if c == q {
                        q = 0;
                    }
                } else if c == b'"' || c == b'\'' {
                    q = c;
                } else if c == b'(' {
                    paren += 1;
                } else if c == b')' {
                    paren -= 1;
                } else if paren <= 0 && (c == b'{' || c == b';' || c == b'}') {
                    break;
                }
                j += 1;
            }
            if j >= n {
                break;
            }
            if b[j] != b'{' {
                i = j + 1;
                continue;
            }
            let prelude = src[start..j].trim();
            let (mut k, mut depth, mut q) = (j + 1, 1, 0u8);
            while k < n {
                let c = b[k];
                if q != 0 {
                    if c == b'\\' {
                        k += 2;
                        continue;
                    }
                    if c == q {
                        q = 0;
                    }
                } else if c == b'"' || c == b'\'' {
                    q = c;
                } else if c == b'{' {
                    depth += 1;
                } else if c == b'}' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                k += 1;
            }
            let body = &src[j + 1..k.min(n)];
            i = k + 1;
            if let Some(at) = prelude.strip_prefix('@') {
                let kw_end = at.find(|c: char| c.is_whitespace() || c == '(').unwrap_or(at.len());
                let kw = at[..kw_end].to_ascii_lowercase();
                let cond = at[kw_end..].trim();
                match kw.as_str() {
                    "media" => {
                        if media_ok(cond, env) {
                            self.parse_rules(body, env, origin)
                        }
                    }
                    "supports" => {
                        if !cond.to_ascii_lowercase().starts_with("not") {
                            self.parse_rules(body, env, origin)
                        }
                    }
                    "layer" | "container" | "document" | "-moz-document" | "scope" | "starting-style" => {
                        if kw != "starting-style" {
                            self.parse_rules(body, env, origin)
                        }
                    }
                    "font-face" => self.add_font_face(body),
                    _ => {}
                }
                continue;
            }
            let decls = Rc::new(parse_decls(body));
            if decls.is_empty() {
                continue;
            }
            for sel in split_top(prelude, b',') {
                match parse_complex(sel.trim()) {
                    Some((cx, spec, pe @ 0..=2)) => self.push(cx, spec, origin, pe, decls.clone()),
                    Some(_) => self.skipped_pe += 1,
                    None => self.bad_sel += 1,
                }
            }
        }
    }

    /// Правило @font-face. Без семейства или без пригодного src (только local()) — пропускаем.
    fn add_font_face(&mut self, body: &str) {
        let (mut family, mut src, mut weight, mut italic) = (None, Vec::new(), (400, 400), false);
        for d in parse_decls(body) {
            match d.name.as_str() {
                "font-family" => family = first_family(&d.value),
                "src" => src = parse_font_src(&d.value),
                "font-weight" => weight = parse_weight(&d.value).unwrap_or(weight),
                "font-style" => {
                    let v = d.value.to_ascii_lowercase();
                    italic = v.starts_with("italic") || v.starts_with("oblique");
                }
                _ => {}
            }
        }
        if let Some(family) = family {
            if !src.is_empty() {
                self.font_faces.push(FontFace { family, src, weight, italic });
            }
        }
    }

    fn push(&mut self, sel: Complex, spec: u32, origin: u8, pseudo: u8, decls: Rc<Vec<Decl>>) {
        let idx = self.rules.len() as u32;
        let subj = sel.parts.last().unwrap();
        let key = subj
            .iter()
            .find_map(|s| if let S::Id(v) = s { Some((0, v.clone())) } else { None })
            .or_else(|| subj.iter().find_map(|s| if let S::Class(v) = s { Some((1, v.clone())) } else { None }))
            .or_else(|| subj.iter().find_map(|s| if let S::Tag(v) = s { Some((2, v.clone())) } else { None }));
        match key {
            Some((0, v)) => self.by_id.entry(v).or_default().push(idx),
            Some((1, v)) => self.by_class.entry(v).or_default().push(idx),
            Some((_, v)) => self.by_tag.entry(v).or_default().push(idx),
            None => self.any.push(idx),
        }
        let anc = bloom::ancestor_keys(&sel);
        let local = self.scan(&sel);
        self.rules.push(Rule { sel, spec, order: self.order, origin, pseudo, decls, anc, local });
        self.order += 1;
    }

    /// Собирает имена атрибутов селектора и говорит, смотрит ли он только на элемент и его предков.
    fn scan(&mut self, sel: &Complex) -> bool {
        let mut local = sel.combs.iter().all(|c| matches!(c, b' ' | b'>'));
        for s in sel.parts.iter().flatten() {
            match s {
                S::Attr(name, ..) => self.sig_attr(name),
                S::Lang(_) => self.sig_attr("lang"),
                S::Not(l) | S::Is(l) => {
                    for cx in l {
                        local &= self.scan(cx);
                    }
                }
                S::Nth { .. } | S::Empty => local = false,
                S::NthOf { of, .. } => {
                    local = false;
                    for cx in of {
                        self.scan(cx);
                    }
                }
                S::Has(l) => {
                    local = false;
                    for (_, cx) in l {
                        self.scan(cx);
                    }
                }
                S::Tag(_) | S::Id(_) | S::Class(_) | S::Root | S::Never | S::Link | S::Checked | S::Disabled | S::Enabled => {}
            }
        }
        local
    }

    fn sig_attr(&mut self, name: &str) {
        if !self.sig_attrs.iter().any(|a| a == name) {
            self.sig_attrs.push(name.to_string());
        }
    }

    pub fn candidates(&self, nd: &Node, out: &mut Vec<u32>) {
        out.clear();
        if !nd.id.is_empty() {
            if let Some(v) = self.by_id.get(&nd.id) {
                out.extend(v);
            }
        }
        for c in &nd.classes {
            if let Some(v) = self.by_class.get(c) {
                out.extend(v);
            }
        }
        if let Some(v) = self.by_tag.get(&nd.tag) {
            out.extend(v);
        }
        out.extend(&self.any);
        out.sort_unstable();
        out.dedup();
    }
}

pub fn split_top(s: &str, sep: u8) -> Vec<&str> {
    let b = s.as_bytes();
    let (mut out, mut start, mut depth, mut q) = (vec![], 0, 0i32, 0u8);
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if q != 0 {
            if c == b'\\' {
                i += 2;
                continue;
            }
            if c == q {
                q = 0;
            }
        } else if c == b'"' || c == b'\'' {
            q = c;
        } else if c == b'(' || c == b'[' || c == b'{' {
            depth += 1;
        } else if c == b')' || c == b']' || c == b'}' {
            depth -= 1;
        } else if c == sep && depth == 0 {
            out.push(&s[start..i]);
            start = i + 1;
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

/// Первое семейство из font-family, без кавычек и в нижнем регистре.
fn first_family(v: &str) -> Option<String> {
    let parts = split_top(v, b',');
    let f = parts.first()?.trim().trim_matches(['"', '\'']).trim();
    (!f.is_empty()).then(|| f.to_ascii_lowercase())
}

/// Адреса из src: `url(...) format(...)` через запятую. local(...) и пустые адреса пропускаем.
fn parse_font_src(v: &str) -> Vec<FontSrc> {
    let mut out = Vec::new();
    for part in split_top(v, b',') {
        let p = part.trim();
        let Some(u) = p.find("url(") else { continue };
        let rest = &p[u + 4..];
        let Some(e) = rest.find(')') else { continue };
        let url = rest[..e].trim().trim_matches(['"', '\'']).to_string();
        if url.is_empty() {
            continue;
        }
        let format = p
            .find("format(")
            .and_then(|f| {
                let r = &p[f + 7..];
                r.find(')').map(|e| r[..e].trim().trim_matches(['"', '\'']).to_ascii_lowercase())
            })
            .unwrap_or_default();
        out.push(FontSrc { url, format });
    }
    out
}

/// font-weight правила @font-face: одно значение или диапазон «100 900».
fn parse_weight(v: &str) -> Option<(u16, u16)> {
    let mut nums = Vec::new();
    for w in v.split_whitespace() {
        let n = match w.to_ascii_lowercase().as_str() {
            "normal" => 400,
            "bold" => 700,
            other => other.parse::<f32>().ok()?.clamp(1.0, 1000.0) as u16,
        };
        nums.push(n);
    }
    match nums.as_slice() {
        [a] => Some((*a, *a)),
        [a, b, ..] => Some((*a, *b)),
        _ => None,
    }
}

pub fn parse_decls(body: &str) -> Vec<Decl> {
    let mut v = vec![];
    for part in split_top(body, b';') {
        if part.contains('{') {
            continue;
        }
        let Some(c) = part.find(':') else { continue };
        let name = part[..c].trim();
        if name.is_empty() {
            continue;
        }
        let mut val = part[c + 1..].trim().to_string();
        let mut imp = false;
        if let Some(p) = val.to_ascii_lowercase().rfind("!important") {
            if val[p + 10..].trim().is_empty() {
                imp = true;
                val = val[..p].trim().to_string();
            }
        }
        let name = if name.starts_with("--") { name.to_string() } else { name.to_ascii_lowercase() };
        v.push(Decl { name, value: val, imp });
    }
    v
}
