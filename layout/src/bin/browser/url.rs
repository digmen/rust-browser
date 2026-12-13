//! Мелкие операции с адресами.

/// Узел из адреса: `https://a.b/x` → `a.b`.
pub fn host_of(url: &str) -> String {
    url.split_once("://").map(|x| x.1).unwrap_or(url).split('/').next().unwrap_or("").to_string()
}

/// Превращает ссылку `href` со страницы `base` в полный адрес.
pub fn resolve(base: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        return href.into();
    }
    let scheme = base.split("://").next().unwrap_or("https");
    if let Some(r) = href.strip_prefix("//") {
        return format!("{scheme}://{r}");
    }
    let after = base.split_once("://").map(|x| x.1).unwrap_or(base);
    let host = after.split('/').next().unwrap_or("");
    if href.starts_with('/') {
        return format!("{scheme}://{host}{href}");
    }
    let path = base.split(['?', '#']).next().unwrap_or(base);
    format!("{}/{}", &path[..path.rfind('/').unwrap_or(path.len())], href)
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
