//! Кэш пересчёта стилей: между запросами размеров и кадрами одной страницы заново считается только то,
//! у чего изменились входные данные. Отдельной «инвалидации» нет: ключ собирается из всего, от чего зависит
//! результат, и на каждом проходе заново.
//!
//! 1. Подбор правил. Правило «по цепочке» (только потомок и ребёнок; тег, id, класс, атрибуты) даёт один и тот же
//!    ответ для элементов с одинаковой цепочкой «я и мои предки» — ответ берётся по хэшу цепочки. Остальные
//!    правила (соседи, :nth-*, :has, :empty) проверяются у каждого элемента каждый раз.
//! 2. Вычисленный стиль. Ключ — стиль родителя, сработавшие правила, атрибут style, атрибуты-подсказки и
//!    размер корневого шрифта.
//!
//! Записи, не понадобившиеся на проходе, выбрасываются: память не больше одной страницы.
//! `STYLE_CACHE=0` выключает кэш, `STYLE_CHECK=1` на каждом проходе сверяет его с полным пересчётом.

use super::Style;
use crate::css::{Bloom, Dom, Env, Sheet};
use crate::html::Node;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

/// Подбор для одной цепочки: сработавшие правила «по цепочке» и остальные кандидаты (проверяются всегда).
struct Matched {
    local: Vec<u32>,
    rest: Vec<u32>,
}

pub(super) struct Entry {
    pub style: Style,
    /// номер стиля: дети ссылаются на него в своём ключе
    pub serial: u64,
    pub pass: u32,
}

/// Сработавшие правила каждого элемента дерева (без узлов `::before`/`::after`: они берут список родителя).
pub(super) struct Matches {
    ids: Vec<u32>,
    at: Vec<(u32, u32)>,
}

impl Matches {
    pub(super) fn of(&self, e: usize) -> &[u32] {
        match self.at.get(e) {
            Some(&(a, b)) => &self.ids[a as usize..b as usize],
            None => &[],
        }
    }
}

pub struct CascadeCache {
    pub(super) on: bool,
    matched: HashMap<u64, (Rc<Matched>, u32)>,
    pub(super) styles: HashMap<u64, Entry>,
    pub(super) pass: u32,
    pub(super) next_serial: u64,
    font_gen: u64,
    /// счётчики последнего прохода: стилей элементов посчитано заново и взято из кэша
    pub computed: usize,
    pub reused: usize,
}

impl Default for CascadeCache {
    fn default() -> Self {
        Self::new()
    }
}

impl CascadeCache {
    pub fn new() -> Self {
        Self::with(std::env::var_os("STYLE_CACHE").map_or(true, |v| v != "0"))
    }

    /// Без кэша: всё считается заново (эталон для сверки).
    pub fn off() -> Self {
        Self::with(false)
    }

    fn with(on: bool) -> Self {
        CascadeCache {
            on,
            matched: HashMap::new(),
            styles: HashMap::new(),
            pass: 0,
            next_serial: 0,
            font_gen: 0,
            computed: 0,
            reused: 0,
        }
    }

    /// Начало прохода: счётчики; загрузился веб-шрифт — `font-family` раскрывается иначе, стили считаются заново.
    pub(super) fn begin(&mut self) {
        self.pass = self.pass.wrapping_add(1);
        self.computed = 0;
        self.reused = 0;
        let g = crate::fontreg::generation();
        if g != self.font_gen {
            self.font_gen = g;
            self.styles.clear();
        }
    }

    /// Конец прохода: лишние записи долой.
    pub(super) fn end(&mut self) {
        let p = self.pass;
        self.styles.retain(|_, e| e.pass == p);
    }

    /// Правила каждого элемента дерева `dom`.
    pub(super) fn match_all(&mut self, dom: &[Node], sheet: &Sheet) -> Matches {
        let d = Dom { n: dom };
        let chain: Vec<Bloom> = d.bloom_chain();
        let pass = self.pass.wrapping_add(1);
        let mut sig: Vec<u64> = vec![0; if self.on { dom.len() } else { 0 }];
        let mut ids: Vec<u32> = vec![];
        let mut at: Vec<(u32, u32)> = Vec::with_capacity(dom.len());
        let mut cand: Vec<u32> = vec![];
        for (e, nd) in dom.iter().enumerate() {
            let start = ids.len() as u32;
            if !nd.is_el() || nd.pseudo != 0 {
                if self.on && nd.parent != e {
                    sig[e] = sig[nd.parent];
                }
                at.push((start, start));
                continue;
            }
            if self.on {
                sig[e] = signature(if nd.parent == e { 0 } else { sig[nd.parent] }, nd, sheet);
                let m = match self.matched.get_mut(&sig[e]) {
                    Some(m) => {
                        m.1 = pass;
                        m.0.clone()
                    }
                    None => {
                        sheet.candidates(nd, &mut cand);
                        let (mut local, mut rest) = (vec![], vec![]);
                        for &ri in &cand {
                            let r = &sheet.rules[ri as usize];
                            if !r.local {
                                rest.push(ri);
                            } else if d.rule_matches(r, e, &chain) {
                                local.push(ri);
                            }
                        }
                        let m = Rc::new(Matched { local, rest });
                        self.matched.insert(sig[e], (m.clone(), pass));
                        m
                    }
                };
                ids.extend_from_slice(&m.local);
                ids.extend(m.rest.iter().copied().filter(|&ri| d.rule_matches(&sheet.rules[ri as usize], e, &chain)));
            } else {
                sheet.candidates(nd, &mut cand);
                ids.extend(cand.iter().copied().filter(|&ri| d.rule_matches(&sheet.rules[ri as usize], e, &chain)));
            }
            at.push((start, ids.len() as u32));
        }
        self.matched.retain(|_, m| m.1 == pass);
        Matches { ids, at }
    }
}

/// Хэш цепочки: всё, что правила «по цепочке» могут спросить у элемента, и такой же хэш родителя.
fn signature(parent: u64, nd: &Node, sheet: &Sheet) -> u64 {
    let mut h = DefaultHasher::new();
    parent.hash(&mut h);
    nd.tag.hash(&mut h);
    nd.id.hash(&mut h);
    nd.classes.hash(&mut h);
    // :link, :checked, :disabled
    for a in ["href", "checked", "selected", "disabled"] {
        nd.attr(a).is_some().hash(&mut h);
    }
    nd.attr("type").hash(&mut h);
    for a in &sheet.sig_attrs {
        nd.attr(a).hash(&mut h);
    }
    h.finish()
}

/// Ключ вычисленного стиля. `parts` — сработавшие правила этого узла (с нужным `pseudo`).
pub(super) fn style_key(
    parent: u64,
    nd: &Node,
    parts: &[u32],
    inline: Option<&str>,
    hints: &[crate::css::Decl],
    root_fs: f32,
    env: &Env,
) -> u64 {
    let mut h = DefaultHasher::new();
    parent.hash(&mut h);
    nd.pseudo.hash(&mut h);
    // `compute` спрашивает у узла только эти два тега
    (nd.tag == "html", nd.tag == "table").hash(&mut h);
    parts.hash(&mut h);
    inline.hash(&mut h);
    for d in hints {
        d.name.hash(&mut h);
        d.value.hash(&mut h);
    }
    (root_fs.to_bits(), env.vw.to_bits(), env.vh.to_bits(), env.dpr.to_bits()).hash(&mut h);
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::super::{style_page, Style};
    use super::*;
    use crate::html::parse;

    const CSS: &str = r#"
:root { --c: #112233; --pad: 4px }
html { font-size: 20px }
body.dark { --c: #eeeeee; color: white }
div { padding: var(--pad); color: var(--c) }
.list > li { margin-left: 1rem }
.list li + li { border-top: 1px solid }
li:nth-child(odd) { background: #ddd }
li:last-child { font-weight: bold }
.box:has(> .flag) { width: 300px }
.void:empty { height: 7px }
.a ~ .b { line-height: 3 }
a:link { text-decoration: underline }
input:checked { width: 33px }
[data-state="on"] span { font-style: italic }
[data-state="on"] + p { text-transform: uppercase }
p:not(.skip) em { letter-spacing: 2px }
.q::before { content: attr(data-t) ": "; color: red }
.list:hover li { color: red }
"#;

    fn doc(body_class: &str, items: &str, rest: &str, root_style: &str) -> String {
        format!(
            "<html style=\"{root_style}\"><head><style>{CSS}</style></head><body class=\"{body_class}\">\
             <ul class=\"list\">{items}</ul>{rest}</body></html>"
        )
    }

    fn check(a: &(std::borrow::Cow<[Node]>, Vec<Style>), b: &(std::borrow::Cow<[Node]>, Vec<Style>), step: usize) {
        assert_eq!(a.0.len(), b.0.len(), "шаг {step}: число узлов");
        for (i, (x, y)) in a.1.iter().zip(b.1.iter()).enumerate() {
            assert!(x.same(y), "шаг {step}, узел {i} <{}>: {x:?} != {y:?}", a.0[i].tag);
        }
    }

    #[test]
    fn cache_equals_full_recompute_across_changes() {
        let li = |n: usize| (0..n).map(|i| format!("<li data-jid=\"{i}\">n{i}</li>")).collect::<String>();
        let rest = "<div class=\"box\"><i class=\"flag\">f</i></div><div class=\"void\"></div>\
                    <span class=\"a\">a</span><span class=\"b\">b</span><a href=\"/x\">l</a>\
                    <input type=\"checkbox\"><div data-state=\"off\"><span>s</span></div><p><em>e</em></p>\
                    <q class=\"q\" data-t=\"x\">q</q><table border=\"1\" cellpadding=\"3\"><tr><td>c</td></tr></table>";
        let changed = rest
            .replace("<i class=\"flag\">f</i>", "<i>f</i>")
            .replace("<div class=\"void\"></div>", "<div class=\"void\">t</div>")
            .replace("<span class=\"a\">a</span>", "<span>a</span>")
            .replace("<a href=\"/x\">l</a>", "<a>l</a>")
            .replace("type=\"checkbox\"", "type=\"checkbox\" checked")
            .replace("data-state=\"off\"", "data-state=\"on\"")
            .replace("<p><em>", "<p class=\"skip\"><em>")
            .replace("data-t=\"x\"", "data-t=\"y\"")
            .replace("cellpadding=\"3\"", "cellpadding=\"9\"");
        let steps = [
            doc("", &li(5), rest, ""),
            doc("", &li(5), rest, ""),
            doc("dark", &li(5), rest, ""),
            doc("dark", &li(6), &changed, ""),
            doc("", &li(3), &changed, "font-size: 10px"),
            doc("", &li(3), rest, ""),
            doc("", "", rest, ""),
            doc("", &li(5), rest, ""),
        ];
        let env = Env { vw: 800.0, vh: 600.0, dpr: 1.0 };
        let mut sheet = Sheet::default();
        sheet.add_css(crate::UA, &env, 0);
        sheet.add_css(CSS, &env, 1);
        let mut kept = CascadeCache::with(true);
        for (n, html) in steps.iter().enumerate() {
            let dom = parse(html);
            let full = style_page(&dom, &sheet, &env, &mut CascadeCache::off());
            let cached = style_page(&dom, &sheet, &env, &mut kept);
            check(&cached, &full, n);
            if n == 1 {
                assert_eq!(kept.computed, 0, "без изменений заново ничего не считается");
                assert!(kept.reused > 20);
            }
        }
    }
}
