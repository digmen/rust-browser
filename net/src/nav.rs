//! Адреса для переадресаций (Location относительно текущего адреса) и заголовок Referer,
//! как в Chrome по умолчанию (strict-origin-when-cross-origin).

/// Адрес из Location относительно адреса запроса `base` (RFC 3986, упрощённо: схема, хост, путь с точками).
pub fn join_url(base: &str, loc: &str) -> Option<String> {
    if loc.starts_with("http://") || loc.starts_with("https://") { return Some(loc.to_string()); }
    let no_frag = base.split('#').next().unwrap_or(base);
    if loc.is_empty() { return Some(no_frag.to_string()); }
    if loc.starts_with('#') { return Some(format!("{no_frag}{loc}")); }
    let (scheme, rest) = base.split_once("://")?;
    if let Some(r) = loc.strip_prefix("//") { return Some(format!("{scheme}://{r}")); }
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let origin = format!("{scheme}://{}", &rest[..auth_end]);
    let base_path = rest[auth_end..].split(['?', '#']).next().unwrap_or("");
    let base_path = if base_path.is_empty() { "/" } else { base_path };
    if loc.starts_with('?') { return Some(format!("{origin}{base_path}{loc}")); }
    let (path_part, tail) = match loc.find(['?', '#']) {
        Some(i) => (&loc[..i], &loc[i..]),
        None => (loc, ""),
    };
    let joined = if path_part.starts_with('/') {
        path_part.to_string()
    } else {
        // base_path начинается с «/», так что последний «/» есть всегда
        let dir_end = base_path.rfind('/').unwrap_or(0) + 1;
        format!("{}{path_part}", &base_path[..dir_end])
    };
    Some(format!("{origin}{}{tail}", remove_dots(&joined)))
}

/// Убирает «.» и «..» из пути (путь начинается с «/»).
fn remove_dots(p: &str) -> String {
    let segs: Vec<&str> = p.split('/').collect();
    let n = segs.len();
    let mut out: Vec<&str> = Vec::new();
    for (i, s) in segs.iter().enumerate().skip(1) {
        match *s {
            "." => { if i == n - 1 { out.push(""); } }
            ".." => {
                out.pop();
                if i == n - 1 { out.push(""); }
            }
            other => out.push(other),
        }
    }
    format!("/{}", out.join("/"))
}

/// «схема://хост[:порт]» в нижнем регистре; None, если адрес без схемы.
fn origin_of(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let auth = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    let auth = auth.rsplit('@').next().unwrap_or(auth);
    Some(format!("{}://{}", scheme.to_ascii_lowercase(), auth.to_ascii_lowercase()))
}

/// Referer для запроса к `target` со страницы `page`, как Chrome по умолчанию:
/// тот же сайт — полный адрес страницы без фрагмента; чужой сайт — только адрес сайта с «/» на конце;
/// переход с https на http — не шлём совсем.
pub fn referer_for(page: &str, target: &str) -> Option<String> {
    let p_origin = origin_of(page)?;
    let t_origin = origin_of(target)?;
    if p_origin == t_origin { return Some(page.split('#').next().unwrap_or(page).to_string()); }
    if p_origin.starts_with("https://") && t_origin.starts_with("http://") { return None; }
    Some(format!("{p_origin}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_locations_resolve_like_browsers() {
        assert_eq!(join_url("http://a.b/x/y?q=1", "/z").unwrap(), "http://a.b/z");
        assert_eq!(join_url("http://a.b/x/y", "z").unwrap(), "http://a.b/x/z");
        assert_eq!(join_url("http://a.b/x/y", "../z?k#f").unwrap(), "http://a.b/z?k#f");
        assert_eq!(join_url("http://a.b/x", "//c.d/p").unwrap(), "http://c.d/p");
        assert_eq!(join_url("https://a.b/p?x=1#f", "?y=2").unwrap(), "https://a.b/p?y=2");
        assert_eq!(join_url("https://a.b/p?x=1#f", "#g").unwrap(), "https://a.b/p?x=1#g");
        assert_eq!(join_url("http://a.b", "/").unwrap(), "http://a.b/");
        assert_eq!(join_url("http://a.b", "c").unwrap(), "http://a.b/c");
        assert_eq!(join_url("http://a.b/x", "https://e.f/").unwrap(), "https://e.f/");
        assert_eq!(join_url("http://a.b/x/y", "/a/./b/../c/").unwrap(), "http://a.b/a/c/");
        assert_eq!(join_url("http://a.b/x", "/..").unwrap(), "http://a.b/");
    }

    #[test]
    fn referer_follows_chrome_default_policy() {
        assert_eq!(referer_for("https://a.b/p?q#f", "https://a.b/img.png").unwrap(), "https://a.b/p?q");
        assert_eq!(referer_for("https://a.b/p", "https://c.d/x").unwrap(), "https://a.b/");
        assert_eq!(referer_for("http://a.b/p", "https://c.d/x").unwrap(), "http://a.b/");
        assert_eq!(referer_for("https://a.b/p", "http://c.d/x"), None);
        assert_eq!(referer_for("https://A.b/p", "https://a.b/x").unwrap(), "https://A.b/p");
    }
}
