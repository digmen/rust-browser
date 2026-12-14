//! Построение сцены (стили, раскладка) в отдельном потоке.
//!
//! Раньше окно строило сцену само, и каждый новый кадр страницы (на YouTube 80–250 мс)
//! останавливал прокрутку и реакцию на мышь. Теперь окно отправляет задание и продолжает
//! показывать прежнюю сцену, пока не придёт новая.
use layout::layout::Fonts;
use layout::paint::{build_cached, Scene};
use layout::Page;
use layout::StyleCache;
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use std::time::Instant;

pub struct Job {
    pub seq: u64,
    pub page: Arc<Page>,
    pub vw: f32,
    pub vh: f32,
    pub sc: f32,
}

pub struct Built {
    pub seq: u64,
    /// страница, из которой построена сцена: номера узлов сцены относятся к ней
    pub page: Arc<Page>,
    pub scene: Scene,
    pub ms: f64,
}

pub struct SceneBuilder {
    tx: Sender<Job>,
}

impl SceneBuilder {
    /// `fonts` — пути к обычному и полужирному шрифтам (поток читает свои метрики).
    pub fn new(fonts: (String, String), on_built: impl Fn(Built) + Send + 'static) -> SceneBuilder {
        let (tx, rx) = channel::<Job>();
        let retry = tx.clone();
        std::thread::spawn(move || {
            let metrics = Fonts::from_files(&fonts.0, &fonts.1);
            // разобранные стили живут между кадрами: пока css и размер окна те же, заново их не разбираем
            let mut cache = StyleCache::new();
            while let Ok(mut job) = rx.recv() {
                // пока строили прошлое, могли прийти новые задания: нужно только последнее
                while let Ok(next) = rx.try_recv() {
                    job = next;
                }
                let t = Instant::now();
                // ошибка раскладки одной страницы не должна убивать поток: иначе окно навсегда перестанет показывать сцены
                let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    build_cached(&job.page, &metrics, job.vw, job.vh, job.sc, &mut cache)
                }));
                let scene = match built {
                    Ok(s) => s,
                    Err(_) => {
                        eprintln!("ошибка раскладки страницы: эту версию не нарисовать, окно продолжит работу");
                        // кэш стилей мог остаться в середине разбора: начинаем с чистого
                        cache = StyleCache::new();
                        continue;
                    }
                };
                // картинки без width/height: узнаём их размеры в фоне и раскладываем страницу заново
                let urls = layout::paint::unsized_img_urls(&job.page);
                if !urls.is_empty() {
                    let again = Job { seq: job.seq, page: job.page.clone(), vw: job.vw, vh: job.vh, sc: job.sc };
                    let retry = retry.clone();
                    std::thread::spawn(move || {
                        if layout::paint::probe_sizes(&urls) {
                            let _ = retry.send(again);
                        }
                    });
                }
                on_built(Built { seq: job.seq, page: job.page, scene, ms: t.elapsed().as_secs_f64() * 1000.0 });
            }
        });
        SceneBuilder { tx }
    }

    pub fn request(&self, job: Job) {
        let _ = self.tx.send(job);
    }
}
