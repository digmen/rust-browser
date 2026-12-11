//! Сеть браузера: HTTP(S) с куками, сжатием и дисковым кэшем для неизменяемых файлов
//! (скрипты, стили, шрифты, картинки по адресам с версией).
use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

pub const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36";

#[derive(Clone, Debug)]
pub struct Resp { pub status: u16, pub url: String, pub headers: Vec<(String, String)>, pub body: Vec<u8> }
impl Resp {
    pub fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() }
    pub fn header(&self, k: &str) -> Option<&str> { self.headers.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str()) }
}

fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| ureq::Agent::config_builder()
        .http_status_as_error(false)
        .user_agent(UA)
        .max_redirects(10)
        .timeout_global(Some(Duration::from_secs(30)))
        .build().into())
}

pub fn cache_dir() -> std::path::PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(home).join("Library/Caches/rust-browser/net")
}

/// Файлы, которые по этому адресу никогда не меняются: их можно хранить на диске.
fn immutable(url: &str) -> bool {
    ["/s/desktop/", "/s/player/", "/s/_/", "/s/search/", "fonts.gstatic.com/", "i.ytimg.com/", "yt3.ggpht.com/", "yt3.googleusercontent.com/", "www.gstatic.com/"].iter().any(|p| url.contains(p))
}

fn key(url: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn from_cache(url: &str) -> Option<Resp> {
    let p = cache_dir().join(key(url));
    let body = std::fs::read(&p).ok()?;
    let ct = std::fs::read_to_string(p.with_extension("type")).unwrap_or_default();
    Some(Resp { status: 200, url: url.to_string(), headers: vec![("content-type".into(), ct)], body })
}

fn to_cache(r: &Resp) {
    let d = cache_dir(); let _ = std::fs::create_dir_all(&d);
    let p = d.join(key(&r.url));
    let _ = std::fs::write(p.with_extension("type"), r.header("content-type").unwrap_or(""));
    let _ = std::fs::write(&p, &r.body);
}

pub fn get(url: &str) -> Option<Resp> { request("GET", url, &[], None) }

/// Запрос. None — сетевая ошибка (как «Failed to fetch» в Chrome); код 4xx/5xx — обычный ответ.
/// GET с указанной строкой браузера (например, чтобы Google Fonts отдал шрифт в TTF, а не в WOFF2).
pub fn get_ua(url: &str, ua: &str) -> Option<Resp> { send("GET", url, &[], None, Some(ua)) }

pub fn request(method: &str, url: &str, headers: &[(String, String)], body: Option<&[u8]>) -> Option<Resp> { send(method, url, headers, body, None) }

fn send(method: &str, url: &str, headers: &[(String, String)], body: Option<&[u8]>, ua: Option<&str>) -> Option<Resp> {
    if !url.starts_with("http://") && !url.starts_with("https://") { return None; }
    let cacheable = method == "GET" && immutable(url) && ua.is_none();
    if cacheable { if let Some(r) = from_cache(url) { return Some(r); } }
    let mut b = ureq::http::Request::builder().method(method).uri(url);
    let mut has_lang = false;
    for (k, v) in headers {
        let kl = k.to_ascii_lowercase();
        if matches!(kl.as_str(), "host" | "content-length" | "connection" | "accept-encoding" | "cookie" | "user-agent") { continue; }
        if kl == "accept-language" { has_lang = true; }
        b = b.header(k.as_str(), v.as_str());
    }
    if !has_lang { b = b.header("accept-language", "ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7"); }
    if let Some(u) = ua { b = b.header("user-agent", u); }
    let req = b.body(body.map(|x| x.to_vec()).unwrap_or_default()).ok()?;
    let t0 = std::time::Instant::now();
    let res = agent().run(req);
    let mut res = match res { Ok(r) => r, Err(e) => { log(&format!("СЕТЬ ошибка {} {}: {}", method, url, e)); return None; } };
    let status = res.status().as_u16();
    let headers: Vec<(String, String)> = res.headers().iter().map(|(k, v)| (k.as_str().to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect();
    let mut buf = Vec::new();
    if res.body_mut().with_config().limit(256 << 20).reader().read_to_end(&mut buf).is_err() { log(&format!("СЕТЬ обрыв {} {}", method, url)); return None; }
    log(&format!("СЕТЬ {} {} {} {} байт {:.0} мс", status, method, url.chars().take(140).collect::<String>(), buf.len(), t0.elapsed().as_secs_f64() * 1000.0));
    let r = Resp { status, url: url.to_string(), headers, body: buf };
    if cacheable && status == 200 { to_cache(&r); }
    Some(r)
}

fn log(s: &str) { if std::env::var("NET_LOG").is_ok() { eprintln!("{s}"); } }
