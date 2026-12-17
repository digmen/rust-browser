//! Каскад: какие объявления применяются к узлу (приоритет, специфичность, порядок), var(), наследование.

use super::cache::{style_key, CascadeCache, Entry, Matches};
use super::compute::{compute, root_fs, set_root_fs};
use super::hints::presentation_hints;
use super::shorthands::expand;
use super::vars::{own_layer, subst, VarScope};
use super::Style;
use crate::css::{Env, Sheet};
use crate::html::Node;
use std::borrow::Cow;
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

/// Стили всех узлов дерева без кэша между проходами.
pub fn compute_all(dom: &[Node], sheet: &Sheet, env: &Env) -> Vec<Style> {
    let mut cache = CascadeCache::new();
    cache.begin();
    let m = cache.match_all(dom, sheet);
    compute_matched(dom, sheet, env, &m, &mut cache)
}

/// Дерево с `::before`/`::after` и стили его узлов; то, что не изменилось с прошлого прохода, берётся из `cache`.
pub fn style_page<'a>(dom: &'a [Node], sheet: &Sheet, env: &Env, cache: &mut CascadeCache) -> (Cow<'a, [Node]>, Vec<Style>) {
    cache.begin();
    let m = cache.match_all(dom, sheet);
    let full = super::pseudo::expand_matched(dom, sheet, &m);
    let st = compute_matched(&full, sheet, env, &m, cache);
    cache.end();
    if cache.on && std::env::var_os("STYLE_CHECK").is_some() {
        let mut off = CascadeCache::off();
        let (_, want) = style_page(dom, sheet, env, &mut off);
        let bad: Vec<usize> = (0..st.len().max(want.len())).filter(|&i| !matches!((st.get(i), want.get(i)), (Some(a), Some(b)) if a.same(b))).collect();
        eprintln!(
            "STYLE_CHECK расхождений {} из {} (первые узлы {:?}); заново {}, из кэша {}",
            bad.len(),
            want.len(),
            &bad[..bad.len().min(5)],
            cache.computed,
            cache.reused
        );
    }
    (full, st)
}

fn compute_matched(dom: &[Node], sheet: &Sheet, env: &Env, m: &Matches, cache: &mut CascadeCache) -> Vec<Style> {
    let mut out: Vec<Style> = Vec::with_capacity(dom.len());
    // номера стилей узлов (0 — начальный)
    let mut serial: Vec<u64> = Vec::with_capacity(dom.len());
    let root = Style::initial();
    // rem на самом <html> считается от начальных 16px, а не от прошлого прохода
    set_root_fs(16.0);
    let mut parts: Vec<u32> = vec![];
    // диагностика (RB_MEMSTAT): сколько элементов с собственными переменными и сколько записей в их слоях
    let stat = std::env::var_os("RB_MEMSTAT").is_some();
    let (mut n_own, mut n_stored) = (0usize, 0usize);
    for e in 0..dom.len() {
        let nd = &dom[e];
        if !nd.is_el() {
            let (p, s) = if e == 0 { (root.clone(), 0) } else { (out[nd.parent].clone(), serial[nd.parent]) };
            out.push(p);
            serial.push(s);
            continue;
        }
        let parent = if nd.parent == e { &root } else { &out[nd.parent] };
        // у ::before/::after правила ищутся по породившему элементу, у остальных — по самому узлу
        let subject = if nd.pseudo != 0 { nd.parent } else { e };
        parts.clear();
        parts.extend(m.of(subject).iter().copied().filter(|&ri| sheet.rules[ri as usize].pseudo == nd.pseudo));
        let inline_text = nd.attr("style").filter(|_| nd.pseudo == 0);
        // атрибуты HTML, которые действуют как стили (border, cellpadding, bgcolor…): ниже любых правил
        let hint = if nd.pseudo == 0 { presentation_hints(nd, dom, e) } else { vec![] };
        let mut key = 0;
        if cache.on {
            let ps = if nd.parent == e { 0 } else { serial[nd.parent] };
            key = style_key(ps, nd, &parts, inline_text, &hint, root_fs(), env);
            if let Some(hit) = cache.styles.get_mut(&key) {
                hit.pass = cache.pass;
                cache.reused += 1;
                if nd.tag == "html" {
                    set_root_fs(hit.style.font_size);
                }
                serial.push(hit.serial);
                out.push(hit.style.clone());
                continue;
            }
        }
        cache.computed += 1;
        let mut hits: Vec<(u8, u8, u32, u32, usize, usize)> = vec![];
        for &ri in &parts {
            let r = &sheet.rules[ri as usize];
            for (di, dc) in r.decls.iter().enumerate() {
                hits.push((dc.imp as u8, r.origin, r.spec, r.order, ri as usize, di));
            }
        }
        let inline = inline_text.map(crate::css::parse_decls).unwrap_or_default();
        for (di, dc) in inline.iter().enumerate() {
            hits.push((dc.imp as u8, 2, u32::MAX, u32::MAX, usize::MAX, di));
        }
        hits.sort_unstable_by_key(|h| (h.0, h.1, h.2, h.3, h.5));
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
        // 1) переменные: собственные объявления элемента — слоем поверх карты предка (без копии всей карты)
        let mut raw: HashMap<String, String> = HashMap::new();
        for h in &hits {
            let (n, v) = decl(h);
            if n.starts_with("--") {
                raw.insert(n.to_string(), v.to_string());
            }
        }
        let mut custom: Rc<VarScope> = parent.custom.clone();
        if !raw.is_empty() {
            // значения с var() раскрываются по сырым объявлениям этого элемента и карте предка (как раньше по снимку)
            let own_map = own_layer(&raw, &custom);
            if stat {
                n_own += 1;
                n_stored += own_map.len();
            }
            custom = Rc::new(VarScope::child(custom, own_map));
        }
        // 2) обычные свойства
        let mut map: HashMap<String, String> = HashMap::new();
        let mut buf = vec![];
        for h in &hits {
            let (n, v) = decl(h);
            if n.starts_with("--") {
                continue;
            }
            let Some(v) = subst(v, &*custom, 0) else { continue };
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
        if cache.on {
            cache.next_serial += 1;
            serial.push(cache.next_serial);
            cache.styles.insert(key, Entry { style: st.clone(), serial: cache.next_serial, pass: cache.pass });
        } else {
            serial.push(0);
        }
        out.push(st);
    }
    if stat {
        eprintln!("RB_CASCADE узлов={} с_своими_переменными={} записей_в_слоях={}", dom.len(), n_own, n_stored);
    }
    out
}
