pub mod check;
pub mod css;
pub mod fontreg;
pub mod html;
pub mod layout;
pub mod memtrace;
pub mod paint;
pub mod snapshot;
pub mod style;
pub mod svg;
pub mod sysfonts;

pub const UA: &str = r#"
html, body, div, p, section, article, header, footer, nav, main, aside, h1, h2, h3, h4, h5, h6, ul, ol, li, form, figure, figcaption, blockquote, pre, hr, dl, dt, dd, fieldset, legend, address, details, summary, center, menu, dialog, search { display: block }
li { display: list-item }
ul { list-style-type: disc }
ul ul, ol ul { list-style-type: circle }
ul ul ul, ul ol ul, ol ul ul, ol ol ul { list-style-type: square }
ol { list-style-type: decimal }
a:link { color: #0000ee; text-decoration: underline }
u, ins { text-decoration: underline }
s, strike, del { text-decoration: line-through }
head, script, style, link, meta, title, template, noscript, base, datalist, param, source, track, area, map, [hidden], input[type=hidden], dialog:not([open]) { display: none }
details:not([open]) > :not(summary) { display: none }
body { margin: 8px }
p, blockquote, figure, dl, ul, ol, menu { margin-top: 1em; margin-bottom: 1em }
ul, ol, menu { padding-left: 40px }
h1 { font-size: 2em; margin-top: .67em; margin-bottom: .67em; font-weight: bold }
h2 { font-size: 1.5em; margin-top: .83em; margin-bottom: .83em; font-weight: bold }
h3 { font-size: 1.17em; margin-top: 1em; margin-bottom: 1em; font-weight: bold }
h4 { margin-top: 1.33em; margin-bottom: 1.33em; font-weight: bold }
b, strong, th { font-weight: bold }
pre, code, kbd, samp, tt { font-family: monospace }
em, i, cite, dfn, var, address { font-style: italic }
small { font-size: smaller }
big { font-size: larger }
sub, sup { font-size: smaller }
pre { white-space: pre; margin: 1em 0 }
button, input, select, textarea { display: inline-block; margin: 0; font-size: 13.333px; line-height: normal }
button { padding: 1px 6px; border: 2px outset; box-sizing: border-box; text-align: center }
input { padding: 1px 2px; border: 2px inset }
input[type=button], input[type=submit], input[type=reset], select { box-sizing: border-box }
select { border: 1px solid #767676; background-color: #fff; padding: 0 }
input[type=checkbox], input[type=radio] { margin: 3px 3px 3px 4px; padding: 0; border: 0; box-sizing: border-box }
fieldset { margin: 0 2px; padding: 0.35em 0.75em 0.625em }
input[type=radio] { margin: 3px 3px 0 5px }
textarea { padding: 2px; border: 1px solid; font-family: monospace }
/* рамка фокуса: поле с фокусом (с кареткой) берёт синюю рамку, как в Chrome */
input[data-focus], textarea[data-focus], select[data-focus] { border-color: #005fcc }
img, svg, video, canvas, iframe { display: inline-block }
svg:not(:root) { overflow: hidden }
iframe { border: 2px inset }
table { display: table; box-sizing: border-box }
thead, tbody, tfoot, caption { display: block }
tr { display: table-row }
td, th { display: table-cell; min-width: 0 }
th { font-weight: bold; text-align: center }
caption { text-align: center }
center { text-align: -webkit-center }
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
    memtrace::mark("таблица стилей: начало разбора");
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
    declare_faces(&sheet, &p.url);
    memtrace::mark("таблица стилей: разобрана");
    (sheet, ncss)
}

/// Правила @font-face → реестр веб-шрифтов: адреса в очередь на загрузку.
/// Сначала берём не-woff2 адрес (ttf, otf, woff), если его нет — woff2 (его распаковывает webfonts.rs).
fn declare_faces(sheet: &css::Sheet, base: &str) {
    for ff in &sheet.font_faces {
        let is_woff2 = |s: &css::FontSrc| {
            s.format.to_ascii_lowercase().contains("woff2") || s.url.to_ascii_lowercase().contains(".woff2")
        };
        let pick = |want_woff2: bool| {
            ff.src.iter().filter(|s| is_woff2(s) == want_woff2).find_map(|s| paint::resolve(base, &s.url))
        };
        if let Some(url) = pick(false).or_else(|| pick(true)) {
            fontreg::declare(&ff.family, ff.weight.0, ff.italic, &url);
        }
    }
}

/// Подготовленные стили: разобранная таблица и ключ, по которому её можно не разбирать заново.
/// Ключ — хэш текстов <style>, адресов и размеров/дат css-файлов и размеров окна (от них зависят @media).
/// Пока ключ тот же, кадр берёт готовую таблицу; изменился любой стиль или размер окна — разбор заново.
#[derive(Default)]
pub struct StyleCache {
    key: Option<u64>,
    sheet: css::Sheet,
    /// вычисленные стили прошлого прохода по этой таблице
    cascade: style::CascadeCache,
    /// сколько раз таблицу пришлось разбирать (для замеров и тестов)
    pub parses: usize,
}

impl StyleCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Готовая таблица стилей страницы; разбирает css только если ключ изменился.
    pub fn get(&mut self, p: &Page, env: &css::Env) -> &css::Sheet {
        let k = style_key(p, env);
        if self.key != Some(k) {
            // старую таблицу отпускаем до разбора новой: в пике памяти не две таблицы сразу
            self.key = None;
            self.sheet = css::Sheet::default();
            self.cascade = style::CascadeCache::new();
            self.sheet = sheet(p, env).0;
            self.key = Some(k);
            self.parses += 1;
        }
        &self.sheet
    }

    /// Таблица стилей и кэш вычисленных стилей к ней.
    pub fn both(&mut self, p: &Page, env: &css::Env) -> (&css::Sheet, &mut style::CascadeCache) {
        self.get(p, env);
        (&self.sheet, &mut self.cascade)
    }

    /// Счётчики последнего прохода: (посчитано заново, взято из кэша).
    pub fn counts(&self) -> (usize, usize) {
        (self.cascade.computed, self.cascade.reused)
    }
}

/// Хэш всего, от чего зависит таблица стилей. Файлы css не читаются, берутся только размер и дата.
pub fn style_key(p: &Page, env: &css::Env) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (env.vw.to_bits(), env.vh.to_bits(), env.dpr.to_bits()).hash(&mut h);
    for nd in &p.dom {
        if nd.tag == "style" {
            nd.text.hash(&mut h);
            for &k in &nd.kids {
                p.dom[k].text.hash(&mut h);
            }
        } else if nd.tag == "link" {
            nd.attr("rel").hash(&mut h);
            nd.attr("href").hash(&mut h);
        }
    }
    for (u, f) in &p.list {
        u.hash(&mut h);
        f.hash(&mut h);
        if let Ok(m) = std::fs::metadata(f) {
            m.len().hash(&mut h);
            m.modified().ok().hash(&mut h);
        }
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(css: &str) -> Page {
        Page { dom: html::parse(&format!("<style>{css}</style><p>x</p>")), list: vec![], url: String::new() }
    }

    #[test]
    fn style_cache_parses_once_per_change() {
        let mut c = StyleCache::new();
        let env = css::Env { vw: 800.0, vh: 600.0, dpr: 1.0 };
        c.get(&page("p{color:red}"), &env);
        c.get(&page("p{color:red}"), &env);
        assert_eq!(c.parses, 1);
        c.get(&page("p{color:blue}"), &env);
        assert_eq!(c.parses, 2);
        c.get(&page("p{color:blue}"), &css::Env { vw: 400.0, vh: 600.0, dpr: 1.0 });
        assert_eq!(c.parses, 3);
    }
}
