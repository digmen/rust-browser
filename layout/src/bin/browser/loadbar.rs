//! Полоса загрузки вверху окна: этапы, сколько скриптов выполнено, сколько байт, время.
use crate::protocol::Progress;
use crate::url::host_of;
use ab_glyph::FontVec;
use layout::layout::Rect;
use layout::paint::{Canvas, Glyphs, Txt};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Сколько секунд полоса остаётся на экране после готовности страницы.
pub const SHOW_AFTER_DONE: Duration = Duration::from_millis(3500);

/// Ход загрузки одной страницы. Ожидаемый объём берётся из прошлой загрузки того же сайта
/// (файл профиля), иначе полоса «бегущая» без процентов.
#[derive(Default)]
pub struct Load {
    pub stage: String,
    pub bytes: usize,
    pub scripts: usize,
    /// запросов в сети сейчас
    pub net: usize,
    pub nets: usize,
    /// миллисекунды от старта движка по последнему сообщению
    pub ms: u64,
    pub page_ms: Option<u64>,
    pub prelude_ms: Option<u64>,
    pub expect: Option<usize>,
    shown: f32,
    /// за сколько секунд страница стала готова
    pub done: Option<f64>,
    pub done_at: Option<Instant>,
}

impl Load {
    pub fn for_url(url: &str) -> Load {
        Load {
            expect: profile_get(&host_of(url)),
            ..Default::default()
        }
    }

    pub fn apply(&mut self, p: &Progress) {
        let (a, b) = (p.a, p.b);
        self.ms = p.ms;
        match p.stage.as_str() {
            "page" => self.page_ms = Some(p.ms),
            "prelude" => self.prelude_ms = Some(p.ms),
            "compile" if self.prelude_ms.is_some() => {
                self.stage = format!("перевод скрипта {:.1} МБ", a as f64 / 1e6);
                self.scripts = b.saturating_sub(1);
            }
            "run" if self.prelude_ms.is_some() => {
                self.bytes = a;
                self.scripts = b;
                self.stage = "выполнение скриптов".into();
            }
            "fetch" => self.stage = "скачивание скрипта".into(),
            "net" => {
                self.net = a;
                self.nets = b;
                if self.prelude_ms.is_some() && self.stage.starts_with("скачивание") {
                    self.stage = "выполнение скриптов".into();
                }
            }
            _ => {}
        }
    }

    /// Страница готова: запоминаем время и объём для следующей загрузки сайта.
    pub fn finish(&mut self, secs: f64, url: &str) {
        self.done = Some(secs);
        self.done_at = Some(Instant::now());
        if self.bytes > 0 {
            profile_put(&host_of(url), self.bytes);
        }
    }

    /// Полосу ещё надо показывать (идёт загрузка или после готовности не прошло 3,5 с).
    pub fn recently_done(&self) -> bool {
        self.done_at.is_some_and(|t| t.elapsed() < SHOW_AFTER_DONE)
    }

    /// Доля 0..1 и признак «длина известна». Полоса не отступает назад.
    fn fraction(&mut self) -> (f32, bool) {
        if self.done.is_some() {
            self.shown = 1.0;
            return (1.0, true);
        }
        let base = if self.prelude_ms.is_some() {
            0.12
        } else if self.page_ms.is_some() {
            0.06
        } else {
            0.01
        };
        let f = match self.expect {
            Some(e) if e > 0 && self.prelude_ms.is_some() => {
                base + 0.85 * (self.bytes as f32 / e as f32).min(1.0)
            }
            _ => base,
        };
        self.shown = self.shown.max(f.min(0.97));
        (
            self.shown,
            self.expect.is_some() && self.prelude_ms.is_some(),
        )
    }
}

// --- профиль: сколько байт скриптов было у сайта в прошлый раз ---

fn profile_path() -> PathBuf {
    crate::data_dir().join("load_profile.txt")
}

fn profile_get(host: &str) -> Option<usize> {
    let text = std::fs::read_to_string(profile_path()).ok()?;
    text.lines().find_map(|l| {
        let (h, b) = l.split_once(' ')?;
        if h == host {
            b.trim().parse().ok()
        } else {
            None
        }
    })
}

fn profile_put(host: &str, bytes: usize) {
    let old = std::fs::read_to_string(profile_path()).unwrap_or_default();
    let mut lines: Vec<String> = old
        .lines()
        .filter(|l| l.split_once(' ').is_some_and(|(h, _)| h != host))
        .map(String::from)
        .collect();
    lines.push(format!("{host} {bytes}"));
    let _ = std::fs::write(profile_path(), lines.join("\n") + "\n");
}

// --- рисование ---

const FILL_LOADING: u32 = 0x1a73e8;
const FILL_DONE: u32 = 0x188038;
const TRACK: u32 = 0xe8eaed;

/// Полоса поверх страницы: заливка, подпись «сколько прошло, что идёт», время по этапам.
pub fn draw_bar(
    cv: &mut Canvas,
    ld: &mut Load,
    open: Duration,
    sc: f32,
    vw: f32,
    font: &FontVec,
    cache: &mut Glyphs,
) {
    let secs = ld.done.unwrap_or_else(|| open.as_secs_f64());
    let (frac, known) = ld.fraction();
    let (bw, bh) = (cv.w as usize, ((6.0 * sc) as usize).max(3));
    let fill = if ld.done.is_some() {
        FILL_DONE
    } else {
        FILL_LOADING
    };
    let filled_to = frac * bw as f32;
    // длина неизвестна: по полосе бежит отрезок
    let (run_centre, run_half) = {
        let t = (open.as_millis() % 1400) as f32 / 1400.0;
        ((t * 1.4 - 0.2) * bw as f32, bw as f32 * 0.2)
    };
    let fixed_length = known || ld.done.is_some();
    for y in 0..bh {
        for x in 0..bw {
            let fx = x as f32;
            let on = if fixed_length {
                fx < filled_to
            } else {
                (fx > run_centre - run_half && fx < run_centre + run_half) || fx < filled_to
            };
            cv.buf[y * bw + x] = if on { fill } else { TRACK };
        }
    }

    let head = if ld.done.is_some() {
        format!(
            "Готово за {:.1} с · скриптов {}, {:.1} МБ",
            secs,
            ld.scripts,
            ld.bytes as f64 / 1e6
        )
    } else {
        let pct = if known {
            format!("{:.0}% · ", frac * 100.0)
        } else {
            String::new()
        };
        let what = if ld.page_ms.is_none() {
            "скачивание страницы".to_string()
        } else if ld.prelude_ms.is_none() {
            "объекты браузера".to_string()
        } else if ld.stage.is_empty() {
            "запуск скриптов".to_string()
        } else {
            ld.stage.clone()
        };
        let net = if ld.net > 0 {
            format!(" · в сети {}", ld.net)
        } else {
            String::new()
        };
        format!(
            "{pct}{secs:.1} с · {what} · скриптов {}, {:.1} МБ{net}",
            ld.scripts,
            ld.bytes as f64 / 1e6
        )
    };
    let steps = {
        let sec = |x: f64| format!("{x:.1} с");
        let page = ld.page_ms.map(|x| x as f64 / 1000.0);
        let browser = ld
            .prelude_ms
            .zip(ld.page_ms)
            .map(|(a, b)| (a - b) as f64 / 1000.0);
        let scripts = ld.prelude_ms.map(|a| (ld.ms.max(a) - a) as f64 / 1000.0);
        let show = |v: Option<f64>| v.map_or("…".to_string(), sec);
        format!(
            "страница {} · браузер {} · скрипты {}",
            show(page),
            show(browser),
            show(scripts)
        )
    };
    let clip = Rect {
        x: 0.0,
        y: 0.0,
        w: 1e6,
        h: 1e6,
    };
    for (i, t) in [head, steps].into_iter().enumerate() {
        let line = Txt {
            r: Rect {
                x: 24.0,
                y: 56.0 + 24.0 * i as f32,
                w: vw,
                h: 22.0,
            },
            t,
            fs: 14.0,
            bold: i == 0,
            c: [60, 64, 67, 255],
            a: 1.0,
            clip,
            fixed: true,
        };
        cv.text(&line, 0.0, font, cache);
    }
}

/// Цвет заливки «идёт загрузка» (нужен проверке рисования полосы без окна).
pub const LOADING_COLOR: u32 = FILL_LOADING;
