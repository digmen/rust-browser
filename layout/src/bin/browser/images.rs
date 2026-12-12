//! Загрузка картинок страницы: несколько потоков берут адреса из общей очереди.
use layout::paint::{load_img, Img, Scene};
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

const WORKERS: usize = 6;

pub struct ImageLoader {
    queue: Sender<String>,
    /// адреса, которые уже поставлены в очередь (повторно не качаем)
    asked: HashSet<String>,
}

impl ImageLoader {
    /// `on_loaded` вызывается из потока загрузки: адрес и картинка (`None` — не скачалась или не раскодировалась).
    pub fn new(on_loaded: impl Fn(String, Option<Img>) + Send + Sync + 'static) -> ImageLoader {
        let (tx, rx) = channel::<String>();
        let rx: Arc<Mutex<Receiver<String>>> = Arc::new(Mutex::new(rx));
        let on_loaded = Arc::new(on_loaded);
        for _ in 0..WORKERS {
            let (rx, on_loaded) = (rx.clone(), on_loaded.clone());
            std::thread::spawn(move || loop {
                // замок держится только пока ждём адрес; закачка идёт уже без него
                let Ok(url) = rx.lock().unwrap().recv() else {
                    return;
                };
                let img = load_img(&url);
                on_loaded(url, img);
            });
        }
        ImageLoader {
            queue: tx,
            asked: HashSet::new(),
        }
    }

    /// Ставит в очередь картинки сцены, которых ещё не просили: сначала те, что ближе к верху страницы.
    pub fn request_scene(&mut self, scene: &Scene) {
        let mut want: Vec<(f32, &String)> = scene
            .items
            .iter()
            .filter_map(|x| x.2.src.as_ref().map(|u| (x.2.r.y, u)))
            .filter(|(_, u)| !self.asked.contains(*u))
            .collect();
        want.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, url) in want {
            if self.asked.insert(url.clone()) {
                let _ = self.queue.send(url.clone());
            }
        }
    }
}
