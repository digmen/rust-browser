//! Псевдоэлементы `::before` и `::after`: перед вычислением стилей в дерево добавляются настоящие узлы.
//!
//! Узел-псевдоэлемент получает индекс в конце списка (родитель всегда раньше потомка, как и у остальных узлов),
//! в списке детей породившего элемента встаёт первым (before) или последним (after). Если у него есть
//! текст `content`, под ним создаётся обычный текстовый узел. Стили берутся из правил с `pseudo` 1 или 2.

use super::cache::Matches;
use crate::css::Sheet;
use crate::html::Node;
use std::borrow::Cow;

/// Элементы, у которых псевдоэлементов нет (замещаемые и без содержимого).
const NO_PSEUDO: &[&str] = &[
    "img", "input", "br", "hr", "textarea", "select", "svg", "video", "canvas", "iframe", "area", "base", "col",
    "embed", "link", "meta", "source", "track", "wbr", "script", "style", "head", "title",
];

/// Дерево с добавленными узлами `::before`/`::after`; без правил с псевдоэлементами — то же дерево без копирования.
pub fn expand<'a>(dom: &'a [Node], sheet: &Sheet) -> Cow<'a, [Node]> {
    if !sheet.rules.iter().any(|r| r.pseudo != 0) {
        return Cow::Borrowed(dom);
    }
    let m = super::CascadeCache::off().match_all(dom, sheet);
    expand_matched(dom, sheet, &m)
}

/// То же, когда правила элементов уже подобраны.
pub(super) fn expand_matched<'a>(dom: &'a [Node], sheet: &Sheet, m: &Matches) -> Cow<'a, [Node]> {
    // (элемент, какой псевдоэлемент, текст)
    let mut add: Vec<(usize, u8, String)> = vec![];
    for (e, nd) in dom.iter().enumerate() {
        if !nd.is_el() || NO_PSEUDO.contains(&nd.tag.as_str()) {
            continue;
        }
        let rules = m.of(e);
        for pe in 1..=2u8 {
            // побеждает последнее по приоритету объявление content
            let mut best: Option<((u8, u8, u32, u32), &str)> = None;
            for &ri in rules {
                let r = &sheet.rules[ri as usize];
                if r.pseudo != pe {
                    continue;
                }
                for dc in r.decls.iter().filter(|dc| dc.name == "content") {
                    let key = (dc.imp as u8, r.origin, r.spec, r.order);
                    if best.map_or(true, |(k, _)| key >= k) {
                        best = Some((key, dc.value.as_str()));
                    }
                }
            }
            if let Some(text) = best.and_then(|(_, v)| content_text(v, nd)) {
                add.push((e, pe, text));
            }
        }
    }
    if add.is_empty() {
        return Cow::Borrowed(dom);
    }
    let mut out = dom.to_vec();
    for (e, pe, text) in add {
        let mut n = Node::new(if pe == 1 { "::before" } else { "::after" }, e);
        n.pseudo = pe;
        let id = out.len();
        out.push(n);
        if !text.is_empty() {
            let mut t = Node::new("#text", id);
            t.text = text;
            let tid = out.len();
            out.push(t);
            out[id].kids.push(tid);
        }
        if pe == 1 {
            out[e].kids.insert(0, id);
        } else {
            out[e].kids.push(id);
        }
    }
    Cow::Owned(out)
}

/// Значение `content` → строка. `None`: коробки нет (none, normal или не разобрали).
/// Картинки и счётчики пока дают пустую строку: коробка создаётся, текста в ней нет.
fn content_text(v: &str, owner: &Node) -> Option<String> {
    let v = v.trim();
    let low = v.to_ascii_lowercase();
    if low == "none" || low == "normal" || v.is_empty() {
        return None;
    }
    let cs: Vec<char> = v.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '"' || c == '\'' {
            i += 1;
            while i < cs.len() && cs[i] != c {
                if cs[i] == '\\' && i + 1 < cs.len() {
                    i += 1;
                    if cs[i].is_ascii_hexdigit() {
                        let st = i;
                        while i < cs.len() && i - st < 6 && cs[i].is_ascii_hexdigit() {
                            i += 1;
                        }
                        let hex: String = cs[st..i].iter().collect();
                        if let Some(ch) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                            out.push(ch);
                        }
                        if i < cs.len() && cs[i] == ' ' {
                            i += 1;
                        }
                        continue;
                    }
                    if cs[i] == '\n' {
                        i += 1;
                        continue;
                    }
                }
                out.push(cs[i]);
                i += 1;
            }
            i += 1;
        } else if c == '/' {
            // «/ "альтернативный текст"» в конце — для скринридеров, на экране не виден
            break;
        } else if c.is_whitespace() {
            i += 1;
        } else {
            // функция или ключевое слово: читаем до пробела вне скобок
            let st = i;
            let mut depth = 0;
            while i < cs.len() && (depth > 0 || !cs[i].is_whitespace()) {
                match cs[i] {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            let tok: String = cs[st..i].iter().collect();
            let tl = tok.to_ascii_lowercase();
            if let Some(arg) = tl.strip_prefix("attr(").and_then(|a| a.strip_suffix(')')) {
                out.push_str(owner.attr(arg.split_whitespace().next().unwrap_or("")).unwrap_or(""));
            } else if tl == "open-quote" {
                out.push('\u{201c}');
            } else if tl == "close-quote" {
                out.push('\u{201d}');
            }
        }
    }
    Some(out)
}
