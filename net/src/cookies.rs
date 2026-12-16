//! Куки по правилам Chrome: разбор Set-Cookie (Domain, Path, Expires/Max-Age, Secure, HttpOnly, SameSite,
//! префиксы __Secure- и __Host-), отправка по адресу, document.cookie и постоянные куки на диске.
//! Свой список, а не куки ureq: ureq не отдаёт домен и путь, без них не сделать document.cookie и файл.
//! Сессионные куки живут до конца работы браузера и на диск не пишутся, как в Chrome по умолчанию.
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SameSite { Unset, Lax, Strict, None }

impl SameSite {
    fn code(self) -> u8 {
        match self { SameSite::Unset => 0, SameSite::Lax => 1, SameSite::Strict => 2, SameSite::None => 3 }
    }
    fn from_code(s: &str) -> SameSite {
        match s { "1" => SameSite::Lax, "2" => SameSite::Strict, "3" => SameSite::None, _ => SameSite::Unset }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    /// Домен без точки в начале, в нижнем регистре.
    pub domain: String,
    /// Без атрибута Domain: уходит только на точный хост.
    pub host_only: bool,
    pub path: String,
    /// Unix-секунды; None — сессионная кука.
    pub expires: Option<u64>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
    /// Порядок создания: при равном пути раньше созданная уходит первой.
    seq: u64,
}

struct Jar {
    cookies: Vec<Cookie>,
    seq: u64,
    /// Писать ли постоянные куки на диск; включает браузер вызовом use_disk(). Без него диск не трогаем.
    disk: bool,
}

fn jar() -> MutexGuard<'static, Jar> {
    static J: OnceLock<Mutex<Jar>> = OnceLock::new();
    J.get_or_init(|| Mutex::new(Jar { cookies: Vec::new(), seq: 0, disk: false }))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Включает постоянные куки на диске: читает сохранённые при прошлом запуске и дальше пишет туда новые.
/// Вызывать один раз при старте браузера; тесты и утилиты без него работают только в памяти.
pub fn use_disk() {
    let mut j = jar();
    if j.disk { return; }
    j.disk = true;
    j.cookies = load_file(&file_path(), now());
    j.seq = j.cookies.len() as u64;
}

/// Файл постоянных кук. Лежит в «Поддержке приложений», а не в «Кэше»: macOS кэш иногда чистит, а логины терять нельзя.
pub fn file_path() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join("Library/Application Support/rust-browser/net/cookies.tsv")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Схема (да — https), хост в нижнем регистре без порта и скобок IPv6, путь без запроса и фрагмента.
fn split_url(url: &str) -> Option<(bool, String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let https = match scheme.to_ascii_lowercase().as_str() {
        "https" => true,
        "http" => false,
        _ => return None,
    };
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let auth = rest[..auth_end].rsplit('@').next().unwrap_or("");
    let host = match auth.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => auth.split(':').next().unwrap_or(""),
    };
    let path = rest[auth_end..].split(['?', '#']).next().unwrap_or("");
    let path = if path.is_empty() { "/" } else { path };
    Some((https, host.to_ascii_lowercase(), path.to_string()))
}

/// Путь по умолчанию (RFC 6265, 5.1.4): каталог запроса.
fn default_path(p: &str) -> String {
    match p.rfind('/') {
        Some(i) if i > 0 => p[..i].to_string(),
        _ => "/".to_string(),
    }
}

fn path_matches(cookie_path: &str, req: &str) -> bool {
    req == cookie_path
        || (req.starts_with(cookie_path) && (cookie_path.ends_with('/') || req[cookie_path.len()..].starts_with('/')))
}

fn domain_matches(c: &Cookie, host: &str) -> bool {
    if host == c.domain { return true; }
    !c.host_only && host.len() > c.domain.len() && host.ends_with(&c.domain) && host.as_bytes()[host.len() - c.domain.len() - 1] == b'.'
}

fn live(c: &Cookie, now: u64) -> bool {
    c.expires.is_none_or(|e| e > now)
}

/// Публичные суффиксы, на которые нельзя ставить куку (Domain=com, Domain=co.uk). Список неполный:
/// полного списка публичных суффиксов в проекте нет, поэтому покрыты только частые зоны.
fn is_public_suffix(d: &str) -> bool {
    const LIST: &[&str] = &[
        "co.uk", "org.uk", "ac.uk", "gov.uk", "com.au", "net.au", "org.au", "co.jp", "ne.jp", "or.jp",
        "com.br", "com.cn", "net.cn", "org.cn", "com.mx", "co.kr", "co.in", "com.tr", "com.ua", "com.kg", "gov.kg", "org.kg",
    ];
    if !d.contains('.') || LIST.contains(&d) { return true; }
    let labels: Vec<&str> = d.split('.').collect();
    labels.len() == 2 && ["co", "com", "net", "org", "gov", "edu", "ac"].contains(&labels[0]) && labels[1].len() == 2
}

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Дата из Expires: терпимо, по частям (день, месяц, год, время), в любом из трёх форматов HTTP.
fn parse_date(s: &str) -> Option<u64> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let (mut day, mut month, mut year, mut time) = (None, None, None, None);
    for tok in s.split(|c: char| !(c.is_ascii_alphanumeric() || c == ':')).filter(|t| !t.is_empty()) {
        if tok.contains(':') {
            let p: Vec<u64> = tok.split(':').filter_map(|x| x.parse().ok()).collect();
            if p.len() == 3 && time.is_none() { time = Some((p[0], p[1], p[2])); }
        } else if tok.bytes().all(|b| b.is_ascii_digit()) {
            let n: u64 = tok.parse().ok()?;
            if day.is_none() && tok.len() <= 2 { day = Some(n); } else if year.is_none() { year = Some(n); }
        } else if month.is_none() && tok.len() >= 3 {
            month = MONTHS.iter().position(|m| tok[..3].eq_ignore_ascii_case(m)).map(|i| i as u64 + 1);
        }
    }
    let (h, mi, sec) = time?;
    let (d, m, mut y) = (day?, month?, year?);
    if y <= 69 { y += 2000; } else if y <= 99 { y += 1900; }
    let t = days_from_civil(y as i64, m as i64, d as i64) * 86400 + (h * 3600 + mi * 60 + sec) as i64;
    u64::try_from(t).ok()
}

/// Разбор одного Set-Cookie, пришедшего с адреса (https, host, путь). None — куку отклоняем, как Chrome.
/// Кука с истёкшим сроком возвращается с expires <= now: вызывающий удалит такую же старую.
fn parse_set_cookie(line: &str, https: bool, host: &str, req_path: &str, now: u64) -> Option<Cookie> {
    let mut parts = line.split(';');
    let (name, value) = parts.next()?.split_once('=')?;
    let (name, value) = (name.trim(), value.trim());
    if name.is_empty() { return None; }
    let mut c = Cookie {
        name: name.to_string(),
        value: value.to_string(),
        domain: host.to_string(),
        host_only: true,
        path: default_path(req_path),
        expires: None,
        secure: false,
        http_only: false,
        same_site: SameSite::Unset,
        seq: 0,
    };
    let mut max_age: Option<i64> = None;
    let mut expires_at: Option<u64> = None;
    let mut domain_attr: Option<String> = None;
    for a in parts {
        let (k, v) = match a.split_once('=') {
            Some((k, v)) => (k.trim(), v.trim()),
            None => (a.trim(), ""),
        };
        match k.to_ascii_lowercase().as_str() {
            "expires" => expires_at = parse_date(v),
            "max-age" => max_age = v.parse().ok(),
            "domain" => {
                let d = v.trim_start_matches('.').to_ascii_lowercase();
                if !d.is_empty() { domain_attr = Some(d); }
            }
            "path" => { if v.starts_with('/') { c.path = v.to_string(); } }
            "secure" => c.secure = true,
            "httponly" => c.http_only = true,
            "samesite" => {
                c.same_site = match v.to_ascii_lowercase().as_str() {
                    "lax" => SameSite::Lax,
                    "strict" => SameSite::Strict,
                    "none" => SameSite::None,
                    _ => SameSite::Unset,
                }
            }
            _ => {}
        }
    }
    // Max-Age важнее Expires (RFC 6265, 5.3); Max-Age <= 0 — удалить
    c.expires = match max_age {
        Some(s) if s <= 0 => Some(0),
        Some(s) => Some(now.saturating_add(s as u64)),
        None => expires_at,
    };
    if let Some(d) = domain_attr {
        // домен-кука: Domain должен быть самим хостом или его родителем и не быть публичным суффиксом
        let host_ip = host.parse::<std::net::IpAddr>().is_ok();
        let inside = d == host || (!host_ip && host.ends_with(&format!(".{d}")));
        if !inside || is_public_suffix(&d) { return None; }
        c.domain = d;
        c.host_only = false;
    }
    if c.name.starts_with("__Secure-") && !c.secure { return None; }
    if c.name.starts_with("__Host-") && (!c.secure || !c.host_only || c.path != "/") { return None; }
    // Secure — только по https (localhost Chrome пускает и по http); SameSite=None без Secure Chrome отбрасывает
    if c.secure && !https && host != "localhost" { return None; }
    if c.same_site == SameSite::None && !c.secure { return None; }
    if [&c.name, &c.value, &c.path, &c.domain].iter().any(|s| s.chars().any(|ch| ch.is_control())) { return None; }
    Some(c)
}

/// Кладёт куку в список: та же (имя, домен, путь) заменяет старую и сохраняет её порядок; истёкшая только удаляет.
fn store_one(j: &mut Jar, mut c: Cookie, now: u64) {
    let old = j.cookies.iter().position(|o| o.name == c.name && o.domain == c.domain && o.path == c.path);
    match old {
        Some(i) => { c.seq = j.cookies[i].seq; j.cookies.remove(i); }
        None => { j.seq += 1; c.seq = j.seq; }
    }
    if c.expires.is_some_and(|e| e <= now) { return; }
    j.cookies.push(c);
}

/// Куки, которые уходят на адрес, в порядке Chrome: сначала более длинный путь, потом раньше созданные.
fn matching<'a>(cookies: &'a [Cookie], https: bool, host: &str, path: &str, now: u64, for_script: bool) -> Vec<&'a Cookie> {
    let mut v: Vec<&Cookie> = cookies
        .iter()
        .filter(|c| live(c, now) && (https || !c.secure) && domain_matches(c, host) && path_matches(&c.path, path))
        .filter(|c| !(for_script && c.http_only))
        .collect();
    v.sort_by(|a, b| b.path.len().cmp(&a.path.len()).then(a.seq.cmp(&b.seq)));
    v
}

/// Значение заголовка Cookie для запроса по адресу; None, если подходящих кук нет.
pub fn header_for(url: &str) -> Option<String> {
    let (https, host, path) = split_url(url)?;
    let j = jar();
    let v: Vec<String> = matching(&j.cookies, https, &host, &path, now(), false)
        .iter()
        .map(|c| format!("{}={}", c.name, c.value))
        .collect();
    if v.is_empty() { None } else { Some(v.join("; ")) }
}

/// Запоминает куки из Set-Cookie ответа на запрос по адресу `url` и сохраняет постоянные на диск.
pub(crate) fn store_response(url: &str, headers: &[(String, String)]) {
    let Some((https, host, path)) = split_url(url) else { return };
    let now = now();
    let mut j = jar();
    let mut changed = false;
    for (k, v) in headers {
        if !k.eq_ignore_ascii_case("set-cookie") { continue; }
        if let Some(c) = parse_set_cookie(v, https, &host, &path, now) {
            store_one(&mut j, c, now);
            changed = true;
        }
    }
    if changed && j.disk { save_file(&file_path(), &j.cookies, now); }
}

/// Значение document.cookie для страницы по адресу: куки без HttpOnly, строкой «a=1; b=2».
pub fn document_cookie(url: &str) -> String {
    let Some((https, host, path)) = split_url(url) else { return String::new() };
    let j = jar();
    matching(&j.cookies, https, &host, &path, now(), true)
        .iter()
        .map(|c| format!("{}={}", c.name, c.value))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Присваивание document.cookie = «…» на странице по адресу. Кука без HttpOnly; не трогает HttpOnly-куку с тем же именем.
pub fn set_document_cookie(url: &str, s: &str) {
    let Some((https, host, path)) = split_url(url) else { return };
    let now = now();
    let Some(mut c) = parse_set_cookie(s, https, &host, &path, now) else { return };
    c.http_only = false;
    let mut j = jar();
    let protected = j.cookies.iter().any(|o| o.http_only && o.name == c.name && o.domain == c.domain && o.path == c.path && live(o, now));
    if protected { return; }
    store_one(&mut j, c, now);
    if j.disk { save_file(&file_path(), &j.cookies, now); }
}

/// Постоянные куки (с будущим сроком) одной строкой на куку; поля через табуляцию. Права файла 0600.
fn save_file(p: &Path, cookies: &[Cookie], now: u64) {
    let mut out = String::new();
    for c in cookies.iter().filter(|c| c.expires.is_some_and(|e| e > now)) {
        out.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            c.domain, c.host_only as u8, c.path, c.expires.unwrap_or(0),
            c.secure as u8, c.http_only as u8, c.same_site.code(), c.name, c.value
        ));
    }
    if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
    let tmp = p.with_extension("tmp");
    let _ = std::fs::remove_file(&tmp);
    let res = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| f.write_all(out.as_bytes()));
    if res.is_ok() { let _ = std::fs::rename(&tmp, p); } else { let _ = std::fs::remove_file(&tmp); }
}

/// Читает сохранённые куки, пропуская просроченные и испорченные строки.
fn load_file(p: &Path, now: u64) -> Vec<Cookie> {
    let Ok(text) = std::fs::read_to_string(p) else { return Vec::new() };
    let mut seq = 0;
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() != 9 { return None; }
            let expires: u64 = f[3].parse().ok()?;
            if expires <= now { return None; }
            seq += 1;
            Some(Cookie {
                domain: f[0].to_string(),
                host_only: f[1] == "1",
                path: f[2].to_string(),
                expires: Some(expires),
                secure: f[4] == "1",
                http_only: f[5] == "1",
                same_site: SameSite::from_code(f[6]),
                name: f[7].to_string(),
                value: f[8].to_string(),
                seq,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(url: &str, line: &str) {
        store_response(url, &[("set-cookie".to_string(), line.to_string())]);
    }

    #[test]
    fn dates_parse_in_all_http_formats() {
        assert_eq!(parse_date("Thu, 01 Jan 1970 00:00:10 GMT"), Some(10));
        assert_eq!(parse_date("Wed, 21 Oct 2015 07:28:00 GMT"), Some(1445412480));
        assert_eq!(parse_date("Sunday, 06-Nov-94 08:49:37 GMT"), Some(784111777));
        assert_eq!(parse_date("nonsense"), None);
    }

    #[test]
    fn max_age_wins_and_zero_deletes() {
        let now = 1_000;
        let c = parse_set_cookie("a=1; Max-Age=60; Expires=Thu, 01 Jan 1970 00:00:10 GMT", false, "x.test", "/", now).unwrap();
        assert_eq!(c.expires, Some(1060));
        let c = parse_set_cookie("a=1; Max-Age=0", false, "x.test", "/", now).unwrap();
        assert_eq!(c.expires, Some(0));
        assert!(c.expires.is_some_and(|e| e <= now));
    }

    #[test]
    fn domain_cookie_reaches_subdomains_host_only_does_not() {
        // свой домен: хранилище общее на все тесты, домен-кука не должна попадать в чужие проверки
        set("https://dom.cookie-domain.test/login", "dsub=1; Domain=.cookie-domain.test; Path=/");
        set("https://host.cookie-domain.test/login", "honly=1; Path=/");
        assert!(header_for("https://other.cookie-domain.test/").unwrap().contains("dsub=1"));
        let h = header_for("https://host.cookie-domain.test/").unwrap();
        assert!(h.contains("honly=1"));
        assert!(!header_for("https://other.cookie-domain.test/").unwrap_or_default().contains("honly"));
    }

    #[test]
    fn rejects_foreign_domain_public_suffix_and_insecure_secure() {
        assert!(parse_set_cookie("a=1; Domain=other.test", false, "www.a.test", "/", 0).is_none());
        assert!(parse_set_cookie("a=1; Domain=test", false, "www.test", "/", 0).is_none());
        assert!(parse_set_cookie("a=1; Domain=co.uk", false, "www.shop.co.uk", "/", 0).is_none());
        assert!(parse_set_cookie("a=1; Secure", false, "plain.test", "/", 0).is_none());
        assert!(parse_set_cookie("a=1; Secure", false, "localhost", "/", 0).is_some());
        assert!(parse_set_cookie("a=1; SameSite=None", true, "x.test", "/", 0).is_none());
        assert!(parse_set_cookie("a=1; SameSite=None; Secure", true, "x.test", "/", 0).is_some());
    }

    #[test]
    fn name_prefixes_are_enforced() {
        assert!(parse_set_cookie("__Secure-a=1; Path=/", true, "p.test", "/", 0).is_none());
        assert!(parse_set_cookie("__Host-a=1; Path=/x; Secure", true, "p.test", "/", 0).is_none());
        assert!(parse_set_cookie("__Host-a=1; Path=/; Secure", true, "p.test", "/", 0).is_some());
    }

    #[test]
    fn path_rules_and_order() {
        set("https://paths.cookie-tests.test/", "p1=root; Path=/");
        set("https://paths.cookie-tests.test/", "p2=sub; Path=/sub");
        let in_sub = header_for("https://paths.cookie-tests.test/sub/x").unwrap();
        assert_eq!(in_sub, "p2=sub; p1=root", "более длинный путь идёт первым");
        assert_eq!(header_for("https://paths.cookie-tests.test/subway").unwrap(), "p1=root");
    }

    #[test]
    fn secure_cookie_not_sent_over_http() {
        set("https://sec.cookie-tests.test/", "s=1; Secure; Path=/");
        assert!(header_for("http://sec.cookie-tests.test/").is_none());
        assert!(header_for("https://sec.cookie-tests.test/").unwrap().contains("s=1"));
    }

    #[test]
    fn max_age_zero_removes_existing_cookie() {
        set("https://del.cookie-tests.test/", "old=1; Path=/");
        assert!(header_for("https://del.cookie-tests.test/").unwrap().contains("old=1"));
        set("https://del.cookie-tests.test/", "old=; Path=/; Max-Age=0");
        assert!(header_for("https://del.cookie-tests.test/").is_none());
    }

    #[test]
    fn document_cookie_hides_http_only_and_cannot_overwrite_it() {
        set("https://doc.cookie-tests.test/", "hid=real; HttpOnly; Path=/");
        set("https://doc.cookie-tests.test/", "vis=1; Path=/");
        assert_eq!(document_cookie("https://doc.cookie-tests.test/"), "vis=1");
        set_document_cookie("https://doc.cookie-tests.test/", "hid=fake; Path=/");
        assert!(header_for("https://doc.cookie-tests.test/").unwrap().contains("hid=real"));
        set_document_cookie("https://doc.cookie-tests.test/", "js=2; Path=/");
        assert!(document_cookie("https://doc.cookie-tests.test/").contains("js=2"));
    }

    #[test]
    fn save_and_load_keep_only_persistent_cookies() {
        let now = 5_000;
        let mut v = Vec::new();
        for line in ["keep=1; Path=/; Max-Age=100", "session=2; Path=/", "gone=3; Path=/; Max-Age=0"] {
            if let Some(c) = parse_set_cookie(line, true, "save.test", "/", now) {
                if c.expires.is_some_and(|e| e <= now) { continue; }
                v.push(c);
            }
        }
        let p = std::env::temp_dir().join(format!("cookies-test-{}.tsv", std::process::id()));
        // в файл попадают только постоянные: сессионная без срока не пишется
        v.retain(|c| c.expires.is_some());
        save_file(&p, &v, now);
        let back = load_file(&p, now);
        assert_eq!(back.len(), 1);
        assert_eq!((back[0].name.as_str(), back[0].value.as_str()), ("keep", "1"));
        assert!(load_file(&p, 5_200).is_empty(), "после срока кука не грузится");
        let _ = std::fs::remove_file(&p);
    }
}
