//! Запись и воспроизведение сети на локальном сервере (см. net/src/replay.rs).
//! Режим задаётся в коде (`replay::configure`), а проверка переменных окружения идёт через дочерний процесс.
use net::replay::{self, Mode};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// Режим сети общий на весь процесс, поэтому тесты идут по очереди; по выходу настройка сбрасывается.
static SERIAL: Mutex<()> = Mutex::new(());
struct Guard(#[allow(dead_code)] MutexGuard<'static, ()>);
fn serial() -> Guard { Guard(SERIAL.lock().unwrap_or_else(|e| e.into_inner())) }
impl Drop for Guard {
    fn drop(&mut self) { replay::reset(); replay::clear_miss_log(); }
}

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("net-replay-{}-{}", std::process::id(), name));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn bin_body() -> Vec<u8> { (0..=255u8).chain(0..=255u8).collect() }

type Reply = (u16, Vec<(&'static str, String)>, Vec<u8>);

/// Сервер: любой запрос отдаёт по сценарию `handler`; считает соединения; `/stop` завершает его.
struct Server { base: String, addr: SocketAddr, conns: Arc<AtomicUsize>, h: std::thread::JoinHandle<()> }

fn start(handler: fn(&str, &str, &[u8]) -> Reply) -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let conns = Arc::new(AtomicUsize::new(0));
    let c2 = conns.clone();
    let h = std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            c2.fetch_add(1, Ordering::SeqCst);
            let Some((method, path, body)) = read_request(&mut s) else { continue };
            if path == "/stop" { respond(&mut s, 200, &[], b""); break; }
            let (status, headers, b) = handler(&method, &path, &body);
            respond(&mut s, status, &headers, &b);
        }
    });
    Server { base: format!("http://{addr}"), addr, conns, h }
}

impl Server {
    /// Останавливает сервер (порт закрывается) и возвращает число принятых соединений.
    fn stop(self) -> usize {
        let mut s = TcpStream::connect(self.addr).unwrap();
        s.write_all(b"GET /stop HTTP/1.1\r\nhost: x\r\n\r\n").unwrap();
        let mut sink = Vec::new();
        let _ = s.read_to_end(&mut sink);
        self.h.join().unwrap();
        self.conns.load(Ordering::SeqCst)
    }
}

fn read_request(s: &mut TcpStream) -> Option<(String, String, Vec<u8>)> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 4096];
    let end = loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") { break p + 4; }
        let n = s.read(&mut tmp).ok()?;
        if n == 0 { return None; }
        buf.extend_from_slice(&tmp[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let first = head.lines().next()?;
    let mut it = first.split(' ');
    let method = it.next()?.to_string();
    let path = it.next()?.to_string();
    let len = head.to_ascii_lowercase().lines().find_map(|l| l.strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
    while buf.len() < end + len {
        let n = s.read(&mut tmp).ok()?;
        if n == 0 { break; }
        buf.extend_from_slice(&tmp[..n]);
    }
    let stop = (end + len).min(buf.len());
    Some((method, path, buf[end..stop].to_vec()))
}

fn respond(s: &mut TcpStream, status: u16, headers: &[(&str, String)], body: &[u8]) {
    let mut h = format!("HTTP/1.1 {status} X\r\n");
    for (k, v) in headers { h.push_str(&format!("{k}: {v}\r\n")); }
    h.push_str(&format!("content-length: {}\r\nconnection: close\r\n\r\n", body.len()));
    let _ = s.write_all(h.as_bytes());
    let _ = s.write_all(body);
}

static SEQ: AtomicUsize = AtomicUsize::new(0);

fn handler(method: &str, path: &str, body: &[u8]) -> Reply {
    let p = path.split('?').next().unwrap_or(path);
    let plain = || vec![("content-type", "text/plain".to_string())];
    match (method, p) {
        ("GET", "/bin") => (200, vec![
            ("content-type", "application/octet-stream".into()),
            ("set-cookie", "a=1; Path=/".into()),
            ("set-cookie", "b=2; Path=/x; HttpOnly".into()),
            ("date", "Mon, 14 Dec 2026 10:00:00 GMT".into()),
            ("x-note", "hello".into()),
        ], bin_body()),
        ("GET", "/redir") => (302, vec![("location", "/bin".into())], vec![]),
        ("GET", "/seq") => (200, plain(), SEQ.fetch_add(1, Ordering::SeqCst).to_string().into_bytes()),
        ("POST", "/echo") => (201, plain(), body.to_vec()),
        ("GET", _) => (200, plain(), format!("v:{path}").into_bytes()),
        ("POST", _) => (200, plain(), format!("p:{}", String::from_utf8_lossy(body)).into_bytes()),
        _ => (404, plain(), b"no".to_vec()),
    }
}

fn same(a: &net::Resp, b: &net::Resp) {
    assert_eq!(a.status, b.status);
    assert_eq!(a.url, b.url);
    assert_eq!(a.headers, b.headers);
    assert_eq!(a.body, b.body);
}

#[test]
fn recorded_answers_come_back_byte_for_byte_without_a_socket() {
    let _g = serial();
    let dir = tmp("roundtrip");
    let srv = start(handler);
    let base = srv.base.clone();
    replay::configure(Mode::Record, &dir);
    let l1 = net::get(&format!("{base}/bin")).expect("get");
    let jbody: &[u8] = br#"{"a":1,"ts":5}"#;
    let l2 = net::request("POST", &format!("{base}/echo"), &[("content-type".into(), "application/json".into())], Some(jbody)).expect("post");
    let l3 = net::get(&format!("{base}/redir")).expect("redirect");
    assert_eq!(l1.body, bin_body());
    assert_eq!(l2.status, 201);
    assert_eq!(l3.url, format!("{base}/bin"), "после переадресации адрес конечный");
    // архив: индекс и тела по хэшу
    let index = std::fs::read_to_string(dir.join("index.jsonl")).unwrap();
    assert_eq!(index.lines().count(), 3);
    assert_eq!(std::fs::read(dir.join("blobs").join(replay::sha256_hex(&bin_body()))).unwrap(), bin_body());
    // сервер выключен, порт закрыт: любая попытка сокета дала бы ошибку соединения
    let conns = srv.conns.clone();
    let accepted = srv.stop();
    replay::configure(Mode::Replay, &dir);
    let r1 = net::get(&format!("{base}/bin")).expect("replay get");
    let r2 = net::request("POST", &format!("{base}/echo"), &[], Some(jbody)).expect("replay post");
    let r3 = net::get(&format!("{base}/redir")).expect("replay redirect");
    same(&l1, &r1);
    same(&l2, &r2);
    same(&l3, &r3);
    assert_eq!(r1.body.len(), 512);
    // Set-Cookie (оба) и Date сохранены как есть
    let cookies: Vec<&str> = r1.headers.iter().filter(|(k, _)| k == "set-cookie").map(|(_, v)| v.as_str()).collect();
    assert_eq!(cookies, ["a=1; Path=/", "b=2; Path=/x; HttpOnly"]);
    assert_eq!(r1.header("date"), Some("Mon, 14 Dec 2026 10:00:00 GMT"));
    assert!(replay::miss_log().is_empty());
    assert_eq!(conns.load(Ordering::SeqCst), accepted, "replay открыл соединение");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn replay_makes_no_connection_even_to_a_live_server() {
    let _g = serial();
    let dir = tmp("nosocket");
    let srv = start(handler);
    let base = srv.base.clone();
    replay::configure(Mode::Record, &dir);
    let live = net::get(&format!("{base}/v?x=1")).unwrap();
    let before = srv.conns.load(Ordering::SeqCst);
    replay::configure(Mode::Replay, &dir);
    let again = net::get(&format!("{base}/v?x=1")).unwrap();
    // промах тоже не ходит в сеть: сервер жив, но соединений не прибавилось
    let miss = net::get(&format!("{base}/other")).unwrap();
    assert_eq!(miss.status, 504);
    same(&live, &again);
    assert_eq!(srv.conns.load(Ordering::SeqCst), before, "replay открыл соединение");
    replay::reset();
    srv.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn miss_gives_504_with_header_and_replay_miss_line() {
    let _g = serial();
    let dir = tmp("miss");
    std::fs::create_dir_all(&dir).unwrap();
    replay::configure(Mode::Replay, &dir);
    // порт 1 никто не слушает: настоящий запрос кончился бы сетевой ошибкой, а не 504
    let r = net::get("http://127.0.0.1:1/nothing?q=1").expect("промах — обычный ответ");
    assert_eq!(r.status, 504);
    assert_eq!(r.header("x-replay-miss"), Some("1"));
    assert_eq!(r.text(), "REPLAY_MISS GET http://127.0.0.1:1/nothing?q=1");
    let p = net::request("POST", "http://127.0.0.1:1/p", &[], Some(b"x")).unwrap();
    assert_eq!(p.status, 504);
    assert_eq!(replay::miss_log(), ["REPLAY_MISS GET http://127.0.0.1:1/nothing?q=1", "REPLAY_MISS POST http://127.0.0.1:1/p"]);
    // пустой архив и несуществующая папка — тоже промахи, а не паника
    replay::configure(Mode::Replay, dir.join("нет такой"));
    assert_eq!(net::get("http://127.0.0.1:1/z").unwrap().status, 504);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn volatile_params_do_not_break_matching_but_real_changes_do() {
    let _g = serial();
    let dir = tmp("volatile");
    let srv = start(handler);
    let base = srv.base.clone();
    replay::configure(Mode::Record, &dir);
    let rec = net::get(&format!("{base}/v?id=1&t=111&cb=x")).unwrap();
    let jrec = net::request("POST", &format!("{base}/api?rn=1"), &[], Some(br#"{"a":1,"ts":5,"ctx":{"cb":"q"}}"#)).unwrap();
    let frec = net::request("POST", &format!("{base}/form"), &[], Some(b"a=1&cb=3&b=2")).unwrap();
    srv.stop();
    replay::configure(Mode::Replay, &dir);
    for q in ["id=1&t=999&rn=5", "id=1&random=7&sig=abc&ts=1&_=2&cpn=3&rbuf=4", "id=1"] {
        let r = net::get(&format!("{base}/v?{q}#frag")).unwrap();
        assert_eq!((r.status, r.body.as_slice()), (200, rec.body.as_slice()), "запрос с {q}");
    }
    let miss = net::get(&format!("{base}/v?id=2&t=111")).unwrap();
    assert_eq!(miss.status, 504, "обычный параметр отличается — это другой запрос");
    // POST: ключ = метод + адрес + хэш тела без изменчивых полей
    let ok = net::request("POST", &format!("{base}/api?rn=99"), &[], Some(br#"{"ts":9,"ctx":{"cb":"zzz"},"a":1}"#)).unwrap();
    assert_eq!(ok.body, jrec.body);
    let bad = net::request("POST", &format!("{base}/api?rn=1"), &[], Some(br#"{"a":2,"ts":5,"ctx":{"cb":"q"}}"#)).unwrap();
    assert_eq!(bad.status, 504);
    let ok = net::request("POST", &format!("{base}/form"), &[], Some(b"a=1&b=2&cb=777")).unwrap();
    assert_eq!(ok.body, frec.body);
    let bad = net::request("POST", &format!("{base}/form"), &[], Some(b"a=1&b=3&cb=3")).unwrap();
    assert_eq!(bad.status, 504);
    let wrong_method = net::request("POST", &format!("{base}/v?id=1"), &[], Some(b"")).unwrap();
    assert_eq!(wrong_method.status, 504);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn volatile_list_can_be_extended_by_a_file_in_the_archive() {
    let _g = serial();
    let dir = tmp("extend");
    let srv = start(handler);
    let base = srv.base.clone();
    replay::configure(Mode::Record, &dir);
    let rec = net::get(&format!("{base}/x?tok=1&id=7")).unwrap();
    srv.stop();
    replay::configure(Mode::Replay, &dir);
    assert_eq!(net::get(&format!("{base}/x?tok=2&id=7")).unwrap().status, 504, "tok пока не в списке");
    std::fs::write(dir.join("archive_volatile.json"), r#"{"params":["tok"]}"#).unwrap();
    replay::configure(Mode::Replay, &dir);
    let r = net::get(&format!("{base}/x?tok=2&id=7")).unwrap();
    assert_eq!((r.status, r.body), (200, rec.body));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn repeated_requests_are_replayed_in_order_then_last_repeats() {
    let _g = serial();
    let dir = tmp("seq");
    let srv = start(handler);
    let base = srv.base.clone();
    SEQ.store(10, Ordering::SeqCst);
    replay::configure(Mode::Record, &dir);
    for _ in 0..3 { net::get(&format!("{base}/seq")).unwrap(); }
    srv.stop();
    replay::configure(Mode::Replay, &dir);
    let got: Vec<String> = (0..5).map(|_| net::get(&format!("{base}/seq")).unwrap().text()).collect();
    assert_eq!(got, ["10", "11", "12", "12", "12"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn live_mode_still_goes_to_the_network_and_writes_no_archive() {
    let _g = serial();
    let dir = tmp("live");
    let srv = start(handler);
    let base = srv.base.clone();
    // без настройки и без NET_MODE — live
    replay::reset();
    if std::env::var("NET_MODE").is_err() { assert_eq!(replay::current().mode, Mode::Live); }
    replay::configure(Mode::Live, &dir);
    let a = net::get(&format!("{base}/bin")).unwrap();
    let b = net::request("POST", &format!("{base}/echo"), &[], Some(b"zz")).unwrap();
    assert_eq!(a.body, bin_body());
    assert_eq!((b.status, b.body.as_slice()), (201, &b"zz"[..]));
    assert_eq!(a.header("date"), Some("Mon, 14 Dec 2026 10:00:00 GMT"));
    assert_eq!(srv.conns.load(Ordering::SeqCst), 2, "каждый запрос ушёл на сервер");
    assert!(!dir.exists(), "live не создаёт архив");
    // промах в live невозможен: недоступный адрес даёт сетевую ошибку, а не 504
    srv.stop();
    assert!(net::get(&format!("{base}/gone")).is_none());
    assert!(replay::miss_log().is_empty());
}

/// Дочерний процесс для проверки переменных окружения: сам по себе ничего не делает.
#[test]
fn child_env() {
    let Ok(base) = std::env::var("RB_CHILD_URL") else { return };
    let mode = replay::current().mode;
    let r = net::get(&format!("{base}/bin")).unwrap();
    println!("CHILD MODE {:?} STATUS {} LEN {}", mode, r.status, r.body.len());
    if mode == Mode::Replay {
        let m = net::get("http://127.0.0.1:1/miss").unwrap();
        println!("CHILD MISS {}", m.status);
    }
}

fn run_child(base: &str, mode: &str, dir: &std::path::Path) -> std::process::Output {
    std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_env", "--nocapture", "--test-threads=1"])
        .env("NET_MODE", mode)
        .env("NET_ARCHIVE", dir)
        .env("RB_CHILD_URL", base)
        .output()
        .unwrap()
}

#[test]
fn modes_are_chosen_by_environment_variables() {
    let _g = serial();
    let dir = tmp("env");
    let srv = start(handler);
    let base = srv.base.clone();
    let rec = run_child(&base, "record", &dir);
    let out = String::from_utf8_lossy(&rec.stdout).to_string();
    assert!(rec.status.success(), "{out}\n{}", String::from_utf8_lossy(&rec.stderr));
    assert!(out.contains("CHILD MODE Record STATUS 200 LEN 512"), "{out}");
    assert!(dir.join("index.jsonl").exists());
    srv.stop();
    let rep = run_child(&base, "replay", &dir);
    let out = String::from_utf8_lossy(&rep.stdout).to_string();
    let err = String::from_utf8_lossy(&rep.stderr).to_string();
    assert!(rep.status.success(), "{out}\n{err}");
    assert!(out.contains("CHILD MODE Replay STATUS 200 LEN 512"), "{out}");
    assert!(out.contains("CHILD MISS 504"), "{out}");
    assert!(err.contains("REPLAY_MISS GET http://127.0.0.1:1/miss"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
