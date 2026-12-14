//! Шрифты окна: Roboto (как у YouTube), нет сети — системный Arial.
use ab_glyph::FontVec;
use layout::layout::Fonts;
use layout::paint::Glyphs;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const ARIAL: &str = "/System/Library/Fonts/Supplemental/Arial.ttf";
const ARIAL_BOLD: &str = "/System/Library/Fonts/Supplemental/Arial Bold.ttf";

/// Всё, что нужно для измерения и рисования текста.
pub struct Typefaces {
    /// метрики для раскладки
    pub metrics: Fonts,
    pub regular: FontVec,
    pub bold: FontVec,
    /// растровые буквы, нарисованные ранее
    pub glyphs: Glyphs,
    /// путь к обычному шрифту (для отчётов)
    pub regular_path: String,
    pub bold_path: String,
}

impl Typefaces {
    /// Загружает шрифты. Ошибка — готовая фраза для человека (нет файла шрифта).
    pub fn load() -> Result<Typefaces, String> {
        let (reg, bold) = font_paths();
        Self::from_paths(reg, bold)
    }

    /// Шрифты из репозитория (`layout/tests/fonts`, Roboto 2, Apache-2.0): одинаковые на любой машине, для `--fonts bundled`.
    /// Обычный и «полужирный» (Medium, как у окна) берутся оттуда же. Папку можно задать переменной `LAYOUT_FONT_DIR`.
    pub fn load_bundled() -> Result<Typefaces, String> {
        let dir = bundled_dir();
        let p = |n: &str| dir.join(n).display().to_string();
        Self::from_paths(p("Roboto-Regular.ttf"), p("Roboto-Medium.ttf"))
    }

    fn from_paths(reg: String, bold: String) -> Result<Typefaces, String> {
        let read = |p: &str| -> Result<FontVec, String> {
            let bytes = std::fs::read(p).map_err(|e| {
                format!(
                    "не найден шрифт {p} ({e}). Нужен интернет при первом запуске (скачивается Roboto) \
                     или системный Arial в /System/Library/Fonts/Supplemental"
                )
            })?;
            FontVec::try_from_vec(bytes).map_err(|_| format!("файл шрифта {p} повреждён"))
        };
        let (regular, bold_face) = (read(&reg)?, read(&bold)?);
        Ok(Typefaces {
            metrics: Fonts::from_files(&reg, &bold),
            regular,
            bold: bold_face,
            glyphs: HashMap::new(),
            regular_path: reg,
            bold_path: bold,
        })
    }
}

/// Папка шрифтов из репозитория: `LAYOUT_FONT_DIR` или `layout/tests/fonts` рядом с исходниками.
pub fn bundled_dir() -> PathBuf {
    match std::env::var_os("LAYOUT_FONT_DIR") {
        Some(d) => PathBuf::from(d),
        None => Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fonts"),
    }
}

fn fonts_dir() -> PathBuf {
    crate::data_dir().join("fonts")
}

/// Файл на месте и не пустой.
fn present(p: &Path) -> bool {
    std::fs::metadata(p).map(|m| m.len() > 10000).unwrap_or(false)
}

/// Пути к обычному и полужирному шрифтам. Roboto при первом запуске скачивается с Google Fonts.
fn font_paths() -> (String, String) {
    let dir = fonts_dir();
    let (regular, bold) = (dir.join("Roboto-400.ttf"), dir.join("Roboto-500.ttf"));
    if !(present(&regular) && present(&bold)) {
        download(&dir, &regular, &bold);
    }
    let usable =
        present(&regular) && present(&bold) && std::fs::read(&regular).is_ok_and(|b| FontVec::try_from_vec(b).is_ok());
    if usable {
        (regular.display().to_string(), bold.display().to_string())
    } else {
        (ARIAL.into(), ARIAL_BOLD.into())
    }
}

/// Google Fonts отдаёт TTF только «старым» браузерам, поэтому запрос идёт с простой строкой User-Agent.
fn download(dir: &Path, regular: &Path, bold: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let Some(css) = net::get_ua("https://fonts.googleapis.com/css2?family=Roboto:wght@400;500", "Mozilla/5.0") else {
        return;
    };
    let css = css.css_text();
    for block in css.split("@font-face").skip(1) {
        let weight = block.split("font-weight:").nth(1).and_then(|x| x.trim().split(';').next()).unwrap_or("").trim();
        let Some(url) = block.split("url(").nth(1).and_then(|x| x.split(')').next()) else {
            continue;
        };
        let dst = match weight {
            "400" => regular,
            "500" => bold,
            _ => continue,
        };
        if let Some(f) = net::get(url.trim_matches(['\'', '"'])).filter(|f| f.status == 200) {
            let _ = std::fs::write(dst, &f.body);
        }
    }
}
