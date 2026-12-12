//! Мелкие операции с адресами.

/// Узел из адреса: `https://a.b/x` → `a.b`.
pub fn host_of(url: &str) -> String {
    url.split_once("://")
        .map(|x| x.1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or("")
        .to_string()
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
    format!(
        "{}/{}",
        &path[..path.rfind('/').unwrap_or(path.len())],
        href
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves() {
        assert_eq!(
            resolve("https://a.b/x/y.html?q=1", "z.css"),
            "https://a.b/x/z.css"
        );
        assert_eq!(resolve("https://a.b/x/y", "/z.css"), "https://a.b/z.css");
        assert_eq!(resolve("https://a.b/x", "//c.d/e"), "https://c.d/e");
        assert_eq!(resolve("https://a.b/x", "http://c.d/e"), "http://c.d/e");
        assert_eq!(host_of("https://a.b/x"), "a.b");
    }
}
