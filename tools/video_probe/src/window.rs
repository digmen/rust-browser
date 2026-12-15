// Окно: кадры подряд с частотой ролика (30 к/с) и звук через cpal. Запускается только флагом --window.
// На CI окна нет: этот режим там не запускается (см. REPORT.md, «окно на CI не проверено»).
use crate::audio::Pcm;
use crate::frame::Frame;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::num::NonZeroU32;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

const FPS: u64 = 30;

/// Звук: поток cpal проигрывает PCM f32; счётчик проигранных кадров — часы звука.
struct Audio {
    _stream: cpal::Stream,
    played: Arc<AtomicU64>,
    rate: u32,
}

fn start_audio(pcm: Pcm) -> Result<Audio, String> {
    let host = cpal::default_host();
    let dev = host
        .default_output_device()
        .ok_or("нет устройства вывода звука")?;
    let sup = dev
        .default_output_config()
        .map_err(|e| format!("конфиг вывода: {e}"))?;
    if sup.sample_format() != cpal::SampleFormat::F32 {
        return Err(format!(
            "формат вывода {:?}, проба умеет только f32",
            sup.sample_format()
        ));
    }
    let cfg = sup.config();
    if cfg.sample_rate.0 != pcm.rate {
        return Err(format!(
            "частота устройства {} не равна частоте звука {} (ресэмплинга нет, не проверено)",
            cfg.sample_rate.0, pcm.rate
        ));
    }
    let out_ch = cfg.channels as usize;
    let in_ch = pcm.channels.max(1);
    let total = (pcm.samples.len() / in_ch) as u64;
    let rate = pcm.rate;
    let data = pcm.samples;
    let played = Arc::new(AtomicU64::new(0));
    let p2 = played.clone();
    let stream = dev
        .build_output_stream(
            &cfg,
            move |out: &mut [f32], _: &cpal::OutputCallbackInfo| {
                let mut pos = p2.load(Ordering::Relaxed);
                for frame in out.chunks_mut(out_ch) {
                    for (c, s) in frame.iter_mut().enumerate() {
                        *s = if pos < total {
                            data[pos as usize * in_ch + c.min(in_ch - 1)]
                        } else {
                            0.0
                        };
                    }
                    if pos < total {
                        pos += 1;
                    }
                }
                p2.store(pos, Ordering::Relaxed);
            },
            |e| eprintln!("звук: ошибка потока {e}"),
            None,
        )
        .map_err(|e| format!("поток вывода: {e}"))?;
    stream.play().map_err(|e| format!("старт звука: {e}"))?;
    Ok(Audio {
        _stream: stream,
        played,
        rate,
    })
}

fn clamp8(v: i32) -> u32 {
    v.clamp(0, 255) as u32
}

/// YUV 4:2:0 (BT.601, ограниченный диапазон) -> 0RGB для softbuffer.
fn yuv_to_argb(f: &Frame, out: &mut [u32]) {
    let cw = (f.w + 1) / 2;
    for y in 0..f.h {
        for x in 0..f.w {
            let yy = f.planes[0][y * f.w + x] as i32 - 16;
            let ci = (y / 2) * cw + x / 2;
            let u = f.planes[1][ci] as i32 - 128;
            let v = f.planes[2][ci] as i32 - 128;
            let r = clamp8((298 * yy + 409 * v + 128) >> 8);
            let g = clamp8((298 * yy - 100 * u - 208 * v + 128) >> 8);
            let b = clamp8((298 * yy + 516 * u + 128) >> 8);
            out[y * f.w + x] = (r << 16) | (g << 8) | b;
        }
    }
}

struct Player {
    frames: Vec<Frame>,
    w: u32,
    h: u32,
    pcm: Option<Pcm>,
    audio: Option<Audio>,
    start: Instant,
    shown: usize,
    late: u64,
    max_drift_ms: f64,
    window: Option<Arc<Window>>,
    context: Option<softbuffer::Context<Arc<Window>>>,
    surface: Option<softbuffer::Surface<Arc<Window>, Arc<Window>>>,
}

impl Player {
    fn due(&self, k: usize) -> Instant {
        self.start + Duration::from_nanos(k as u64 * 1_000_000_000 / FPS)
    }

    fn draw(&mut self) {
        let k = self.shown;
        if k >= self.frames.len() {
            return;
        }
        let now = Instant::now();
        if now > self.due(k) + Duration::from_millis(50) {
            self.late += 1;
        }
        if let Some(a) = &self.audio {
            let audio_t = a.played.load(Ordering::Relaxed) as f64 / a.rate as f64;
            let video_t = k as f64 / FPS as f64;
            self.max_drift_ms = self.max_drift_ms.max(((audio_t - video_t) * 1000.0).abs());
        }
        if let Some(s) = self.surface.as_mut() {
            if let Ok(mut buf) = s.buffer_mut() {
                yuv_to_argb(&self.frames[k], &mut buf[..]);
                let _ = buf.present();
            }
        }
        self.shown += 1;
    }
}

impl ApplicationHandler for Player {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("пробник видео")
            .with_inner_size(LogicalSize::new(self.w, self.h));
        let win = match el.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                eprintln!("окно не создано: {e}");
                el.exit();
                return;
            }
        };
        let ctx = match softbuffer::Context::new(win.clone()) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("softbuffer: контекст не создан: {e}");
                el.exit();
                return;
            }
        };
        let mut surf = match softbuffer::Surface::new(&ctx, win.clone()) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("softbuffer: поверхность не создана: {e}");
                el.exit();
                return;
            }
        };
        if let (Some(w), Some(h)) = (NonZeroU32::new(self.w), NonZeroU32::new(self.h)) {
            let _ = surf.resize(w, h);
        }
        self.window = Some(win);
        self.context = Some(ctx);
        self.surface = Some(surf);
        // Звук стартует в тот же момент, что и отсчёт кадров.
        if let Some(pcm) = self.pcm.take() {
            match start_audio(pcm) {
                Ok(a) => self.audio = Some(a),
                Err(e) => println!("звук: нет ({e})"),
            }
        }
        self.start = Instant::now();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::RedrawRequested => self.draw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            return;
        }
        if self.shown >= self.frames.len() {
            el.exit();
            return;
        }
        let now = Instant::now();
        let due = self.due(self.shown);
        if now >= due {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
            el.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(1)));
        } else {
            el.set_control_flow(ControlFlow::WaitUntil(due));
        }
    }
}

/// Показывает кадры подряд. Звук (если есть) задаёт часы; расхождение звук/кадр печатается.
pub fn run(frames: Vec<Frame>, pcm: Option<Pcm>) -> Result<(), String> {
    let (w, h) = (frames[0].w as u32, frames[0].h as u32);
    let el = EventLoop::new().map_err(|e| format!("цикл окна: {e}"))?;
    let mut p = Player {
        frames,
        w,
        h,
        pcm,
        audio: None,
        start: Instant::now(),
        shown: 0,
        late: 0,
        max_drift_ms: 0.0,
        window: None,
        context: None,
        surface: None,
    };
    el.run_app(&mut p).map_err(|e| format!("цикл окна: {e}"))?;
    println!(
        "window frames_shown={} late_over_50ms={} max_av_drift_ms={:.1} audio={}",
        p.shown,
        p.late,
        p.max_drift_ms,
        if p.audio.is_some() { "да" } else { "нет" }
    );
    Ok(())
}
