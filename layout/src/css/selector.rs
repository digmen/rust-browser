//! Разбор селекторов: текст → `Complex` и специфичность.

use super::*;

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

pub(super) fn parse_list(s: &str) -> Option<(Vec<Complex>, u32, u8)> {
    let (mut v, mut spec, mut pe) = (vec![], 0, 0u8);
    for part in split_top(s, b',') {
        let (cx, sp, p) = parse_complex(part.trim())?;
        v.push(cx);
        spec = spec.max(sp);
        pe = pe.max(p);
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

/// Возвращает (селектор, специфичность, псевдоэлемент: 0 нет, 1 before, 2 after, 3 прочие — не поддерживаются)
pub fn parse_complex(s: &str) -> Option<(Complex, u32, u8)> {
    let cs: Vec<char> = s.chars().collect();
    let mut p = 0;
    let mut parts: Vec<Vec<S>> = vec![];
    let mut combs: Vec<u8> = vec![];
    let (mut a, mut b, mut c) = (0u32, 0u32, 0u32);
    let mut pe = 0u8;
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
                        // флаг s в Chrome 159 — синтаксическая ошибка (SyntaxError), поэтому то же самое
                        if v.ends_with(" s") || v.ends_with(" S") {
                            return None;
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
                    pe = match name.as_str() {
                        "before" => 1,
                        "after" => 2,
                        _ => 3,
                    };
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
                    "has" => {
                        let mut v = vec![];
                        let mut spmax = 0u32;
                        for part in split_top(arg.as_deref()?, b',') {
                            let t = part.trim();
                            let (rel, rest) = match t.as_bytes().first() {
                                Some(&c @ (b'>' | b'+' | b'~')) => (c, t[1..].trim()),
                                _ => (b' ', t),
                            };
                            let (cx, sp, _) = parse_complex(rest)?;
                            spmax = spmax.max(sp);
                            v.push((rel, cx));
                        }
                        comp.push(S::Has(v));
                        add(&mut a, &mut b, &mut c, spmax);
                    }
                    "lang" => {
                        let t = arg.as_deref()?.trim().trim_matches(|c| c == '"' || c == '\'').to_ascii_lowercase();
                        comp.push(S::Lang(t));
                        b += 1;
                    }
                    "nth-child" | "nth-last-child"
                        if arg.as_deref().map_or(false, |x| x.to_ascii_lowercase().contains(" of ")) =>
                    {
                        let x = arg.as_deref()?;
                        let k = x.to_ascii_lowercase().find(" of ")?;
                        let (np, of) = (parse_nth(&x[..k])?, parse_list(&x[k + 4..])?);
                        let (l, sp, _) = of;
                        comp.push(S::NthOf { a: np.0, b: np.1, last: name == "nth-last-child", of: l });
                        add(&mut a, &mut b, &mut c, sp);
                        b += 1;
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
                    // состояния мыши и фокуса ставит оболочка окна атрибутами data-hover / data-focus (на элементе и его предках)
                    "hover" => {
                        comp.push(S::Attr("data-hover".into(), 0, String::new(), false));
                        b += 1;
                    }
                    "focus" | "focus-visible" => {
                        comp.push(S::Attr("data-focus".into(), 0, String::new(), false));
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
                    "defined" | "valid" | "in-range" | "optional" | "read-write" => {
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
