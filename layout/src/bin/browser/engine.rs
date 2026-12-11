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
use std::time::{Duration, Instant};

/// Как часто страница получает «ход времени» (таймеры, анимации), когда окно ничего не делает.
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
    stdin: ChildStdin,
    busy: bool,
    queue: Vec<Command>,
    sent_scroll: f32,
    last_tick: Instant,
    hover: HoverSupport,
}

/// Файл с сообщениями движка (stderr) для разбора ошибок.
pub fn log_path() -> PathBuf {
    crate::data_dir().join("engine.log")
}

/// Понятное сообщение, почему страница не открылась: последняя строка журнала движка
/// (он пишет туда причину) и подсказка, где искать подробности.
pub fn failure_text(url: &str, exit_code: Option<i32>) -> String {
    let log = std::fs::read_to_string(log_path()).unwrap_or_default();
    let reason = log
        .lines()
        .rev()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("PROG"))
        .unwrap_or("движок остановился без сообщения");
    let code = exit_code.map(|c| format!(" (код {c})")).unwrap_or_default();
    format!(
        "Не удалось открыть {url}: {reason}{code}. Проверьте адрес и сеть; F5 — повторить, подробности: {}",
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
    pub fn start(
        url: &str,
        viewport: (f64, f64),
        sink: impl Fn(Event) + Send + 'static,
    ) -> Result<PipeSource, String> {
        let jsvm = find_jsvm();
        let mut cmd = Process::new(&jsvm);
        cmd.args([
            "--open",
            url,
            "--viewport",
            &format!("{}x{}", viewport.0, viewport.1),
            "--serve",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
        match std::fs::File::create(log_path()) {
            Ok(f) => cmd.stderr(f),
            Err(_) => cmd.stderr(Stdio::null()),
        };
        let mut child = cmd.spawn().map_err(|e| {
            format!("не удалось запустить движок {} ({e}). Соберите jspack: cargo build --release --bin jsvm", jsvm.display())
        })?;
        let stdin = child.stdin.take().ok_or("у движка нет входа")?;
        let out = child.stdout.take().ok_or("у движка нет выхода")?;
        std::thread::spawn(move || read_loop(out, sink));
        // пока не пришёл первый кадр, движок занят загрузкой страницы
        Ok(PipeSource {
            child,
            stdin,
            busy: true,
            queue: vec![],
            sent_scroll: 0.0,
            last_tick: Instant::now(),
            hover: HoverSupport::Unknown,
        })
    }

    fn write(&mut self, cmd: &Command) {
        if writeln!(self.stdin, "{}", command_line(cmd)).is_ok() && self.stdin.flush().is_ok() {
            self.busy = true;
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
    /// (раз в полсекунды) ход времени.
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
            self.write(&Command::Hover {
                jid: 0,
                x: 0.0,
                y: 0.0,
            });
            return;
        }
        if !self.queue.is_empty() {
            let cmd = self.queue.remove(0);
            self.write(&cmd);
        } else if (scroll - self.sent_scroll).abs() >= 1.0 {
            self.sent_scroll = scroll;
            self.write(&Command::Scroll(scroll));
        } else if self.last_tick.elapsed() >= TICK_EVERY {
            self.last_tick = Instant::now();
            self.write(&Command::Tick(500));
        }
    }

    fn set_idle(&mut self) {
        if matches!(self.hover, HoverSupport::Probing(_)) {
            self.hover = HoverSupport::Yes;
        }
        self.busy = false;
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
        let _ = writeln!(self.stdin, "quit");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Тот же перевод `:hover` для стилей, записанных прямо в странице (`<style>`).
fn shim_inline_styles(dom: &mut [layout::html::Node]) {
    // текст стиля лежит в дочерних текстовых узлах, а иногда в самом узле
    let holders: Vec<usize> = (0..dom.len()).filter(|&i| dom[i].tag == "style").collect();
    for i in holders {
        let targets: Vec<usize> = dom[i].kids.iter().copied().chain([i]).collect();
        for k in targets {
            if dom[k].text.contains(":hover") {
                dom[k].text = css_fetch::hover_shim(&dom[k].text);
            }
        }
    }
}

fn digest(f: &crate::protocol::RawFrame) -> u64 {
    let mut h = DefaultHasher::new();
    (&f.url, &f.title, &f.html).hash(&mut h);
    h.finish()
}

/// Поток чтения: разбирает сообщения движка; кадр сразу превращается в `Page` (разбор html, стили).
/// Кадр, ничем не отличающийся от предыдущего, окну не передаётся: сцену заново строить незачем.
fn read_loop(out: ChildStdout, sink: impl Fn(Event)) {
    let mut reader = BufReader::new(out);
    let mut css: HashMap<String, String> = HashMap::new();
    let mut last: Option<u64> = None;
    while let Some(msg) = read_message(&mut reader) {
        match msg {
            Message::Done => sink(Event::Done),
            Message::Prog(p) => sink(Event::Prog(p)),
            Message::Frame(f) => {
                let d = digest(&f);
                if f.nav.is_empty() && last == Some(d) {
                    continue;
                }
                last = Some(d);
                let mut dom = layout::html::parse(&f.html);
                shim_inline_styles(&mut dom);
                let list = css_fetch::stylesheets(&dom, &f.url, &mut css);
                sink(Event::Frame(Frame {
                    page: Page { dom, list },
                    title: f.title,
                    url: f.url,
                    nav: f.nav,
                }));
            }
        }
    }
    sink(Event::Gone);
}
