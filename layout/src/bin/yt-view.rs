// Окно: рисует посчитанную раскладку страницы YouTube (коробки, рамки, текст).
use ab_glyph::{point, Font, FontVec, PxScale, ScaleFont};
use layout::layout::{Fonts, Rect, L};
use layout::style::{Pos, Style};
use layout::{css, style, Page};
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

struct Item { r: Rect, bg: [u8; 4], bc: [u8; 4], b: [f32; 4], rad: f32, a: f32, clip: Rect, fixed: bool, ph: bool }
struct Txt { r: Rect, t: String, fs: f32, bold: bool, c: [u8; 4], a: f32, clip: Rect, fixed: bool }
struct Scene { items: Vec<(i32, usize, Item)>, texts: Vec<(i32, usize, Txt)>, h: f32, canvas: u32 }

fn rgb(c: [u8; 4]) -> u32 { (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32 }
fn inter(a: Rect, b: Rect) -> Rect { let x = a.x.max(b.x); let y = a.y.max(b.y); Rect { x, y, w: ((a.x + a.w).min(b.x + b.w) - x).max(0.0), h: ((a.y + a.h).min(b.y + b.h) - y).max(0.0) } }

fn build(p: &Page, fonts: &Fonts, vw: f32, vh: f32, dpr: f32) -> Scene {
    let t0 = Instant::now();
    let env = css::Env { vw, vh, dpr };
    let (sheet, _) = layout::sheet(p, &env);
    let st: Vec<Style> = style::compute_all(&p.dom, &sheet, &env);
    let mut l = L::new(&p.dom, &st, fonts, vw, vh);
    l.run();
    let dom = &p.dom;
    let n = dom.len();
    let big = Rect { x: -1e6, y: -1e6, w: 2e6, h: 2e6 };
    // для каждого узла: прозрачность, обрезка, «закреплён», слой
    let mut alpha = vec![1.0f32; n]; let mut clip = vec![big; n]; let mut fixed = vec![false; n]; let mut layer = vec![0i32; n];
    let mut items = vec![]; let mut h = vh;
    for i in 0..n {
        let par = dom[i].parent;
        let (pa, pc, pf, pl) = if par == i || i == 0 { (1.0, big, false, 0) } else { (alpha[par], clip[par], fixed[par], layer[par]) };
        let s = &st[i];
        alpha[i] = pa * if dom[i].is_el() { s.opacity } else { 1.0 };
        fixed[i] = pf || (dom[i].is_el() && s.position == Pos::Fixed);
        layer[i] = if dom[i].is_el() && s.position != Pos::Static && s.z != 0 { s.z } else if dom[i].is_el() && s.position == Pos::Fixed { pl.max(1) } else { pl };
        clip[i] = pc;
        let Some(r) = l.rects[i] else { continue };
        if !fixed[i] { h = h.max(r.y + r.h); }
        if dom[i].is_el() && s.overflow_hidden { clip[i] = inter(pc, r); }
        if !dom[i].is_el() || !s.visible { continue; }
        let ph = matches!(dom[i].tag.as_str(), "img" | "video" | "canvas" | "iframe") && r.w > 4.0 && r.h > 4.0;
        if s.bg[3] == 0 && s.border.iter().all(|&b| b == 0.0) && !ph { continue; }
        items.push((layer[i], i, Item { r, bg: s.bg, bc: s.border_color, b: s.border, rad: s.radius, a: alpha[i], clip: pc, fixed: fixed[i], ph }));
    }
    let mut texts = vec![];
    for (k, t) in l.texts.iter().enumerate() {
        let s = &st[t.node];
        if !s.visible || s.color[3] == 0 { continue; }
        let p = dom[t.node].parent;
        texts.push((layer[p], k, Txt { r: Rect { x: t.x, y: t.y, w: t.w, h: t.h }, t: t.text.clone(), fs: s.font_size, bold: s.bold, c: s.color, a: alpha[p] * s.color[3] as f32 / 255.0, clip: clip[p], fixed: fixed[p] }));
    }
    items.sort_by_key(|x| (x.0, x.1));
    texts.sort_by_key(|x| (x.0, x.1));
    let root_bg = ["html", "body", "ytd-app"].iter().filter_map(|t| dom.iter().position(|d| d.tag == *t)).map(|i| st[i].bg).find(|c| c[3] > 0).map(rgb).unwrap_or(0xffffff);
    eprintln!("сцена {:.0}×{:.0}: коробок {} текстов {} за {:.0} мс", vw, h, items.len(), texts.len(), t0.elapsed().as_secs_f64() * 1000.0);
    Scene { items, texts, h, canvas: root_bg }
}

type Glyphs = HashMap<(char, bool, u32), (i32, i32, usize, usize, Vec<u8>)>;
struct Canvas<'a> { buf: &'a mut [u32], w: i32, h: i32, sc: f32 }

fn blend(dst: u32, src: u32, a: f32) -> u32 {
    let mix = |sh: u32| { let d = ((dst >> sh) & 255) as f32; let s = ((src >> sh) & 255) as f32; ((d + (s - d) * a).round() as u32) << sh };
    mix(16) | mix(8) | mix(0)
}

impl Canvas<'_> {
    fn rrect(&mut self, r: Rect, rad: f32, c: u32, alpha: f32, clip: Rect) {
        let sc = self.sc;
        let (x0, y0, x1, y1) = (r.x * sc, r.y * sc, (r.x + r.w) * sc, (r.y + r.h) * sc);
        let rad = (rad * sc).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        let (cx0, cy0, cx1, cy1) = (clip.x * sc, clip.y * sc, (clip.x + clip.w) * sc, (clip.y + clip.h) * sc);
        let iy0 = y0.max(cy0).floor().max(0.0) as i32; let iy1 = y1.min(cy1).ceil().min(self.h as f32) as i32;
        let ix0 = x0.max(cx0).floor().max(0.0) as i32; let ix1 = x1.min(cx1).ceil().min(self.w as f32) as i32;
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let mut a = (fx - x0 + 0.5).min(x1 - fx + 0.5).clamp(0.0, 1.0) * (fy - y0 + 0.5).min(y1 - fy + 0.5).clamp(0.0, 1.0);
                if rad > 0.0 {
                    let ccx = if fx < x0 + rad { Some(x0 + rad) } else if fx > x1 - rad { Some(x1 - rad) } else { None };
                    let ccy = if fy < y0 + rad { Some(y0 + rad) } else if fy > y1 - rad { Some(y1 - rad) } else { None };
                    if let (Some(a1), Some(b1)) = (ccx, ccy) { let d = ((fx - a1).powi(2) + (fy - b1).powi(2)).sqrt(); a = a.min((rad - d + 0.5).clamp(0.0, 1.0)); }
                }
                let a = a * alpha;
                if a > 0.0 { let p = &mut self.buf[(y * self.w + x) as usize]; *p = if a >= 1.0 { c } else { blend(*p, c, a) }; }
            }
        }
    }
    fn text(&mut self, t: &Txt, dy: f32, f: &FontVec, cache: &mut Glyphs) -> usize {
        let size = t.fs * self.sc;
        let scale = PxScale::from(size * f.height_unscaled() / f.units_per_em().unwrap());
        let sf = f.as_scaled(scale);
        let base = (t.r.y - dy) * self.sc + (t.r.h * self.sc - (sf.ascent() - sf.descent())) / 2.0 + sf.ascent();
        if base < -50.0 || base > self.h as f32 + 50.0 { return 0; }
        let clip = Rect { x: t.clip.x * self.sc, y: (t.clip.y - dy) * self.sc, w: t.clip.w * self.sc, h: t.clip.h * self.sc };
        let mut pen = t.r.x * self.sc; let mut prev = None; let mut drawn = 0;
        let c = rgb(t.c);
        for ch in t.t.chars() {
            let gid = f.glyph_id(ch);
            if let Some(p) = prev { pen += sf.kern(p, gid); }
            let (ox, oy, w, h, bmp) = cache.entry((ch, t.bold, (size * 64.0) as u32)).or_insert_with(|| match f.outline_glyph(gid.with_scale_and_position(scale, point(0.0, 0.0))) {
                Some(og) => { let bb = og.px_bounds(); let (w, h) = (bb.width() as usize, bb.height() as usize); let mut bmp = vec![0u8; w * h]; og.draw(|x, y, c| { let i = y as usize * w + x as usize; if i < bmp.len() { bmp[i] = (c.min(1.0) * 255.0) as u8; } }); (bb.min.x as i32, bb.min.y as i32, w, h, bmp) }
                None => (0, 0, 0, 0, vec![]),
            });
            let gx = pen.round() as i32 + *ox; let gy = base.round() as i32 + *oy;
            if *w > 0 { drawn += 1; }
            for yy in 0..*h { for xx in 0..*w {
                let a = bmp[yy * *w + xx] as f32 / 255.0 * t.a;
                let (px, py) = (gx + xx as i32, gy + yy as i32);
                if a > 0.0 && px >= 0 && py >= 0 && px < self.w && py < self.h && (px as f32) >= clip.x && (px as f32) < clip.x + clip.w && (py as f32) >= clip.y && (py as f32) < clip.y + clip.h {
                    let p = &mut self.buf[(py * self.w + px) as usize]; *p = blend(*p, c, a);
                }
            } }
            pen += sf.h_advance(gid); prev = Some(gid);
        }
        drawn
    }
    fn paint(&mut self, sc: &Scene, scroll: f32, fr: &FontVec, fb: &FontVec, cache: &mut Glyphs) -> (usize, usize) {
        self.buf.fill(sc.canvas);
        let mut nb = 0; let mut ng = 0;
        let vis_h = self.h as f32 / self.sc;
        let (mut ii, mut ti) = (0, 0);
        // коробки и текст одного слоя: коробки слоя, затем его текст
        while ii < sc.items.len() || ti < sc.texts.len() {
            let li = sc.items.get(ii).map_or(i32::MAX, |x| x.0); let lt = sc.texts.get(ti).map_or(i32::MAX, |x| x.0);
            let layer = li.min(lt);
            while ii < sc.items.len() && sc.items[ii].0 == layer {
                let it = &sc.items[ii].2; ii += 1;
                let dy = if it.fixed { 0.0 } else { scroll };
                if it.r.y - dy > vis_h || it.r.y + it.r.h - dy < 0.0 { continue; }
                let r = Rect { y: it.r.y - dy, ..it.r }; let clip = Rect { y: it.clip.y - dy, ..it.clip };
                nb += 1;
                if it.b.iter().any(|&b| b > 0.0) && it.bc[3] > 0 {
                    self.rrect(r, it.rad, rgb(it.bc), it.a * it.bc[3] as f32 / 255.0, clip);
                    let inner = Rect { x: r.x + it.b[3], y: r.y + it.b[0], w: r.w - it.b[1] - it.b[3], h: r.h - it.b[0] - it.b[2] };
                    let fill = if it.bg[3] > 0 { rgb(it.bg) } else { sc.canvas };
                    self.rrect(inner, (it.rad - it.b[0]).max(0.0), fill, if it.bg[3] > 0 { it.a * it.bg[3] as f32 / 255.0 } else { 1.0 }, clip);
                } else if it.bg[3] > 0 { self.rrect(r, it.rad, rgb(it.bg), it.a * it.bg[3] as f32 / 255.0, clip); }
                else if it.ph { self.rrect(r, it.rad, 0xe5e5e5, it.a, clip); }
            }
            while ti < sc.texts.len() && sc.texts[ti].0 == layer {
                let t = &sc.texts[ti].2; ti += 1;
                ng += self.text(t, if t.fixed { 0.0 } else { scroll }, if t.bold { fb } else { fr }, cache);
            }
        }
        (nb, ng)
    }
}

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
