//! Текстовый протокол между окном и движком `jsvm --serve`.
//!
//! Окно → движок (stdin), одна команда в строке:
//!   click <jid> <x> <y> | hover <jid> <x> <y> | scroll <y> | tick <мс> | type <текст> | key <имя> | eval <js>
//! Движок → окно (stdout):
//!   PROG <этап> <a> <b> <мс>   ход загрузки
//!   FRAME <байт>\n<json>\n     снимок страницы (url, title, nav, html с data-jid)
//!   DONE                       команда выполнена, можно слать следующую
//!
//! Первый FRAME приходит без DONE; дальше за каждой командой следует DONE.
use crate::source::Command;
use std::io::BufRead;

/// Ход загрузки: этап, два числа (смысл зависит от этапа) и миллисекунды от старта движка.
#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub stage: String,
    pub a: usize,
    pub b: usize,
    pub ms: u64,
}

/// Снимок страницы так, как его прислал движок (html ещё не разобран).
#[derive(Debug, Clone, PartialEq)]
pub struct RawFrame {
    pub url: String,
    pub title: String,
    /// переходы, которые страница запросила (`location = …`); «reload» — перезагрузка
    pub nav: Vec<String>,
    pub html: String,
}

#[derive(Debug, PartialEq)]
pub enum Message {
    Frame(RawFrame),
    Done,
    Prog(Progress),
    /// запрос раскладки от движка: html документа (мост геометрии)
    Layout(String),
    /// через сколько мс движку нужен следующий такт (-1 — не нужен)
    Wake(i64),
}

/// Читает следующее сообщение движка. Непонятные и битые строки пропускаются.
/// `None` — движок закрыл вывод (завершился).
pub fn read_message(r: &mut impl BufRead) -> Option<Message> {
    let mut line = String::new();
    loop {
        line.clear();
        if r.read_line(&mut line).unwrap_or(0) == 0 {
            return None;
        }
        let l = line.trim_end();
        if l == "DONE" {
            return Some(Message::Done);
        }
        if let Some(ms) = l.strip_prefix("WAKE ").and_then(|x| x.parse::<i64>().ok()) {
            return Some(Message::Wake(ms));
        }
        if let Some(rest) = l.strip_prefix("PROG ") {
            match parse_progress(rest) {
                Some(p) => return Some(Message::Prog(p)),
                None => continue,
            }
        }
        if let Some(n) = l.strip_prefix("LAYOUT ").and_then(|x| x.parse::<usize>().ok()) {
            let mut buf = vec![0u8; n + 1];
            if r.read_exact(&mut buf).is_err() {
                return None;
            }
            return Some(Message::Layout(String::from_utf8_lossy(&buf[..n]).into_owned()));
        }
        let Some(n) = l.strip_prefix("FRAME ").and_then(|x| x.parse::<usize>().ok()) else {
            continue;
        };
        // после json идёт ещё один перевод строки
        let mut buf = vec![0u8; n + 1];
        if r.read_exact(&mut buf).is_err() {
            continue;
        }
        if let Some(f) = parse_frame(&buf[..n]) {
            return Some(Message::Frame(f));
        }
    }
}

fn parse_progress(rest: &str) -> Option<Progress> {
    let p: Vec<&str> = rest.split(' ').collect();
    if p.len() != 4 {
        return None;
    }
    Some(Progress {
        stage: p[0].into(),
        a: p[1].parse().unwrap_or(0),
        b: p[2].parse().unwrap_or(0),
        ms: p[3].parse().unwrap_or(0),
    })
}

fn parse_frame(json: &[u8]) -> Option<RawFrame> {
    let j: serde_json::Value = serde_json::from_slice(json).ok()?;
    let text = |k: &str| j[k].as_str().unwrap_or("").to_string();
    let nav = j["nav"]
        .as_array()
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    Some(RawFrame { url: text("url"), title: text("title"), nav, html: text("html") })
}

/// Строка для stdin движка (без перевода строки). Управляющие знаки в тексте
/// заменяются пробелами: перевод строки внутри команды сломал бы протокол.
pub fn command_line(cmd: &Command) -> String {
    let clean = |s: &str| s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>();
    match cmd {
        Command::Click { jid, x, y } => format!("click {jid} {} {}", x.round(), y.round()),
        Command::Hover { jid, x, y } => format!("hover {jid} {} {}", x.round(), y.round()),
        Command::Scroll(y) => format!("scroll {}", y.round()),
        Command::Tick(ms) => format!("tick {ms}"),
        Command::Type(t) => format!("type {}", clean(t)),
        Command::Key(k) => format!("key {}", clean(k)),
        Command::Eval(js) => format!("eval {}", clean(js)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_stream() {
        let json = r#"{"url":"https://a/","title":"T","nav":["reload"],"html":"<p>x</p>"}"#;
        let s = format!("PROG page 1 2 30\nмусор\nFRAME {}\n{}\nDONE\n", json.len(), json);
        let mut r = Cursor::new(s.into_bytes());
        assert_eq!(read_message(&mut r), Some(Message::Prog(Progress { stage: "page".into(), a: 1, b: 2, ms: 30 })));
        match read_message(&mut r) {
            Some(Message::Frame(f)) => {
                assert_eq!((f.url.as_str(), f.title.as_str(), f.html.as_str()), ("https://a/", "T", "<p>x</p>"));
                assert_eq!(f.nav, vec!["reload".to_string()]);
            }
            m => panic!("ожидался кадр, пришло {m:?}"),
        }
        assert_eq!(read_message(&mut r), Some(Message::Done));
        assert_eq!(read_message(&mut r), None);
    }

    #[test]
    fn bad_frame_is_skipped() {
        let mut r = Cursor::new(b"FRAME 3\nabc\nDONE\n".to_vec());
        assert_eq!(read_message(&mut r), Some(Message::Done));
    }

    #[test]
    fn command_lines() {
        assert_eq!(command_line(&Command::Click { jid: 7, x: 10.4, y: 20.6 }), "click 7 10 21");
        assert_eq!(command_line(&Command::Hover { jid: 3, x: 1.0, y: 2.0 }), "hover 3 1 2");
        assert_eq!(command_line(&Command::Type("a\nb".into())), "type a b");
        assert_eq!(command_line(&Command::Eval("1\n+2".into())), "eval 1 +2");
        assert!(Command::Scroll(5.0).replaces(&Command::Scroll(1.0)));
        assert!(!Command::Scroll(5.0).replaces(&Command::Hover { jid: 1, x: 0.0, y: 0.0 }));
    }
}
