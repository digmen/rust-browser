pub mod check;
pub mod css;
pub mod html;
pub mod layout;
pub mod paint;
pub mod snapshot;
pub mod style;
pub mod svg;

pub const UA: &str = r#"
html, body, div, p, section, article, header, footer, nav, main, aside, h1, h2, h3, h4, h5, h6, ul, ol, li, form, figure, figcaption, blockquote, pre, hr, dl, dt, dd, fieldset, legend, address, details, summary, center, menu, dialog, search { display: block }
li { display: list-item }
head, script, style, link, meta, title, template, noscript, base, datalist, param, source, track, area, map, [hidden], dialog:not([open]) { display: none }
body { margin: 8px }
p, blockquote, figure, dl, ul, ol, menu { margin-top: 1em; margin-bottom: 1em }
ul, ol, menu { padding-left: 40px }
h1 { font-size: 2em; margin-top: .67em; margin-bottom: .67em; font-weight: bold }
h2 { font-size: 1.5em; margin-top: .83em; margin-bottom: .83em; font-weight: bold }
h3 { font-size: 1.17em; margin-top: 1em; margin-bottom: 1em; font-weight: bold }
h4 { margin-top: 1.33em; margin-bottom: 1.33em; font-weight: bold }
b, strong, th { font-weight: bold }
pre, code, kbd, samp, tt { font-family: monospace }
pre { white-space: pre; margin: 1em 0 }
button, input, select, textarea { display: inline-block; margin: 0; font-size: 13.333px; line-height: normal }
button { padding: 1px 6px; border: 2px outset; box-sizing: border-box; text-align: center }
input { padding: 1px 2px; border: 2px inset }
input[type=button], input[type=submit], input[type=reset], select { box-sizing: border-box }
input[type=checkbox], input[type=radio] { margin: 3px 3px 3px 4px; padding: 0; border: 0; box-sizing: border-box }
input[type=radio] { margin: 3px 3px 0 5px }
textarea { padding: 2px; border: 1px solid; font-family: monospace }
img, svg, video, canvas, iframe { display: inline-block }
svg:not(:root) { overflow: hidden }
iframe { border: 2px inset }
table { display: block; box-sizing: border-box }
thead, tbody, tfoot, caption { display: block }
tr { display: flex }
td, th { display: block; flex: 1 1 0; padding: 1px; min-width: 0 }
th { font-weight: bold; text-align: center }
caption { text-align: center }
hr { border: 1px inset; margin: .5em auto }
"#;

/// Страница на входе слоя вёрстки: дерево, файлы стилей и адрес (от него считаются относительные ссылки).
pub struct Page {
    pub dom: Vec<html::Node>,
    pub list: Vec<(String, String)>,
    pub url: String,
}

/// Загружает отчёт jsvm (поле html) и список css-файлов страницы.
pub fn load(rep: &str, cssdir: Option<&str>) -> Page {
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(rep).unwrap()).unwrap();
    let dom = html::parse(j["html"].as_str().expect("в отчёте нет html"));
    let list = cssdir
        .map(|d| {
            std::fs::read_to_string(format!("{d}/list.txt"))
                .unwrap_or_default()
                .lines()
                .filter_map(|l| {
                    let (i, u) = l.split_once(' ')?;
                    Some((u.to_string(), format!("{d}/{i}.css")))
                })
                .collect()
        })
        .unwrap_or_default();
    Page { dom, list, url: j["url"].as_str().unwrap_or("").to_string() }
}

/// Таблица стилей в порядке документа: <link rel=stylesheet> → файл, <style> → текст.
pub fn sheet(p: &Page, env: &css::Env) -> (css::Sheet, usize) {
    let mut sheet = css::Sheet::default();
    sheet.add_css(UA, env, 0);
    let mut ncss = 0usize;
    let mut used = std::collections::HashSet::new();
    for nd in &p.dom {
        if nd.tag == "style" {
            // текст стиля лежит в дочерних текстовых узлах
            let t: String = nd.kids.iter().map(|&k| p.dom[k].text.as_str()).collect::<Vec<_>>().concat();
            let t = if t.is_empty() { nd.text.clone() } else { t };
            sheet.add_css(&t, env, 1);
            ncss += t.len();
        }
        if nd.tag == "link" && nd.attr("rel").map_or(false, |r| r.contains("stylesheet")) {
            if let Some(h) = nd.attr("href") {
                if let Some((u, f)) = p.list.iter().find(|(u, _)| u == h || u.ends_with(h) || h.ends_with(u.as_str())) {
                    if used.insert(u.clone()) {
                        if let Ok(t) = std::fs::read_to_string(f) {
                            ncss += t.len();
                            sheet.add_css(&t, env, 1);
                        }
                    }
                }
            }
        }
    }
    for (u, f) in &p.list {
        if !used.contains(u) {
            if let Ok(t) = std::fs::read_to_string(f) {
                ncss += t.len();
                sheet.add_css(&t, env, 1);
            }
        }
    }
    (sheet, ncss)
}
