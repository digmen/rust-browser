//! Построение сцены (стили, раскладка) в отдельном потоке.
//!
//! Раньше окно строило сцену само, и каждый новый кадр страницы (на YouTube 80–250 мс)
//! останавливал прокрутку и реакцию на мышь. Теперь окно отправляет задание и продолжает
//! показывать прежнюю сцену, пока не придёт новая.
use layout::layout::Fonts;
use layout::paint::{build_cached, Scene};
use layout::StyleCache;
use layout::Page;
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
                let scene = build_cached(&job.page, &metrics, job.vw, job.vh, job.sc, &mut cache);
                on_built(Built {
                    seq: job.seq,
                    page: job.page,
                    scene,
                    ms: t.elapsed().as_secs_f64() * 1000.0,
                });
            }
        });
        SceneBuilder { tx }
    }

    pub fn request(&self, job: Job) {
        let _ = self.tx.send(job);
    }
}
