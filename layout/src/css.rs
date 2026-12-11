// Разбор таблиц стилей, селекторы и их проверка на элементе.
use crate::html::Node;
use std::collections::HashMap;
use std::rc::Rc;

pub struct Decl {
    pub name: String,
    pub value: String,
    pub imp: bool,
}

#[derive(Debug, Clone)]
pub enum S {
    Tag(String),
    Id(String),
    Class(String),
    Attr(String, u8, String, bool), // имя, оператор (0 есть, = ~ | ^ $ *), значение, без учёта регистра
    Not(Vec<Complex>),
    Is(Vec<Complex>),
    Nth { a: i32, b: i32, last: bool, of_type: bool },
    Empty,
    Root,
    Never,
    Link,
    Checked,
    Disabled,
    Enabled,
}
#[derive(Debug, Clone)]
pub struct Complex {
    pub parts: Vec<Vec<S>>,
    pub combs: Vec<u8>,
}

pub struct Rule {
    pub sel: Complex,
    pub spec: u32,
    pub order: u32,
    pub origin: u8,
    pub decls: Rc<Vec<Decl>>,
}

pub struct Env {
    pub vw: f32,
    pub vh: f32,
    pub dpr: f32,
}

#[derive(Default)]
pub struct Sheet {
    pub rules: Vec<Rule>,
    pub by_id: HashMap<String, Vec<u32>>,
    pub by_class: HashMap<String, Vec<u32>>,
    pub by_tag: HashMap<String, Vec<u32>>,
    pub any: Vec<u32>,
    pub order: u32,
    pub skipped_pe: usize,
    pub bad_sel: usize,
}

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
                    Some((cx, spec, false)) => self.push(cx, spec, origin, decls.clone()),
                    Some((_, _, true)) => self.skipped_pe += 1,
                    None => self.bad_sel += 1,
                }
            }
        }
    }

    fn push(&mut self, sel: Complex, spec: u32, origin: u8, decls: Rc<Vec<Decl>>) {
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
        self.rules.push(Rule { sel, spec, order: self.order, origin, decls });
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

fn px_of(v: &str) -> Option<f32> {
    let v = v.trim();
    if let Some(x) = v.strip_suffix("px") {
        return x.trim().parse().ok();
    }
    if let Some(x) = v.strip_suffix("em") {
        return x.trim().parse::<f32>().ok().map(|x| x * 16.0);
    }
    v.parse().ok()
}

pub fn media_ok(cond: &str, env: &Env) -> bool {
    let c = cond.to_ascii_lowercase();
    split_top(&c, b',').iter().any(|q| {
        let mut q = q.trim();
        let mut neg = false;
        if let Some(r) = q.strip_prefix("not ") {
            neg = true;
            q = r.trim();
        }
        if let Some(r) = q.strip_prefix("only ") {
            q = r.trim();
        }
        let mut ok = true;
        for part in q.split(" and ") {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            let r = if let Some(f) = p.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
                feature(f.trim(), env)
            } else {
                matches!(p, "screen" | "all")
            };
            ok &= r;
        }
        ok != neg
    })
}

fn feature(f: &str, env: &Env) -> bool {
    for (op, k) in [(">=", 0), ("<=", 1), (">", 2), ("<", 3)] {
        if let Some(p) = f.find(op) {
            let (l, r) = (f[..p].trim(), f[p + op.len()..].trim());
            let (name, val, flip) =
                if l.chars().next().map_or(false, |c| c.is_alphabetic()) { (l, r, false) } else { (r, l, true) };
            let base = match name {
                "width" => env.vw,
                "height" => env.vh,
                _ => return false,
            };
            let Some(x) = px_of(val) else { return false };
            let k = if flip { [1, 0, 3, 2][k] } else { k };
            return match k {
                0 => base >= x,
                1 => base <= x,
                2 => base > x,
                _ => base < x,
            };
        }
    }
    let (name, val) = match f.find(':') {
        Some(p) => (f[..p].trim(), f[p + 1..].trim()),
        None => (f, ""),
    };
    let num = || px_of(val);
    match name {
        "min-width" => num().map_or(false, |x| env.vw >= x),
        "max-width" => num().map_or(false, |x| env.vw <= x),
        "min-height" => num().map_or(false, |x| env.vh >= x),
        "max-height" => num().map_or(false, |x| env.vh <= x),
        "orientation" => (val == "landscape") == (env.vw >= env.vh),
        "prefers-color-scheme" => val == "light",
        "prefers-reduced-motion" => val == "no-preference",
        "prefers-contrast" => val == "no-preference",
        "hover" | "any-hover" => val == "hover" || val.is_empty(),
        "pointer" | "any-pointer" => val == "fine" || val.is_empty(),
        "-webkit-min-device-pixel-ratio" | "min-device-pixel-ratio" => {
            val.parse::<f32>().map_or(false, |x| env.dpr >= x)
        }
        "-webkit-max-device-pixel-ratio" | "max-device-pixel-ratio" => {
            val.parse::<f32>().map_or(false, |x| env.dpr <= x)
        }
        "min-resolution" => val
            .trim_end_matches("dppx")
            .trim_end_matches('x')
            .parse::<f32>()
            .map(|x| env.dpr >= x)
            .or_else(|_| val.trim_end_matches("dpi").parse::<f32>().map(|x| env.dpr * 96.0 >= x))
            .unwrap_or(false),
        "max-resolution" => val
            .trim_end_matches("dppx")
            .trim_end_matches('x')
            .parse::<f32>()
            .map(|x| env.dpr <= x)
            .or_else(|_| val.trim_end_matches("dpi").parse::<f32>().map(|x| env.dpr * 96.0 <= x))
            .unwrap_or(false),
        "color" => true,
        "forced-colors" => val == "none",
        "display-mode" => val == "browser",
        "scripting" => val == "enabled",
        _ => false,
    }
}

// ---------- селекторы ----------

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '-' || c == '_' || !c.is_ascii() || c == '\\'
}

fn ident(cs: &[char], p: &mut usize) -> String {
    let mut s = String::new();
    while *p < cs.len() && is_ident(cs[*p]) {
        if cs[*p] == '\\' && *p + 1 < cs.len() {
            *p += 1;
            let mut h = String::new();
            while *p < cs.len() && cs[*p].is_ascii_hexdigit() && h.len() < 6 {
                h.push(cs[*p]);
                *p += 1;
            }
            if !h.is_empty() {
                if let Some(c) = u32::from_str_radix(&h, 16).ok().and_then(char::from_u32) {
                    s.push(c);
                }
                if *p < cs.len() && cs[*p] == ' ' {
                    *p += 1;
                }
            } else {
                s.push(cs[*p]);
                *p += 1;
            }
            continue;
        }
        s.push(cs[*p]);
        *p += 1;
    }
    s
}

fn args(cs: &[char], p: &mut usize) -> String {
    // *p стоит на '('
    let mut depth = 0;
    let mut s = String::new();
    while *p < cs.len() {
        let c = cs[*p];
        if c == '(' {
            depth += 1;
            if depth == 1 {
                *p += 1;
                continue;
            }
        }
        if c == ')' {
            depth -= 1;
            if depth == 0 {
                *p += 1;
                break;
            }
        }
        s.push(c);
        *p += 1;
    }
    s
}

fn parse_list(s: &str) -> Option<(Vec<Complex>, u32, bool)> {
    let (mut v, mut spec, mut pe) = (vec![], 0, false);
    for part in split_top(s, b',') {
        let (cx, sp, p) = parse_complex(part.trim())?;
        v.push(cx);
        spec = spec.max(sp);
        pe |= p;
    }
    Some((v, spec, pe))
}

fn parse_nth(s: &str) -> Option<(i32, i32)> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
    match s.as_str() {
        "odd" => return Some((2, 1)),
        "even" => return Some((2, 0)),
        _ => {}
    }
    if let Some(p) = s.find('n') {
        let a = match &s[..p] {
            "" | "+" => 1,
            "-" => -1,
            x => x.parse().ok()?,
        };
        let b = if p + 1 < s.len() { s[p + 1..].parse().ok()? } else { 0 };
        Some((a, b))
    } else {
        Some((0, s.parse().ok()?))
    }
}

/// Возвращает (селектор, специфичность, есть псевдоэлемент)
pub fn parse_complex(s: &str) -> Option<(Complex, u32, bool)> {
    let cs: Vec<char> = s.chars().collect();
    let mut p = 0;
    let mut parts: Vec<Vec<S>> = vec![];
    let mut combs: Vec<u8> = vec![];
    let (mut a, mut b, mut c) = (0u32, 0u32, 0u32);
    let mut pe = false;
    let mut pending: Option<u8> = None;
    loop {
        let mut ws = false;
        while p < cs.len() && cs[p].is_whitespace() {
            p += 1;
            ws = true;
        }
        if p >= cs.len() {
            break;
        }
        if matches!(cs[p], '>' | '+' | '~') {
            pending = Some(cs[p] as u8);
            p += 1;
            continue;
        }
        if !parts.is_empty() {
            combs.push(match pending.take() {
                Some(c) => c,
                None if ws => b' ',
                None => return None,
            });
        }
        let mut comp = vec![];
        let mut any = false;
        while p < cs.len() {
            let ch = cs[p];
            if ch == '*' {
                any = true;
                p += 1;
            } else if ch == '#' {
                p += 1;
                comp.push(S::Id(ident(&cs, &mut p)));
                a += 1;
            } else if ch == '.' {
                p += 1;
                comp.push(S::Class(ident(&cs, &mut p)));
                b += 1;
            } else if ch == '[' {
                let e = (p..cs.len()).find(|&i| cs[i] == ']')?;
                let inner: String = cs[p + 1..e].iter().collect();
                p = e + 1;
                b += 1;
                let ops = ["~=", "|=", "^=", "$=", "*=", "="];
                let mut found = None;
                for o in ops {
                    if let Some(i) = inner.find(o) {
                        if found.map_or(true, |(fi, _): (usize, &str)| i < fi) {
                            found = Some((i, o));
                        }
                    }
                }
                match found {
                    None => comp.push(S::Attr(inner.trim().to_ascii_lowercase(), 0, String::new(), false)),
                    Some((i, o)) => {
                        let name = inner[..i].trim().to_ascii_lowercase();
                        let mut v = inner[i + o.len()..].trim().to_string();
                        let mut ci = false;
                        if v.ends_with(" i") || v.ends_with(" I") {
                            ci = true;
                            v.truncate(v.len() - 2);
                            v = v.trim().to_string();
                        }
                        if v.ends_with(" s") {
                            v.truncate(v.len() - 2);
                            v = v.trim().to_string();
                        }
                        let v = v.trim_matches(|c| c == '"' || c == '\'').to_string();
                        comp.push(S::Attr(name, o.as_bytes()[0], v, ci));
                    }
                }
            } else if ch == ':' {
                p += 1;
                let dbl = p < cs.len() && cs[p] == ':';
                if dbl {
                    p += 1;
                }
                let name = ident(&cs, &mut p).to_ascii_lowercase();
                let arg = if p < cs.len() && cs[p] == '(' { Some(args(&cs, &mut p)) } else { None };
                if dbl
                    || matches!(
                        name.as_str(),
                        "before" | "after" | "first-line" | "first-letter" | "selection" | "placeholder" | "marker"
                    )
                {
                    pe = true;
                    continue;
                }
                let nth = |last, of_type, arg: &Option<String>| -> Option<S> {
                    let (x, y) = parse_nth(arg.as_deref()?)?;
                    Some(S::Nth { a: x, b: y, last, of_type })
                };
                match name.as_str() {
                    "not" => {
                        let (l, sp, _) = parse_list(arg.as_deref()?)?;
                        comp.push(S::Not(l));
                        add(&mut a, &mut b, &mut c, sp);
                    }
                    "is" | "matches" | "-webkit-any" | "any" => {
                        let (l, sp, _) = parse_list(arg.as_deref()?)?;
                        comp.push(S::Is(l));
                        add(&mut a, &mut b, &mut c, sp);
                    }
                    "where" => {
                        let (l, _, _) = parse_list(arg.as_deref()?)?;
                        comp.push(S::Is(l));
                    }
                    "first-child" => {
                        comp.push(S::Nth { a: 0, b: 1, last: false, of_type: false });
                        b += 1;
                    }
                    "last-child" => {
                        comp.push(S::Nth { a: 0, b: 1, last: true, of_type: false });
                        b += 1;
                    }
                    "only-child" => {
                        comp.push(S::Nth { a: 0, b: 1, last: false, of_type: false });
                        comp.push(S::Nth { a: 0, b: 1, last: true, of_type: false });
                        b += 1;
                    }
                    "first-of-type" => {
                        comp.push(S::Nth { a: 0, b: 1, last: false, of_type: true });
                        b += 1;
                    }
                    "last-of-type" => {
                        comp.push(S::Nth { a: 0, b: 1, last: true, of_type: true });
                        b += 1;
                    }
                    "only-of-type" => {
                        comp.push(S::Nth { a: 0, b: 1, last: false, of_type: true });
                        comp.push(S::Nth { a: 0, b: 1, last: true, of_type: true });
                        b += 1;
                    }
                    "nth-child" => {
                        comp.push(nth(false, false, &arg).unwrap_or(S::Never));
                        b += 1;
                    }
                    "nth-last-child" => {
                        comp.push(nth(true, false, &arg).unwrap_or(S::Never));
                        b += 1;
                    }
                    "nth-of-type" => {
                        comp.push(nth(false, true, &arg).unwrap_or(S::Never));
                        b += 1;
                    }
                    "nth-last-of-type" => {
                        comp.push(nth(true, true, &arg).unwrap_or(S::Never));
                        b += 1;
                    }
                    "empty" => {
                        comp.push(S::Empty);
                        b += 1;
                    }
                    "root" | "scope" => {
                        comp.push(S::Root);
                        b += 1;
                    }
                    "link" | "any-link" => {
                        comp.push(S::Link);
                        b += 1;
                    }
                    "checked" => {
                        comp.push(S::Checked);
                        b += 1;
                    }
                    "disabled" => {
                        comp.push(S::Disabled);
                        b += 1;
                    }
                    "enabled" => {
                        comp.push(S::Enabled);
                        b += 1;
                    }
                    "defined" | "lang" | "valid" | "in-range" | "optional" | "read-write" => {
                        b += 1;
                    }
                    "dir" => {
                        if arg.as_deref().map(str::trim) != Some("ltr") {
                            comp.push(S::Never);
                        }
                        b += 1;
                    }
                    _ => {
                        comp.push(S::Never);
                        b += 1;
                    }
                }
            } else if is_ident(ch) {
                let t = ident(&cs, &mut p).to_ascii_lowercase();
                comp.push(S::Tag(t));
                c += 1;
            } else if ch == '&' {
                return None;
            } else {
                break;
            }
        }
        if comp.is_empty() && !any {
            return None;
        }
        parts.push(comp);
    }
    if parts.is_empty() || pending.is_some() || combs.len() + 1 != parts.len() {
        return None;
    }
    Some((Complex { parts, combs }, (a.min(1023) << 20) | (b.min(1023) << 10) | c.min(1023), pe))
}

fn add(a: &mut u32, b: &mut u32, c: &mut u32, sp: u32) {
    *a += sp >> 20;
    *b += (sp >> 10) & 1023;
    *c += sp & 1023;
}

// ---------- проверка ----------

pub struct Dom<'a> {
    pub n: &'a [Node],
}

impl<'a> Dom<'a> {
    fn parent_el(&self, e: usize) -> Option<usize> {
        let p = self.n[e].parent;
        if p != e && self.n[p].is_el() {
            Some(p)
        } else {
            None
        }
    }
    fn siblings(&self, e: usize) -> impl Iterator<Item = usize> + '_ {
        let p = self.n[e].parent;
        self.n[p].kids.iter().copied().filter(move |&k| self.n[k].is_el())
    }
    fn prev_el(&self, e: usize) -> Option<usize> {
        let mut prev = None;
        for k in self.siblings(e) {
            if k == e {
                return prev;
            }
            prev = Some(k);
        }
        None
    }

    pub fn matches(&self, cx: &Complex, e: usize) -> bool {
        self.match_from(cx, cx.parts.len() - 1, e)
    }

    fn match_from(&self, cx: &Complex, i: usize, e: usize) -> bool {
        if !self.compound(&cx.parts[i], e) {
            return false;
        }
        if i == 0 {
            return true;
        }
        match cx.combs[i - 1] {
            b'>' => self.parent_el(e).map_or(false, |p| self.match_from(cx, i - 1, p)),
            b'+' => self.prev_el(e).map_or(false, |p| self.match_from(cx, i - 1, p)),
            b'~' => {
                for k in self.siblings(e) {
                    if k == e {
                        return false;
                    }
                    if self.match_from(cx, i - 1, k) {
                        return true;
                    }
                }
                false
            }
            _ => {
                let mut p = self.parent_el(e);
                while let Some(x) = p {
                    if self.match_from(cx, i - 1, x) {
                        return true;
                    }
                    p = self.parent_el(x);
                }
                false
            }
        }
    }

    fn compound(&self, c: &[S], e: usize) -> bool {
        c.iter().all(|s| self.simple(s, e))
    }

    fn simple(&self, s: &S, e: usize) -> bool {
        let nd = &self.n[e];
        match s {
            S::Tag(t) => &nd.tag == t,
            S::Id(v) => &nd.id == v,
            S::Class(v) => nd.classes.iter().any(|c| c == v),
            S::Attr(name, op, val, ci) => {
                let Some(a) = nd.attr(name) else { return false };
                let (a, val) = if *ci { (a.to_lowercase(), val.to_lowercase()) } else { (a.to_string(), val.clone()) };
                match op {
                    0 => true,
                    b'=' => a == val,
                    b'~' => a.split_ascii_whitespace().any(|w| w == val),
                    b'|' => a == val || a.starts_with(&format!("{}-", val)),
                    b'^' => !val.is_empty() && a.starts_with(&val),
                    b'$' => !val.is_empty() && a.ends_with(&val),
                    b'*' => !val.is_empty() && a.contains(&val),
                    _ => false,
                }
            }
            S::Not(l) => !l.iter().any(|cx| self.matches(cx, e)),
            S::Is(l) => l.iter().any(|cx| self.matches(cx, e)),
            S::Nth { a, b, last, of_type } => {
                let sibs: Vec<usize> = self.siblings(e).filter(|&k| !*of_type || self.n[k].tag == nd.tag).collect();
                let pos = sibs.iter().position(|&k| k == e).unwrap_or(0) as i32;
                let idx = if *last { sibs.len() as i32 - pos } else { pos + 1 };
                if *a == 0 {
                    idx == *b
                } else {
                    let d = idx - b;
                    d % a == 0 && d / a >= 0
                }
            }
            S::Empty => nd.kids.iter().all(|&k| self.n[k].tag == "#comment"),
            S::Root => nd.tag == "html",
            S::Link => (nd.tag == "a" || nd.tag == "area") && nd.attr("href").is_some(),
            S::Checked => nd.attr("checked").is_some() || nd.attr("selected").is_some(),
            S::Disabled => nd.attr("disabled").is_some(),
            S::Enabled => {
                matches!(nd.tag.as_str(), "button" | "input" | "select" | "textarea" | "option")
                    && nd.attr("disabled").is_none()
            }
            S::Never => false,
        }
    }

    pub fn query(&self, sel: &str) -> Option<usize> {
        let (l, _, _) = parse_list(sel)?;
        (0..self.n.len()).find(|&e| self.n[e].is_el() && l.iter().any(|cx| self.matches(cx, e)))
    }
}
