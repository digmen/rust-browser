//! Окно браузера: события winit и состояние страницы.
//! Ввод мыши и клавиш — в `pointer`, построение сцены и рисование — в `render`.
mod pointer;
mod render;

use pointer::HoverTarget;
use render::debug_frames;
use std::collections::HashMap;

use crate::addressbar::AddressBar;
use crate::fonts::Typefaces;
use crate::images::ImageLoader;
use crate::input;
use crate::loadbar::Load;
use crate::scenebuild::{Built, SceneBuilder};
use crate::selectmenu::Menu;
use crate::source::{self, Command, Event, PageSource};
use crate::toolbar::{self, TOOLBAR_H};
use crate::url;
use crate::VIEWPORT;
use layout::paint::{Images, Img, Scene};
use layout::Page;
use softbuffer::Surface;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

/// События, которые приходят в цикл окна из других потоков.
pub enum Ev {
    /// событие источника страницы; число — поколение (номер открытия), чтобы отбросить устаревшее
    Source(u32, Event),
    Img(String, Option<Img>),
    /// сцена построена в фоновом потоке
    Scene(Built),
    /// сцену задания (номер) не удалось построить даже со второй попытки
    SceneFailed(u64),
    /// отложенный переход страницы (мета-обновление с задержкой); число — поколение открытия
    Nav(u32, String),
}

/// Шаг колеса мыши (строка) в пикселях.
const WHEEL_LINE: f32 = 60.0;

/// Запись истории: адрес и прокрутка, с которой с него ушли.
#[derive(Clone)]
struct Visit {
    url: String,
    scroll: f32,
}

/// Сколько страница может грузиться, прежде чем окно сочтёт движок зависшим.
const LOAD_LIMIT: Duration = Duration::from_secs(180);

pub struct App {
    proxy: EventLoopProxy<Ev>,
    source: Option<Box<dyn PageSource>>,
    /// номер текущего открытия страницы
    gen: u32,
    url: String,
    /// куда можно вернуться кнопкой «назад» (последний — самый недавний)
    history: Vec<Visit>,
    /// куда можно вернуться кнопкой «вперёд»; новый переход по адресу очищает её
    forward: Vec<Visit>,
    /// переходы, которые страница сделала сама подряд (скрипт), с последнего действия пользователя
    nav_chain: Vec<String>,
    /// прокрутка, которую нужно восстановить, когда придёт первый кадр открытой страницы
    restore: Option<f32>,
    /// адресная строка (правка текста)
    addr: AddressBar,
    /// нажатые Shift, Cmd и т. д.
    mods: ModifiersState,
    /// кнопка или поле полосы под мышью
    tb_hover: Option<toolbar::Hit>,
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
    /// номер задания, чья сцена сейчас показана: более старые (например, повтор после картинок) не заменяют её
    shown_seq: u64,
    /// страница изменилась: сцену надо построить заново
    dirty: bool,
    /// прокрутка блоков с overflow (узел → смещение) на текущей странице
    scrolls: HashMap<usize, f32>,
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
    /// якорь (#раздел), к которому прокрутить, когда построится сцена новой кадра
    anchor: Option<String>,
    cursor: input::CursorKind,
    opened_at: Instant,
    /// после щелчка по полю ввода клавиши идут странице
    typing: bool,
    /// открытый выпадающий список (`<select>`)
    menu: Option<Menu>,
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
            forward: vec![],
            nav_chain: vec![],
            restore: None,
            addr: AddressBar::new(),
            mods: ModifiersState::default(),
            tb_hover: None,
            status: String::new(),
            page: None,
            scene: None,
            scene_page: None,
            builder: None,
            seq: 0,
            accept_from: 0,
            shown_seq: 0,
            dirty: false,
            scrolls: HashMap::new(),
            type_faces,
            scene_width: 0.0,
            scene_scale: 0.0,
            scroll: 0.0,
            mouse: (0.0, 0.0),
            hover: None,
            hover_sent: None,
            anchor: None,
            cursor: input::CursorKind::Default,
            opened_at: Instant::now(),
            typing: false,
            menu: None,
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
        self.open_with(url, push_history, None);
    }

    /// Открыть адрес; `post` — отправка формы (тело POST), иначе обычный GET.
    fn open_with(&mut self, url: &str, push_history: bool, post: Option<&source::Post>) {
        self.source = None;
        self.restore = None;
        self.menu = None;
        if push_history && !self.url.is_empty() {
            self.history.push(Visit { url: self.url.clone(), scroll: self.scroll });
            self.forward.clear();
        }
        self.gen += 1;
        eprintln!("открываю {url}");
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
        }, post) {
            Ok(s) => self.source = Some(s),
            Err(e) => self.show_error(source::error_frame(url, &e)),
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

    /// Переход по новому адресу (из адресной строки): текущая страница уходит в историю.
    /// Тот же адрес, что открыт сейчас, — это «обновить».
    fn navigate(&mut self, url: &str) {
        self.nav_chain.clear();
        // тот же документ, меняется только #фрагмент: страницу не перезагружаем, прокручиваем к якорю
        let same_doc = url.split('#').next() == self.url.split('#').next();
        if same_doc && url != self.url && self.page.is_some() && !self.url.is_empty() {
            self.history.push(Visit { url: self.url.clone(), scroll: self.scroll });
            self.forward.clear();
            self.url = url.to_string();
            self.anchor = url.split_once('#').map(|x| x.1.to_string()).filter(|f| !f.is_empty());
            if self.anchor.is_none() {
                self.scroll = 0.0;
            }
            self.dirty = true;
            self.redraw();
            return;
        }
        self.open(url, url != self.url);
    }

    /// Переход, который запросила сама страница (скрипт): не дальше `NAV_CHAIN_LIMIT` шагов подряд
    /// и не по кругу. Иначе показываем страницу ошибки, адрес и история не меняются.
    /// `raw` с префиксом `=` — замена текущей записи истории (location.replace, мета-обновление).
    /// Отправка формы приходит как «POST» + адрес + тип тела + тело (см. source::parse_nav).
    fn auto_nav(&mut self, raw: &str) {
        let (replace, rest) = url::nav_request(raw);
        let (next, post) = source::parse_nav(rest);
        if let Some(why) = url::chain_problem(&self.nav_chain, &self.url, &next) {
            // движок прежней страницы больше не нужен; его события из старого открытия игнорируем
            self.source = None;
            self.gen += 1;
            self.show_error(source::error_frame(&next, &why));
            return;
        }
        self.nav_chain.push(next.clone());
        eprintln!("переход запросила сама страница: {next}");
        self.open_with(&next, !replace, post.as_ref());
    }

    /// «Остановить» (Cmd+.): страница, которая ещё грузится, больше не ждётся. Движок закрывается.
    fn stop(&mut self) {
        if self.page.is_none() && self.source.is_some() {
            self.source = None;
            self.gen += 1;
            self.show_error(source::error_frame(&self.url, "загрузка остановлена"));
        }
    }

    /// «Назад»: возвращаемся на прежний адрес и на ту же прокрутку, с которой ушли.
    fn go_back(&mut self) {
        self.nav_chain.clear();
        if let Some(v) = self.history.pop() {
            if !self.url.is_empty() {
                self.forward.push(Visit { url: self.url.clone(), scroll: self.scroll });
            }
            self.open(&v.url, false);
            self.restore = Some(v.scroll);
        }
    }

    fn go_forward(&mut self) {
        self.nav_chain.clear();
        if let Some(v) = self.forward.pop() {
            if !self.url.is_empty() {
                self.history.push(Visit { url: self.url.clone(), scroll: self.scroll });
            }
            self.open(&v.url, false);
            self.restore = Some(v.scroll);
        }
    }

    fn reload(&mut self) {
        self.nav_chain.clear();
        let (u, y) = (self.url.clone(), self.scroll);
        self.open(&u, false);
        // обновление не сбрасывает прокрутку
        self.restore = Some(y);
    }

    /// Ширина окна в css-пикселях.
    fn view_width(&self) -> f32 {
        self.window
            .as_ref()
            .map(|w| w.inner_size().width as f32 / w.scale_factor() as f32)
            .unwrap_or(VIEWPORT.0 as f32)
    }

    fn on_source_event(&mut self, ev: Event) {
        match ev {
            Event::Frame(f) => self.on_frame(f),
            Event::Prog(p) => {
                if self.page.is_none() {
                    self.load.apply(&p);
                    self.redraw();
                }
            }
            Event::Done => {
                self.set_idle();
                self.pump();
            }
            Event::Gone => self.on_source_gone(),
        }
    }

    fn set_idle(&mut self) {
        if let Some(s) = self.source.as_mut() {
            s.set_idle();
        }
    }

    /// Пришёл новый кадр страницы (или просьба перейти по адресу).
    fn on_frame(&mut self, f: source::Frame) {
        let first = self.page.is_none();
        // страница просит перейти (скрипт): адрес, который окно не открывает, просто игнорируем
        let asked = f.nav.iter().find(|n| *n != "reload").cloned();
        if let Some(n) = asked {
            if url::openable(&source::parse_nav(url::nav_request(&n).1).0) {
                self.auto_nav(&n);
                return;
            }
        }
        // мета-обновление первого кадра: сразу (задержка 0) или через заданное время
        if first {
            if let Some((secs, to)) = url::meta_refresh(&f.page.dom, &f.url) {
                let raw = format!("={to}");
                if url::openable(&to) {
                    if secs <= 0.0 {
                        self.auto_nav(&raw);
                        return;
                    }
                    let (proxy, gen) = (self.proxy.clone(), self.gen);
                    let wait = Duration::from_secs_f64(secs.min(86_400.0));
                    std::thread::spawn(move || {
                        std::thread::sleep(wait);
                        let _ = proxy.send_event(Ev::Nav(gen, raw));
                    });
                }
            }
        }
        if self.page.is_none() {
            let sec = self.opened_at.elapsed().as_secs_f64();
            eprintln!("страница готова за {sec:.1} с: {}", self.url);
            self.load.finish(sec, &self.url);
            self.set_idle();
        }
        if debug_frames() {
            eprintln!("кадр {:.1} с: {} узлов", self.opened_at.elapsed().as_secs_f64(), f.page.dom.len());
        }
        // переход на якорь этой же страницы (#раздел): страница та же, прокрутим к элементу
        // якорь ставим только при переходе (первый кадр или смена адреса), а не на каждом кадре той же страницы
        let same_page = self.url.split('#').next().unwrap_or("").to_string();
        if first || f.url != self.url {
            if let Some((base, frag)) = f.url.split_once('#') {
                if base == same_page && !frag.is_empty() {
                    self.anchor = Some(frag.to_string());
                }
            }
        }
        if first {
            if let Some(y) = self.restore.take() {
                self.scroll = y;
            }
        }
        self.page = Some(Arc::new(f.page));
        self.dirty = true;
        self.status.clear();
        if !f.url.is_empty() && f.url != self.url {
            if first {
                // первый кадр открытия: адрес изменился из-за переадресации, в историю его не кладём
                self.url = f.url;
            } else {
                let from = std::mem::replace(&mut self.url, f.url);
                self.history.push(Visit { url: from, scroll: self.scroll });
                self.forward.clear();
            }
        }
        if let Some(w) = &self.window {
            w.set_title(&if f.title.is_empty() { self.url.clone() } else { format!("{} — rust-browser", f.title) });
        }
        self.redraw();
    }

    /// Движок страницы закрылся: если страницы не было, показываем страницу ошибки с причиной по-русски.
    fn on_source_gone(&mut self) {
        let code = self.source.as_mut().and_then(|s| s.exit_code());
        self.source = None;
        if self.page.is_none() {
            let reason = crate::engine::failure_reason(code);
            self.show_error(source::error_frame(&self.url, &reason));
        } else {
            self.status = "Связь с движком страницы потеряна: страница больше не обновляется. F5 — открыть заново".into();
            self.redraw();
        }
    }

    /// Показывает страницу ошибки вместо страницы. Адрес и история не меняются: кнопки «назад» и «вперёд» работают.
    fn show_error(&mut self, f: source::Frame) {
        self.page = Some(Arc::new(f.page));
        self.dirty = true;
        self.status.clear();
        if let Some(w) = &self.window {
            w.set_title(&format!("{} — rust-browser", f.title));
        }
        self.redraw();
    }

    /// Страница грузится дольше `LOAD_LIMIT` (движок висит): останавливаем его и показываем ошибку.
    fn check_load_limit(&mut self) {
        if self.page.is_none() && self.source.is_some() && self.opened_at.elapsed() > LOAD_LIMIT {
            self.source = None;
            let reason = format!("страница не ответила за {} с", LOAD_LIMIT.as_secs());
            self.show_error(source::error_frame(&self.url, &reason));
        }
    }

    fn pump(&mut self) {
        let scroll = self.scroll;
        if let Some(s) = self.source.as_mut() {
            s.pump(scroll);
        }
    }
}

impl ApplicationHandler<Ev> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("rust-browser")
            .with_inner_size(LogicalSize::new(VIEWPORT.0, VIEWPORT.1 + TOOLBAR_H as f64));
        let w = match el.create_window(attrs) {
            Ok(w) => Rc::new(w),
            Err(e) => return fatal(el, &format!("не удалось открыть окно: {e}")),
        };
        let surface = softbuffer::Context::new(w.clone()).and_then(|ctx| Surface::new(&ctx, w.clone()));
        match surface {
            Ok(s) => self.surface = Some(s),
            Err(e) => return fatal(el, &format!("не удалось подготовить рисование в окне: {e}")),
        }
        self.window = Some(w);
        let u = std::mem::take(&mut self.url);
        self.open(&u, false);
    }

    fn user_event(&mut self, _: &ActiveEventLoop, ev: Ev) {
        match ev {
            Ev::Source(gen, e) if gen == self.gen => self.on_source_event(e),
            // отложенное обновление — по таймеру, а не цепочкой переходов: счётчик цепочки сбрасываем
            Ev::Nav(gen, raw) if gen == self.gen => {
                self.nav_chain.clear();
                self.auto_nav(&raw);
            }
            Ev::Scene(b) => self.on_scene_built(b),
            Ev::SceneFailed(seq) => self.on_scene_failed(seq),
            Ev::Img(u, Some(im)) => {
                self.images.insert(u, im);
                self.redraw();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.check_load_limit();
        self.send_hover();
        self.pump();
        // ход времени странице нужен к сроку (шаг кадра), иначе окно просыпается раз в 100 мс
        let poll = self.source.as_ref().and_then(|s| s.next_wake()).map_or(Duration::from_millis(100), |d| d.min(Duration::from_millis(100)));
        el.set_control_flow(ControlFlow::WaitUntil(Instant::now() + poll));
        if self.scene.is_none() || self.load.recently_done() {
            self.redraw();
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        let Some(w) = self.window.clone() else { return };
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
                let d = match delta {
                    MouseScrollDelta::LineDelta(_, y) => -y * WHEEL_LINE,
                    MouseScrollDelta::PixelDelta(p) => -(p.y as f32 / sc),
                };
                // колесо сначала берёт блок с прокруткой под мышью, странице — только если блок не может сдвинуться
                if !self.wheel_box(d) {
                    self.scroll += d;
                    let vh = (w.inner_size().height as f32 / sc - TOOLBAR_H).max(1.0);
                    self.clamp_scroll(vh);
                }
                w.request_redraw();
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => self.on_click(),
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Back, .. } => self.go_back(),
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Forward, .. } => {
                self.go_forward()
            }
            WindowEvent::ModifiersChanged(m) => self.mods = m.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let page_height = ((w.inner_size().height as f32 / sc) - TOOLBAR_H).max(1.0) * 0.9;
                self.on_key(&event, page_height);
            }
            WindowEvent::RedrawRequested => self.paint(&w),
            _ => {}
        }
    }
}

/// Неисправимая ошибка при запуске окна: сообщение по-русски и выход.
fn fatal(el: &ActiveEventLoop, msg: &str) {
    eprintln!("ОШИБКА: {msg}");
    el.exit();
}
