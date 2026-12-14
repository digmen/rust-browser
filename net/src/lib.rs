//! Сеть браузера: HTTP(S) с куками, сжатием, общим пулом соединений, повтором при обрыве
//! и дисковым кэшем для неизменяемых файлов (скрипты, стили, шрифты, картинки по адресам с версией).
use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;
use ureq::ResponseExt;

pub const UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36";

/// Версия Chrome в UA: подсказки клиента (Sec-CH-UA) называют ту же версию; менять вместе с UA.
const CHROME: &str = "158";

/// Подсказки клиента, которые Chrome шлёт с каждым запросом к https-адресу (низкая детализация).
fn client_hints() -> [(&'static str, String); 3] {
    [
        ("sec-ch-ua", format!("\"Chromium\";v=\"{CHROME}\", \"Google Chrome\";v=\"{CHROME}\", \"Not.A/Brand\";v=\"8\"")),
        ("sec-ch-ua-mobile", "?0".to_string()),
        ("sec-ch-ua-platform", "\"macOS\"".to_string()),
    ]
}

/// Самый большой ответ, который мы готовы держать в памяти.
pub const MAX_BODY: u64 = 256 << 20;
/// Сколько раз повторять запрос на чтение (GET/HEAD) после обрыва соединения.
const RETRIES: usize = 2;

#[derive(Clone, Debug)]
pub struct Resp { pub status: u16, pub url: String, pub headers: Vec<(String, String)>, pub body: Vec<u8> }
impl Resp {
    pub fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() }
    pub fn header(&self, k: &str) -> Option<&str> { self.headers.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str()) }
}

/// Общий клиент: куки и открытые соединения живут между запросами (TLS-рукопожатие один раз на хост).
/// Куки сохранены с прошлого запуска загружаются сразу (см. `load_jar`).
fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| {
        let a: ureq::Agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .user_agent(UA)
            .max_redirects(10)
            .max_idle_connections(64)
            .max_idle_connections_per_host(16)
            .timeout_resolve(Some(Duration::from_secs(8)))
            .timeout_connect(Some(Duration::from_secs(10)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_global(Some(Duration::from_secs(120)))
            .build().into();
        load_jar(&a);
        a
    })
}

/// Куки хранятся на диске, как в обычном браузере: вход на сайт и настройки переживают перезапуск.
fn jar_path() -> std::path::PathBuf { cache_dir().join("cookies.json") }

fn load_jar(a: &ureq::Agent) {
    if let Ok(f) = std::fs::File::open(jar_path()) {
        let mut jar = a.cookie_jar_lock();
        let _ = jar.load_json(std::io::BufReader::new(f));
    }
}

/// Пишет куки на диск, только если они изменились (пустой набор не сохраняем, чтобы не плодить файл).
fn save_jar() {
    let mut buf = Vec::new();
    {
        let jar = agent().cookie_jar_lock();
        if jar.iter().next().is_none() || jar.save_json(&mut buf).is_err() { return; }
    }
    if std::fs::read(jar_path()).map(|old| old == buf).unwrap_or(false) { return; }
    let _ = std::fs::create_dir_all(cache_dir());
    let _ = write_atomic(&jar_path(), &buf);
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

/// Запись «во временный файл и переименование»: параллельный читатель видит либо старый файл, либо целый новый,
/// а оборванная запись не оставляет в кэше половину скрипта.
fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    let tag: String = format!("{:?}", std::thread::current().id()).chars().filter(|c| c.is_ascii_digit()).collect();
    let tmp = path.with_extension(format!("tmp{}-{}", std::process::id(), tag));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path).inspect_err(|_| { let _ = std::fs::remove_file(&tmp); })
}

fn to_cache(requested: &str, r: &Resp) {
    if r.body.is_empty() { return; }
    let d = cache_dir(); let _ = std::fs::create_dir_all(&d);
    let p = d.join(key(requested));
    // сначала тип, потом тело: читатель начинает с тела, поэтому тип к этому времени уже на месте
    let _ = write_atomic(&p.with_extension("type"), r.header("content-type").unwrap_or("").as_bytes());
    let _ = write_atomic(&p, &r.body);
}

pub fn get(url: &str) -> Option<Resp> { request("GET", url, &[], None) }

/// Загрузка страницы по адресу, как переход в адресной строке обычного браузера:
/// Accept для документа и Sec-Fetch-* для навигации. Ошибка — с причиной для человека.
pub fn navigate(url: &str) -> Result<Resp, String> {
    let nav: Vec<(String, String)> = [
        ("accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7"),
        ("upgrade-insecure-requests", "1"),
        ("sec-fetch-site", "none"),
        ("sec-fetch-mode", "navigate"),
        ("sec-fetch-user", "?1"),
        ("sec-fetch-dest", "document"),
    ].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    send("GET", url, &nav, None, None)
}

/// GET с указанной строкой браузера (например, чтобы Google Fonts отдал шрифт в TTF, а не в WOFF2).
pub fn get_ua(url: &str, ua: &str) -> Option<Resp> { send("GET", url, &[], None, Some(ua)).ok() }

/// Запрос. None — сетевая ошибка (как «Failed to fetch» в Chrome); код 4xx/5xx — обычный ответ.
pub fn request(method: &str, url: &str, headers: &[(String, String)], body: Option<&[u8]>) -> Option<Resp> { send(method, url, headers, body, None).ok() }

/// То же, но с причиной ошибки простыми словами — чтобы окно могло показать её человеку.
pub fn request_checked(method: &str, url: &str, headers: &[(String, String)], body: Option<&[u8]>) -> Result<Resp, String> { send(method, url, headers, body, None) }

/// Объяснение сетевой ошибки для человека.
fn explain(e: &ureq::Error) -> String {
    use ureq::Error as E;
    match e {
        E::HostNotFound => "адрес не найден: нет интернета или в адресе опечатка".into(),
        E::Io(_) if dns_failure(e) => "адрес не найден: нет интернета или в адресе опечатка".into(),
        E::ConnectionFailed => "сервер не отвечает на соединение".into(),
        E::Timeout(_) => "сервер слишком долго не отвечает".into(),
        E::TooManyRedirects | E::RedirectFailed => "сайт гоняет по кругу переадресациями".into(),
        E::BodyExceedsLimit(_) => format!("ответ больше {} МБ, не загружаем", MAX_BODY >> 20),
        E::BadUri(_) => "адрес записан неверно".into(),
        E::Tls(_) | E::Rustls(_) | E::Pem(_) => format!("защищённое соединение не удалось: {e}"),
        _ => e.to_string(),
    }
}

/// Стоит ли повторять запрос: обрыв соединения случается, а имя, которого нет, и неверный адрес сами не починятся.
fn transient(e: &ureq::Error) -> bool {
    if dns_failure(e) { return false; }
    matches!(e, ureq::Error::Io(_) | ureq::Error::ConnectionFailed | ureq::Error::BodyStalled)
}

/// Имя хоста не разрешилось (ureq отдаёт это как ошибку ввода-вывода, а не HostNotFound).
fn dns_failure(e: &ureq::Error) -> bool {
    let s = e.to_string().to_lowercase();
    s.contains("failed to lookup address") || s.contains("nodename nor servname") || s.contains("name or service not known") || s.contains("no such host")
}

/// Путь на диске для адреса `file:///путь` (проценты раскрываются, `?`/`#` отбрасываются).
pub fn file_path(url: &str) -> Option<std::path::PathBuf> {
    let rest = url.strip_prefix("file://")?;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    Some(std::path::PathBuf::from(percent_decode(rest)))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(v) = hex {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Тип содержимого файла по расширению (для file:// нет заголовков сервера).
pub fn mime_of(path: &std::path::Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase());
    match ext.as_deref() {
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("xhtml") => "application/xhtml+xml",
        Some("css") => "text/css",
        Some("js") | Some("mjs") => "text/javascript",
        Some("json") => "application/json",
        Some("txt") | Some("md") | Some("log") | Some("csv") => "text/plain; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("pdf") => "application/pdf",
        Some("zip") => "application/zip",
        _ => "application/octet-stream",
    }
}

/// Чтение локального файла (`file://`) так же, как ответ сети: статус 200 и тип по расширению.
fn read_local(url: &str) -> Result<Resp, String> {
    let path = file_path(url).ok_or_else(|| "адрес файла записан неверно".to_string())?;
    if path.is_dir() {
        return Err(format!("это папка, а не файл: {}", path.display()));
    }
    match std::fs::read(&path) {
        Ok(body) => {
            log(&format!("ФАЙЛ {} {} байт", path.display(), body.len()));
            let ct = mime_of(&path).to_string();
            Ok(Resp { status: 200, url: url.to_string(), headers: vec![("content-type".into(), ct)], body })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(format!("файл не найден: {}", path.display())),
        Err(e) => Err(format!("файл не открылся ({e}): {}", path.display())),
    }
}

fn send(method: &str, url: &str, headers: &[(String, String)], body: Option<&[u8]>, ua: Option<&str>) -> Result<Resp, String> {
    if url.starts_with("file://") { return read_local(url); }
    if !url.starts_with("http://") && !url.starts_with("https://") { return Err("адрес должен начинаться с http://, https:// или file://".into()); }
    let cacheable = method == "GET" && immutable(url) && ua.is_none();
    if cacheable { if let Some(r) = from_cache(url) { return Ok(r); } }
    let idempotent = matches!(method, "GET" | "HEAD");
    let mut attempt = 0;
    loop {
        match send_once(method, url, headers, body, ua) {
            Ok(r) => {
                if cacheable && r.status == 200 { to_cache(url, &r); }
                return Ok(r);
            }
            Err(e) => {
                if idempotent && attempt < RETRIES && transient(&e) {
                    log(&format!("СЕТЬ повтор {} {} ({}): {}", attempt + 1, method, url, e));
                    std::thread::sleep(Duration::from_millis(150 << (attempt * 2)));
                    attempt += 1;
                    continue;
                }
                log(&format!("СЕТЬ ошибка {} {}: {}", method, url, e));
                return Err(explain(&e));
            }
        }
    }
}

fn send_once(method: &str, url: &str, headers: &[(String, String)], body: Option<&[u8]>, ua: Option<&str>) -> Result<Resp, ureq::Error> {
    let mut b = ureq::http::Request::builder().method(method).uri(url);
    let mut has_lang = false;
    for (k, v) in headers {
        let kl = k.to_ascii_lowercase();
        if matches!(kl.as_str(), "host" | "content-length" | "connection" | "accept-encoding" | "cookie" | "user-agent") { continue; }
        if kl == "accept-language" { has_lang = true; }
        b = b.header(k.as_str(), v.as_str());
    }
    if !has_lang { b = b.header("accept-language", "ru-RU,ru;q=0.9,en-US;q=0.8,en;q=0.7"); }
    if url.starts_with("https://") {
        let given: Vec<String> = headers.iter().map(|(k, _)| k.to_ascii_lowercase()).collect();
        for (k, v) in client_hints() {
            if !given.iter().any(|g| g == k) { b = b.header(k, v.as_str()); }
        }
    }
    if let Some(u) = ua { b = b.header("user-agent", u); }
    let req = b.body(body.map(|x| x.to_vec()).unwrap_or_default()).map_err(ureq::Error::Http)?;
    let t0 = std::time::Instant::now();
    let mut res = agent().run(req)?;
    save_jar();
    let status = res.status().as_u16();
    let final_url = final_url(url, &res.get_uri().to_string());
    let headers: Vec<(String, String)> = res.headers().iter().map(|(k, v)| (k.as_str().to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect();
    let mut buf = Vec::new();
    res.body_mut().with_config().limit(MAX_BODY).reader().read_to_end(&mut buf).map_err(|e| {
        // ureq прячет свою ошибку (лимит, остановка тела) внутри io::Error — достаём её обратно
        match e.get_ref().and_then(|i| i.downcast_ref::<ureq::Error>()) {
            Some(ureq::Error::BodyExceedsLimit(n)) => ureq::Error::BodyExceedsLimit(*n),
            _ => ureq::Error::Io(e),
        }
    })?;
    log(&format!("СЕТЬ {} {} {} {} байт {:.0} мс", status, method, url.chars().take(140).collect::<String>(), buf.len(), t0.elapsed().as_secs_f64() * 1000.0));
    Ok(Resp { status, url: final_url, headers, body: buf })
}

/// Адрес после переадресаций. Если переадресации не было, остаётся адрес как просили
/// (без приведения «http://a.b» к «http://a.b/» и без потери #фрагмента).
fn final_url(requested: &str, got: &str) -> String {
    let plain = requested.split('#').next().unwrap_or(requested);
    if got.trim_end_matches('/') == plain.trim_end_matches('/') { requested.to_string() } else { got.to_string() }
}

fn log(s: &str) { if std::env::var("NET_LOG").is_ok() { eprintln!("{s}"); } }

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use std::net::TcpListener;

    /// Маленький сервер на своей машине: на каждое соединение берёт готовый сценарий.
    /// Сценарий получает прочитанный запрос, сокет и номер соединения; вернув false, закрывает соединение без ответа.
    fn serve(script: fn(&str, &mut std::net::TcpStream, usize) -> bool) -> (String, std::thread::JoinHandle<()>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            for (n, s) in l.incoming().enumerate() {
                let mut s = s.unwrap();
                let mut buf = [0u8; 4096];
                let k = s.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..k]).to_string();
                if req.contains("/stop") { let _ = s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"); break; }
                script(&req, &mut s, n);
            }
        });
        (base, h)
    }
    fn ok(s: &mut std::net::TcpStream, body: &str) {
        let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}", body.len(), body);
    }

    #[test]
    fn redirect_reports_final_url_and_retry_survives_dropped_connection() {
        let (base, h) = serve(|req, s, n| {
            if req.starts_with("GET /a ") { let _ = s.write_all(b"HTTP/1.1 302 Found\r\nlocation: /b\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"); }
            else if req.starts_with("GET /flaky ") { if n % 2 == 0 { return false; } ok(s, "after-retry"); }
            else { ok(s, "final"); }
            true
        });
        let r = get(&format!("{base}/a")).expect("redirect");
        assert_eq!((r.status, r.text().as_str()), (200, "final"));
        assert_eq!(r.url, format!("{base}/b"), "после переадресации адрес должен быть конечным");
        let r = get(&format!("{base}/flaky")).expect("retry");
        assert_eq!(r.text(), "after-retry");
        let r = get(&format!("{base}/plain#frag")).unwrap();
        assert_eq!(r.url, format!("{base}/plain#frag"));
        let _ = get(&format!("{base}/stop"));
        h.join().unwrap();
    }

    #[test]
    fn dead_port_gives_readable_error_and_bad_scheme_is_refused() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        drop(l);
        let e = request_checked("GET", &format!("http://{addr}/"), &[], None).unwrap_err();
        assert!(!e.is_empty());
        assert!(request_checked("GET", "ftp://x/", &[], None).unwrap_err().contains("http"));
        assert!(get("file:///nonexistent-rb-test/x.png").is_none());
    }

    #[test]
    fn local_files_are_read_like_responses() {
        let d = std::env::temp_dir().join(format!("net-local-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("my page.html");
        std::fs::write(&p, b"<p>hi</p>").unwrap();
        let url = format!("file://{}", p.display()).replace(' ', "%20");
        let r = get(&url).expect("file");
        assert_eq!((r.status, r.text().as_str()), (200, "<p>hi</p>"));
        assert!(r.header("content-type").unwrap().starts_with("text/html"));
        let missing = format!("file://{}/none.png", d.display());
        assert!(request_checked("GET", &missing, &[], None).unwrap_err().contains("не найден"));
        let dir = format!("file://{}", d.display());
        assert!(request_checked("GET", &dir, &[], None).unwrap_err().contains("папка"));
        assert_eq!(mime_of(std::path::Path::new("a.SVG")), "image/svg+xml");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn post_is_not_retried_and_server_errors_are_plain_responses() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static POSTS: AtomicUsize = AtomicUsize::new(0);
        let (base, h) = serve(|req, s, _| {
            if req.starts_with("POST /drop ") { POSTS.fetch_add(1, Ordering::SeqCst); return false; }
            if req.starts_with("GET /boom ") { let _ = s.write_all(b"HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"); }
            else { ok(s, "x"); }
            true
        });
        // запись нельзя повторять: сервер мог её уже принять
        assert!(request("POST", &format!("{base}/drop"), &[], Some(b"a")).is_none());
        assert_eq!(POSTS.load(Ordering::SeqCst), 1, "POST повторился после обрыва");
        // 5xx — обычный ответ с кодом, а не сетевая ошибка
        assert_eq!(get(&format!("{base}/boom")).unwrap().status, 503);
        let _ = get(&format!("{base}/stop"));
        h.join().unwrap();
    }

    #[test]
    fn atomic_write_replaces_file_and_leaves_no_temp() {
        let d = std::env::temp_dir().join(format!("net-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("x");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn final_url_keeps_requested_form_when_not_redirected() {
        assert_eq!(final_url("http://a.b", "http://a.b/"), "http://a.b");
        assert_eq!(final_url("http://a.b/p#x", "http://a.b/p"), "http://a.b/p#x");
        assert_eq!(final_url("http://a.b/p", "https://www.a.b/p"), "https://www.a.b/p");
    }

    #[test]
    fn navigation_sends_browser_document_headers_only_for_pages() {
        let (base, h) = serve(|req, s, _| {
            let l = req.to_ascii_lowercase();
            ok(s, &format!("{}|{}", l.contains("sec-fetch-dest: document"), l.contains("sec-ch-ua")));
            true
        });
        assert_eq!(navigate(&format!("{base}/page")).unwrap().text(), "true|false");
        assert_eq!(get(&format!("{base}/page")).unwrap().text(), "false|false");
        let _ = get(&format!("{base}/stop"));
        h.join().unwrap();
    }

    #[test]
    fn client_hints_name_the_same_chrome_as_user_agent() {
        assert!(UA.contains(&format!("Chrome/{CHROME}.")));
        let hints = client_hints();
        assert!(hints[0].1.contains(&format!("v=\"{CHROME}\"")));
    }

    #[test]
    fn immutable_list_and_key_are_stable() {
        assert!(immutable("https://www.youtube.com/s/player/abc/base.js"));
        assert!(!immutable("https://www.youtube.com/watch?v=1"));
        assert_eq!(key("x"), key("x"));
        assert_ne!(key("x"), key("y"));
    }
}
