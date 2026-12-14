//! Мышь и клавиатура: курсор, наведение, щелчок, клавиши.
use super::App;
use crate::input::{self, PageKey, Typing};
use crate::selectmenu::{self, Menu};
use crate::source::Command;
use crate::toolbar::{self, Hit, TOOLBAR_H};
use crate::VIEWPORT;
use layout::layout::Rect;
use std::time::{Duration, Instant};
use winit::event::KeyEvent;
use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};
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

/// Меняет вид курсора, только если он другой.
fn set_cursor(current: &mut input::CursorKind, window: &Window, kind: input::CursorKind) {
    if kind != *current {
        *current = kind;
        window.set_cursor(match kind {
            input::CursorKind::Default => CursorIcon::Default,
            input::CursorKind::Pointer => CursorIcon::Pointer,
            input::CursorKind::Text => CursorIcon::Text,
        });
    }
}

impl App {
    /// Курсор над элементом (рука над ссылкой, палочка над полем) и отложенное наведение.
    pub(super) fn on_mouse_move(&mut self, window: &Window) {
        let (x, y) = self.mouse;
        // над открытым списком подсветка идёт за курсором
        if let Some(m) = self.menu.as_mut() {
            if let Some(i) = m.item_at(x, y) {
                if i != m.hl {
                    m.hl = i;
                    self.dirty = true;
                }
            }
        }
        if y < TOOLBAR_H {
            let over = toolbar::hit(x, y, self.view_width());
            let kind = match over {
                Some(Hit::Field) => input::CursorKind::Text,
                Some(_) => input::CursorKind::Pointer,
                None => input::CursorKind::Default,
            };
            set_cursor(&mut self.cursor, window, kind);
            if over != self.tb_hover {
                self.tb_hover = over;
                self.redraw();
            }
            return;
        }
        if self.tb_hover.is_some() {
            self.tb_hover = None;
            self.redraw();
        }
        // дальше координаты страницы: полоса сверху не входит
        let y = y - TOOLBAR_H;
        let hit = self.scene.as_ref().and_then(|s| s.hit(x, y, self.scroll));
        let dom = self.scene_page.as_ref().map(|p| &p.dom);
        let kind = match (hit, dom) {
            (Some(n), Some(dom)) => input::cursor_of(dom, n),
            _ => input::CursorKind::Default,
        };
        set_cursor(&mut self.cursor, window, kind);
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
        // открытый список: щелчок по пункту выбирает, внутри рамки ничего, мимо — закрывает (щелчок не проходит дальше)
        if let Some(mut m) = self.menu.take() {
            if let Some(i) = m.item_at(x, y) {
                self.pick(&mut m, i);
                if m.multiple {
                    self.menu = Some(m);
                }
            } else if m.contains(x, y) {
                self.menu = Some(m);
            }
            self.redraw();
            return;
        }
        if y < TOOLBAR_H {
            self.on_toolbar_click(x, y);
            self.redraw();
            return;
        }
        // щелчок по странице: правка адреса заканчивается
        self.addr.blur();
        let y = y - TOOLBAR_H;
        let hit = self.scene.as_ref().and_then(|s| s.hit(x, y, self.scroll));
        let Some(dom) = self.scene_page.as_ref().map(|p| &p.dom) else {
            return;
        };
        let typing = hit.is_some_and(|n| input::is_field(dom, n));
        let jid = hit.and_then(|n| input::jid_of(dom, n));
        self.typing = typing;
        // щелчок — действие пользователя: цепочка переходов страницы начинается заново
        self.nav_chain.clear();
        // список выбора открывается щелчком (если он не отключён)
        let select = hit.and_then(|n| selectmenu::select_of(dom, n)).filter(|&s| dom[s].attr("disabled").is_none());
        if let Some(jid) = jid {
            self.send(Command::Click { jid, x, y });
            if typing {
                if let Some(pos) = self.caret_at(hit, x, y) {
                    self.send(Command::Eval(format!("__rbCaret({jid},{pos})")));
                }
            }
        }
        if let (Some(sel), Some(jid)) = (select, jid) {
            self.open_select(sel, jid);
        }
    }

    /// Отправить странице выбор пункта `idx` списка меню `m` и обновить меню (для множественного выбора).
    fn pick(&mut self, m: &mut Menu, idx: usize) {
        self.send(m.pick_cmd(idx));
        if m.multiple {
            m.items[idx].selected = !m.items[idx].selected;
        }
        m.hl = idx;
    }

    /// Открыть список `sel` под его рамкой (над ней, если снизу не помещается).
    fn open_select(&mut self, sel: usize, jid: u32) {
        let Some((r, fixed)) = self.scene.as_ref().and_then(|s| s.hits.iter().rev().find(|h| h.1 == sel).map(|h| (h.2, h.3))) else {
            return;
        };
        let top = TOOLBAR_H + if fixed { r.y } else { r.y - self.scroll };
        let view_h = self.window.as_ref().map_or(VIEWPORT.1 as f32 + TOOLBAR_H, |w| w.inner_size().height as f32 / w.scale_factor() as f32);
        let Some(dom) = self.scene_page.as_ref().map(|p| &p.dom) else {
            return;
        };
        let rect = Rect { x: r.x, y: top + r.h, w: r.w.max(160.0), h: 0.0 };
        let Some(mut m) = Menu::open(dom, sel, jid, rect) else {
            return;
        };
        if m.rect.y + m.rect.h > view_h && top - m.rect.h >= 0.0 {
            m.rect.y = top - m.rect.h;
        }
        self.menu = Some(m);
        self.redraw();
    }

    /// Каретка в поле `node` при щелчке в точке (x, y) окна: позиция в тексте поля (единицы UTF-16).
    fn caret_at(&self, node: Option<usize>, x: f32, y: f32) -> Option<usize> {
        let page = self.scene_page.as_ref()?;
        let d = &page.dom[node?];
        if d.tag != "input" && d.tag != "textarea" {
            return None;
        }
        let value = d.attr("value").unwrap_or("");
        let scene = self.scene.as_ref()?;
        let py = y + self.scroll;
        let (_, _, t) = scene
            .texts
            .iter()
            .rev()
            .find(|(_, _, t)| t.r.x <= x && x < t.r.x + t.r.w && t.r.y <= py && py < t.r.y + t.r.h)?;
        let fs = t.fs;
        Some(input::caret_index(value, x - t.r.x, |s| self.type_faces.metrics.width(s, fs, false)))
    }

    /// Щелчок в полосе: кнопки или поле адреса.
    fn on_toolbar_click(&mut self, x: f32, y: f32) {
        let width = self.view_width();
        match toolbar::hit(x, y, width) {
            Some(Hit::Back) => self.go_back(),
            Some(Hit::Forward) => self.go_forward(),
            Some(Hit::Reload) => self.reload(),
            Some(Hit::Field) => {
                self.typing = false;
                if self.addr.focused {
                    // поле уже открыто: курсор встаёт между знаками, ближайшими к щелчку
                    let faces = &self.type_faces;
                    let rel = x - toolbar::text_origin(width) + self.addr.scroll_x;
                    let at = self.addr.index_at(rel, |s| faces.metrics.width(s, toolbar::FONT, false));
                    self.addr.place(at);
                } else {
                    self.focus_address();
                }
            }
            None => self.addr.blur(),
        }
    }

    /// Cmd+L: фокус в адресную строку, весь адрес выделен.
    fn focus_address(&mut self) {
        self.typing = false;
        let url = self.url.clone();
        self.addr.start_edit(&url);
    }

    /// Клавиши с Cmd, которые работают везде. `true` — клавиша обработана.
    fn global_shortcut(&mut self, ev: &KeyEvent) -> bool {
        if let PhysicalKey::Code(code) = ev.physical_key {
            match code {
                KeyCode::KeyL => {
                    self.focus_address();
                    return true;
                }
                KeyCode::KeyR => {
                    self.reload();
                    return true;
                }
                KeyCode::BracketLeft => {
                    self.go_back();
                    return true;
                }
                KeyCode::BracketRight => {
                    self.go_forward();
                    return true;
                }
                KeyCode::Period => {
                    self.stop();
                    return true;
                }
                _ => {}
            }
        }
        // Cmd+стрелки как в других браузерах (в поле адреса они значат начало/конец строки)
        if !self.addr.focused {
            match &ev.logical_key {
                Key::Named(NamedKey::ArrowLeft) => {
                    self.go_back();
                    return true;
                }
                Key::Named(NamedKey::ArrowRight) => {
                    self.go_forward();
                    return true;
                }
                _ => {}
            }
        }
        false
    }

    /// Клавиша, пока поле адреса в фокусе: ни одна не уходит странице.
    fn on_addr_key(&mut self, ev: &KeyEvent) {
        let shift = self.mods.shift_key();
        if self.mods.super_key() {
            match (&ev.physical_key, &ev.logical_key) {
                (PhysicalKey::Code(KeyCode::KeyA), _) => self.addr.select_all(),
                (PhysicalKey::Code(KeyCode::KeyV), _) => {
                    if let Some(t) = crate::clipboard::read() {
                        self.addr.insert(&t);
                    }
                }
                (PhysicalKey::Code(KeyCode::KeyC), _) => {
                    if let Some(t) = self.addr.selected_text() {
                        crate::clipboard::write(&t);
                    }
                }
                (PhysicalKey::Code(KeyCode::KeyX), _) => {
                    if let Some(t) = self.addr.selected_text() {
                        crate::clipboard::write(&t);
                        self.addr.backspace();
                    }
                }
                (_, Key::Named(NamedKey::ArrowLeft)) => self.addr.home(shift),
                (_, Key::Named(NamedKey::ArrowRight)) => self.addr.end(shift),
                _ => {}
            }
            return;
        }
        match &ev.logical_key {
            Key::Named(NamedKey::Enter) => {
                let target = crate::url::from_input_on(&self.url, &self.addr.text());
                self.addr.blur();
                if !target.is_empty() {
                    self.navigate(&target);
                }
            }
            Key::Named(NamedKey::Escape) => self.addr.blur(),
            Key::Named(NamedKey::Backspace) => self.addr.backspace(),
            Key::Named(NamedKey::Delete) => self.addr.delete(),
            Key::Named(NamedKey::ArrowLeft) => self.addr.left(shift),
            Key::Named(NamedKey::ArrowRight) => self.addr.right(shift),
            Key::Named(NamedKey::Home | NamedKey::ArrowUp) => self.addr.home(shift),
            Key::Named(NamedKey::End | NamedKey::ArrowDown) => self.addr.end(shift),
            _ => {
                if let Some(t) = ev.text.as_ref().filter(|t| !t.chars().any(|c| c.is_control())) {
                    self.addr.insert(t);
                }
            }
        }
    }

    pub(super) fn on_key(&mut self, ev: &KeyEvent, page_height: f32) {
        if self.mods.super_key() && self.global_shortcut(ev) {
            self.redraw();
            return;
        }
        // открытый список: стрелки, Enter и Escape; другие клавиши закрывают список и идут дальше
        if let Some(mut m) = self.menu.take() {
            let keep = match &ev.logical_key {
                Key::Named(NamedKey::ArrowDown) => {
                    m.step(1);
                    true
                }
                Key::Named(NamedKey::ArrowUp) => {
                    m.step(-1);
                    true
                }
                Key::Named(NamedKey::Enter) => {
                    let hl = m.hl;
                    self.pick(&mut m, hl);
                    m.multiple
                }
                Key::Named(NamedKey::Escape) => false,
                _ => return self.on_key_page(ev, page_height),
            };
            if keep {
                self.menu = Some(m);
            }
            self.redraw();
            return;
        }
        self.on_key_page(ev, page_height);
    }

    fn on_key_page(&mut self, ev: &KeyEvent, page_height: f32) {
        // пока поле адреса в фокусе, клавиши не уходят странице
        if self.addr.focused {
            self.on_addr_key(ev);
            self.redraw();
            return;
        }
        // Cmd+V в поле страницы: текст из буфера уходит полю (переводы строк решает страница)
        if self.typing && self.mods.super_key() && matches!(ev.physical_key, PhysicalKey::Code(KeyCode::KeyV)) {
            if let Some(t) = crate::clipboard::read() {
                self.send(Command::Type(t.replace("\r\n", "\n").replace('\r', "\n")));
            }
            self.redraw();
            return;
        }
        // Cmd+A, C, X в поле страницы: выделить всё, скопировать и вырезать выделенное
        if self.typing && self.mods.super_key() {
            match ev.physical_key {
                PhysicalKey::Code(KeyCode::KeyA) => self.send(Command::Key("SelectAll".into())),
                PhysicalKey::Code(code @ (KeyCode::KeyC | KeyCode::KeyX)) => {
                    let text = self.scene_page.as_ref().and_then(|p| input::selected_text(&p.dom));
                    if let Some(t) = text {
                        crate::clipboard::write(&t);
                        if code == KeyCode::KeyX {
                            self.send(Command::Key("Backspace".into()));
                        }
                    }
                }
                _ => {}
            }
            self.redraw();
            return;
        }
        // Cmd+другие буквы странице не нужны
        if self.mods.super_key() {
            return;
        }
        // после щелчка по полю ввода клавиши идут странице: буквы, Enter, стирание
        if self.typing {
            if let Typing::Send { cmd, leave } = input::typing_key(ev, self.mods.shift_key()) {
                if leave {
                    self.typing = false;
                }
                self.send(cmd);
            }
            self.redraw();
            return;
        }
        // пробел на кнопке, флажке или переключателе в фокусе: нажимает его, страницу не листает
        if ev.logical_key == Key::Named(NamedKey::Space) && self.scene_page.as_ref().is_some_and(|p| input::focused_is_button(&p.dom)) {
            self.send(Command::Key("Space".into()));
            self.redraw();
            return;
        }
        // Shift+пробел листает назад
        let key = if self.mods.shift_key() && ev.logical_key == Key::Named(NamedKey::Space) {
            Some(PageKey::Page(-1.0))
        } else {
            input::page_key(&ev.logical_key)
        };
        match key {
            Some(PageKey::ScrollBy(d)) => self.scroll += d,
            Some(PageKey::Page(k)) => self.scroll += k * page_height,
            Some(PageKey::Top) => self.scroll = 0.0,
            Some(PageKey::Bottom) => self.scroll = 1e9,
            Some(PageKey::Back) => self.go_back(),
            Some(PageKey::Reload) => self.reload(),
            None => {}
        }
        self.clamp_scroll(page_height / 0.9);
        self.redraw();
    }
}

impl App {
    /// Колесо над блоком с прокруткой (вложенным, не страницей): true, если блок его взял.
    pub(super) fn wheel_box(&mut self, d: f32) -> bool {
        // прокрутка сдвигает страницу под списком: список закрывается
        self.menu = None;
        let (x, y) = self.mouse;
        let y = y - TOOLBAR_H;
        let Some((node, next)) = self.scene.as_ref().and_then(|s| s.wheel(x, y, self.scroll, d)) else {
            return false;
        };
        self.scrolls.insert(node, next);
        self.dirty = true;
        true
    }
}
