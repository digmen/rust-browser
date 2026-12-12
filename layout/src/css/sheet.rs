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
        self.rules.push(Rule { sel, spec, order: self.order, origin, pseudo, decls, anc });
        self.order += 1;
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
