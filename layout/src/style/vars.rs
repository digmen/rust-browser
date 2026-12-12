//! Подстановка var(--имя, запасное).

use std::collections::HashMap;

pub fn subst(v: &str, vars: &HashMap<String, String>, depth: u32) -> Option<String> {
    if !v.contains("var(") {
        return Some(v.to_string());
    }
    if depth > 24 {
        return None;
    }
    let mut out = String::new();
    let mut rest = v;
    while let Some(p) = rest.find("var(") {
        out.push_str(&rest[..p]);
        let b = rest.as_bytes();
        let (mut i, mut d) = (p + 4, 1);
        while i < b.len() {
            if b[i] == b'(' {
                d += 1
            } else if b[i] == b')' {
                d -= 1;
                if d == 0 {
                    break;
                }
            }
            i += 1;
        }
        let inner = &rest[p + 4..i.min(rest.len())];
        let (name, fb) = match crate::css::split_top(inner, b',').as_slice() {
            [n] => (n.trim(), None),
            [n, ..] => (n.trim(), Some(inner[inner.find(',').unwrap() + 1..].trim())),
            _ => ("", None),
        };
        let got = vars.get(name).filter(|x| !x.trim().is_empty() || x.is_empty()).cloned();
        match got.or_else(|| fb.map(String::from)) {
            Some(x) => out.push_str(&subst(&x, vars, depth + 1)?),
            None => return None,
        }
        rest = &rest[(i + 1).min(rest.len())..];
    }
    out.push_str(rest);
    Some(out)
}
