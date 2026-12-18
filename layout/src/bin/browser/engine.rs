//! Источник страницы через процесс `jsvm --serve` и текстовую трубу (временная реализация
//! `PageSource`, см. source.rs): запуск, очередь команд, чтение ответов в отдельном потоке.
//!
//! Движок отвечает на команды строго по одной: пока не пришёл `DONE`, новая команда
//! не отправляется, а ждёт в очереди (см. `PipeSource::submit`).
use crate::css_fetch;
use crate::protocol::{command_line, read_message, Message};
use crate::source::{Command, Event, Frame, PageSource};
use layout::Page;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::io::{BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command as Process, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Без строки `WAKE` (старый движок) такт идёт как раньше: раз в 500 мс.
/// С `WAKE` — когда движок попросил (см. `plan_tick`).
const TICK_EVERY: Duration = Duration::from_millis(500);

/// Сколько ждать ответа на пробное `hover`. Движок, который команду не знает, молчит
/// (и не присылает `DONE`) — тогда наведение отключается до конца работы источника.
const HOVER_PROBE_WAIT: Duration = Duration::from_millis(1500);

/// Понимает ли движок команду `hover`; узнаём один раз пробной командой.
#[derive(Clone, Copy, PartialEq)]
enum HoverSupport {
    Unknown,
    /// пробная команда отправлена в такой момент
    Probing(Instant),
    Yes,
    No,
}

pub struct PipeSource {
    child: Child,
    // общая с потоком чтения: ответы на запросы раскладки уходят туда же
    stdin: Arc<Mutex<ChildStdin>>,
    busy: bool,
    queue: Vec<Command>,
    sent_scroll: f32,
    last_tick: Instant,
    /// когда отправить следующий такт; None — такт не нужен (движок ничего не ждёт)
    next_tick: Option<Instant>,
    /// последняя строка `WAKE` движка (мс; -1 — не нужен); заполняет поток чтения
    wake: Arc<Mutex<Option<i64>>>,
    hover: HoverSupport,
}

/// Файл с сообщениями движка (stderr) для разбора ошибок.
pub fn log_path() -> PathBuf {
    crate::data_dir().join("engine.log")
}

/// Причина, почему движок не дал страницу: последняя строка его журнала (кроме строк хода загрузки),
/// с кодом выхода, если он известен.
pub fn failure_reason(exit_code: Option<i32>) -> String {
    let log = std::fs::read_to_string(log_path()).unwrap_or_default();
    let reason = log
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("PROG"))
        .unwrap_or("движок остановился без сообщения");
    let code = exit_code.map(|c| format!(" (код {c})")).unwrap_or_default();
    format!("{reason}{code}")
}

/// Одна строка для журнала и текстового режима: адрес, причина и где искать подробности.
pub fn failure_text(url: &str, exit_code: Option<i32>) -> String {
    format!(
        "Не удалось открыть {url}: {}. Проверьте адрес и сеть; F5 — повторить, подробности: {}",
        failure_reason(exit_code),
        log_path().display()
    )
}

fn find_jsvm() -> PathBuf {
    if let Ok(p) = std::env::var("RB_JSVM") {
        return p.into();
    }
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors() {
            for candidate in ["jsvm", "jspack/target/release/jsvm"] {
                let p = dir.join(candidate);
                if p.is_file() {
                    return p;
                }
            }
        }
    }
    "jsvm".into()
}

impl PipeSource {
    /// Расписание тактов по последней строке `WAKE`: без неё (старый движок) — раз в 500 мс.
    fn plan_tick(&mut self) {
        let w = self.wake.lock().ok().and_then(|w| *w);
        self.next_tick = match w {
            None => Some(self.last_tick + TICK_EVERY),
            Some(ms) if ms < 0 => None,
            Some(ms) => Some(Instant::now() + Duration::from_millis(ms as u64)),
        };
    }

    pub fn start(
        url: &str,
        viewport: (f64, f64),
        sink: impl Fn(Event) + Send + 'static,
        post: Option<&crate::source::Post>,
    ) -> Result<PipeSource, String> {
        let jsvm = find_jsvm();
        let mut cmd = Process::new(&jsvm);
        cmd.args(["--open", url, "--viewport", &format!("{}x{}", viewport.0, viewport.1), "--serve"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if let Some(p) = post {
            cmd.args(["--post-type", &p.ctype, "--post-body", &p.body]);
        }
        // папки данных может не быть при первом запуске: без неё журнал не создаётся и причина теряется
        let _ = std::fs::create_dir_all(crate::data_dir());
        match std::fs::File::create(log_path()) {
            Ok(f) => cmd.stderr(f),
            Err(_) => cmd.stderr(Stdio::null()),
        };
        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "не удалось запустить движок {} ({e}). Соберите jspack: cargo build --release --bin jsvm",
                jsvm.display()
            )
        })?;
        let stdin = Arc::new(Mutex::new(child.stdin.take().ok_or("у движка нет входа")?));
        let out = child.stdout.take().ok_or("у движка нет выхода")?;
        let answer = stdin.clone();
        let wake = Arc::new(Mutex::new(None));
        let wake_r = wake.clone();
        std::thread::spawn(move || read_loop(out, sink, answer, viewport, wake_r));
        // пока не пришёл первый кадр, движок занят загрузкой страницы
        Ok(PipeSource {
            child,
            stdin,
            busy: true,
            queue: vec![],
            sent_scroll: 0.0,
            last_tick: Instant::now(),
            next_tick: None,
            wake,
            hover: HoverSupport::Unknown,
        })
    }

    fn write(&mut self, cmd: &Command) {
        let line = command_line(cmd);
        if let Ok(mut s) = self.stdin.lock() {
            if writeln!(s, "{line}").is_ok() && s.flush().is_ok() {
                self.busy = true;
            }
        }
    }
}

impl PageSource for PipeSource {
    /// Отправляет команду сразу, если движок свободен, иначе ставит в очередь.
    /// Прокрутка и наведение в очереди заменяют друг друга: нужна только последняя.
    fn submit(&mut self, cmd: Command) {
        if matches!(cmd, Command::Hover { .. }) && self.hover != HoverSupport::Yes {
            return;
        }
        if self.busy {
            self.queue.retain(|q| !cmd.replaces(q));
            self.queue.push(cmd);
            return;
        }
        self.write(&cmd);
    }

    /// Свободному движку отдаёт по очереди: команды, новую позицию прокрутки, затем
    /// ход времени, когда он подошёл по расписанию движка.
    fn pump(&mut self, scroll: f32) {
        if self.busy {
            if matches!(self.hover, HoverSupport::Probing(t) if t.elapsed() > HOVER_PROBE_WAIT) {
                self.hover = HoverSupport::No;
                self.busy = false;
            }
            return;
        }
        if self.hover == HoverSupport::Unknown {
            self.hover = HoverSupport::Probing(Instant::now());
            self.write(&Command::Hover { jid: 0, x: 0.0, y: 0.0 });
            return;
        }
        if !self.queue.is_empty() {
            let cmd = self.queue.remove(0);
            self.write(&cmd);
        } else if (scroll - self.sent_scroll).abs() >= 1.0 {
            self.sent_scroll = scroll;
            self.write(&Command::Scroll(scroll));
        } else if self.next_tick.is_some_and(|t| Instant::now() >= t) {
            // такт несёт реально прошедшее время: виртуальные часы страницы идут вровень с настоящими
            let now = Instant::now();
            let ms = now.duration_since(self.last_tick).as_millis().clamp(1, 5000) as u32;
            self.last_tick = now;
            self.next_tick = None;
            self.write(&Command::Tick(ms));
        }
    }

    fn set_idle(&mut self) {
        if matches!(self.hover, HoverSupport::Probing(_)) {
            self.hover = HoverSupport::Yes;
        }
        self.busy = false;
        self.plan_tick();
    }

    fn next_wake(&self) -> Option<Duration> {
        if self.busy {
            return None;
        }
        self.next_tick.map(|t| t.saturating_duration_since(Instant::now()))
    }

    fn is_busy(&self) -> bool {
        self.busy
    }

    fn exit_code(&mut self) -> Option<i32> {
        self.child.try_wait().ok().flatten().and_then(|s| s.code())
    }
}

impl Drop for PipeSource {
    /// Движок всегда убирается вместе с источником: убить и дождаться, чтобы не оставалось зомби.
    fn drop(&mut self) {
        if let Ok(mut s) = self.stdin.lock() {
            let _ = writeln!(s, "quit");
        }
        // после quit движок дописывает кэш кода на диск и выходит сам; ждём не дольше двух секунд, потом убираем
        let t0 = std::time::Instant::now();
        while t0.elapsed() < std::time::Duration::from_millis(2000) {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn digest(f: &crate::protocol::RawFrame) -> u64 {
    let mut h = DefaultHasher::new();
    (&f.url, &f.title, &f.html).hash(&mut h);
    h.finish()
}

/// Поток чтения: разбирает сообщения движка; кадр сразу превращается в `Page` (разбор html, стили).
/// Кадр, ничем не отличающийся от предыдущего, окну не передаётся: сцену заново строить незачем.
fn read_loop(
    out: ChildStdout,
    sink: impl Fn(Event),
    answer: Arc<Mutex<ChildStdin>>,
    viewport: (f64, f64),
    wake: Arc<Mutex<Option<i64>>>,
) {
    let mut reader = BufReader::new(out);
    let mut css: HashMap<String, String> = HashMap::new();
    let mut last: Option<u64> = None;
    let mut url = String::new();
    let mut fonts: Option<layout::layout::Fonts> = None;
    while let Some(msg) = read_message(&mut reader) {
        match msg {
            Message::Done => sink(Event::Done),
            Message::Wake(ms) => {
                if let Ok(mut w) = wake.lock() {
                    *w = Some(ms);
                }
            }
            Message::Prog(p) => sink(Event::Prog(p)),
            Message::Layout(html) => {
                // раскладка по html движка: ответ уходит в его stdin (мост геометрии, 8A1)
                let reply = crate::geometry::reply(&html, &url, &mut css, &mut fonts, viewport);
                if let Ok(mut s) = answer.lock() {
                    let _ = s.write_all(reply.as_bytes());
                    let _ = s.flush();
                }
            }
            Message::Frame(f) => {
                let d = digest(&f);
                if f.nav.is_empty() && last == Some(d) {
                    continue;
                }
                last = Some(d);
                url = f.url.clone();
                let dom = layout::html::parse(&f.html);
                crate::memstat::mark("кадр: html разобран в дерево");
                let list = css_fetch::stylesheets(&dom, &f.url, &mut css);
                sink(Event::Frame(Frame {
                    page: Page { dom, list, url: f.url.clone() },
                    title: f.title,
                    url: f.url,
                    nav: f.nav,
                }));
            }
        }
    }
    sink(Event::Gone);
}
