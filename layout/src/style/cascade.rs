//! Каскад: какие объявления применяются к узлу (приоритет, специфичность, порядок), var(), наследование.

use super::compute::compute;
use super::hints::presentation_hints;
use super::shorthands::expand;
use super::vars::subst;
use super::Style;
use crate::css::{Dom, Env, Sheet};
use crate::html::Node;
use std::collections::HashMap;
use std::rc::Rc;

pub const INHERITED: &[&str] = &[
    "font-size",
    "line-height",
    "font-weight",
    "color",
    "white-space",
    "visibility",
    "text-align",
    "font-family",
    "font-style",
    "letter-spacing",
    "word-break",
    "overflow-wrap",
    "word-wrap",
    "text-transform",
    "direction",
    "cursor",
    "list-style-type",
    "white-space-collapse",
    "text-wrap",
    "text-wrap-mode",
];

pub fn compute_all(dom: &[Node], sheet: &Sheet, env: &Env) -> Vec<Style> {
    let mut out: Vec<Style> = Vec::with_capacity(dom.len());
    let d = Dom { n: dom };
    let mut cand = vec![];
    let chain = d.bloom_chain();
    let root = Style::initial();
    // диагностика (RB_MEMSTAT): сколько раз копируется карта переменных и сколько записей в копиях
    let stat = std::env::var_os("RB_MEMSTAT").is_some();
    let (mut n_own, mut n_copied, mut max_vars) = (0usize, 0usize, 0usize);
    for e in 0..dom.len() {
        let nd = &dom[e];
        if !nd.is_el() {
            let p = if e == 0 { root.clone() } else { out[nd.parent].clone() };
            out.push(p);
            continue;
        }
        let parent = if nd.parent == e { &root } else { &out[nd.parent] };
        // у ::before/::after правила ищутся по породившему элементу, у остальных — по самому узлу
        let subject = if nd.pseudo != 0 { nd.parent } else { e };
        sheet.candidates(&dom[subject], &mut cand);
        let mut hits: Vec<(u8, u8, u32, u32, usize, usize)> = vec![];
        for &ri in &cand {
            let r = &sheet.rules[ri as usize];
            if r.pseudo == nd.pseudo && d.rule_matches(r, subject, &chain) {
                for (di, dc) in r.decls.iter().enumerate() {
                    hits.push((dc.imp as u8, r.origin, r.spec, r.order, ri as usize, di));
                }
            }
        }
        let inline = nd.attr("style").filter(|_| nd.pseudo == 0).map(crate::css::parse_decls).unwrap_or_default();
        for (di, dc) in inline.iter().enumerate() {
            hits.push((dc.imp as u8, 2, u32::MAX, u32::MAX, usize::MAX, di));
        }
        hits.sort_unstable_by_key(|h| (h.0, h.1, h.2, h.3, h.5));
        // атрибуты HTML, которые действуют как стили (border, cellpadding, bgcolor…): ниже любых правил
        let hint = if nd.pseudo == 0 { presentation_hints(nd, dom, e) } else { vec![] };
        for (di, _) in hint.iter().enumerate() {
            hits.push((0, 0, 0, 0, usize::MAX - 1, di));
        }
        hits.sort_unstable_by_key(|h| (h.0, h.1, h.2, h.3, h.5));
        let decl = |h: &(u8, u8, u32, u32, usize, usize)| -> (&str, &str) {
            if h.4 == usize::MAX - 1 {
                let x = &hint[h.5];
                (x.name.as_str(), x.value.as_str())
            } else if h.4 == usize::MAX {
                let x = &inline[h.5];
                (x.name.as_str(), x.value.as_str())
            } else {
                let x = &sheet.rules[h.4].decls[h.5];
                (x.name.as_str(), x.value.as_str())
            }
        };
        // 1) переменные
        let mut custom = parent.custom.clone();
        let mut own = false;
        for h in &hits {
            let (n, v) = decl(h);
            if let Some(_) = n.strip_prefix("--") {
                Rc::make_mut(&mut custom).insert(n.to_string(), v.to_string());
                own = true;
            }
        }
        if own {
            n_own += 1;
            n_copied += custom.len() * 2;
            max_vars = max_vars.max(custom.len());
            let snapshot = (*custom).clone();
            let keys: Vec<String> =
                hits.iter().map(|h| decl(h).0).filter(|n| n.starts_with("--")).map(String::from).collect();
            let m = Rc::make_mut(&mut custom);
            for k in keys {
                if let Some(v) = snapshot.get(&k) {
                    if v.contains("var(") {
                        match subst(v, &snapshot, 0) {
                            Some(x) => {
                                m.insert(k, x);
                            }
                            None => {
                                m.remove(&k);
                            }
                        }
                    }
                }
            }
        }
        // 2) обычные свойства
        let mut map: HashMap<String, String> = HashMap::new();
        let mut buf = vec![];
        for h in &hits {
            let (n, v) = decl(h);
            if n.starts_with("--") {
                continue;
            }
            let Some(v) = subst(v, &custom, 0) else { continue };
            buf.clear();
            expand(n, &v, &mut buf);
            for (k, x) in buf.drain(..) {
                map.insert(k, x);
            }
        }
        // наследуемые свойства берутся из стиля родителя; inherit — просто не трогать, initial — начальное значение
        for k in INHERITED {
            match map.get(*k).map(|s| s.trim().to_ascii_lowercase()) {
                Some(ref x) if x == "inherit" || x == "unset" || x == "revert" || x == "revert-layer" => {
                    map.remove(*k);
                }
                Some(ref x) if x == "initial" => {
                    let iv = match *k {
                        "font-size" => "16px",
                        "line-height" | "white-space" | "font-weight" => "normal",
                        "color" => "black",
                        "visibility" => "visible",
                        "text-align" => "left",
                        _ => "",
                    };
                    if iv.is_empty() {
                        map.remove(*k);
                    } else {
                        map.insert(k.to_string(), iv.into());
                    }
                }
                _ => {}
            }
        }
        let st = compute(&map, parent, custom, env, nd);
        out.push(st);
    }
    if stat {
        eprintln!(
            "RB_CASCADE узлов={} с_своими_переменными={} записей_скопировано={} max_карта={}",
            dom.len(),
            n_own,
            n_copied,
            max_vars
        );
    }
    out
}
