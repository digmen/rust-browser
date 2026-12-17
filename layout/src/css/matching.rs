//! Проверка селектора на элементе дерева.

use super::selector::parse_list;
use super::*;

/// Атрибуты, значения которых в HTML сравниваются без учёта регистра.
const CI_ATTRS: &[&str] = &[
    "type", "lang", "dir", "method", "rel", "target", "align", "valign", "scope", "shape", "media", "enctype", "rules",
    "frame", "checked", "disabled", "readonly", "selected", "multiple", "nowrap", "defer",
];
/// Элементы, к которым применимы :disabled и :enabled.
const FORM_TAGS: &[&str] = &["button", "input", "select", "textarea", "optgroup", "option", "fieldset"];

/// An+B для позиции `idx` (1-based).
fn nth_ok(a: i32, b: i32, idx: i32) -> bool {
    if a == 0 {
        idx == b
    } else {
        let d = idx - b;
        d % a == 0 && d / a >= 0
    }
}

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
        self.match_anc(cx, i, e, None)
    }

    /// Как match_from, но самая левая часть должна стоять в связи `rel` с якорем (для :has).
    fn match_anc(&self, cx: &Complex, i: usize, e: usize, anc: Option<(u8, usize)>) -> bool {
        if !self.compound(&cx.parts[i], e) {
            return false;
        }
        if i == 0 {
            return anc.map_or(true, |(rel, a)| self.relates(rel, a, e));
        }
        match cx.combs[i - 1] {
            b'>' => self.parent_el(e).map_or(false, |p| self.match_anc(cx, i - 1, p, anc)),
            b'+' => self.prev_el(e).map_or(false, |p| self.match_anc(cx, i - 1, p, anc)),
            b'~' => {
                for k in self.siblings(e) {
                    if k == e {
                        return false;
                    }
                    if self.match_anc(cx, i - 1, k, anc) {
                        return true;
                    }
                }
                false
            }
            _ => {
                let mut p = self.parent_el(e);
                while let Some(x) = p {
                    if self.match_anc(cx, i - 1, x, anc) {
                        return true;
                    }
                    p = self.parent_el(x);
                }
                false
            }
        }
    }

    /// Стоит ли `x` в связи `rel` с `a`: ребёнок, сосед слева, соседи слева, потомок.
    fn relates(&self, rel: u8, a: usize, x: usize) -> bool {
        match rel {
            b'>' => self.parent_el(x) == Some(a),
            b'+' => self.prev_el(x) == Some(a),
            b'~' => self.siblings(x).take_while(|&k| k != x).any(|k| k == a),
            _ => {
                let mut p = self.parent_el(x);
                while let Some(q) = p {
                    if q == a {
                        return true;
                    }
                    p = self.parent_el(q);
                }
                false
            }
        }
    }

    /// Кандидаты для :has с ведущим комбинатором: потомки (для ' ' и '>') или соседи справа и их потомки (для '+' и '~').
    fn has_match(&self, rel: u8, cx: &Complex, e: usize) -> bool {
        fn down(d: &Dom, e: usize, out: &mut Vec<usize>) {
            for &k in &d.n[e].kids {
                if d.n[k].is_el() && d.n[k].pseudo == 0 {
                    out.push(k);
                    down(d, k, out);
                }
            }
        }
        let mut cands = vec![];
        if rel == b'+' || rel == b'~' {
            let mut after = false;
            for k in self.siblings(e) {
                if k == e {
                    after = true;
                } else if after {
                    cands.push(k);
                    down(self, k, &mut cands);
                }
            }
        } else {
            down(self, e, &mut cands);
        }
        let last = cx.parts.len() - 1;
        cands.into_iter().any(|y| self.match_anc(cx, last, y, Some((rel, e))))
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
                let ci = *ci || CI_ATTRS.contains(&name.as_str());
                let (a, val) = if ci { (a.to_lowercase(), val.to_lowercase()) } else { (a.to_string(), val.clone()) };
                match op {
                    0 => true,
                    b'=' => a == val,
                    b'~' => !val.is_empty() && a.split_ascii_whitespace().any(|w| w == val),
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
                nth_ok(*a, *b, idx)
            }
            S::NthOf { a, b, last, of } => {
                if !of.iter().any(|cx| self.matches(cx, e)) {
                    return false;
                }
                let sibs: Vec<usize> = self.siblings(e).filter(|&k| of.iter().any(|cx| self.matches(cx, k))).collect();
                let Some(pos) = sibs.iter().position(|&k| k == e) else { return false };
                let pos = pos as i32;
                let idx = if *last { sibs.len() as i32 - pos } else { pos + 1 };
                nth_ok(*a, *b, idx)
            }
            S::Has(list) => list.iter().any(|(rel, cx)| self.has_match(*rel, cx, e)),
            S::Lang(v) => {
                let mut x = Some(e);
                while let Some(k) = x {
                    if let Some(l) = self.n[k].attr("lang") {
                        let l = l.to_ascii_lowercase();
                        return !l.is_empty() && (l == *v || l.starts_with(&format!("{}-", v)));
                    }
                    x = self.parent_el(k);
                }
                false
            }
            S::Empty => nd.kids.iter().all(|&k| self.n[k].tag == "#comment" || self.n[k].pseudo != 0),
            S::Root => nd.tag == "html",
            S::Link => (nd.tag == "a" || nd.tag == "area") && nd.attr("href").is_some(),
            S::Checked => {
                let ty = nd.attr("type").unwrap_or("").to_ascii_lowercase();
                (nd.tag == "input" && (ty == "checkbox" || ty == "radio") && nd.attr("checked").is_some())
                    || (nd.tag == "option" && nd.attr("selected").is_some())
            }
            S::Disabled => FORM_TAGS.contains(&nd.tag.as_str()) && nd.attr("disabled").is_some(),
            S::Enabled => FORM_TAGS.contains(&nd.tag.as_str()) && nd.attr("disabled").is_none(),
            S::Never => false,
        }
    }

    pub fn query(&self, sel: &str) -> Option<usize> {
        let (l, _, _) = parse_list(sel)?;
        (0..self.n.len()).find(|&e| self.n[e].is_el() && l.iter().any(|cx| self.matches(cx, e)))
    }
}

/// Сверка с Chrome: те же фикстура и список селекторов, что в jspack/tests/js/130_selectors_dom.js,
/// эталон — jspack/tests/expected/130_selectors_dom.txt (снят в headless Chrome).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse;

    const JS: &str = include_str!("../../../jspack/tests/js/130_selectors_dom.js");
    const EXPECTED: &str = include_str!("../../../jspack/tests/expected/130_selectors_dom.txt");

    /// Строковые литералы в одинарных кавычках из куска JS (\\ — единственное экранирование, которое здесь нужно).
    fn literals(src: &str) -> Vec<String> {
        let (mut out, mut cur, mut open) = (vec![], String::new(), false);
        let mut it = src.chars();
        while let Some(c) = it.next() {
            if !open {
                if c == '\'' {
                    open = true;
                    cur.clear();
                }
                continue;
            }
            match c {
                '\'' => {
                    out.push(std::mem::take(&mut cur));
                    open = false;
                }
                '\\' => cur.push(it.next().unwrap_or('\\')),
                c => cur.push(c),
            }
        }
        out
    }

    fn section<'a>(src: &'a str, from: &str, to: &str) -> &'a str {
        let a = src.find(from).expect("нет начала в JS") + from.len();
        &src[a..a + src[a..].find(to).expect("нет конца в JS")]
    }

    #[test]
    fn selectors_match_chrome() {
        let fix = literals(section(JS, "var FIX = ", ";\n"));
        let cases = literals(section(JS, "var CASES = [", "];"));
        let html = format!("<!DOCTYPE html><html id=\"root\"><body id=\"b\">{}</body></html>", fix[0]);
        let nodes = parse(&html);
        let dom = Dom { n: &nodes };
        let mut got = vec![];
        for case in &cases {
            let line = match parse_list(case) {
                None => format!("{} => ERR", case),
                Some((l, _, _)) => {
                    let ids: Vec<&str> = (0..nodes.len())
                        .filter(|&e| nodes[e].is_el() && l.iter().any(|cx| dom.matches(cx, e)))
                        .map(|e| nodes[e].id.as_str())
                        .collect();
                    format!("{} => {}", case, if ids.is_empty() { "-".to_string() } else { ids.join(",") })
                }
            };
            got.push(line);
        }
        let want: Vec<&str> = EXPECTED.lines().collect();
        assert_eq!(got.len(), want.len(), "число строк");
        for (g, w) in got.iter().zip(want.iter()) {
            assert_eq!(g.as_str(), *w);
        }
    }
}
