//! Мелкие операции с адресами.

/// Узел из адреса: `https://a.b/x` → `a.b`.
pub fn host_of(url: &str) -> String {
    url.split_once("://").map(|x| x.1).unwrap_or(url).split('/').next().unwrap_or("").to_string()
}

/// Превращает ссылку `href` со страницы `base` в полный адрес.
/// `#фрагмент` и `?запрос` относятся к той же странице (путь берётся из `base`), обычный путь —
/// к папке `base`, пустая ссылка — сама страница без фрагмента.
pub fn resolve(base: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        return href.into();
    }
    let (scheme, after) = base.split_once("://").unwrap_or(("https", base));
    if let Some(r) = href.strip_prefix("//") {
        return format!("{scheme}://{r}");
    }
    // хост — до первого `/`, `?` или `#`; остаток (путь, запрос, фрагмент) — то, что дальше
    let end = after.find(['/', '?', '#']).unwrap_or(after.len());
    let (host, rest) = (&after[..end], &after[end..]);
    let origin = format!("{scheme}://{host}");
    if href.starts_with('/') {
        return format!("{origin}{href}");
    }
    if href.is_empty() {
        return format!("{origin}{}", rest.split('#').next().unwrap_or(""));
    }
    if href.starts_with('#') {
        return format!("{origin}{}{href}", rest.split('#').next().unwrap_or(""));
    }
    if href.starts_with('?') {
        return format!("{origin}{}{href}", rest.split(['?', '#']).next().unwrap_or(""));
    }
    // обычный путь: папка страницы (до последнего `/` её пути), без запроса и фрагмента
    let path = rest.split(['?', '#']).next().unwrap_or("");
    let dir = match path.rfind('/') {
        Some(i) => &path[..=i],
        None => "/",
    };
    format!("{origin}{dir}{href}")
}

/// Сколько переходов подряд страница может сделать сама (без действий пользователя), прежде чем окно остановит её.
pub const NAV_CHAIN_LIMIT: usize = 20;

/// Почему страница не может перейти на `next` сама: `chain` — её переходы подряд с последнего действия
/// пользователя (последний — текущий адрес), `current` — открытый адрес. `None` — переход можно.
pub fn chain_problem(chain: &[String], current: &str, next: &str) -> Option<String> {
    if chain.len() >= NAV_CHAIN_LIMIT {
        return Some(format!("больше {NAV_CHAIN_LIMIT} переходов подряд без ваших действий"));
    }
    if chain.iter().any(|u| u == next) || (!chain.is_empty() && next == current) {
        return Some("страница ведёт по кругу: этот адрес уже открывался в цепочке переходов".into());
    }
    None
}

/// Поисковая страница для текста, который не похож на адрес.
const SEARCH: &str = "https://www.google.com/search?q=";

/// Процентное кодирование для запроса поиска: буквы, цифры и `-_.~` как есть, пробел — `+`,
/// остальное (в том числе русские буквы) байтами UTF-8 в виде `%XX`.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Узел из введённого текста (до первого `/`, `?`, `#`), без порта.
fn typed_host(s: &str) -> &str {
    let end = s.find(['/', '?', '#']).unwrap_or(s.len());
    let h = &s[..end];
    h.rsplit_once(':').map_or(h, |x| if x.1.chars().all(|c| c.is_ascii_digit()) { x.0 } else { h })
}

/// Похоже ли на имя сайта: `localhost` или имя с точкой, где ни одна часть не пустая (`a.b`, `127.0.0.1`).
fn looks_like_host(s: &str) -> bool {
    let h = typed_host(s);
    if h.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let mut parts = h.split('.');
    let first = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    !first.is_empty() && !rest.is_empty() && rest.iter().all(|p| !p.is_empty()) && !h.contains(':')
}

/// Что делать с текстом из адресной строки: возвращает адрес для открытия.
/// - есть `://` и нет пробелов — как есть;
/// - `about:…` — как есть;
/// - абсолютный путь (`/…`) или `file:…` — адрес вида `file:///…`;
/// - есть точка (и все части имени непустые) или `localhost`, пробелов нет — добавляется `https://`;
/// - всё остальное — поиск в Google с процентным кодированием.
/// Пустой ввод даёт пустую строку (открывать нечего).
pub fn from_input(input: &str) -> String {
    let t = input.trim();
    if t.is_empty() {
        return String::new();
    }
    let spaced = t.chars().any(char::is_whitespace);
    if !spaced && (t.contains("://") || t.starts_with("about:")) {
        return t.to_string();
    }
    if let Some(rest) = t.strip_prefix("file:") {
        return format!("file:///{}", rest.trim_start_matches('/').replace(' ', "%20"));
    }
    if t.starts_with('/') {
        return format!("file://{}", t.replace(' ', "%20"));
    }
    if !spaced && looks_like_host(t) {
        return format!("https://{t}");
    }
    format!("{SEARCH}{}", percent_encode(t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves() {
        assert_eq!(resolve("https://a.b/x/y.html?q=1", "z.css"), "https://a.b/x/z.css");
        assert_eq!(resolve("https://a.b/x/y", "/z.css"), "https://a.b/z.css");
        assert_eq!(resolve("https://a.b/x", "//c.d/e"), "https://c.d/e");
        assert_eq!(resolve("https://a.b/x", "http://c.d/e"), "http://c.d/e");
        assert_eq!(host_of("https://a.b/x"), "a.b");
    }

    #[test]
    fn resolves_fragment_and_query_on_same_page() {
        // #фрагмент: та же страница, с её запросом
        assert_eq!(resolve("https://a.b/x/y.html?q=1", "#s"), "https://a.b/x/y.html?q=1#s");
        assert_eq!(resolve("https://a.b/x/y.html", "#s"), "https://a.b/x/y.html#s");
        assert_eq!(resolve("https://a.b/x/y.html#old", "#new"), "https://a.b/x/y.html#new");
        // ?запрос: та же страница, новый запрос
        assert_eq!(resolve("https://a.b/x/y.html", "?p=2"), "https://a.b/x/y.html?p=2");
        assert_eq!(resolve("https://a.b/x/y.html?q=1#f", "?p=2"), "https://a.b/x/y.html?p=2");
        // пустая ссылка: сама страница без фрагмента
        assert_eq!(resolve("https://a.b/x/y.html?q=1#f", ""), "https://a.b/x/y.html?q=1");
    }

    #[test]
    fn resolves_relative_paths_without_query_or_fragment_leaking() {
        assert_eq!(resolve("https://a.b/x/y.html?q=1#f", "z.css"), "https://a.b/x/z.css");
        assert_eq!(resolve("https://a.b/x/y.html#f", "z/w?a=1"), "https://a.b/x/z/w?a=1");
        // у адреса без пути папка — корень
        assert_eq!(resolve("https://a.b", "x"), "https://a.b/x");
        assert_eq!(resolve("https://a.b?q=1", "x"), "https://a.b/x");
        assert_eq!(resolve("https://a.b", "#s"), "https://a.b#s");
        assert_eq!(resolve("https://a.b/", "/z"), "https://a.b/z");
    }

    #[test]
    fn chain_stops_loops_and_long_chains() {
        let c = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // первый переход после действия пользователя — можно, даже на ту же страницу
        assert_eq!(chain_problem(&[], "https://a.b/", "https://a.b/"), None);
        assert_eq!(chain_problem(&c(&["https://a.b/"]), "https://a.b/", "https://c.d/"), None);
        // A → B → A: петля
        assert!(chain_problem(&c(&["https://a.b/", "https://c.d/"]), "https://c.d/", "https://a.b/").is_some());
        // самоперенаправление внутри цепочки
        assert!(chain_problem(&c(&["https://a.b/"]), "https://a.b/", "https://a.b/").is_some());
        // предел глубины
        let long: Vec<String> = (0..NAV_CHAIN_LIMIT).map(|i| format!("https://h{i}.b/")).collect();
        assert!(chain_problem(&long, "https://h0.b/", "https://new.b/").is_some());
        assert_eq!(chain_problem(&long[1..], "https://h0.b/", "https://new.b/"), None);
    }

    #[test]
    fn input_with_scheme_is_kept() {
        assert_eq!(from_input("https://a.b/x?y=1"), "https://a.b/x?y=1");
        assert_eq!(from_input("  http://localhost:3000/  "), "http://localhost:3000/");
        assert_eq!(from_input("ftp://x"), "ftp://x");
        assert_eq!(from_input("about:blank"), "about:blank");
    }

    #[test]
    fn input_that_looks_like_site_gets_https() {
        assert_eq!(from_input("example.com"), "https://example.com");
        assert_eq!(from_input("news.ycombinator.com/item?id=1"), "https://news.ycombinator.com/item?id=1");
        assert_eq!(from_input("localhost"), "https://localhost");
        assert_eq!(from_input("localhost:8080/a"), "https://localhost:8080/a");
        assert_eq!(from_input("127.0.0.1:8000"), "https://127.0.0.1:8000");
        assert_eq!(from_input("пример.рф"), "https://пример.рф");
    }

    #[test]
    fn input_paths_become_file_urls() {
        assert_eq!(from_input("/Users/a/page.html"), "file:///Users/a/page.html");
        assert_eq!(from_input("/Users/a/my page.html"), "file:///Users/a/my%20page.html");
        assert_eq!(from_input("file:///tmp/x.html"), "file:///tmp/x.html");
        assert_eq!(from_input("file:/tmp/x.html"), "file:///tmp/x.html");
    }

    #[test]
    fn input_otherwise_is_search() {
        assert_eq!(from_input("погода"), "https://www.google.com/search?q=%D0%BF%D0%BE%D0%B3%D0%BE%D0%B4%D0%B0");
        assert_eq!(from_input("rust lang"), "https://www.google.com/search?q=rust+lang");
        // точка есть, но пробел — это поиск
        assert_eq!(from_input("how to e.g. rust"), "https://www.google.com/search?q=how+to+e.g.+rust");
        // пустые части имени — не сайт
        assert_eq!(from_input("e.g."), "https://www.google.com/search?q=e.g.");
        assert_eq!(from_input(".com"), "https://www.google.com/search?q=.com");
        // спецзнаки кодируются
        assert_eq!(from_input("a&b=c#d"), "https://www.google.com/search?q=a%26b%3Dc%23d");
        // схема в середине фразы с пробелами — не адрес
        assert_eq!(from_input("what is http://x.y"), "https://www.google.com/search?q=what+is+http%3A%2F%2Fx.y");
    }

    #[test]
    fn empty_input_is_empty() {
        assert_eq!(from_input(""), "");
        assert_eq!(from_input("   "), "");
    }

    #[test]
    fn percent_encoding() {
        assert_eq!(percent_encode("a b-c_d.e~"), "a+b-c_d.e~");
        assert_eq!(percent_encode("é"), "%C3%A9");
        assert_eq!(percent_encode("100%"), "100%25");
    }
}
