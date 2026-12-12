//! Снимок страницы в один самодостаточный html-файл (без скриптов, стили вписаны в <style>).
//! Нужен для повторяемых проверок: живой сайт каждый раз отдаёт немного другое дерево,
//! а снимок раскладывается и рисуется одинаково. Включается переменной SNAP_SAVE=<файл> при `browser --test`.

use crate::html::Node;
use crate::Page;
use std::fmt::Write;

const VOID: &[&str] = &["area", "base", "br", "col", "embed", "hr", "img", "input", "meta", "source", "track", "wbr"];

fn esc_attr(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
}

fn esc_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;")
}

/// Текст стилей, на который ссылается <link rel=stylesheet>, по списку файлов страницы.
fn linked_css(p: &Page, href: &str) -> Option<(String, String)> {
    let (u, f) = p.list.iter().find(|(u, _)| u == href || u.ends_with(href) || href.ends_with(u.as_str()))?;
    Some((u.clone(), std::fs::read_to_string(f).ok()?))
}

fn write_node(p: &Page, n: usize, used: &mut Vec<String>, out: &mut String) {
    let nd: &Node = &p.dom[n];
    match nd.tag.as_str() {
        "#text" => out.push_str(&esc_text(&nd.text)),
        "#document" => {
            for &k in &nd.kids {
                write_node(p, k, used, out);
            }
        }
        "script" | "noscript" => {}
        "link" => {
            let is_css = nd.attr("rel").map_or(false, |r| r.contains("stylesheet"));
            if let (true, Some(h)) = (is_css, nd.attr("href")) {
                if let Some((u, css)) = linked_css(p, h) {
                    if !used.contains(&u) {
                        used.push(u);
                        let _ = write!(out, "<style>{css}</style>");
                    }
                }
            }
        }
        "style" => {
            let t: String = nd.kids.iter().map(|&k| p.dom[k].text.as_str()).collect();
            let _ = write!(out, "<style>{}</style>", if t.is_empty() { &nd.text } else { &t });
        }
        tag => {
            let _ = write!(out, "<{tag}");
            for (k, v) in &nd.attrs {
                let _ = write!(out, " {k}=\"{}\"", esc_attr(v));
            }
            out.push('>');
            if VOID.contains(&tag) {
                return;
            }
            for &k in &nd.kids {
                write_node(p, k, used, out);
            }
            let _ = write!(out, "</{tag}>");
        }
    }
}

/// Страница одним html-текстом.
pub fn to_html(p: &Page) -> String {
    let mut out = String::new();
    let mut used = vec![];
    write_node(p, 0, &mut used, &mut out);
    // файлы стилей без <link> попадают в конец, как это делает `sheet`
    for (u, f) in &p.list {
        if !used.contains(u) {
            if let Ok(t) = std::fs::read_to_string(f) {
                let _ = write!(out, "<style>{t}</style>");
            }
        }
    }
    out
}
