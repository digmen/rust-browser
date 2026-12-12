//! Ввод: что значит нажатие клавиши, где поле ввода, какой элемент под курсором.
use crate::source::Command;
use layout::html::Node;
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

/// Номер элемента для движка: у самого узла или у ближайшего предка есть `data-jid`.
pub fn jid_of(dom: &[Node], node: usize) -> Option<u32> {
    let mut i = node;
    loop {
        if let Some(j) = dom[i].attr("data-jid") {
            return j.parse().ok();
        }
        if dom[i].parent == i {
            return None;
        }
        i = dom[i].parent;
    }
}

/// Какой курсор показать над узлом.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorKind {
    Default,
    /// рука: ссылка, кнопка, подпись, флажок
    Pointer,
    /// текстовое поле
    Text,
}

/// Вид курсора над узлом: смотрим сам узел и до восьми предков (ссылка часто обёрнута в span).
pub fn cursor_of(dom: &[Node], node: usize) -> CursorKind {
    let mut i = node;
    for _ in 0..8 {
        let d = &dom[i];
        let kind = d.attr("type").unwrap_or("text");
        match d.tag.as_str() {
            "textarea" => return CursorKind::Text,
            "input"
                if matches!(
                    kind,
                    "checkbox" | "radio" | "submit" | "button" | "image" | "reset" | "file"
                ) =>
            {
                return CursorKind::Pointer
            }
            "input" => return CursorKind::Text,
            "a" if d.attr("href").is_some() => return CursorKind::Pointer,
            "button" | "label" | "summary" | "select" => return CursorKind::Pointer,
            _ => {}
        }
        if d.attr("contenteditable").is_some_and(|v| v != "false") {
            return CursorKind::Text;
        }
        if d.attr("onclick").is_some()
            || matches!(d.attr("role"), Some("button" | "link" | "tab" | "menuitem"))
        {
            return CursorKind::Pointer;
        }
        if d.parent == i {
            break;
        }
        i = d.parent;
    }
    CursorKind::Default
}

/// Узел — поле ввода (или обёртка, внутри которой поле): тогда клавиатура идёт странице.
pub fn is_field(dom: &[Node], n: usize) -> bool {
    let field = |i: usize| {
        let text_input = matches!(dom[i].tag.as_str(), "input" | "textarea")
            && !matches!(
                dom[i].attr("type").unwrap_or("text"),
                "checkbox" | "radio" | "submit" | "button" | "image" | "file" | "range"
            );
        text_input || dom[i].attr("contenteditable").is_some_and(|v| v != "false")
    };
    // сам узел или один из ближайших предков
    let mut i = n;
    for _ in 0..4 {
        if field(i) {
            return true;
        }
        if dom[i].parent == i {
            break;
        }
        i = dom[i].parent;
    }
    // обёртка: поле среди ближайших потомков
    let mut stack = vec![(n, 0)];
    while let Some((i, depth)) = stack.pop() {
        if field(i) {
            return true;
        }
        if depth < 4 {
            for (k, x) in dom.iter().enumerate().skip(i + 1).take(400) {
                if x.parent == i {
                    stack.push((k, depth + 1));
                }
            }
        }
    }
    false
}

/// Что делать с нажатой клавишей, пока курсор стоит в поле ввода.
pub enum Typing {
    /// отправить странице; `leave` — после этого поле больше не получает клавиши
    Send {
        cmd: Command,
        leave: bool,
    },
    Ignore,
}

pub fn typing_key(ev: &KeyEvent) -> Typing {
    match &ev.logical_key {
        Key::Named(NamedKey::Escape) => Typing::Send {
            cmd: Command::Key("Escape".into()),
            leave: true,
        },
        Key::Named(
            k @ (NamedKey::Enter
            | NamedKey::Backspace
            | NamedKey::Tab
            | NamedKey::ArrowLeft
            | NamedKey::ArrowRight
            | NamedKey::ArrowUp
            | NamedKey::ArrowDown),
        ) => {
            let name = format!("{k:?}");
            let leave = name == "Enter";
            Typing::Send {
                cmd: Command::Key(name),
                leave,
            }
        }
        _ => match ev
            .text
            .as_ref()
            .filter(|t| !t.chars().any(|c| c.is_control()))
        {
            Some(t) => Typing::Send {
                cmd: Command::Type(t.to_string()),
                leave: false,
            },
            None => Typing::Ignore,
        },
    }
}

/// Клавиши прокрутки и навигации вне полей ввода.
pub enum PageKey {
    ScrollBy(f32),
    /// страница вниз/вверх: доля высоты окна со знаком
    Page(f32),
    Top,
    Bottom,
    Back,
    Reload,
}

pub fn page_key(key: &Key) -> Option<PageKey> {
    Some(match key {
        Key::Named(NamedKey::ArrowDown) => PageKey::ScrollBy(40.0),
        Key::Named(NamedKey::ArrowUp) => PageKey::ScrollBy(-40.0),
        Key::Named(NamedKey::PageDown | NamedKey::Space) => PageKey::Page(1.0),
        Key::Named(NamedKey::PageUp) => PageKey::Page(-1.0),
        Key::Named(NamedKey::Home) => PageKey::Top,
        Key::Named(NamedKey::End) => PageKey::Bottom,
        Key::Named(NamedKey::Backspace) => PageKey::Back,
        Key::Named(NamedKey::F5) => PageKey::Reload,
        _ => return None,
    })
}
