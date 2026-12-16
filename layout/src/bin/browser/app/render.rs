//! Построение сцены в фоне и рисование кадра окна.
use super::{App, Ev};
use crate::images::ImageLoader;
use crate::loadbar::draw_bar;
use crate::overlay::draw_status;
use crate::scenebuild::{Built, Job, SceneBuilder};
use crate::toolbar::{self, TOOLBAR_H};
use layout::paint::{Canvas, Scene};
use std::num::NonZeroU32;
use std::sync::Arc;
use winit::window::Window;

impl App {
    /// Просит фоновый поток построить сцену, если страница изменилась или сменился размер окна.
    pub(super) fn ensure_scene(&mut self, vw: f32, vh: f32, sc: f32) {
        let Some(page) = &self.page else { return };
        if !(self.dirty || vw != self.scene_width || sc != self.scene_scale) {
            return;
        }
        self.scene_width = vw;
        self.scene_scale = sc;
        self.dirty = false;
        self.seq += 1;
        // прокрутка блоков относится к странице, которую показываем: у новой страницы начинаем с нуля
        if !self.scene_page.as_ref().is_some_and(|p| Arc::ptr_eq(p, page)) {
            self.scrolls.clear();
        }
        let view = layout::paint::View { scroll: self.scroll, boxes: self.scrolls.clone() };
        let proxy = self.proxy.clone();
        let paths = (self.type_faces.regular_path.clone(), self.type_faces.bold_path.clone());
        let proxy_failed = proxy.clone();
        let builder = self.builder.get_or_insert_with(|| {
            SceneBuilder::new(
                paths,
                move |b| {
                    let _ = proxy.send_event(Ev::Scene(b));
                },
                move |seq| {
                    let _ = proxy_failed.send_event(Ev::SceneFailed(seq));
                },
            )
        });
        builder.request(Job { seq: self.seq, gen: self.gen, page: page.clone(), vw, vh, sc, view });
    }

    /// Сцену не удалось построить: страница остаётся прежней, пользователь видит сообщение.
    pub(super) fn on_scene_failed(&mut self, seq: u64) {
        if seq < self.accept_from || seq < self.shown_seq {
            return;
        }
        self.status = "страницу не удалось отрисовать".to_string();
        self.redraw();
    }

    /// Готовая сцена из фонового потока: показываем её и просим картинки.
    pub(super) fn on_scene_built(&mut self, b: Built) {
        // старше открытой страницы или старше уже показанной сцены: новее её не заменит
        if b.seq < self.accept_from || b.seq < self.shown_seq {
            return;
        }
        self.shown_seq = b.seq;
        if debug_frames() {
            eprintln!("сцена построена за {:.0} мс (окно не ждало)", b.ms);
        }
        let loader = self.loader.get_or_insert_with(|| {
            let proxy = self.proxy.clone();
            ImageLoader::new(move |u, im| {
                let _ = proxy.send_event(Ev::Img(u, im));
            })
        });
        loader.request_scene(&b.scene);
        // якорь применяем только к сцене текущей страницы: сцена старой не даёт верной высоты
        if self.page.as_ref().is_some_and(|p| Arc::ptr_eq(p, &b.page)) {
            if let Some(frag) = self.anchor.take() {
                if let Some(y) = anchor_y(&b.page.dom, &b.scene, &frag) {
                    self.scroll = y;
                    // прилипший элемент зависит от прокрутки: сцену надо построить заново
                    self.dirty = self.dirty || b.scene.sticky;
                }
            }
        }
        self.scene = Some(b.scene);
        self.scene_page = Some(b.page);
        self.redraw();
    }

    pub(super) fn paint(&mut self, window: &Window) {
        let sc = window.scale_factor() as f32;
        let size = window.inner_size();
        let (pw, ph) = (size.width.max(1), size.height.max(1));
        // сверху полоса с адресом, страница занимает остальное
        let bar_px = ((TOOLBAR_H * sc).round() as u32).min(ph);
        let (vw, vh) = ((pw as f32 / sc).round(), ((ph as f32 / sc).round() - TOOLBAR_H).max(1.0));
        self.ensure_scene(vw, vh, sc);
        let Some(surface) = self.surface.as_mut() else {
            return;
        };
        let (Some(nw), Some(nh)) = (NonZeroU32::new(pw), NonZeroU32::new(ph)) else {
            return;
        };
        if let Err(e) = surface.resize(nw, nh) {
            eprintln!("не удалось изменить размер окна: {e}");
            return;
        }
        let mut buf = match surface.buffer_mut() {
            Ok(b) => b,
            Err(e) => {
                eprintln!("не удалось получить буфер окна: {e}");
                return;
            }
        };
        let (bar_buf, page_buf) = buf.split_at_mut(bar_px as usize * pw as usize);
        let mut cv = Canvas { buf: page_buf, w: pw as i32, h: (ph - bar_px) as i32, sc };
        let tf = &mut self.type_faces;
        // паника в рисовании страницы не должна валить окно: кадр без страницы, дальше показываем страницу ошибки
        let mut paint_failed = false;
        if let Some(scene) = &self.scene {
            self.scroll = self.scroll.clamp(0.0, (scene.h - vh).max(0.0));
            let scroll = self.scroll;
            let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cv.paint_with(scene, scroll, &tf.regular, &tf.bold, &tf.metrics.extra, &mut tf.glyphs, &self.images);
            }));
            paint_failed = drawn.is_err();
        } else {
            cv.buf.fill(0xffffff);
        }
        if !self.status.is_empty() {
            // пока страница грузится, за сообщением бегут точки
            let loading = self.page.is_none() && self.source.is_some();
            let dots = if loading {
                ".".repeat((self.opened_at.elapsed().as_millis() / 400 % 4) as usize)
            } else {
                String::new()
            };
            let shown = format!("{}{}", self.status, dots);
            let is_error = self.source.is_none();
            draw_status(&mut cv, &tf.regular, &mut tf.glyphs, &shown, is_error, vw);
        }
        // открытый список поверх всего, кроме полосы загрузки
        if let Some(m) = &self.menu {
            m.draw(&mut cv, &tf.regular, &mut tf.glyphs);
        }
        // полоса загрузки: идёт, пока страницы нет, и ещё 3,5 с после готовности
        if self.scene.is_none() && self.source.is_some() || self.load.recently_done() {
            draw_bar(&mut cv, &mut self.load, self.opened_at.elapsed(), sc, vw, &tf.regular, &mut tf.glyphs);
        }
        // полоса с кнопками и адресом поверх верхних строк окна
        let state = toolbar::State {
            can_back: !self.history.is_empty(),
            can_forward: !self.forward.is_empty(),
            loading: self.page.is_none() && self.source.is_some(),
            hover: self.tb_hover,
        };
        let mut bar = Canvas { buf: bar_buf, w: pw as i32, h: bar_px as i32, sc };
        toolbar::draw(&mut bar, &state, &mut self.addr, &self.url, vw, &mut self.type_faces);
        if let Err(e) = buf.present() {
            eprintln!("не удалось показать кадр: {e}");
        }
        if paint_failed {
            self.on_paint_failed();
        }
    }

    /// Рисование страницы упало: сцену отбрасываем и показываем страницу ошибки вместо неё. Окно живёт дальше.
    fn on_paint_failed(&mut self) {
        eprintln!("ошибка отрисовки страницы: показываем страницу ошибки, окно продолжает работу");
        self.scene = None;
        let url = self.url.clone();
        self.show_error(crate::source::error_frame(&url, "страницу не удалось отрисовать"));
    }
}

/// Печатать в stderr время кадров и сцен (переменная окружения FRAME_DBG).
pub(super) fn debug_frames() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FRAME_DBG").is_some())
}

/// Где на странице элемент с `id` (или `name`) из якоря `#frag`: его верх в координатах страницы.
fn anchor_y(dom: &[layout::html::Node], scene: &Scene, frag: &str) -> Option<f32> {
    let want = percent_decode(frag);
    let n = dom.iter().position(|x| x.attr("id") == Some(want.as_str()) || x.attr("name") == Some(want.as_str()))?;
    scene.ids.iter().find(|(i, _)| *i == n).map(|(_, y)| *y)
}

impl App {
    /// Держит прокрутку в пределах страницы (до построения сцены — не ниже верха).
    pub(super) fn clamp_scroll(&mut self, vh: f32) {
        let max = self.scene.as_ref().map_or(f32::MAX, |s| (s.h - vh).max(0.0));
        self.scroll = self.scroll.clamp(0.0, max);
        // прилипший элемент (position: sticky у страницы) сдвигается вместе с прокруткой: строим сцену заново
        if self.scene.as_ref().is_some_and(|s| s.sticky) {
            self.dirty = true;
        }
    }
}

/// Снимает %XX из адреса якоря (кириллица приходит закодированной).
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
        match (b[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(v)) => {
                out.push(v);
                i += 3;
            }
            _ => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}
