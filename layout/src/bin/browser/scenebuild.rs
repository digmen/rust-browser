//! Построение сцены (стили, раскладка) в отдельном потоке.
//!
//! Раньше окно строило сцену само, и каждый новый кадр страницы (на YouTube 80–250 мс)
//! останавливал прокрутку и реакцию на мышь. Теперь окно отправляет задание и продолжает
//! показывать прежнюю сцену, пока не придёт новая.
use layout::layout::Fonts;
use layout::paint::{build_cached_view, Scene, View};
use layout::Page;
use layout::StyleCache;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;

pub struct Job {
    pub seq: u64,
    /// номер открытия страницы: у другой страницы кэш стилей начинается заново
    pub gen: u32,
    pub page: Arc<Page>,
    pub vw: f32,
    pub vh: f32,
    pub sc: f32,
    /// прокрутка страницы и блоков, с которой строится сцена
    pub view: View,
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

/// Из очереди берём задание с самым большим номером. Повтор после картинок (старый номер)
/// не должен вытеснить задание новой страницы: иначе новая страница не нарисуется никогда.
fn newest(first: Job, rx: &Receiver<Job>) -> Job {
    let mut job = first;
    while let Ok(next) = rx.try_recv() {
        if next.seq >= job.seq {
            job = next;
        }
    }
    job
}

/// Строит сцену; при ошибке раскладки начинает с чистого кэша стилей и пробует ещё раз.
fn build_or_retry(job: &Job, metrics: &Fonts, cache: &mut StyleCache) -> Option<Scene> {
    for attempt in 0..2 {
        if attempt > 0 {
            *cache = StyleCache::new();
        }
        let built = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            build_cached_view(&job.page, metrics, job.vw, job.vh, job.sc, cache, &job.view)
        }));
        if let Ok(s) = built {
            return Some(s);
        }
    }
    None
}

impl SceneBuilder {
    /// `fonts` — пути к обычному и полужирному шрифтам (поток читает свои метрики).
    /// `on_failed` — сцену задания `seq` построить не удалось (окно должно сказать об этом).
    pub fn new(
        fonts: (String, String),
        on_built: impl Fn(Built) + Send + 'static,
        on_failed: impl Fn(u64) + Send + 'static,
    ) -> SceneBuilder {
        let (tx, rx) = channel::<Job>();
        let retry = tx.clone();
        std::thread::spawn(move || {
            let metrics = Fonts::from_files(&fonts.0, &fonts.1);
            // разобранные стили живут между кадрами одной страницы: пока css и размер окна те же, заново их не разбираем
            let mut cache = StyleCache::new();
            let mut cache_gen = None;
            while let Ok(first) = rx.recv() {
                // пока строили прошлое, могли прийти новые задания: нужно только самое новое
                let job = newest(first, &rx);
                if cache_gen != Some(job.gen) {
                    cache = StyleCache::new();
                    cache_gen = Some(job.gen);
                }
                let t = Instant::now();
                let Some(scene) = build_or_retry(&job, &metrics, &mut cache) else {
                    eprintln!("ошибка раскладки страницы: эту версию не нарисовать, окно продолжит работу");
                    cache = StyleCache::new();
                    on_failed(job.seq);
                    continue;
                };
                // шрифты @font-face: качаем в фоне и строим страницу заново (до того текст идёт запасным шрифтом)
                let faces = layout::fontreg::take_pending();
                if !faces.is_empty() {
                    let again = Job {
                        seq: job.seq,
                        gen: job.gen,
                        page: job.page.clone(),
                        vw: job.vw,
                        vh: job.vh,
                        sc: job.sc,
                        view: job.view.clone(),
                    };
                    let retry = retry.clone();
                    std::thread::spawn(move || {
                        if crate::webfonts::fetch(faces) {
                            let _ = retry.send(again);
                        }
                    });
                }
                // картинки без width/height: узнаём их размеры в фоне и раскладываем страницу заново
                let urls = layout::paint::unsized_img_urls(&job.page);
                if !urls.is_empty() {
                    let again = Job {
                        seq: job.seq,
                        gen: job.gen,
                        page: job.page.clone(),
                        vw: job.vw,
                        vh: job.vh,
                        sc: job.sc,
                        view: job.view.clone(),
                    };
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

#[cfg(test)]
mod tests {
    use super::*;

    fn job(seq: u64) -> Job {
        let page = Arc::new(Page { dom: vec![], list: vec![], url: String::new() });
        Job { seq, gen: 0, page, vw: 1.0, vh: 1.0, sc: 1.0, view: View::default() }
    }

    #[test]
    fn stale_retry_does_not_replace_newer_page() {
        // задание новой страницы (11) стоит в очереди, а повтор старой (10) пришёл после него
        let (tx, rx) = channel::<Job>();
        tx.send(job(11)).unwrap();
        tx.send(job(10)).unwrap();
        let first = rx.recv().unwrap();
        assert_eq!(newest(first, &rx).seq, 11);
    }

    #[test]
    fn retry_of_newest_page_is_taken() {
        // повтор текущей страницы (тот же номер, но с размерами картинок) берём
        let (tx, rx) = channel::<Job>();
        tx.send(job(11)).unwrap();
        tx.send(job(11)).unwrap();
        tx.send(job(12)).unwrap();
        let first = rx.recv().unwrap();
        assert_eq!(newest(first, &rx).seq, 12);
    }
}
