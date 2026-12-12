//! Окно браузера: события winit, состояние страницы, рисование кадра.
use crate::fonts::Typefaces;
use crate::images::ImageLoader;
use crate::input::{self, PageKey, Typing};
use crate::loadbar::{draw_bar, Load};
use crate::scenebuild::{Built, Job, SceneBuilder};
use crate::source::{self, Command, Event, PageSource};
use crate::VIEWPORT;
use layout::layout::Rect;
use layout::paint::{Canvas, Images, Img, Scene, Txt};
use layout::Page;
use softbuffer::Surface;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::window::{CursorIcon, Window, WindowId};

/// События, которые приходят в цикл окна из других потоков.
pub enum Ev {
    /// событие источника страницы; число — поколение (номер открытия), чтобы отбросить устаревшее
    Source(u32, Event),
    Img(String, Option<Img>),
    /// сцена построена в фоновом потоке
    Scene(Built),
}

/// Шаг колеса мыши (строка) в пикселях.
const WHEEL_LINE: f32 = 60.0;

/// Сколько мышь должна постоять на элементе, прежде чем странице сообщат о наведении
/// (иначе каждое движение мыши заставляло бы пересобирать страницу).
const HOVER_REST: Duration = Duration::from_millis(120);

/// Наведение, которое ещё не отправлено странице.
struct HoverTarget {
    jid: Option<u32>,
    at: (f32, f32),
    since: Instant,
}

pub struct App {
    proxy: EventLoopProxy<Ev>,
    source: Option<Box<dyn PageSource>>,
    /// номер текущего открытия страницы
    gen: u32,
    url: String,
    history: Vec<String>,
    /// сообщение поверх страницы («Загрузка…», ошибка)
    status: String,
    /// последний кадр страницы
    page: Option<Arc<Page>>,
    scene: Option<Scene>,
    /// кадр, из которого построена `scene` (номера узлов сцены относятся к нему)
    scene_page: Option<Arc<Page>>,
    builder: Option<SceneBuilder>,
    /// номер последнего задания на построение; сцены старше `accept_from` отбрасываются
    seq: u64,
    accept_from: u64,
    /// страница изменилась: сцену надо построить заново
    dirty: bool,
    type_faces: Typefaces,
    /// ширина (css-пикселей), для которой построена сцена
    scene_width: f32,
    scene_scale: f32,
    scroll: f32,
    mouse: (f32, f32),
    /// элемент под мышью, о котором страница ещё не знает
    hover: Option<HoverTarget>,
    /// последний элемент, о наведении на который сообщили странице
    hover_sent: Option<u32>,
    cursor: input::CursorKind,
    opened_at: Instant,
    /// после щелчка по полю ввода клавиши идут странице
    typing: bool,
    images: Images,
    loader: Option<ImageLoader>,
    window: Option<Rc<Window>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    load: Load,
}

impl App {
    pub fn new(proxy: EventLoopProxy<Ev>, url: String, type_faces: Typefaces) -> App {
        App {
            proxy,
            source: None,
            gen: 0,
            url,
            history: vec![],
            status: String::new(),
            page: None,
            scene: None,
            scene_page: None,
            builder: None,
            seq: 0,
            accept_from: 0,
            dirty: false,
            type_faces,
            scene_width: 0.0,
            scene_scale: 0.0,
            scroll: 0.0,
            mouse: (0.0, 0.0),
            hover: None,
            hover_sent: None,
            cursor: input::CursorKind::Default,
            opened_at: Instant::now(),
            typing: false,
            images: Images::new(),
            loader: None,
            window: None,
            surface: None,
            load: Load::default(),
        }
    }

    fn redraw(&self) {
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    /// Открывает страницу: прежний источник закрывается, новый начинает загрузку.
    fn open(&mut self, url: &str, push_history: bool) {
        self.source = None;
        if push_history && !self.url.is_empty() {
            self.history.push(self.url.clone());
        }
        self.gen += 1;
        self.url = url.to_string();
        self.scroll = 0.0;
        self.page = None;
        self.scene = None;
        self.scene_page = None;
        self.accept_from = self.seq + 1;
        self.scene_width = 0.0;
        self.opened_at = Instant::now();
        self.typing = false;
        self.hover = None;
        self.hover_sent = None;
        self.status = format!("Загрузка {url} …");
        self.load = Load::for_url(url);
        let (proxy, gen) = (self.proxy.clone(), self.gen);
        match source::open(url, VIEWPORT, move |e| {
            let _ = proxy.send_event(Ev::Source(gen, e));
        }) {
            Ok(s) => self.source = Some(s),
            Err(e) => self.status = e,
        }
        if let Some(w) = &self.window {
            w.set_title(&format!("{url} — rust-browser"));
        }
        self.redraw();
    }

    fn send(&mut self, cmd: Command) {
        if let Some(s) = self.source.as_mut() {
            s.submit(cmd);
        }
    }

    fn go_back(&mut self) {
        if let Some(u) = self.history.pop() {
            self.open(&u, false);
        }
    }

    fn on_source_event(&mut self, ev: Event) {
        match ev {
            Event::Frame(f) => {
                if let Some(n) = f.nav.into_iter().next() {
                    if n != "reload" {
                        self.open(&n, true);
                        return;
                    }
                }
                if self.page.is_none() {
                    let sec = self.opened_at.elapsed().as_secs_f64();
                    eprintln!("страница готова за {sec:.1} с");
                    self.load.finish(sec, &self.url);
                    if let Some(s) = self.source.as_mut() {
                        s.set_idle();
                    }
                }
                if std::env::var("FRAME_DBG").is_ok() {
                    eprintln!(
                        "кадр {:.1} с: {} узлов",
                        self.opened_at.elapsed().as_secs_f64(),
                        f.page.dom.len()
                    );
                }
                self.page = Some(Arc::new(f.page));
                self.dirty = true;
                self.status.clear();
                if f.url != self.url {
                    self.history.push(std::mem::replace(&mut self.url, f.url));
                }
                if let Some(w) = &self.window {
                    w.set_title(&if f.title.is_empty() {
                        self.url.clone()
                    } else {
                        format!("{} — rust-browser", f.title)
                    });
                }
                self.redraw();
            }
            Event::Prog(p) => {
                if self.page.is_none() {
                    self.load.apply(&p);
                    self.redraw();
                }
            }
            Event::Done => {
                if let Some(s) = self.source.as_mut() {
                    s.set_idle();
                }
                self.pump();
            }
            Event::Gone => {
                let code = self.source.as_mut().and_then(|s| s.exit_code());
                self.source = None;
                if self.page.is_none() {
                    self.status = crate::engine::failure_text(&self.url, code);
                } else {
                    self.status = "Связь с движком страницы потеряна: страница больше не обновляется. F5 — открыть заново".into();
                }
                self.redraw();
            }
        }
    }

    fn pump(&mut self) {
        let scroll = self.scroll;
        if let Some(s) = self.source.as_mut() {
            s.pump(scroll);
        }
    }

    /// Курсор над элементом (рука над ссылкой, палочка над полем) и отложенное наведение.
    fn on_mouse_move(&mut self, window: &Window) {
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
            _ => {
                self.hover = Some(HoverTarget {
                    jid,
                    at: (x, y),
                    since: Instant::now(),
                })
            }
        }
    }

    /// Сообщает странице о наведении, когда мышь постояла на месте.
    fn send_hover(&mut self) {
        let Some(t) = &self.hover else { return };
        if t.since.elapsed() < HOVER_REST {
            return;
        }
        let (jid, (x, y)) = (t.jid, t.at);
        self.hover = None;
        self.hover_sent = jid;
        // «ушла с элементов» передаём как номер 0
        self.send(Command::Hover {
            jid: jid.unwrap_or(0),
            x,
            y,
        });
    }

    fn on_click(&mut self) {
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

    fn on_key(&mut self, ev: &winit::event::KeyEvent, page_height: f32) {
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

    /// Просит фоновый поток построить сцену, если страница изменилась или сменился размер окна.
    fn ensure_scene(&mut self, vw: f32, vh: f32, sc: f32) {
        let Some(page) = &self.page else { return };
        if !(self.dirty || vw != self.scene_width || sc != self.scene_scale) {
            return;
        }
        self.scene_width = vw;
        self.scene_scale = sc;
        self.dirty = false;
        self.seq += 1;
        let proxy = self.proxy.clone();
        let paths = (
            self.type_faces.regular_path.clone(),
            self.type_faces.bold_path.clone(),
        );
        let builder = self.builder.get_or_insert_with(|| {
            SceneBuilder::new(paths, move |b| {
                let _ = proxy.send_event(Ev::Scene(b));
            })
        });
        builder.request(Job {
            seq: self.seq,
            page: page.clone(),
            vw,
            vh,
            sc,
        });
    }

    /// Готовая сцена из фонового потока: показываем её и просим картинки.
    fn on_scene_built(&mut self, b: Built) {
        if b.seq < self.accept_from {
            return;
        }
        if std::env::var("FRAME_DBG").is_ok() {
            eprintln!("сцена построена за {:.0} мс (окно не ждало)", b.ms);
        }
        let loader = self.loader.get_or_insert_with(|| {
            let proxy = self.proxy.clone();
            ImageLoader::new(move |u, im| {
                let _ = proxy.send_event(Ev::Img(u, im));
            })
        });
        loader.request_scene(&b.scene);
        self.scene = Some(b.scene);
        self.scene_page = Some(b.page);
        self.redraw();
    }

    fn paint(&mut self, window: &Window) {
        let sc = window.scale_factor() as f32;
        let size = window.inner_size();
        let (pw, ph) = (size.width.max(1), size.height.max(1));
        let (vw, vh) = ((pw as f32 / sc).round(), (ph as f32 / sc).round());
        self.ensure_scene(vw, vh, sc);
        let surface = self.surface.as_mut().unwrap();
        surface
            .resize(NonZeroU32::new(pw).unwrap(), NonZeroU32::new(ph).unwrap())
            .unwrap();
        let mut buf = surface.buffer_mut().unwrap();
        let mut cv = Canvas {
            buf: &mut buf,
            w: pw as i32,
            h: ph as i32,
            sc,
        };
        let tf = &mut self.type_faces;
        if let Some(scene) = &self.scene {
            self.scroll = self.scroll.clamp(0.0, (scene.h - vh).max(0.0));
            cv.paint_with(
                scene,
                self.scroll,
                &tf.regular,
                &tf.bold,
                &mut tf.glyphs,
                &self.images,
            );
        } else {
            cv.buf.fill(0xffffff);
        }
        if !self.status.is_empty() {
            let dots = if self.page.is_none() && self.source.is_some() {
                ".".repeat((self.opened_at.elapsed().as_millis() / 400 % 4) as usize)
            } else {
                String::new()
            };
            let error = self.source.is_none();
            let shown = format!("{}{}", self.status, dots);
            // длинное сообщение переносится по словам (примерно 9 px на знак)
            let per_line = (((vw - 48.0) / 9.0) as usize).max(20);
            for (n, line) in wrap(&shown, per_line).into_iter().enumerate() {
                let t = Txt {
                    r: Rect {
                        x: 24.0,
                        y: 20.0 + n as f32 * 24.0,
                        w: vw,
                        h: 24.0,
                    },
                    t: line,
                    fs: 16.0,
                    bold: error && n == 0,
                    c: if error {
                        [170, 40, 40, 255]
                    } else {
                        [96, 96, 96, 255]
                    },
                    a: 1.0,
                    clip: Rect {
                        x: 0.0,
                        y: 0.0,
                        w: 1e6,
                        h: 1e6,
                    },
                    fixed: true,
                };
                cv.text(&t, 0.0, &tf.regular, &mut tf.glyphs);
            }
        }
        // полоса загрузки: идёт, пока страницы нет, и ещё 3,5 с после готовности
        if self.scene.is_none() && self.source.is_some() || self.load.recently_done() {
            draw_bar(
                &mut cv,
                &mut self.load,
                self.opened_at.elapsed(),
                sc,
                vw,
                &tf.regular,
                &mut tf.glyphs,
            );
        }
        buf.present().unwrap();
    }
}

impl ApplicationHandler<Ev> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("rust-browser")
            .with_inner_size(LogicalSize::new(VIEWPORT.0, VIEWPORT.1));
        let w = Rc::new(el.create_window(attrs).unwrap());
        let ctx = softbuffer::Context::new(w.clone()).unwrap();
        self.surface = Some(Surface::new(&ctx, w.clone()).unwrap());
        self.window = Some(w);
        let u = std::mem::take(&mut self.url);
        self.open(&u, false);
    }

    fn user_event(&mut self, _: &ActiveEventLoop, ev: Ev) {
        match ev {
            Ev::Source(gen, e) if gen == self.gen => self.on_source_event(e),
            Ev::Scene(b) => self.on_scene_built(b),
            Ev::Img(u, Some(im)) => {
                self.images.insert(u, im);
                self.redraw();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.send_hover();
        self.pump();
        el.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(100),
        ));
        if self.scene.is_none() || self.load.recently_done() {
            self.redraw();
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        let w = self.window.clone().unwrap();
        let sc = w.scale_factor() as f32;
        match ev {
            WindowEvent::CloseRequested => {
                self.source = None;
                el.exit();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => w.request_redraw(),
            WindowEvent::CursorMoved { position, .. } => {
                self.mouse = (position.x as f32 / sc, position.y as f32 / sc);
                self.on_mouse_move(&w);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.scroll -= match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * WHEEL_LINE,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / sc,
                };
                w.request_redraw();
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => self.on_click(),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Back,
                ..
            } => self.go_back(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let page_height = (w.inner_size().height as f32 / sc) * 0.9;
                self.on_key(&event, page_height);
            }
            WindowEvent::RedrawRequested => self.paint(&w),
            _ => {}
        }
    }
}

/// Разбивает текст на строки не длиннее `width` знаков по границам слов.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + word.chars().count() <= width => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn wraps_on_words() {
        assert_eq!(wrap("aaa bbb ccc", 7), vec!["aaa bbb", "ccc"]);
        assert_eq!(wrap("", 7), Vec::<String>::new());
        assert_eq!(wrap("длинноеслово x", 3), vec!["длинноеслово", "x"]);
    }
}
