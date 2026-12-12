// Браузер: окно + живая страница. Движок jsvm работает отдельным процессом в режиме --serve:
// присылает кадры (дерево страницы), получает щелчки, прокрутку и ход времени.
use ab_glyph::FontVec;
use layout::layout::{Fonts, Rect};
use layout::paint::{build, load_img, Canvas, Glyphs, Images, Img, Scene, Txt};
use layout::Page;
use softbuffer::Surface;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::num::NonZeroU32;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::rc::Rc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Window, WindowId};

const VW: f64 = 1280.0;
const VH: f64 = 800.0;

enum Ev { Frame { gen: u32, page: Page, title: String, url: String, nav: Vec<String> }, Done(u32), Gone(u32, String), Img(String, Option<Img>), Prog { gen: u32, stage: String, a: usize, b: usize, ms: u64 } }

/// Ход загрузки страницы для полосы вверху окна: этапы, сколько скриптов уже выполнено, сколько байт.
/// Ожидаемый объём берётся из прошлой загрузки того же сайта (файл в кэше), иначе полоса «бегущая».
#[derive(Default)]
struct Load { stage: String, bytes: usize, scripts: usize, net: usize, nets: usize, ms: u64, page_ms: Option<u64>, prelude_ms: Option<u64>, expect: Option<usize>, shown: f32, done: Option<f64>, done_at: Option<Instant> }

fn host_of(url: &str) -> String { url.split_once("://").map(|x| x.1).unwrap_or(url).split('/').next().unwrap_or("").to_string() }
fn profile_path() -> std::path::PathBuf { net::cache_dir().join("../load_profile.txt") }
fn profile_get(host: &str) -> Option<usize> {
    std::fs::read_to_string(profile_path()).ok()?.lines().find_map(|l| { let (h, b) = l.split_once(' ')?; if h == host { b.trim().parse().ok() } else { None } })
}
fn profile_put(host: &str, bytes: usize) {
    let old = std::fs::read_to_string(profile_path()).unwrap_or_default();
    let mut out: Vec<String> = old.lines().filter(|l| l.split_once(' ').map_or(false, |(h, _)| h != host)).map(String::from).collect();
    out.push(format!("{host} {bytes}"));
    let _ = std::fs::write(profile_path(), out.join("\n") + "\n");
}

impl Load {
    fn apply(&mut self, stage: &str, a: usize, b: usize, ms: u64) {
        self.ms = ms;
        match stage {
            "page" => { self.page_ms = Some(ms); }
            "prelude" => { self.prelude_ms = Some(ms); }
            "compile" if self.prelude_ms.is_some() => { self.bytes = self.bytes.max(0); self.stage = format!("перевод скрипта {:.1} МБ", a as f64 / 1e6); self.scripts = b.saturating_sub(1); }
            "run" if self.prelude_ms.is_some() => { self.bytes = a; self.scripts = b; self.stage = "выполнение скриптов".into(); }
            "fetch" => { self.stage = "скачивание скрипта".into(); }
            "net" => { self.net = a; self.nets = b; if self.prelude_ms.is_some() && self.stage.starts_with("скачивание") { self.stage = "выполнение скриптов".into(); } }
            _ => {}
        }
    }
    /// доля 0..1 и признак «известна ли»
    fn frac(&mut self) -> (f32, bool) {
        if self.done.is_some() { self.shown = 1.0; return (1.0, true); }
        let base = if self.prelude_ms.is_some() { 0.12 } else if self.page_ms.is_some() { 0.06 } else { 0.01 };
        let f = match self.expect { Some(e) if e > 0 && self.prelude_ms.is_some() => base + 0.85 * (self.bytes as f32 / e as f32).min(1.0), _ => base };
        self.shown = self.shown.max(f.min(0.97)); (self.shown, self.expect.is_some() && self.prelude_ms.is_some())
    }
}

/// Загрузчики картинок: несколько потоков берут адреса из общей очереди.
fn img_workers(proxy: EventLoopProxy<Ev>) -> std::sync::mpsc::Sender<String> {
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
    for _ in 0..6 { let rx = rx.clone(); let p = proxy.clone(); std::thread::spawn(move || loop { let Ok(u) = rx.lock().unwrap().recv() else { return }; let im = load_img(&u); if p.send_event(Ev::Img(u, im)).is_err() { return; } }); }
    tx
}

fn find_jsvm() -> std::path::PathBuf {
    if let Ok(p) = std::env::var("RB_JSVM") { return p.into(); }
    let exe = std::env::current_exe().unwrap();
    for d in exe.ancestors() {
        for c in ["jsvm", "jspack/target/release/jsvm"] { let p = d.join(c); if p.is_file() { return p; } }
    }
    "jsvm".into()
}

fn resolve(base: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") { return href.into(); }
    let scheme = base.split("://").next().unwrap_or("https");
    if let Some(r) = href.strip_prefix("//") { return format!("{scheme}://{r}"); }
    let after = base.split_once("://").map(|x| x.1).unwrap_or(base);
    let host = after.split('/').next().unwrap_or("");
    if href.starts_with('/') { return format!("{scheme}://{host}{href}"); }
    let path = base.split(['?', '#']).next().unwrap_or(base);
    format!("{}/{}", &path[..path.rfind('/').unwrap_or(path.len())], href)
}

/// Стили страницы: <link rel=stylesheet> скачиваются (один раз) и кладутся файлами для раскладки.
fn css_list(dom: &[layout::html::Node], url: &str, have: &mut HashMap<String, String>) -> Vec<(String, String)> {
    let dir = net::cache_dir().join("css"); let _ = std::fs::create_dir_all(&dir);
    let mut out = vec![];
    for nd in dom {
        if nd.tag != "link" || !nd.attr("rel").map_or(false, |r| r.contains("stylesheet")) { continue; }
        let Some(h) = nd.attr("href") else { continue };
        let u = resolve(url, h);
        if !have.contains_key(&u) {
            let f = dir.join(format!("{:016x}.css", { use std::hash::{Hash, Hasher}; let mut s = std::collections::hash_map::DefaultHasher::new(); u.hash(&mut s); s.finish() }));
            if !f.is_file() { if let Some(r) = net::get(&u) { if r.status < 400 { let _ = std::fs::write(&f, &r.body); } } }
            have.insert(u.clone(), f.to_string_lossy().into_owned());
        }
        out.push((h.to_string(), have[&u].clone()));
    }
    out
}

struct Engine { child: Child, stdin: ChildStdin, busy: bool }

fn start(url: &str, gen: u32, proxy: impl Fn(Ev) + Send + 'static) -> Engine {
    let log = std::fs::File::create(net::cache_dir().join("../engine.log")).ok();
    let mut cmd = Command::new(find_jsvm());
    cmd.args(["--open", url, "--viewport", &format!("{}x{}", VW, VH), "--serve"]).stdin(Stdio::piped()).stdout(Stdio::piped());
    match log { Some(f) => { cmd.stderr(f); } None => { cmd.stderr(Stdio::null()); } }
    let mut child = cmd.spawn().expect("движок jsvm не найден: соберите jspack");
    let stdin = child.stdin.take().unwrap();
    let out = child.stdout.take().unwrap();
    std::thread::spawn(move || {
        let mut r = BufReader::new(out); let mut css: HashMap<String, String> = HashMap::new();
        let mut line = String::new();
        loop {
            line.clear();
            if r.read_line(&mut line).unwrap_or(0) == 0 { proxy(Ev::Gone(gen, "движок остановился".into())); return; }
            let l = line.trim_end();
            if l == "DONE" { proxy(Ev::Done(gen)); continue; }
            if let Some(r) = l.strip_prefix("PROG ") {
                let p: Vec<&str> = r.split(' ').collect();
                if p.len() == 4 { proxy(Ev::Prog { gen, stage: p[0].into(), a: p[1].parse().unwrap_or(0), b: p[2].parse().unwrap_or(0), ms: p[3].parse().unwrap_or(0) }); }
                continue;
            }
            let Some(n) = l.strip_prefix("FRAME ").and_then(|x| x.parse::<usize>().ok()) else { continue };
            let mut buf = vec![0u8; n + 1];
            if r.read_exact(&mut buf).is_err() { continue; }
            let Ok(j) = serde_json::from_slice::<serde_json::Value>(&buf[..n]) else { continue };
            let url = j["url"].as_str().unwrap_or("").to_string();
            let dom = layout::html::parse(j["html"].as_str().unwrap_or(""));
            let list = css_list(&dom, &url, &mut css);
            let nav = j["nav"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
            proxy(Ev::Frame { gen, page: Page { dom, list, url: url.clone() }, title: j["title"].as_str().unwrap_or("").to_string(), url, nav });
        }
    });
    Engine { child, stdin, busy: true }
}

struct App {
    proxy: EventLoopProxy<Ev>, eng: Option<Engine>, gen: u32, url: String, history: Vec<String>, status: String,
    page: Option<Page>, scene: Option<Scene>, dirty: bool, fonts: Fonts, fr: FontVec, fb: FontVec, cache: Glyphs,
    vw: f32, scroll: f32, sent_scroll: f32, mouse: (f32, f32), queue: Vec<String>, last_tick: Instant, t_open: Instant, typing: bool,
    imgs: Images, asked: std::collections::HashSet<String>, img_tx: Option<std::sync::mpsc::Sender<String>>,
    win: Option<Rc<Window>>, surf: Option<Surface<Rc<Window>, Rc<Window>>>, load: Load,
}

impl App {
    fn open(&mut self, url: &str, push: bool) {
        if let Some(mut e) = self.eng.take() { let _ = e.child.kill(); let _ = e.child.wait(); }
        if push && !self.url.is_empty() { self.history.push(self.url.clone()); }
        self.gen += 1; self.url = url.to_string(); self.scroll = 0.0; self.sent_scroll = 0.0; self.queue.clear();
        self.page = None; self.scene = None; self.t_open = Instant::now(); self.typing = false;
        self.status = format!("Загрузка {url} …");
        self.load = Load { expect: profile_get(&host_of(url)), ..Default::default() };
        let p = self.proxy.clone(); self.eng = Some(start(url, self.gen, move |e| { let _ = p.send_event(e); }));
        if let Some(w) = &self.win { w.set_title(&format!("{url} — rust-browser")); w.request_redraw(); }
    }
    fn send(&mut self, cmd: String) {
        let Some(e) = self.eng.as_mut() else { return };
        if e.busy { if !cmd.starts_with("tick") { self.queue.retain(|q| !(q.starts_with("scroll") && cmd.starts_with("scroll"))); self.queue.push(cmd); } return; }
        if writeln!(e.stdin, "{cmd}").is_ok() { e.busy = true; }
    }
    fn pump(&mut self) {
        if self.eng.as_ref().map_or(true, |e| e.busy) { return; }
        if !self.queue.is_empty() { let c = self.queue.remove(0); self.send(c); return; }
        if (self.scroll - self.sent_scroll).abs() >= 1.0 { self.sent_scroll = self.scroll; self.send(format!("scroll {}", self.scroll.round())); return; }
        if self.last_tick.elapsed() >= Duration::from_millis(500) { self.last_tick = Instant::now(); self.send("tick 500".into()); }
    }
}

impl ApplicationHandler<Ev> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() { return; }
        let w = Rc::new(el.create_window(Window::default_attributes().with_title("rust-browser").with_inner_size(LogicalSize::new(VW, VH))).unwrap());
        let ctx = softbuffer::Context::new(w.clone()).unwrap();
        self.surf = Some(Surface::new(&ctx, w.clone()).unwrap());
        self.win = Some(w);
        let u = self.url.clone(); self.url.clear(); self.open(&u, false);
    }
    fn user_event(&mut self, _: &ActiveEventLoop, ev: Ev) {
        match ev {
            Ev::Frame { gen, page, title, url, nav } if gen == self.gen => {
                if let Some(n) = nav.into_iter().next() { if n != "reload" { self.open(&n, true); return; } }
                if self.page.is_none() { let sec = self.t_open.elapsed().as_secs_f64(); eprintln!("страница готова за {:.1} с", sec); self.load.done = Some(sec); self.load.done_at = Some(Instant::now()); if self.load.bytes > 0 { profile_put(&host_of(&self.url), self.load.bytes); } if let Some(e) = self.eng.as_mut() { e.busy = false; } }
                if std::env::var("FRAME_DBG").is_ok() { eprintln!("кадр {:.1} с: {} узлов", self.t_open.elapsed().as_secs_f64(), page.dom.len()); }
                self.page = Some(page); self.dirty = true; self.status.clear();
                if url != self.url { self.history.push(std::mem::replace(&mut self.url, url)); }
                if let Some(w) = &self.win { w.set_title(&if title.is_empty() { self.url.clone() } else { format!("{title} — rust-browser") }); w.request_redraw(); }
            }
            Ev::Prog { gen, stage, a, b, ms } if gen == self.gen => { if self.page.is_none() { self.load.apply(&stage, a, b, ms); if let Some(w) = &self.win { w.request_redraw(); } } }
            Ev::Img(u, im) => { if let Some(im) = im { self.imgs.insert(u, im); if let Some(w) = &self.win { w.request_redraw(); } } }
            Ev::Done(gen) if gen == self.gen => { if let Some(e) = self.eng.as_mut() { e.busy = false; } self.pump(); }
            Ev::Gone(gen, why) if gen == self.gen => { self.eng = None; if self.page.is_none() { self.status = format!("{why}: страница не открылась (подробности в журнале движка)"); } if let Some(w) = &self.win { w.request_redraw(); } }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.pump();
        el.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(100)));
        if self.page.is_none() || self.load.done_at.map_or(false, |t| t.elapsed() < Duration::from_millis(3500)) { if let Some(w) = &self.win { w.request_redraw(); } }
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        let w = self.win.clone().unwrap();
        let sc = w.scale_factor() as f32;
        match ev {
            WindowEvent::CloseRequested => { if let Some(mut e) = self.eng.take() { let _ = writeln!(e.stdin, "quit"); let _ = e.child.kill(); } el.exit() }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => w.request_redraw(),
            WindowEvent::CursorMoved { position, .. } => { self.mouse = (position.x as f32 / sc, position.y as f32 / sc); }
            WindowEvent::MouseWheel { delta, .. } => { self.scroll -= match delta { MouseScrollDelta::LineDelta(_, y) => y * 60.0, MouseScrollDelta::PixelDelta(p) => p.y as f32 / sc }; w.request_redraw(); }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                let (x, y) = self.mouse;
                let hit = self.scene.as_ref().and_then(|s| s.hit(x, y, self.scroll));
                let jid = hit.and_then(|n| { let dom = &self.page.as_ref()?.dom; let mut i = n; loop { if let Some(j) = dom[i].attr("data-jid") { return Some(j.to_string()); } if dom[i].parent == i { return None; } i = dom[i].parent; } });
                self.typing = hit.map_or(false, |n| self.page.as_ref().map_or(false, |p| is_field(&p.dom, n)));
                if let Some(j) = jid { self.send(format!("click {j} {} {}", x.round(), y.round())); }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Back, .. } => { if let Some(u) = self.history.pop() { self.open(&u, false); } }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let page_h = (w.inner_size().height as f32 / sc) * 0.9;
                // после щелчка по полю ввода клавиши идут странице: буквы, Enter, стирание
                if self.typing {
                    match &event.logical_key {
                        Key::Named(NamedKey::Escape) => { self.typing = false; self.send("key Escape".into()); }
                        Key::Named(k @ (NamedKey::Enter | NamedKey::Backspace | NamedKey::Tab | NamedKey::ArrowLeft | NamedKey::ArrowRight | NamedKey::ArrowUp | NamedKey::ArrowDown)) => { let k = format!("{k:?}"); if k == "Enter" { self.typing = false; } self.send(format!("key {k}")); }
                        _ => if let Some(t) = event.text.as_ref().filter(|t| !t.chars().any(|c| c.is_control())) { self.send(format!("type {t}")); },
                    }
                    w.request_redraw(); return;
                }
                match event.logical_key {
                    Key::Named(NamedKey::ArrowDown) => self.scroll += 40.0,
                    Key::Named(NamedKey::ArrowUp) => self.scroll -= 40.0,
                    Key::Named(NamedKey::PageDown) | Key::Named(NamedKey::Space) => self.scroll += page_h,
                    Key::Named(NamedKey::PageUp) => self.scroll -= page_h,
                    Key::Named(NamedKey::Home) => self.scroll = 0.0,
                    Key::Named(NamedKey::End) => self.scroll = 1e9,
                    Key::Named(NamedKey::Backspace) => { if let Some(u) = self.history.pop() { self.open(&u, false); } }
                    Key::Named(NamedKey::F5) => { let u = self.url.clone(); self.open(&u, false); }
                    _ => {}
                }
                w.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                let size = w.inner_size();
                let (pw, ph) = (size.width.max(1), size.height.max(1));
                let (vw, vh) = ((pw as f32 / sc).round(), (ph as f32 / sc).round());
                if let Some(p) = &self.page { if self.dirty || vw != self.vw {
                    let s = build(p, &self.fonts, vw, vh, sc); self.vw = vw; self.dirty = false;
                    // картинки: сначала те, что ближе к верху страницы
                    let mut want: Vec<(f32, String)> = s.items.iter().filter_map(|x| x.2.src.as_ref().map(|u| (x.2.r.y, u.clone()))).filter(|(_, u)| !self.asked.contains(u)).collect();
                    want.sort_by(|a, b| a.0.total_cmp(&b.0));
                    if self.img_tx.is_none() { self.img_tx = Some(img_workers(self.proxy.clone())); }
                    for (_, u) in want { if self.asked.insert(u.clone()) { let _ = self.img_tx.as_ref().unwrap().send(u); } }
                    self.scene = Some(s);
                } }
                let surf = self.surf.as_mut().unwrap();
                surf.resize(NonZeroU32::new(pw).unwrap(), NonZeroU32::new(ph).unwrap()).unwrap();
                let mut buf = surf.buffer_mut().unwrap();
                let mut cv = Canvas { buf: &mut buf, w: pw as i32, h: ph as i32, sc };
                if let Some(scene) = &self.scene {
                    self.scroll = self.scroll.clamp(0.0, (scene.h - vh).max(0.0));
                    cv.paint_with(scene, self.scroll, &self.fr, &self.fb, &mut self.cache, &self.imgs);
                } else { cv.buf.fill(0xffffff); }
                if !self.status.is_empty() {
                    let dots = ".".repeat((self.t_open.elapsed().as_millis() / 400 % 4) as usize);
                    let t = Txt { r: Rect { x: 24.0, y: 20.0, w: vw, h: 24.0 }, t: format!("{}{}", self.status, if self.page.is_none() && self.eng.is_some() { dots } else { String::new() }), fs: 16.0, bold: false, c: [96, 96, 96, 255], a: 1.0, clip: Rect { x: 0.0, y: 0.0, w: 1e6, h: 1e6 }, fixed: true };
                    cv.text(&t, 0.0, &self.fr, &mut self.cache);
                }
                // полоса загрузки: идёт, пока страницы нет, и ещё 3,5 с после готовности
                let show_bar = self.page.is_none() && self.eng.is_some() || self.load.done_at.map_or(false, |t| t.elapsed() < Duration::from_millis(3500));
                if show_bar { draw_bar(&mut cv, &mut self.load, self.t_open.elapsed(), sc, vw, &self.fr, &mut self.cache); }
                buf.present().unwrap();
            }
            _ => {}
        }
    }
}

/// Полоса загрузки поверх страницы: заливка, подпись «сколько прошло, что идёт», время по этапам.
fn draw_bar(cv: &mut Canvas, ld: &mut Load, open: Duration, sc: f32, vw: f32, fr: &FontVec, cache: &mut Glyphs) {

                    let secs = ld.done.unwrap_or_else(|| open.as_secs_f64());
                    let (fr_, known) = ld.frac();
                    let (bw, bh) = (cv.w as usize, ((6.0 * sc) as usize).max(3));
                    let fill = if ld.done.is_some() { 0x188038 } else { 0x1a73e8 };
                    for y in 0..bh { for x in 0..bw {
                        let on = if known || ld.done.is_some() { (x as f32) < fr_ * bw as f32 } else {
                            // длина неизвестна: бегущий отрезок
                            let t = (open.as_millis() % 1400) as f32 / 1400.0; let c = (t * 1.4 - 0.2) * bw as f32; let w = bw as f32 * 0.2; (x as f32) > c - w && (x as f32) < c + w || (x as f32) < fr_ * bw as f32
                        };
                        cv.buf[y * bw + x] = if on { fill } else { 0xe8eaed };
                    } }
                    let l = &*ld;
                    let st = |a: Option<u64>, b: u64| a.map(|x| format!("{:.1}", (b.saturating_sub(x)) as f64 / 1000.0));
                    let head = if l.done.is_some() { format!("Готово за {:.1} с · скриптов {}, {:.1} МБ", secs, l.scripts, l.bytes as f64 / 1e6) } else {
                        let pct = if known { format!("{:.0}% · ", fr_ * 100.0) } else { String::new() };
                        let what = if l.page_ms.is_none() { "скачивание страницы".to_string() } else if l.prelude_ms.is_none() { "объекты браузера".to_string() } else if l.stage.is_empty() { "запуск скриптов".to_string() } else { l.stage.clone() };
                        format!("{pct}{secs:.1} с · {what} · скриптов {}, {:.1} МБ{}", l.scripts, l.bytes as f64 / 1e6, if l.net > 0 { format!(" · в сети {}", l.net) } else { String::new() })
                    };
                    let steps = {
                        let p = l.page_ms.map(|x| x as f64 / 1000.0); let pr = l.prelude_ms.zip(l.page_ms).map(|(a, b)| (a - b) as f64 / 1000.0);
                        let sc_ = l.prelude_ms.map(|a| (l.ms.max(a) - a) as f64 / 1000.0);
                        let _ = st;
                        format!("страница {} · браузер {} · скрипты {}", p.map_or("…".into(), |x| format!("{x:.1} с")), pr.map_or("…".into(), |x| format!("{x:.1} с")), sc_.map_or("…".into(), |x| format!("{x:.1} с")))
                    };
                    let clip = Rect { x: 0.0, y: 0.0, w: 1e6, h: 1e6 };
                    for (i, t) in [head, steps].into_iter().enumerate() {
                        let tx = Txt { r: Rect { x: 24.0, y: 56.0 + 24.0 * i as f32, w: vw, h: 22.0 }, t, fs: 14.0, bold: i == 0, c: [60, 64, 67, 255], a: 1.0, clip: clip.clone(), fixed: true };
                        cv.text(&tx, 0.0, fr, cache);
                    }
                }

/// узел — поле ввода (или обёртка, внутри которой поле): тогда клавиатура идёт странице
fn is_field(dom: &[layout::html::Node], n: usize) -> bool {
    let f = |i: usize| matches!(dom[i].tag.as_str(), "input" | "textarea") && !matches!(dom[i].attr("type").unwrap_or("text"), "checkbox" | "radio" | "submit" | "button" | "image" | "file" | "range") || dom[i].attr("contenteditable").map_or(false, |v| v != "false");
    let mut i = n; for _ in 0..4 { if f(i) { return true; } if dom[i].parent == i { break; } i = dom[i].parent; }
    // обёртка: поле среди ближайших потомков
    let mut st = vec![(n, 0)]; while let Some((i, d)) = st.pop() { if f(i) { return true; } if d < 4 { for (k, x) in dom.iter().enumerate().skip(i + 1).take(400) { if x.parent == i { st.push((k, d + 1)); } } } }
    false
}

fn screen_text(s: &Scene, scroll: f32, vh: f32) -> String {
    s.texts.iter().filter(|t| { let y = if t.2.fixed { t.2.r.y } else { t.2.r.y - scroll }; y >= 0.0 && y < vh }).map(|t| t.2.t.as_str()).collect::<Vec<_>>().join(" ").chars().take(500).collect()
}

/// Проверка без окна: --test <адрес> [--click x,y]... [--scroll y]
fn test(url: &str, acts: Vec<String>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let t0 = Instant::now();
    let mut e = start(url, 1, move |ev| { let _ = tx.send(ev); });
    let (fa, fb) = fonts(); println!("шрифт: {fa}");
    let fonts = Fonts::from_files(&fa, &fb);
    let (vw, vh) = (VW as f32, VH as f32);
    let mut page: Option<Page>;
    let wait = |e: &mut Engine, page: &mut Option<Page>| loop {
        match rx.recv_timeout(Duration::from_secs(120)) {
            Ok(Ev::Frame { page: p, title, url, nav, .. }) => { println!("кадр {:.1} с: «{}» {} узлов {} переходы {:?}", t0.elapsed().as_secs_f64(), title, url, p.dom.len(), nav); *page = Some(p); }
            Ok(Ev::Done(_)) => { e.busy = false; return true; }
            Ok(Ev::Gone(_, w)) => { println!("{w}"); return false; }
            Ok(Ev::Img(..)) => {}
            Ok(Ev::Prog { stage, a, b, ms, .. }) => { if std::env::var("PROG_DBG").is_ok() { println!("  ход {ms} мс: {stage} {a} {b}"); } }
            Err(_) => { println!("нет ответа"); return false; }
        }
    };
    // первый кадр приходит без DONE
    let mut ld = Load::default(); let mut last_bar = 0u64; let bar_font = FontVec::try_from_vec(std::fs::read(&fa).unwrap()).unwrap(); let mut bar_cache: Glyphs = HashMap::new();
    loop { match rx.recv_timeout(Duration::from_secs(180)) { Ok(Ev::Frame { page: p, title, url, .. }) => { println!("страница за {:.1} с: «{}» {} узлов {}", t0.elapsed().as_secs_f64(), title, p.dom.len(), url); page = Some(p); break; } Ok(Ev::Gone(_, w)) => { println!("{w}"); return; } Ok(Ev::Prog { stage, a, b, ms, .. }) => {
            if std::env::var("PROG_DBG").is_ok() { println!("  ход {ms} мс: {stage} {a} {b}"); }
            // проверка рисования полосы без окна: раз в секунду считаем закрашенное и «чернила» подписи
            ld.apply(&stage, a, b, ms);
            if std::env::var("BAR_DBG").is_ok() && ms / 1000 > last_bar { last_bar = ms / 1000;
                let (w, h) = (1280usize, 200usize); let mut px = vec![0xffffffu32; w * h];
                draw_bar(&mut Canvas { buf: &mut px, w: w as i32, h: h as i32, sc: 1.0 }, &mut ld, Duration::from_millis(ms), 1.0, 1280.0, &bar_font, &mut bar_cache);
                let filled = px[2 * w..3 * w].iter().filter(|&&c| c == 0x1a73e8).count();
                let ink: usize = px[40 * w..120 * w].iter().filter(|&&c| c != 0xffffff).count();
                println!("  полоса на {ms} мс: закрашено {:.0}% · пикселей подписи {ink} · подпись: {} | {}", filled as f64 * 100.0 / w as f64, ld.stage, ld.scripts);
            } }
        Ok(_) => {} Err(_) => { println!("нет ответа"); return; } } }
    let mut scroll = 0.0f32;
    let show = |page: &Page, scroll: f32| { let t = Instant::now(); let s = build(page, &fonts, vw, vh, 1.0); println!("  раскладка {:.0} мс, высота {:.0}, коробок {}, на экране: {}", t.elapsed().as_secs_f64() * 1000.0, s.h, s.items.len(), screen_text(&s, scroll, vh));
        if std::env::var("BOX_DBG").is_ok() { for x in &s.items { println!("    слой {} прозр {:.2} коробка <{}> {:.0},{:.0} {:.0}×{:.0} фон {:?} рамка {:?} цвет {:?} скругл {:?}", x.0, x.2.a, page.dom[x.1].tag, x.2.r.x, x.2.r.y, x.2.r.w, x.2.r.h, x.2.bg, x.2.b, x.2.bc, x.2.rad); } }
        let srcs: Vec<&String> = s.items.iter().filter_map(|x| x.2.src.as_ref()).collect();
        let imgs = page.dom.iter().filter(|d| d.tag == "img").count();
        if std::env::var("IMG_DBG").is_ok() { let mut m: HashMap<String, (usize, usize, usize, String)> = HashMap::new(); for (i, d) in page.dom.iter().enumerate().filter(|(_, d)| d.tag == "img") { let e = m.entry(d.attr("class").unwrap_or("-").to_string()).or_default(); e.0 += 1; if d.attr("src").map_or(false, |x| !x.is_empty()) { e.1 += 1; if e.3.is_empty() { e.3 = d.attr("src").unwrap().chars().take(60).collect(); } } if s.hits.iter().any(|h| h.1 == i) { e.2 += 1; } } for (k, v) in m { println!("    img class={k:?} всего {} с адресом {} с местом {} {}", v.0, v.1, v.2, v.3); }  for (i, _d) in page.dom.iter().enumerate().filter(|(_, d)| d.tag == "img" && d.attr("src").map_or(false, |x| x.contains("i.ytimg.com/vi"))).take(1) { let mut k = i; for _ in 0..4 { println!("    превью-предок <{} {:?}> {:?}", page.dom[k].tag, page.dom[k].attr("class").map(|c| c.chars().take(50).collect::<String>()), s.hits.iter().find(|h| h.1 == k).map(|h| (h.2.x, h.2.y, h.2.w, h.2.h))); k = page.dom[k].parent; } } }
        // на видимом экране: скачать картинки, нарисовать с ними и без, посчитать изменившиеся точки
        let vis: Vec<&String> = s.items.iter().filter(|x| x.2.r.y - scroll < vh && x.2.r.y + x.2.r.h - scroll > 0.0).filter_map(|x| x.2.src.as_ref()).collect();
        let mut im: Images = HashMap::new(); for u in &vis { if let Some(i) = load_img(u) { im.insert(u.to_string(), i); } }
        let font = |p: &str| FontVec::try_from_vec(std::fs::read(p).unwrap()).unwrap();
        let (fr, fb) = (font(&fa), font(&fb)); let mut gc = HashMap::new();
        let (mut b1, mut b2) = (vec![0u32; (VW * VH) as usize], vec![0u32; (VW * VH) as usize]);
        let (pnb, png) = Canvas { buf: &mut b1, w: VW as i32, h: VH as i32, sc: 1.0 }.paint_with(&s, scroll, &fr, &fb, &mut gc, &HashMap::new()); if std::env::var("PIX_DBG").is_ok() { println!("  нарисовано коробок {pnb}, букв {png}, фон холста {:06x}", s.canvas); }
        Canvas { buf: &mut b2, w: VW as i32, h: VH as i32, sc: 1.0 }.paint_with(&s, scroll, &fr, &fb, &mut gc, &im);
        let diff = b1.iter().zip(&b2).filter(|(a, b)| a != b).count();
        if std::env::var("PIX_DBG").is_ok() { let mut u: HashMap<u32, usize> = HashMap::new(); for &c in &b1 { *u.entry(c).or_default() += 1; } let mut u: Vec<_> = u.into_iter().collect(); u.sort_by_key(|x| std::cmp::Reverse(x.1)); println!("  цвета: {:?}, размер {}", &u[..u.len().min(6)], b1.len()); let w = VW as usize; println!("  не белых точек по полосам по 50 px: {}", (0..(VH as usize / 50)).map(|r| b1[r * 50 * w..(r + 1) * 50 * w].iter().filter(|&&c| c & 0xffffff != 0xffffff).count().to_string()).collect::<Vec<_>>().join(" ")); }
        let svgs: Vec<&layout::paint::Item> = s.items.iter().map(|x| &x.2).filter(|x| x.svg.is_some() && x.r.y - scroll < vh && x.r.y + x.r.h - scroll > 0.0).collect();
        let ink: usize = svgs.iter().map(|x| x.svg.as_ref().unwrap().al.iter().filter(|&&a| a > 127).count()).sum();
        println!("  значков svg на экране {}, закрашено точек {}: {}", svgs.len(), ink, svgs.iter().take(12).map(|x| format!("{:.0},{:.0} {:.0}×{:.0}", x.r.x, x.r.y, x.r.w, x.r.h)).collect::<Vec<_>>().join("; "));
        if let Ok(q) = std::env::var("TEXT_DBG") { let env = layout::css::Env { vw: VW as f32, vh: vh, dpr: 1.0 }; let (sh, _) = layout::sheet(page, &env); let stl = layout::style::compute_all(&page.dom, &sh, &env); for t in s.texts.iter().map(|x| &x.2).filter(|t| t.t.contains(q.as_str())) { println!("    текст {:?} {:.0},{:.0} {:.0}×{:.0} шрифт {} обрезка {:.0},{:.0} {:.0}×{:.0}", t.t, t.r.x, t.r.y, t.r.w, t.r.h, t.fs, t.clip.x, t.clip.y, t.clip.w, t.clip.h); for h in s.hits.iter().filter(|h| h.2.x <= t.r.x + 1.0 && h.2.x + h.2.w >= t.r.x + 1.0 && h.2.y <= t.r.y + 1.0 && h.2.y + h.2.h >= t.r.y + 1.0) { let d = &page.dom[h.1]; let x = &stl[h.1]; println!("      узел (родитель {}) <{} id={:?} class={:?}> {:.0},{:.0} {:.0}×{:.0} {:?} col={} w={:?} maxw={:?} grow={} basis={:?} al={} as={}", page.dom[d.parent].tag, d.tag, d.attr("id"), d.attr("class").map(|c| c.chars().take(60).collect::<String>()), h.2.x, h.2.y, h.2.w, h.2.h, x.display, x.column, x.width, x.max_w, x.grow, x.basis, x.align_items, x.align_self); } } }
        if std::env::var("SVG_ASCII").is_ok() { for it in svgs.iter().take(3) { let im = it.svg.as_ref().unwrap(); for y in 0..im.h { println!("    {}", (0..im.w).map(|x| { let a = im.al[(y * im.w + x) as usize]; if a > 170 { '#' } else if a > 60 { '+' } else { '.' } }).collect::<String>()); } println!(); } }
        println!("  картинок в дереве {imgs}, с местом и адресом {}, на экране {}, раскодировано {}, нарисованных точек картинок {:.0}% экрана", srcs.len(), vis.len(), im.len(), diff as f64 * 100.0 / b1.len() as f64); s };
    let mut scene = show(page.as_ref().unwrap(), scroll);
    for a in acts {
        let a = if let Some(t) = a.strip_prefix("text:") {
            match scene.texts.iter().find(|x| x.2.t.contains(t)) { Some(x) => format!("click:{},{}", x.2.r.x + x.2.r.w.min(40.0) / 2.0, x.2.r.y - if x.2.fixed { 0.0 } else { scroll } + x.2.r.h / 2.0), None => { println!("текст «{t}» не найден"); continue } }
        } else { a };
        if let Some(xy) = a.strip_prefix("click:") {
            let (x, y) = xy.split_once(',').map(|(a, b)| (a.parse::<f32>().unwrap(), b.parse::<f32>().unwrap())).unwrap();
            let p = page.as_ref().unwrap();
            let Some(n) = scene.hit(x, y, scroll) else { println!("щелчок {x},{y}: пусто"); continue };
            let mut i = n; let jid = loop { if let Some(j) = p.dom[i].attr("data-jid") { break j.to_string(); } i = p.dom[i].parent; };
            println!("щелчок {x},{y}: <{} id={:?} class={:?}>", p.dom[n].tag, p.dom[n].attr("id"), p.dom[n].attr("class").map(|c| c.chars().take(60).collect::<String>()));
            writeln!(e.stdin, "click {jid} {x} {y}").unwrap();
        } else if let Some(y) = a.strip_prefix("scroll:") { scroll = y.parse().unwrap(); writeln!(e.stdin, "scroll {scroll}").unwrap(); }
        else if let Some(ms) = a.strip_prefix("wait:") { writeln!(e.stdin, "tick {ms}").unwrap(); }
        else if let Some(t) = a.strip_prefix("type:") { writeln!(e.stdin, "type {t}").unwrap(); }
        else if let Some(k) = a.strip_prefix("key:") { writeln!(e.stdin, "key {k}").unwrap(); }
        else if let Some(js) = a.strip_prefix("eval:") { writeln!(e.stdin, "eval {}", js.replace('\n', " ")).unwrap(); }
        if !wait(&mut e, &mut page) { break; }
        scene = show(page.as_ref().unwrap(), scroll);
    }
    let _ = e.child.kill();
}

/// Шрифт страницы: Roboto (как у YouTube) с Google Fonts, один раз в кэш; нет сети — Arial.
fn fonts() -> (String, String) {
    let dir = std::env::var("HOME").map(|h| std::path::PathBuf::from(h).join("Library/Caches/rust-browser/fonts")).unwrap();
    let (r, b) = (dir.join("Roboto-400.ttf"), dir.join("Roboto-500.ttf"));
    let ok = |p: &std::path::Path| std::fs::metadata(p).map(|m| m.len() > 10000).unwrap_or(false);
    if !(ok(&r) && ok(&b)) {
        let _ = std::fs::create_dir_all(&dir);
        if let Some(css) = net::get_ua("https://fonts.googleapis.com/css2?family=Roboto:wght@400;500", "Mozilla/5.0") {
            let css = String::from_utf8_lossy(&css.body).to_string();
            for blk in css.split("@font-face").skip(1) {
                let w = blk.split("font-weight:").nth(1).and_then(|x| x.trim().split(';').next()).unwrap_or("").trim().to_string();
                let Some(u) = blk.split("url(").nth(1).and_then(|x| x.split(')').next()) else { continue };
                let dst = if w == "400" { &r } else if w == "500" { &b } else { continue };
                if let Some(f) = net::get(u.trim_matches(|c| c == '\'' || c == '"')) { if f.status == 200 { let _ = std::fs::write(dst, &f.body); } }
            }
        }
    }
    if ok(&r) && ok(&b) && FontVec::try_from_vec(std::fs::read(&r).unwrap()).is_ok() { (r.display().to_string(), b.display().to_string()) }
    else { ("/System/Library/Fonts/Supplemental/Arial.ttf".into(), "/System/Library/Fonts/Supplemental/Arial Bold.ttf".into()) }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("--test") { test(&args[2], args[3..].to_vec()); return; }
    let url = args.get(1).cloned().unwrap_or_else(|| "https://www.youtube.com/".into());
    let font = |p: &str| FontVec::try_from_vec(std::fs::read(p).unwrap()).unwrap();
    let (pa, pb) = fonts();
    let (fr, fb) = (font(&pa), font(&pb));
    let el = EventLoop::<Ev>::with_user_event().build().unwrap();
    let mut app = App {
        proxy: el.create_proxy(), eng: None, gen: 0, url, history: vec![], status: String::new(), page: None, scene: None, dirty: false,
        fonts: Fonts::from_files(&pa, &pb), fr, fb, cache: HashMap::new(), vw: 0.0, scroll: 0.0, sent_scroll: 0.0, mouse: (0.0, 0.0), queue: vec![], typing: false, imgs: HashMap::new(), asked: Default::default(), img_tx: None,
        last_tick: Instant::now(), t_open: Instant::now(), win: None, surf: None, load: Load::default(),
    };
    el.run_app(&mut app).unwrap();
}
