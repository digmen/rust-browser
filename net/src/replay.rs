//! Запись и воспроизведение сети (record/replay) для воспроизводимых проверок страниц.
//!
//! Режим выбирается переменными окружения (читаются при каждом запросе):
//!
//! * `NET_MODE=live` (по умолчанию, и любое другое значение) — поведение не меняется: запросы идут в сеть,
//!   дисковый кэш неизменяемых файлов работает как раньше.
//! * `NET_MODE=record` + `NET_ARCHIVE=папка` — запросы идут в сеть как обычно, а каждый успешно полученный ответ
//!   (после переадресаций, которые выполняет сам клиент) дописывается в архив. Без `NET_ARCHIVE` запись не
//!   включается (одно предупреждение в stderr), работает live. Дисковый кэш в этом режиме не читается и не пишется,
//!   чтобы в архив попали все запросы. Сетевые ошибки (нет соединения, обрыв) в архив не пишутся.
//! * `NET_MODE=replay` + `NET_ARCHIVE=папка` — ответы берутся ТОЛЬКО из архива, в сеть не ходим (ни одного сокета,
//!   дисковый кэш тоже не трогаем). Запрос без записи в архиве — это промах: ответ 504 с заголовком
//!   `x-replay-miss: 1`, телом `REPLAY_MISS <метод> <url>` и той же строкой в stderr. Без `NET_ARCHIVE` архив пуст:
//!   все запросы — промахи. Адреса `file://` читаются с диска как всегда (это не сеть).
//!
//! Архив — папка:
//!
//! * `index.jsonl` — по строке JSON на каждый ответ: `v` (версия формата), `key` (ключ запроса справочно),
//!   `method`, `url` (как запрашивали), `ua` (если задавали свою строку браузера), `req_body_sha256` (если было
//!   тело запроса), `final_url` (адрес после переадресаций), `status`, `headers` (пары `[имя, значение]`, как
//!   пришли, включая все `Set-Cookie` и `Date`), `body_sha256`, `body_len`;
//! * `blobs/<sha256>` — тела ответов и запросов, имя файла — SHA-256 содержимого (одинаковые тела хранятся раз);
//! * `archive_volatile.json` (необязательно) — свои изменчивые поля для этого архива (см. ниже).
//!
//! Ключ запроса: метод + адрес + (для всего, кроме GET/HEAD) SHA-256 тела + (если задана своя строка браузера)
//! её хэш. Из адреса убирается #фрагмент, схема и хост приводятся к нижнему регистру, параметры запроса из списка
//! изменчивых отбрасываются (порядок остальных сохраняется). Из тела POST тоже убираются изменчивые поля:
//! в JSON — ключи с такими именами на любой глубине (остальные ключи сортируются, порядок не важен), в форме `a=1&b=2` — пары с такими именами; иное тело
//! хэшируется как есть. Ключ пересчитывается при загрузке архива, поэтому расширение списка работает и для
//! уже записанных архивов.
//!
//! Список изменчивых полей — файл `net/archive_volatile.json` (вшит в сборку; `params` — имена параметров адреса
//! и формы, `post_fields` — дополнительные имена только для тела). Его можно расширять без правки кода:
//! файлом из переменной `NET_VOLATILE=путь` или файлом `archive_volatile.json` в папке архива; списки складываются.
//!
//! Если один и тот же ключ записан несколько раз, воспроизведение отдаёт записи по очереди (первая, вторая, …),
//! а когда записи кончились — последнюю снова и снова.
use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::Resp;

/// Список изменчивых параметров по умолчанию: вшит в сборку.
const DEFAULT_VOLATILE: &str = include_str!("../archive_volatile.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Live, Record, Replay }

#[derive(Clone, Debug)]
pub struct Config { pub mode: Mode, pub dir: PathBuf }

impl Config {
    /// Разбор значений `NET_MODE` и `NET_ARCHIVE`. Неизвестный режим = live.
    pub fn parse(mode: Option<&str>, dir: Option<&str>) -> Config {
        let dir = PathBuf::from(dir.unwrap_or("").trim());
        let m = match mode.unwrap_or("").trim().to_ascii_lowercase().as_str() {
            "record" => Mode::Record,
            "replay" => Mode::Replay,
            _ => Mode::Live,
        };
        if m == Mode::Record && dir.as_os_str().is_empty() {
            static WARNED: AtomicBool = AtomicBool::new(false);
            if !WARNED.swap(true, Ordering::SeqCst) { eprintln!("NET_MODE=record без NET_ARCHIVE: запись не включена, работаю как live"); }
            return Config { mode: Mode::Live, dir };
        }
        Config { mode: m, dir }
    }
}

static OVERRIDE: Mutex<Option<Config>> = Mutex::new(None);
static ARCH: Mutex<Option<Arch>> = Mutex::new(None);
static MISSES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

/// Текущая настройка: явная (`configure`) или из переменных окружения.
pub fn current() -> Config {
    if let Some(c) = lock(&OVERRIDE).clone() { return c; }
    let mode = std::env::var("NET_MODE").ok();
    if mode.is_none() { return Config { mode: Mode::Live, dir: PathBuf::new() }; }
    Config::parse(mode.as_deref(), std::env::var("NET_ARCHIVE").ok().as_deref())
}

/// Задать режим в коде (для тестов и встраивания): перекрывает переменные окружения до `reset`.
pub fn configure(mode: Mode, dir: impl Into<PathBuf>) {
    *lock(&OVERRIDE) = Some(Config { mode, dir: dir.into() });
    *lock(&ARCH) = None;
}

/// Вернуться к настройке из переменных окружения.
pub fn reset() {
    *lock(&OVERRIDE) = None;
    *lock(&ARCH) = None;
}

/// Строки `REPLAY_MISS <метод> <url>` всех промахов с начала работы (или с `clear_miss_log`).
pub fn miss_log() -> Vec<String> { lock(&MISSES).clone() }
pub fn clear_miss_log() { lock(&MISSES).clear(); }

// ---------- SHA-256 ----------

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 (FIPS 180-4), свой короткий вариант без зависимостей.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]); }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v[7] = v[6]; v[6] = v[5]; v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2]; v[2] = v[1]; v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 { h[i] = h[i].wrapping_add(v[i]); }
    }
    let mut out = [0u8; 32];
    for i in 0..8 { out[4 * i..4 * i + 4].copy_from_slice(&h[i].to_be_bytes()); }
    out
}

pub fn sha256_hex(data: &[u8]) -> String { sha256(data).iter().map(|b| format!("{b:02x}")).collect() }

// ---------- маленький JSON ----------

/// Значение JSON. Число хранится исходной строкой, чтобы не терять точность при пересборке.
#[derive(Clone, Debug, PartialEq)]
pub enum J { Null, Bool(bool), Num(String), Str(String), Arr(Vec<J>), Obj(Vec<(String, J)>) }

impl J {
    fn get(&self, k: &str) -> Option<&J> {
        match self { J::Obj(v) => v.iter().find(|(a, _)| a == k).map(|(_, b)| b), _ => None }
    }
    fn str(&self) -> Option<&str> { match self { J::Str(s) => Some(s), _ => None } }
}

struct P<'a> { b: &'a [u8], i: usize }

impl P<'_> {
    fn ws(&mut self) { while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') { self.i += 1; } }
    fn lit(&mut self, s: &str) -> bool {
        if self.b[self.i..].starts_with(s.as_bytes()) { self.i += s.len(); true } else { false }
    }
    fn hex4(&mut self) -> Option<u32> {
        let h = self.b.get(self.i..self.i + 4)?;
        let v = u32::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok()?;
        self.i += 4;
        Some(v)
    }
    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') { return None; }
        self.i += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let c = *self.b.get(self.i)?;
            self.i += 1;
            match c {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let e = *self.b.get(self.i)?;
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"', b'\\' => '\\', b'/' => '/', b'b' => '\u{8}', b'f' => '\u{c}',
                        b'n' => '\n', b'r' => '\r', b't' => '\t',
                        b'u' => {
                            let mut u = self.hex4()?;
                            if (0xD800..0xDC00).contains(&u) && self.lit("\\u") {
                                let lo = self.hex4()?;
                                u = 0x10000 + ((u - 0xD800) << 10) + (lo.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            char::from_u32(u).unwrap_or('\u{fffd}')
                        }
                        _ => return None,
                    };
                    let mut tmp = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                }
                _ => out.push(c),
            }
        }
    }
    fn value(&mut self, depth: usize) -> Option<J> {
        if depth > 64 { return None; }
        self.ws();
        match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut v = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b'}') { self.i += 1; return Some(J::Obj(v)); }
                loop {
                    self.ws();
                    let k = self.string()?;
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') { return None; }
                    self.i += 1;
                    let x = self.value(depth + 1)?;
                    v.push((k, x));
                    self.ws();
                    match *self.b.get(self.i)? {
                        b',' => self.i += 1,
                        b'}' => { self.i += 1; return Some(J::Obj(v)); }
                        _ => return None,
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut v = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b']') { self.i += 1; return Some(J::Arr(v)); }
                loop {
                    v.push(self.value(depth + 1)?);
                    self.ws();
                    match *self.b.get(self.i)? {
                        b',' => self.i += 1,
                        b']' => { self.i += 1; return Some(J::Arr(v)); }
                        _ => return None,
                    }
                }
            }
            b'"' => self.string().map(J::Str),
            b't' => if self.lit("true") { Some(J::Bool(true)) } else { None },
            b'f' => if self.lit("false") { Some(J::Bool(false)) } else { None },
            b'n' => if self.lit("null") { Some(J::Null) } else { None },
            _ => {
                let s = self.i;
                while self.i < self.b.len() && matches!(self.b[self.i], b'0'..=b'9' | b'-' | b'+' | b'.' | b'e' | b'E') { self.i += 1; }
                if self.i == s { return None; }
                Some(J::Num(String::from_utf8_lossy(&self.b[s..self.i]).into_owned()))
            }
        }
    }
}

pub fn parse_json(s: &str) -> Option<J> {
    let mut p = P { b: s.as_bytes(), i: 0 };
    let v = p.value(0)?;
    p.ws();
    if p.i == p.b.len() { Some(v) } else { None }
}

fn write_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn write_json(j: &J, out: &mut String) {
    match j {
        J::Null => out.push_str("null"),
        J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        J::Num(n) => out.push_str(n),
        J::Str(s) => write_str(s, out),
        J::Arr(v) => {
            out.push('[');
            for (i, x) in v.iter().enumerate() { if i > 0 { out.push(','); } write_json(x, out); }
            out.push(']');
        }
        J::Obj(v) => {
            out.push('{');
            for (i, (k, x)) in v.iter().enumerate() {
                if i > 0 { out.push(','); }
                write_str(k, out);
                out.push(':');
                write_json(x, out);
            }
            out.push('}');
        }
    }
}

// ---------- изменчивые поля и ключ запроса ----------

/// Какие параметры адреса и поля тела не влияют на то, «тот же ли это запрос».
#[derive(Clone, Debug, Default)]
pub struct Volatile { pub params: HashSet<String>, pub post_fields: HashSet<String> }

impl Volatile {
    /// Добавить поля из текста JSON `{"params":[...],"post_fields":[...]}`. Ошибка разбора — false.
    pub fn merge_json(&mut self, text: &str) -> bool {
        let Some(j) = parse_json(text) else { return false };
        for (key, set) in [("params", &mut self.params), ("post_fields", &mut self.post_fields)] {
            if let Some(J::Arr(a)) = j.get(key) {
                for x in a { if let Some(s) = x.str() { set.insert(s.to_string()); } }
            }
        }
        true
    }
    /// Вшитый список + файл из `NET_VOLATILE` + `archive_volatile.json` в папке архива.
    pub fn load(dir: &Path) -> Volatile {
        let mut v = Volatile::default();
        v.merge_json(DEFAULT_VOLATILE);
        if let Ok(p) = std::env::var("NET_VOLATILE") {
            match std::fs::read_to_string(&p) {
                Ok(t) => { if !v.merge_json(&t) { eprintln!("NET_VOLATILE {p}: не JSON, пропускаю"); } }
                Err(e) => eprintln!("NET_VOLATILE {p}: не прочитать ({e}), пропускаю"),
            }
        }
        if let Ok(t) = std::fs::read_to_string(dir.join("archive_volatile.json")) {
            if !v.merge_json(&t) { eprintln!("{}: не JSON, пропускаю", dir.join("archive_volatile.json").display()); }
        }
        v
    }
    fn is_post_volatile(&self, name: &str) -> bool { self.params.contains(name) || self.post_fields.contains(name) }
}

/// Адрес для ключа: без #фрагмента, схема и хост в нижнем регистре, изменчивые параметры убраны.
pub fn normalize_url(url: &str, vol: &Volatile) -> String {
    let url = url.split('#').next().unwrap_or(url);
    let (head, tail) = match url.split_once("://") {
        Some((scheme, rest)) => {
            let end = rest.find(['/', '?']).unwrap_or(rest.len());
            (format!("{}://{}", scheme.to_ascii_lowercase(), rest[..end].to_ascii_lowercase()), &rest[end..])
        }
        None => (String::new(), url),
    };
    let (path, query) = match tail.split_once('?') { Some((p, q)) => (p, Some(q)), None => (tail, None) };
    let mut out = format!("{head}{path}");
    if let Some(q) = query {
        let kept: Vec<&str> = q.split('&').filter(|pair| {
            let name = pair.split('=').next().unwrap_or("");
            !pair.is_empty() && !vol.params.contains(name)
        }).collect();
        if !kept.is_empty() { out.push('?'); out.push_str(&kept.join("&")); }
    }
    out
}

fn strip_json(j: &mut J, vol: &Volatile) {
    match j {
        J::Obj(v) => {
            v.retain(|(k, _)| !vol.is_post_volatile(k));
            // порядок ключей в объекте не важен: сортируем, чтобы тот же JSON в другом порядке давал тот же ключ
            v.sort_by(|a, b| a.0.cmp(&b.0));
            for (_, x) in v.iter_mut() { strip_json(x, vol); }
        }
        J::Arr(v) => { for x in v.iter_mut() { strip_json(x, vol); } }
        _ => {}
    }
}

/// Тело запроса для ключа: JSON и форма очищаются от изменчивых полей, остальное как есть.
pub fn normalize_body(body: &[u8], vol: &Volatile) -> Vec<u8> {
    if let Ok(s) = std::str::from_utf8(body) {
        let t = s.trim_start();
        if t.starts_with('{') || t.starts_with('[') {
            if let Some(mut j) = parse_json(s) {
                strip_json(&mut j, vol);
                let mut out = String::new();
                write_json(&j, &mut out);
                return out.into_bytes();
            }
        } else if s.contains('=') && !s.contains(['\n', '\r']) {
            let kept: Vec<&str> = s.split('&').filter(|pair| !vol.is_post_volatile(pair.split('=').next().unwrap_or(""))).collect();
            return kept.join("&").into_bytes();
        }
    }
    body.to_vec()
}

/// Ключ запроса (см. описание в начале файла).
pub fn request_key(method: &str, url: &str, body: Option<&[u8]>, ua: Option<&str>, vol: &Volatile) -> String {
    let m = method.to_ascii_uppercase();
    let mut k = format!("{} {}", m, normalize_url(url, vol));
    if m != "GET" && m != "HEAD" {
        k.push(' ');
        k.push_str(&sha256_hex(&normalize_body(body.unwrap_or(&[]), vol)));
    }
    if let Some(u) = ua {
        k.push_str(" ua:");
        k.push_str(&sha256_hex(u.as_bytes())[..16]);
    }
    k
}

// ---------- архив ----------

struct Entry { final_url: String, status: u16, headers: Vec<(String, String)>, body_sha: String }

struct Arch {
    dir: PathBuf,
    vol: Volatile,
    /// Размер index.jsonl при последней загрузке; изменился — загружаем заново.
    loaded_len: u64,
    map: HashMap<String, Vec<Entry>>,
    /// Сколько раз уже отдали записи по ключу (для очереди одинаковых запросов).
    served: HashMap<String, usize>,
}

fn index_len(dir: &Path) -> u64 { std::fs::metadata(dir.join("index.jsonl")).map(|m| m.len()).unwrap_or(0) }

impl Arch {
    fn new(dir: &Path) -> Arch {
        Arch { dir: dir.to_path_buf(), vol: Volatile::load(dir), loaded_len: u64::MAX, map: HashMap::new(), served: HashMap::new() }
    }

    fn refresh(&mut self) {
        let len = index_len(&self.dir);
        if len == self.loaded_len { return; }
        self.loaded_len = len;
        self.map.clear();
        let Ok(text) = std::fs::read_to_string(self.dir.join("index.jsonl")) else { return };
        for line in text.lines() {
            // оборванная или чужая строка пропускается: архив остаётся читаемым
            let Some(j) = parse_json(line) else { continue };
            let (Some(method), Some(url), Some(status), Some(body_sha)) =
                (j.get("method").and_then(J::str), j.get("url").and_then(J::str), j.get("status"), j.get("body_sha256").and_then(J::str)) else { continue };
            let status = match status { J::Num(n) => n.parse::<u16>().unwrap_or(0), _ => 0 };
            let headers: Vec<(String, String)> = match j.get("headers") {
                Some(J::Arr(a)) => a.iter().filter_map(|p| match p {
                    J::Arr(kv) if kv.len() == 2 => Some((kv[0].str()?.to_string(), kv[1].str()?.to_string())),
                    _ => None,
                }).collect(),
                _ => Vec::new(),
            };
            let req_body = j.get("req_body_sha256").and_then(J::str).and_then(|s| read_blob(&self.dir, s));
            let ua = j.get("ua").and_then(J::str);
            let key = request_key(method, url, req_body.as_deref(), ua, &self.vol);
            let final_url = j.get("final_url").and_then(J::str).unwrap_or(url).to_string();
            self.map.entry(key).or_default().push(Entry { final_url, status, headers, body_sha: body_sha.to_string() });
        }
    }
}

fn blob_path(dir: &Path, sha: &str) -> PathBuf { dir.join("blobs").join(sha) }

fn read_blob(dir: &Path, sha: &str) -> Option<Vec<u8>> {
    // имя файла берётся из индекса: только шестнадцатеричные знаки, никаких путей
    if sha.is_empty() || !sha.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    std::fs::read(blob_path(dir, sha)).ok()
}

fn put_blob(dir: &Path, bytes: &[u8]) -> Option<String> {
    let sha = sha256_hex(bytes);
    let p = blob_path(dir, &sha);
    if p.exists() { return Some(sha); }
    std::fs::create_dir_all(dir.join("blobs")).ok()?;
    crate::write_atomic(&p, bytes).ok()?;
    Some(sha)
}

fn with_arch<R>(dir: &Path, f: impl FnOnce(&mut Arch) -> R) -> R {
    let mut g = lock(&ARCH);
    if g.as_ref().is_none_or(|a| a.dir != dir) { *g = Some(Arch::new(dir)); }
    f(g.as_mut().expect("архив только что создан"))
}

/// Записать ответ в архив (режим record). Ошибки записи — в stderr, запрос от них не ломается.
pub(crate) fn record(dir: &Path, method: &str, url: &str, body: Option<&[u8]>, ua: Option<&str>, r: &Resp) {
    let res = with_arch(dir, |a| -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let body_sha = put_blob(dir, &r.body).ok_or_else(|| std::io::Error::other("не записать тело ответа"))?;
        let mut o: Vec<(String, J)> = vec![
            ("v".into(), J::Num("1".into())),
            ("key".into(), J::Str(request_key(method, url, body, ua, &a.vol))),
            ("method".into(), J::Str(method.to_ascii_uppercase())),
            ("url".into(), J::Str(url.to_string())),
        ];
        if let Some(u) = ua { o.push(("ua".into(), J::Str(u.to_string()))); }
        if let Some(b) = body {
            if !b.is_empty() {
                let sha = put_blob(dir, b).ok_or_else(|| std::io::Error::other("не записать тело запроса"))?;
                o.push(("req_body_sha256".into(), J::Str(sha)));
            }
        }
        o.push(("final_url".into(), J::Str(r.url.clone())));
        o.push(("status".into(), J::Num(r.status.to_string())));
        o.push(("headers".into(), J::Arr(r.headers.iter().map(|(k, v)| J::Arr(vec![J::Str(k.clone()), J::Str(v.clone())])).collect())));
        o.push(("body_sha256".into(), J::Str(body_sha)));
        o.push(("body_len".into(), J::Num(r.body.len().to_string())));
        let mut line = String::new();
        write_json(&J::Obj(o), &mut line);
        line.push('\n');
        // одна запись одним вызовом: строки параллельных запросов не перемешиваются
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("index.jsonl"))?;
        f.write_all(line.as_bytes())
    });
    if let Err(e) = res { eprintln!("NET_MODE=record: запись в {} не удалась: {e}", dir.display()); }
}

/// Ответ из архива (режим replay). Сеть не трогается. Промах — 504 и `REPLAY_MISS` в stderr.
pub(crate) fn lookup(dir: &Path, method: &str, url: &str, body: Option<&[u8]>, ua: Option<&str>) -> Resp {
    let found = with_arch(dir, |a| {
        a.refresh();
        let key = request_key(method, url, body, ua, &a.vol);
        let list = a.map.get(&key)?;
        let n = a.served.entry(key).or_insert(0);
        let e = &list[(*n).min(list.len() - 1)];
        *n += 1;
        Some((e.final_url.clone(), e.status, e.headers.clone(), e.body_sha.clone()))
    });
    if let Some((final_url, status, headers, sha)) = found {
        if let Some(body) = read_blob(dir, &sha) { return Resp { status, url: final_url, headers, body }; }
        return miss(method, url, "в архиве нет файла тела");
    }
    miss(method, url, "")
}

fn miss(method: &str, url: &str, why: &str) -> Resp {
    let line = format!("REPLAY_MISS {} {}", method.to_ascii_uppercase(), url);
    if why.is_empty() { eprintln!("{line}"); } else { eprintln!("{line} ({why})"); }
    lock(&MISSES).push(line.clone());
    Resp { status: 504, url: url.to_string(), headers: vec![("x-replay-miss".into(), "1".into())], body: line.into_bytes() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(sha256_hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        // граница блока: 55, 56 и 64 байта дают разную добивку
        let a = vec![b'a'; 1000];
        assert_eq!(sha256_hex(&a), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3");
        assert_ne!(sha256_hex(&a[..55]), sha256_hex(&a[..56]));
    }

    #[test]
    fn json_roundtrip_and_escapes() {
        let src = r#"{"a":[1,-2.5e3,true,null,"x\n\"y\"é😀"],"b":{}}"#;
        let j = parse_json(src).unwrap();
        let mut out = String::new();
        write_json(&j, &mut out);
        assert_eq!(parse_json(&out).unwrap(), j);
        assert_eq!(j.get("a"), Some(&J::Arr(vec![J::Num("1".into()), J::Num("-2.5e3".into()), J::Bool(true), J::Null, J::Str("x\n\"y\"é😀".into())])));
        assert!(parse_json("{\"a\":}").is_none());
        assert!(parse_json("[1,2] x").is_none());
        assert!(parse_json(&"[".repeat(200)).is_none());
    }

    #[test]
    fn default_volatile_list_is_loaded_from_file() {
        let v = Volatile::load(Path::new("/nonexistent-archive-dir"));
        for p in ["t", "rn", "rbuf", "cpn", "_", "ts", "sig", "random", "cb"] { assert!(v.params.contains(p), "нет {p}"); }
    }

    #[test]
    fn url_normalization_drops_volatile_params_only() {
        let v = Volatile::load(Path::new("/nonexistent-archive-dir"));
        assert_eq!(normalize_url("HTTPS://Ex.COM/a/B?id=1&t=5&cb=x#f", &v), "https://ex.com/a/B?id=1");
        assert_eq!(normalize_url("http://h/p?t=1&_=2", &v), "http://h/p");
        assert_eq!(normalize_url("http://h?x=1&rn=3", &v), "http://h?x=1");
        assert_eq!(normalize_url("http://h/p?a=1&a=2&tt=3", &v), "http://h/p?a=1&a=2&tt=3");
    }

    #[test]
    fn body_normalization_json_and_form() {
        let v = Volatile::load(Path::new("/nonexistent-archive-dir"));
        let a = normalize_body(br#"{"q":"x","ts":1,"ctx":{"cb":"z","k":[{"rn":1,"n":2}]}}"#, &v);
        let b = normalize_body(br#"{"ctx":{"k":[{"rn":7,"n":2}],"cb":"y"},"ts":99,"q":"x"}"#, &v);
        assert_eq!(a, b);
        assert_eq!(normalize_body(b"a=1&ts=5&b=2&cb=9", &v), b"a=1&b=2");
        assert_eq!(normalize_body(b"\x00\x01raw", &v), b"\x00\x01raw");
        let k1 = request_key("POST", "http://h/p?t=1", Some(b"a=1&rn=2"), None, &v);
        let k2 = request_key("post", "http://h/p?t=2", Some(b"a=1&rn=3"), None, &v);
        assert_eq!(k1, k2);
        assert_ne!(k1, request_key("POST", "http://h/p", Some(b"a=2"), None, &v));
        assert_ne!(request_key("GET", "http://h/", None, None, &v), request_key("GET", "http://h/", None, Some("ua"), &v));
    }

    #[test]
    fn config_parse_modes() {
        assert_eq!(Config::parse(None, None).mode, Mode::Live);
        assert_eq!(Config::parse(Some("garbage"), Some("/x")).mode, Mode::Live);
        assert_eq!(Config::parse(Some("REPLAY"), Some("/x")).mode, Mode::Replay);
        assert_eq!(Config::parse(Some("record"), Some("/x")).dir, PathBuf::from("/x"));
        assert_eq!(Config::parse(Some("record"), None).mode, Mode::Live);
        assert_eq!(Config::parse(Some("replay"), None).mode, Mode::Replay);
    }
}
