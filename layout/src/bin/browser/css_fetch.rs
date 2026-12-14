//! Таблицы стилей страницы: `<link rel=stylesheet>` скачиваются (один раз, параллельно)
//! и кладутся файлами в кэш, откуда их читает раскладка.
use layout::html::Node;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Сколько файлов качается одновременно.
const PARALLEL: usize = 8;

/// Возвращает пары (href из страницы, путь к файлу). `have` помнит уже обработанные адреса,
/// чтобы следующие кадры той же страницы не качали стили заново.
pub fn stylesheets(dom: &[Node], page_url: &str, have: &mut HashMap<String, String>) -> Vec<(String, String)> {
    let dir = crate::data_dir().join("net").join("css");
    let _ = std::fs::create_dir_all(&dir);

    let links: Vec<(&str, String)> = dom
        .iter()
        .filter(|n| n.tag == "link" && n.attr("rel").is_some_and(|r| r.contains("stylesheet")))
        .filter_map(|n| n.attr("href"))
        // адрес страницы без пути (`https://хост`) общий resolve из url.rs склеивает неверно, поэтому берём разбор адресов картинок
        .filter_map(|h| Some((h, layout::paint::resolve(page_url, h)?)))
        .collect();

    // новые адреса: файл есть в кэше — берём его, иначе скачиваем
    let mut missing: Vec<(String, PathBuf)> = vec![];
    for (_, url) in &links {
        if have.contains_key(url) {
            continue;
        }
        let file = dir.join(format!("{:016x}.h.css", hash(url)));
        if !file.is_file() {
            missing.push((url.clone(), file.clone()));
        }
        have.insert(url.clone(), file.to_string_lossy().into_owned());
    }
    download_all(&missing);

    links.into_iter().map(|(href, url)| (href.to_string(), have[&url].clone())).collect()
}

fn hash(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Параллельная загрузка: PARALLEL потоков берут адреса по очереди.
fn download_all(items: &[(String, PathBuf)]) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..PARALLEL.min(items.len()) {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((url, file)) = items.get(i) else {
                    return;
                };
                if let Some(r) = net::get(url).filter(|r| r.status < 400) {
                    // в кэш пишем уже декодированный текст (UTF-8), чтобы последующее чтение не гадало кодировку
                    let css = r.css_text();
                    let _ = std::fs::write(file, css.as_bytes());
                }
            });
        }
    });
}
