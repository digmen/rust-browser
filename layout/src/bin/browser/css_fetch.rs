//! Таблицы стилей страницы: `<link rel=stylesheet>` скачиваются (один раз, параллельно)
//! и кладутся файлами в кэш, откуда их читает раскладка.
use crate::url::resolve;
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
pub fn stylesheets(
    dom: &[Node],
    page_url: &str,
    have: &mut HashMap<String, String>,
) -> Vec<(String, String)> {
    let dir = crate::data_dir().join("net").join("css");
    let _ = std::fs::create_dir_all(&dir);

    let links: Vec<(&str, String)> = dom
        .iter()
        .filter(|n| n.tag == "link" && n.attr("rel").is_some_and(|r| r.contains("stylesheet")))
        .filter_map(|n| n.attr("href"))
        .map(|h| (h, resolve(page_url, h)))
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

    links
        .into_iter()
        .map(|(href, url)| (href.to_string(), have[&url].clone()))
        .collect()
}

/// Раскладка не знает `:hover`, а движок помечает элементы под мышью атрибутом `data-hover`
/// (сам элемент и его предки, как настоящее наведение). Поэтому `:hover` в правилах
/// заменяется на `[data-hover]`. Медиа-условия `(hover: hover)` не трогаем.
pub fn hover_shim(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(i) = rest.find(":hover") {
        let before = &rest[..i];
        out.push_str(before);
        let media_feature = before.ends_with("hover") || before.ends_with("hover ");
        out.push_str(if media_feature {
            ":hover"
        } else {
            "[data-hover]"
        });
        rest = &rest[i + ":hover".len()..];
    }
    out.push_str(rest);
    out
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
                    let css = String::from_utf8_lossy(&r.body);
                    let _ = std::fs::write(file, hover_shim(&css));
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::hover_shim;

    #[test]
    fn hover_becomes_attribute() {
        assert_eq!(
            hover_shim(".m:hover .s{display:block}"),
            ".m[data-hover] .s{display:block}"
        );
        assert_eq!(
            hover_shim("a:hover,a:focus{x:y}"),
            "a[data-hover],a:focus{x:y}"
        );
        assert_eq!(
            hover_shim("@media (hover:hover){a{x:y}}"),
            "@media (hover:hover){a{x:y}}"
        );
        assert_eq!(
            hover_shim("@media (any-hover: hover){a:hover{x:y}}"),
            "@media (any-hover: hover){a[data-hover]{x:y}}"
        );
    }
}
