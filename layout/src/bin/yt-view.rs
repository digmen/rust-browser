// Окно: рисует посчитанную раскладку страницы YouTube (коробки, рамки, текст).
use ab_glyph::FontVec;
use layout::layout::Fonts;
use layout::paint::{build, Canvas, Glyphs, Scene};
use layout::Page;
use softbuffer::Surface;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::time::Instant;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{Window, WindowId};

struct App { page: Page, fonts: Fonts, fr: FontVec, fb: FontVec, cache: Glyphs, scene: Option<Scene>, vw: f32, scroll: f32, win: Option<Rc<Window>>, surf: Option<Surface<Rc<Window>, Rc<Window>>> }

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() { return; }
        let w = Rc::new(el.create_window(Window::default_attributes().with_title("YouTube — своя раскладка").with_inner_size(LogicalSize::new(1633.0, 865.0))).unwrap());
        let ctx = softbuffer::Context::new(w.clone()).unwrap();
        self.surf = Some(Surface::new(&ctx, w.clone()).unwrap());
        self.win = Some(w);
    }
    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, ev: WindowEvent) {
        let w = self.win.clone().unwrap();
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => w.request_redraw(),
            WindowEvent::MouseWheel { delta, .. } => { self.scroll -= match delta { MouseScrollDelta::LineDelta(_, y) => y * 60.0, MouseScrollDelta::PixelDelta(p) => p.y as f32 / w.scale_factor() as f32 }; w.request_redraw(); }
            WindowEvent::RedrawRequested => {
                let size = w.inner_size(); let sc = w.scale_factor() as f32;
                let (pw, ph) = (size.width.max(1), size.height.max(1));
                let (vw, vh) = ((pw as f32 / sc).round(), (ph as f32 / sc).round());
                if self.scene.is_none() || vw != self.vw { self.scene = Some(build(&self.page, &self.fonts, vw, vh, sc)); self.vw = vw; }
                let scene = self.scene.as_ref().unwrap();
                self.scroll = self.scroll.clamp(0.0, (scene.h - vh).max(0.0));
                let surf = self.surf.as_mut().unwrap();
                surf.resize(NonZeroU32::new(pw).unwrap(), NonZeroU32::new(ph).unwrap()).unwrap();
                let mut buf = surf.buffer_mut().unwrap();
                Canvas { buf: &mut buf, w: pw as i32, h: ph as i32, sc }.paint(scene, self.scroll, &self.fr, &self.fb, &mut self.cache);
                buf.present().unwrap();
            }
            _ => {}
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let get = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let t0 = Instant::now();
    let page = layout::load(&get("--report").expect("--report rep.json"), get("--css").as_deref());
    let font = |p: &str| FontVec::try_from_vec(std::fs::read(p).unwrap()).unwrap();
    let fr = font("/System/Library/Fonts/Supplemental/Arial.ttf"); let fb = font("/System/Library/Fonts/Supplemental/Arial Bold.ttf");
    let fonts = Fonts::load();
    if let Some(v) = get("--check") {
        // проверка без окна: рисуем в память и считаем, сколько нарисовано
        let (vw, vh) = v.split_once('x').map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap())).unwrap();
        let scene = build(&page, &fonts, vw, vh, 1.0);
        let mut buf = vec![0u32; (vw * vh) as usize];
        let mut cache = HashMap::new();
        let t1 = Instant::now();
        let (nb, ng) = Canvas { buf: &mut buf, w: vw as i32, h: vh as i32, sc: 1.0 }.paint(&scene, 0.0, &fr, &fb, &mut cache);
        let bg = buf.iter().filter(|&&p| p == scene.canvas).count();
        let mut hist: HashMap<u32, usize> = HashMap::new(); for &p in &buf { *hist.entry(p).or_default() += 1; }
        let mut top: Vec<_> = hist.into_iter().collect(); top.sort_by(|a, b| b.1.cmp(&a.1));
        println!("кадр {}×{}: коробок {} букв {} фон {:06x} занимает {:.0}%, рисование {:.0} мс, всего {:.0} мс", vw, vh, nb, ng, scene.canvas, bg as f32 * 100.0 / buf.len() as f32, t1.elapsed().as_secs_f64() * 1000.0, t0.elapsed().as_secs_f64() * 1000.0);
        println!("частые цвета: {}", top.iter().take(6).map(|(c, n)| format!("{:06x} {:.1}%", c, *n as f32 * 100.0 / buf.len() as f32)).collect::<Vec<_>>().join(", "));
        let words: Vec<&str> = scene.texts.iter().filter(|t| !t.2.fixed && t.2.r.y < vh).map(|t| t.2.t.as_str()).collect();
        println!("текст в первом экране: {}", words.join(" ").chars().take(600).collect::<String>());
        return;
    }
    let el = EventLoop::new().unwrap();
    let mut app = App { page, fonts, fr, fb, cache: HashMap::new(), scene: None, vw: 0.0, scroll: 0.0, win: None, surf: None };
    el.run_app(&mut app).unwrap();
}
