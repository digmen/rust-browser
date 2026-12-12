//! Проверка селектора на элементе дерева.

use super::selector::parse_list;
use super::*;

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
        self.n[p].kids.iter().copied().filter(move |&k| self.n[k].is_el() && self.n[k].pseudo == 0)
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

    /// Фильтры предков каждого узла: ключи самого узла и всех его предков.
    pub fn bloom_chain(&self) -> Vec<Bloom> {
        let mut out: Vec<Bloom> = Vec::with_capacity(self.n.len());
        for (e, nd) in self.n.iter().enumerate() {
            let mut b = if nd.parent == e { Bloom::default() } else { out[nd.parent] };
            if nd.is_el() {
                b.add_node(nd);
            }
            out.push(b);
        }
        out
    }

    /// Подходит ли правило элементу `e`; `chain` — результат `bloom_chain`. Сначала дешёвая проверка предков.
    pub fn rule_matches(&self, r: &Rule, e: usize, chain: &[Bloom]) -> bool {
        if !r.anc.is_empty() {
            let p = self.n[e].parent;
            if p != e && !chain[p].has_all(&r.anc) {
                return false;
            }
        }
        self.matches(&r.sel, e)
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
            S::Empty => nd.kids.iter().all(|&k| self.n[k].tag == "#comment" || self.n[k].pseudo != 0),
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
