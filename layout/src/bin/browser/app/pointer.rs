//! Мышь и клавиатура: курсор, наведение, щелчок, клавиши.
use super::App;
use crate::input::{self, PageKey, Typing};
use crate::source::Command;
use std::time::{Duration, Instant};
use winit::window::{CursorIcon, Window};

/// Сколько мышь должна постоять на элементе, прежде чем странице сообщат о наведении
/// (иначе каждое движение мыши заставляло бы пересобирать страницу).
const HOVER_REST: Duration = Duration::from_millis(120);

/// Наведение, которое ещё не отправлено странице.
pub(super) struct HoverTarget {
    pub jid: Option<u32>,
    pub at: (f32, f32),
    pub since: Instant,
}

impl App {
    /// Курсор над элементом (рука над ссылкой, палочка над полем) и отложенное наведение.
    pub(super) fn on_mouse_move(&mut self, window: &Window) {
        let (x, y) = self.mouse;
        let hit = self.scene.as_ref().and_then(|s| s.hit(x, y, self.scroll));
        let dom = self.scene_page.as_ref().map(|p| &p.dom);
        let kind = match (hit, dom) {
            (Some(n), Some(dom)) => input::cursor_of(dom, n),
            _ => input::CursorKind::Default,
        };
        if kind != self.cursor {
            self.cursor = kind;
            window.set_cursor(match kind {
                input::CursorKind::Default => CursorIcon::Default,
                input::CursorKind::Pointer => CursorIcon::Pointer,
                input::CursorKind::Text => CursorIcon::Text,
            });
        }
        let jid = hit.zip(dom).and_then(|(n, dom)| input::jid_of(dom, n));
        match &mut self.hover {
            Some(t) if t.jid == jid => t.at = (x, y),
            _ if self.hover_sent == jid => self.hover = None,
            _ => self.hover = Some(HoverTarget { jid, at: (x, y), since: Instant::now() }),
        }
    }

    /// Сообщает странице о наведении, когда мышь постояла на месте.
    pub(super) fn send_hover(&mut self) {
        let Some(t) = &self.hover else { return };
        if t.since.elapsed() < HOVER_REST {
            return;
        }
        let (jid, (x, y)) = (t.jid, t.at);
        self.hover = None;
        self.hover_sent = jid;
        // «ушла с элементов» передаём как номер 0
        self.send(Command::Hover { jid: jid.unwrap_or(0), x, y });
    }

    pub(super) fn on_click(&mut self) {
        let (x, y) = self.mouse;
        let hit = self.scene.as_ref().and_then(|s| s.hit(x, y, self.scroll));
        let Some(dom) = self.scene_page.as_ref().map(|p| &p.dom) else {
            return;
        };
        let typing = hit.is_some_and(|n| input::is_field(dom, n));
        let jid = hit.and_then(|n| input::jid_of(dom, n));
        self.typing = typing;
        if let Some(jid) = jid {
            self.send(Command::Click { jid, x, y });
        }
    }

    pub(super) fn on_key(&mut self, ev: &winit::event::KeyEvent, page_height: f32) {
        // после щелчка по полю ввода клавиши идут странице: буквы, Enter, стирание
        if self.typing {
            if let Typing::Send { cmd, leave } = input::typing_key(ev) {
                if leave {
                    self.typing = false;
                }
                self.send(cmd);
            }
            self.redraw();
            return;
        }
        match input::page_key(&ev.logical_key) {
            Some(PageKey::ScrollBy(d)) => self.scroll += d,
            Some(PageKey::Page(k)) => self.scroll += k * page_height,
            Some(PageKey::Top) => self.scroll = 0.0,
            Some(PageKey::Bottom) => self.scroll = 1e9,
            Some(PageKey::Back) => self.go_back(),
            Some(PageKey::Reload) => {
                let u = self.url.clone();
                self.open(&u, false);
            }
            None => {}
        }
        self.redraw();
    }
}
