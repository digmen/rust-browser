// Мини-движок: раскладка (block + flex), текст, отрисовка в пиксели, клики.
// Никакого V8, никакого парсера: дерево и стили вшиты при сборке (build.rs).
mod model;
mod site {
    use crate::model::*;
    include!(concat!(env!("OUT_DIR"), "/site.rs"));
}

use ab_glyph::{point, Font, FontVec, PxScale};

use site::{CANVAS_BG, NODES};
use std::{collections::HashMap, num::NonZeroU32, rc::Rc, time::Instant};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    window::{CursorIcon, Window, WindowId},
};

// ---------- шрифты ----------

// Шрифт читается лениво: разбирается только тот знак, который реально рисуем
struct Fonts { reg: FontVec, bold: FontVec }

struct LineM { ascent: f32, descent: f32 }

impl Fonts {
    fn load() -> Fonts {
        let load = |p: &str| FontVec::try_from_vec(std::fs::read(p).unwrap()).unwrap();
        Fonts {
            reg: load("/System/Library/Fonts/Supplemental/Arial.ttf"),
            bold: load("/System/Library/Fonts/Supplemental/Arial Bold.ttf"),
        }
    }
    fn f(&self, bold: bool) -> &FontVec { if bold { &self.bold } else { &self.reg } }
    // fs — размер в CSS-смысле (em), переводим в единицы шрифта
    fn k(&self, bold: bool, fs: f32) -> f32 { fs / self.f(bold).units_per_em().unwrap() }
    fn line(&self, bold: bool, fs: f32) -> LineM {
        let (f, k) = (self.f(bold), self.k(bold, fs));
        LineM { ascent: f.ascent_unscaled() * k, descent: f.descent_unscaled() * k }
    }
    fn width(&self, t: &str, fs: f32, bold: bool) -> f32 {
        let (f, k) = (self.f(bold), self.k(bold, fs));
        let mut w = 0.0;
        let mut prev = None;
        for c in t.chars() {
            let g = f.glyph_id(c);
            if let Some(p) = prev { w += f.kern_unscaled(p, g); }
            w += f.h_advance_unscaled(g);
            prev = Some(g);
        }
        w * k
    }
}

// ---------- состояние страницы (вместо JS) ----------

struct St { texts: HashMap<usize, String>, hidden: Vec<bool> }

impl St {
    fn new() -> St {
        St { texts: HashMap::new(), hidden: NODES.iter().map(|n| n.s.display == 2).collect() }
    }
    fn text(&self, i: usize) -> &str { self.texts.get(&i).map(|s| s.as_str()).unwrap_or(NODES[i].text) }
    fn by_id(id: &str) -> Option<usize> { NODES.iter().position(|n| n.id == id) }
    // Действия «скомпилированы» заранее: тот же смысл, что у app.js в Chrome
    fn act(&mut self, action: &str) {
        let Some((op, target)) = action.split_once(':') else { return };
        let Some(n) = St::by_id(target) else { return };
        match op {
            "inc" => if let Some(&k) = NODES[n].kids.first() {
                let v: i64 = self.text(k).parse().unwrap_or(0) + 1;
                self.texts.insert(k, v.to_string());
            },
            "toggle" => self.hidden[n] = !self.hidden[n],
            _ => {}
        }
    }
}

// Куски, между которыми можно перенести строку: «GPU-процесса» → «GPU-» + «процесса»
fn segments(t: &str) -> impl Iterator<Item = (&str, bool)> {
    t.split(' ').flat_map(|word| {
        let mut parts = vec![];
        let mut start = 0;
        for (i, c) in word.char_indices() {
            if c == '-' && i > 0 && i + 1 < word.len() { parts.push((&word[start..=i], false)); start = i + 1; }
        }
        parts.push((&word[start..], true));
        parts
    })
}

fn is_text(i: usize) -> bool { NODES[i].tag == "#text" }

// ---------- раскладка ----------

#[derive(Clone, Copy, Default, Debug)]
struct R { x: f32, y: f32, w: f32, h: f32 }

struct Run { x: f32, y: f32, lh: f32, text: String, fs: f32, bold: bool, color: u32 }

#[derive(Default)]
struct Out { boxes: Vec<(usize, R)>, runs: Vec<Run> }

struct L<'a> { f: &'a Fonts, st: &'a St, out: Out }

impl<'a> L<'a> {
    fn visible(&self, i: usize) -> bool { !self.st.hidden[i] }
    fn vkids(&self, i: usize) -> Vec<usize> { NODES[i].kids.iter().copied().filter(|&k| self.visible(k)).collect() }

    // Ширина «по содержимому» (max-content), вместе с горизонтальными отступами
    fn intrinsic(&self, i: usize) -> f32 {
        let s = &NODES[i].s;
        if is_text(i) { return self.f.width(self.st.text(i), s.fs, s.bold); }
        let extra = s.pad[1] + s.pad[3] + 2.0 * s.bw;
        let mut c = if s.width >= 0.0 { s.width } else {
            let kids = self.vkids(i);
            let ws = kids.iter().map(|&k| self.intrinsic(k));
            if s.display == 1 {
                ws.sum::<f32>() + s.gap * (kids.len().max(1) - 1) as f32
            } else {
                ws.fold(0.0, f32::max)
            }
        };
        if s.max_w >= 0.0 { c = c.min(s.max_w); }
        c + extra + s.mar[1] + s.mar[3]
    }

    // Самая узкая ширина без вылезания (min-content): самое длинное слово
    fn min_content(&self, i: usize) -> f32 {
        let s = &NODES[i].s;
        if is_text(i) {
            return segments(self.st.text(i)).map(|(w, _)| self.f.width(w, s.fs, s.bold)).fold(0.0, f32::max);
        }
        let extra = s.pad[1] + s.pad[3] + 2.0 * s.bw + s.mar[1] + s.mar[3];
        if s.width >= 0.0 { return s.width + extra; }
        let kids = self.vkids(i);
        let ws = kids.iter().map(|&k| self.min_content(k));
        let c = if s.display == 1 { ws.sum::<f32>() + s.gap * (kids.len().max(1) - 1) as f32 } else { ws.fold(0.0, f32::max) };
        c + extra
    }

    fn block_width(&self, i: usize, avail: f32) -> (f32, f32) {
        let s = &NODES[i].s;
        let extra = s.pad[1] + s.pad[3] + 2.0 * s.bw;
        let hm = s.mar[1] + s.mar[3];
        let mut w = if s.width >= 0.0 { s.width + extra }
            else if s.shrink { (self.intrinsic(i) - hm).min(avail - hm) }
            else { avail - hm };
        if s.max_w >= 0.0 { w = w.min(s.max_w + extra); }
        let off = if s.mar_auto { ((avail - w) / 2.0).max(0.0) } else { s.mar[3] };
        (w, off)
    }

    // Перенос строк: по пробелам и после дефиса, как в Chrome
    fn wrap(&self, t: &str, fs: f32, bold: bool, maxw: f32) -> Vec<(String, f32)> {
        let mut lines = vec![];
        let mut cur = String::new();
        let mut cur_space = false; // заканчивается ли cur на «пробел» между словами
        for (seg, space_after) in segments(t) {
            let joined = if cur.is_empty() { seg.to_string() } else if cur_space { format!("{cur} {seg}") } else { format!("{cur}{seg}") };
            if !cur.is_empty() && self.f.width(&joined, fs, bold) > maxw + 0.01 {
                let w = self.f.width(&cur, fs, bold);
                lines.push((std::mem::take(&mut cur), w));
                cur = seg.to_string();
            } else {
                cur = joined;
            }
            cur_space = space_after;
        }
        if !cur.is_empty() { let w = self.f.width(&cur, fs, bold); lines.push((cur, w)); }
        lines
    }

    fn layout_text(&mut self, i: usize, x: f32, y: f32, w: f32) -> f32 {
        let s = NODES[i].s;
        let lh = s.lh * s.fs;
        let lines = self.wrap(self.st.text(i), s.fs, s.bold, w);
        for (k, (line, lw)) in lines.iter().enumerate() {
            let lx = if s.center { x + (w - lw) / 2.0 } else { x };
            self.out.runs.push(Run { x: lx, y: y + k as f32 * lh, lh, text: line.clone(), fs: s.fs, bold: s.bold, color: s.color });
        }
        lines.len() as f32 * lh
    }

    // x, y, bw — рамка элемента (border-box). Возвращает высоту.
    fn layout_el(&mut self, i: usize, x: f32, y: f32, bw: f32) -> f32 {
        let s = NODES[i].s;
        let slot = self.out.boxes.len();
        self.out.boxes.push((i, R { x, y, w: bw, h: 0.0 }));
        let cx = x + s.bw + s.pad[3];
        let cy = y + s.bw + s.pad[0];
        let cw = (bw - 2.0 * s.bw - s.pad[1] - s.pad[3]).max(0.0);
        let ch = if s.display == 1 { self.layout_flex(i, cx, cy, cw) } else { self.layout_block(i, cx, cy, cw) };
        let h = ch + s.pad[0] + s.pad[2] + 2.0 * s.bw;
        self.out.boxes[slot].1.h = h;
        h
    }

    fn layout_block(&mut self, i: usize, cx: f32, cy: f32, cw: f32) -> f32 {
        let mut y = cy;
        let mut prev_mb = 0.0f32;
        for k in self.vkids(i) {
            if is_text(k) {
                y += prev_mb;
                prev_mb = 0.0;
                y += self.layout_text(k, cx, y, cw);
                continue;
            }
            let s = NODES[k].s;
            y += prev_mb.max(s.mar[0]); // схлопывание соседних отступов, как в CSS
            let (w, off) = self.block_width(k, cw);
            y += self.layout_el(k, cx + off, y, w);
            prev_mb = s.mar[2];
        }
        y + prev_mb - cy
    }

    fn shift(&mut self, b0: usize, b1: usize, r0: usize, r1: usize, dy: f32) {
        for b in &mut self.out.boxes[b0..b1] { b.1.y += dy; }
        for r in &mut self.out.runs[r0..r1] { r.y += dy; }
    }

    fn layout_flex(&mut self, i: usize, cx: f32, cy: f32, cw: f32) -> f32 {
        let s = NODES[i].s;
        let kids = self.vkids(i);
        if kids.is_empty() { return 0.0; }
        let n = kids.len();
        let gaps = s.gap * (n - 1) as f32;
        // Как в CSS: базовые размеры, потом рост/сжатие, но не уже min-content
        let base: Vec<f32> = kids.iter().map(|&k| {
            let ks = &NODES[k].s;
            if !is_text(k) && ks.flex1 { ks.mar[1] + ks.mar[3] } else { self.intrinsic(k) }
        }).collect();
        let mins: Vec<f32> = kids.iter().map(|&k| self.min_content(k)).collect();
        let grow: Vec<f32> = kids.iter().map(|&k| (!is_text(k) && NODES[k].s.flex1) as u8 as f32).collect();
        let mut widths = base.clone();
        let mut frozen = vec![false; n];
        let free;
        loop {
            let used: f32 = (0..n).map(|j| if frozen[j] { widths[j] } else { base[j] }).sum::<f32>() + gaps;
            let rem = cw - used;
            let growing = rem >= 0.0;
            let weight = |j: usize| if growing { grow[j] } else { base[j] };
            let total: f32 = (0..n).filter(|&j| !frozen[j]).map(weight).sum();
            let mut violated = false;
            for j in 0..n {
                if frozen[j] { continue; }
                widths[j] = base[j] + if total > 0.0 { rem * weight(j) / total } else { 0.0 };
                if widths[j] < mins[j] { widths[j] = mins[j]; frozen[j] = true; violated = true; }
            }
            if !violated { free = if total > 0.0 { 0.0 } else { rem.max(0.0) }; break; }
        }
        let (mut x, extra) = match s.justify {
            1 => (cx + free / 2.0, 0.0),
            2 if n > 1 => (cx, free / (n - 1) as f32),
            3 => (cx + free, 0.0),
            _ => (cx, 0.0),
        };
        let mut items = vec![];
        for (&k, &w) in kids.iter().zip(&widths) {
            let (b0, r0) = (self.out.boxes.len(), self.out.runs.len());
            let h = if is_text(k) {
                self.layout_text(k, x, cy, w)
            } else {
                let ks = NODES[k].s;
                self.layout_el(k, x + ks.mar[3], cy + ks.mar[0], w - ks.mar[1] - ks.mar[3]) + ks.mar[0] + ks.mar[2]
            };
            items.push((k, b0, self.out.boxes.len(), r0, self.out.runs.len(), h));
            x += w + s.gap + extra;
        }
        let row_h = items.iter().map(|it| it.5).fold(0.0, f32::max);
        for (k, b0, b1, r0, r1, h) in items {
            match s.align {
                0 if !is_text(k) => { let m = NODES[k].s.mar; self.out.boxes[b0].1.h = row_h - m[0] - m[2]; }
                2 => self.shift(b0, b1, r0, r1, (row_h - h) / 2.0),
                _ => {}
            }
        }
        row_h
    }
}

fn layout_page(f: &Fonts, st: &St, w: f32) -> (Out, f32) {
    let mut l = L { f, st, out: Out::default() };
    let s = NODES[0].s;
    let (bw, off) = l.block_width(0, w);
    let h = l.layout_el(0, off, s.mar[0], bw);
    (l.out, h + s.mar[0] + s.mar[2])
}

// ---------- отрисовка ----------

// (знак, жирный, размер) → (смещение x, смещение y от базовой линии, ширина, высота, маска)
type Glyphs = HashMap<(char, bool, u32), (i32, i32, usize, usize, Vec<u8>)>;

struct Canvas<'a> { buf: &'a mut [u32], w: i32, h: i32, sc: f32, scroll: f32 }

fn blend(dst: u32, src: u32, a: f32) -> u32 {
    let mix = |sh: u32| {
        let d = ((dst >> sh) & 255) as f32;
        let s = ((src >> sh) & 255) as f32;
        ((d + (s - d) * a).round() as u32) << sh
    };
    mix(16) | mix(8) | mix(0)
}

impl<'a> Canvas<'a> {
    fn px(&mut self, x: i32, y: i32, c: u32, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 { return; }
        let p = &mut self.buf[(y * self.w + x) as usize];
        *p = if a >= 1.0 { c } else { blend(*p, c, a) };
    }

    // Прямоугольник со скруглёнными углами и сглаживанием (в CSS-пикселях)
    fn rrect(&mut self, r: R, rad: f32, c: u32) {
        let sc = self.sc;
        let (x0, y0) = (r.x * sc, (r.y - self.scroll) * sc);
        let (x1, y1) = (x0 + r.w * sc, y0 + r.h * sc);
        let rad = (rad * sc).min((x1 - x0) / 2.0).min((y1 - y0) / 2.0);
        let (iy0, iy1) = (y0.floor().max(0.0) as i32, y1.ceil().min(self.h as f32) as i32);
        let (ix0, ix1) = (x0.floor().max(0.0) as i32, x1.ceil().min(self.w as f32) as i32);
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let cov_x = (fx - x0 + 0.5).min(x1 - fx + 0.5).clamp(0.0, 1.0);
                let cov_y = (fy - y0 + 0.5).min(y1 - fy + 0.5).clamp(0.0, 1.0);
                let mut a = cov_x * cov_y;
                if rad > 0.0 {
                    let cx = if fx < x0 + rad { Some(x0 + rad) } else if fx > x1 - rad { Some(x1 - rad) } else { None };
                    let cy = if fy < y0 + rad { Some(y0 + rad) } else if fy > y1 - rad { Some(y1 - rad) } else { None };
                    if let (Some(cx), Some(cy)) = (cx, cy) {
                        let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                        a = a.min((rad - d + 0.5).clamp(0.0, 1.0));
                    }
                }
                self.px(x, y, c, a);
            }
        }
    }

    fn text(&mut self, run: &Run, fonts: &Fonts, cache: &mut Glyphs) {
        let f = fonts.f(run.bold);
        let size = run.fs * self.sc;
        let lm = fonts.line(run.bold, run.fs);
        let base = (run.y + (run.lh - (lm.ascent - lm.descent)) / 2.0 + lm.ascent - self.scroll) * self.sc;
        if base < -100.0 || base > self.h as f32 + 100.0 { return; }
        let k = fonts.k(run.bold, size);
        let scale = PxScale::from(size * f.height_unscaled() / f.units_per_em().unwrap());
        let mut pen = run.x * self.sc;
        let mut prev = None;
        for ch in run.text.chars() {
            let gid = f.glyph_id(ch);
            if let Some(p) = prev { pen += f.kern_unscaled(p, gid) * k; }
            let (ox, oy, w, h, bmp) = cache.entry((ch, run.bold, (size * 64.0) as u32)).or_insert_with(|| {
                match f.outline_glyph(gid.with_scale_and_position(scale, point(0.0, 0.0))) {
                    Some(og) => {
                        let bb = og.px_bounds();
                        let (w, h) = (bb.width() as usize, bb.height() as usize);
                        let mut bmp = vec![0u8; w * h];
                        og.draw(|x, y, c| {
                            let i = y as usize * w + x as usize;
                            if i < bmp.len() { bmp[i] = (c.min(1.0) * 255.0) as u8; }
                        });
                        (bb.min.x as i32, bb.min.y as i32, w, h, bmp)
                    }
                    None => (0, 0, 0, 0, vec![]),
                }
            });
            let gx = pen.round() as i32 + *ox;
            let gy = base.round() as i32 + *oy;
            for yy in 0..*h {
                for xx in 0..*w {
                    let a = bmp[yy * *w + xx] as f32 / 255.0;
                    let (px, py) = (gx + xx as i32, gy + yy as i32);
                    if a > 0.0 && px >= 0 && py >= 0 && px < self.w && py < self.h {
                        let p = &mut self.buf[(py * self.w + px) as usize];
                        *p = blend(*p, run.color, a);
                    }
                }
            }
            pen += f.h_advance_unscaled(gid) * k;
            prev = Some(gid);
        }
    }

    fn paint(&mut self, out: &Out, fonts: &Fonts, cache: &mut Glyphs) {
        self.buf.fill(CANVAS_BG);
        for (i, r) in out.boxes.iter().skip(1) {
            let s = NODES[*i].s;
            if s.bw > 0.0 {
                self.rrect(*r, s.radius, s.bc);
                let inner = R { x: r.x + s.bw, y: r.y + s.bw, w: r.w - 2.0 * s.bw, h: r.h - 2.0 * s.bw };
                self.rrect(inner, (s.radius - s.bw).max(0.0), if s.has_bg { s.bg } else { CANVAS_BG });
            } else if s.has_bg {
                self.rrect(*r, s.radius, s.bg);
            }
        }
        for run in &out.runs { self.text(run, fonts, cache); }
    }
}

// ---------- окно ----------

struct App {
    fonts: Fonts,
    st: St,
    cache: Glyphs,
    window: Option<Rc<Window>>,
    surface: Option<softbuffer::Surface<Rc<Window>, Rc<Window>>>,
    out: Out,
    page_h: f32,
    css_w: f32,
    dirty: bool,
    scroll: f32,
    mouse: (f32, f32),
    started: Instant,
    first_frame: bool,
}

impl App {
    fn hit(&self) -> Option<&'static str> {
        let (mx, my) = (self.mouse.0, self.mouse.1 + self.scroll);
        self.out.boxes.iter().rev()
            .find(|(i, r)| !NODES[*i].action.is_empty() && mx >= r.x && mx < r.x + r.w && my >= r.y && my < r.y + r.h)
            .map(|(i, _)| NODES[*i].action)
    }

    fn draw(&mut self) {
        let win = self.window.clone().unwrap();
        let size = win.inner_size();
        let sc = win.scale_factor() as f32;
        let (pw, ph) = (size.width.max(1), size.height.max(1));
        let css_w = pw as f32 / sc;
        if self.dirty || css_w != self.css_w {
            let (out, h) = layout_page(&self.fonts, &self.st, css_w);
            self.out = out;
            self.page_h = h;
            self.css_w = css_w;
            self.dirty = false;
        }
        let max_scroll = (self.page_h - ph as f32 / sc).max(0.0);
        self.scroll = self.scroll.clamp(0.0, max_scroll);
        let surf = self.surface.as_mut().unwrap();
        surf.resize(NonZeroU32::new(pw).unwrap(), NonZeroU32::new(ph).unwrap()).unwrap();
        let mut buf = surf.buffer_mut().unwrap();
        let mut c = Canvas { buf: &mut buf, w: pw as i32, h: ph as i32, sc, scroll: self.scroll };
        c.paint(&self.out, &self.fonts, &mut self.cache);
        buf.present().unwrap();
        if self.first_frame {
            self.first_frame = false;
            eprintln!("первый кадр через {:.1} мс после запуска", self.started.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() { return; }
        let attrs = Window::default_attributes().with_title("Нативный сайт").with_inner_size(LogicalSize::new(1100.0, 800.0));
        let win = Rc::new(el.create_window(attrs).unwrap());
        let ctx = softbuffer::Context::new(win.clone()).unwrap();
        self.surface = Some(softbuffer::Surface::new(&ctx, win.clone()).unwrap());
        self.window = Some(win);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, ev: WindowEvent) {
        let win = self.window.clone().unwrap();
        match ev {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => self.draw(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => win.request_redraw(),
            WindowEvent::CursorMoved { position, .. } => {
                let sc = win.scale_factor() as f32;
                self.mouse = (position.x as f32 / sc, position.y as f32 / sc);
                win.set_cursor(if self.hit().is_some() { CursorIcon::Pointer } else { CursorIcon::Default });
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. } => {
                if let Some(a) = self.hit() {
                    self.st.act(a);
                    self.dirty = true;
                    win.request_redraw();
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                self.scroll -= match delta {
                    MouseScrollDelta::LineDelta(_, y) => y * 40.0,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / win.scale_factor() as f32,
                };
                win.request_redraw();
            }
            _ => {}
        }
    }
}

// --dump W  — координаты всех элементов (для сравнения с Chrome)
fn dump(w: f32) {
    let fonts = Fonts::load();
    let st = St::new();
    let (out, _) = layout_page(&fonts, &st, w);
    let mut rects = vec![None; NODES.len()];
    for (i, r) in &out.boxes { rects[*i] = Some(*r); }
    fn walk(i: usize, rects: &[Option<R>], acc: &mut Vec<String>) {
        for &k in NODES[i].kids {
            if is_text(k) { continue; }
            let r = rects[k].unwrap_or_default();
            acc.push(format!("[\"{}\",{:.2},{:.2},{:.2},{:.2}]", NODES[k].tag, r.x, r.y, r.w, r.h));
            walk(k, rects, acc);
        }
    }
    let mut acc = vec![];
    walk(0, &rects, &mut acc);
    println!("[{}]", acc.join(","));
}

// --bench  — сколько стоит раскладка + отрисовка кадра
fn bench() {
    let fonts = Fonts::load();
    let st = St::new();
    let mut cache = Glyphs::new();
    let (w, h, sc) = (2200usize, 1600usize, 2.0f32);
    let mut buf = vec![0u32; w * h];
    let t = Instant::now();
    let n = 100;
    for _ in 0..n {
        let (out, _) = layout_page(&fonts, &st, w as f32 / sc);
        Canvas { buf: &mut buf, w: w as i32, h: h as i32, sc, scroll: 0.0 }.paint(&out, &fonts, &mut cache);
    }
    println!("кадр 1100×800 (Retina ×2): {:.2} мс на раскладку + отрисовку", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("--dump") => return dump(args[2].parse().unwrap()),
        Some("--bench") => return bench(),
        _ => {}
    }
    let started = Instant::now();
    let mut app = App {
        fonts: Fonts::load(), st: St::new(), cache: Glyphs::new(), window: None, surface: None,
        out: Out::default(), page_h: 0.0, css_w: 0.0, dirty: true, scroll: 0.0, mouse: (0.0, 0.0),
        started, first_frame: true,
    };
    EventLoop::new().unwrap().run_app(&mut app).unwrap();
}
