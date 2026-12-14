//! Шрифты окна: Roboto (как у YouTube), нет сети — системный Arial.
use ab_glyph::FontVec;
use layout::layout::Fonts;
use layout::paint::Glyphs;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const ARIAL: &str = "/System/Library/Fonts/Supplemental/Arial.ttf";
const ARIAL_BOLD: &str = "/System/Library/Fonts/Supplemental/Arial Bold.ttf";

/// Roboto 2 (Apache-2.0, см. THIRD_PARTY.md и `layout/tests/fonts/LICENSE-Roboto-Apache-2.0.txt`), вшито в бинарник.
/// Roboto-Bold.ttf не вшит: окно рисует «полужирный» через Medium, лишние 0,5 МБ в памяти не нужны.
static ROBOTO_REGULAR: &[u8] = include_bytes!("../../../tests/fonts/Roboto-Regular.ttf");
static ROBOTO_MEDIUM: &[u8] = include_bytes!("../../../tests/fonts/Roboto-Medium.ttf");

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

    /// Шрифты Roboto 2 (Apache-2.0), вшитые в бинарник: одинаковые на любой машине, без интернета и без исходников рядом.
    /// Для `--fonts bundled`. Обычный и «полужирный» (Medium, как у окна). Если задана переменная `LAYOUT_FONT_DIR`,
    /// файлы `Roboto-Regular.ttf` и `Roboto-Medium.ttf` берутся из этой папки (для опытов), иначе — вшитые.
    pub fn load_bundled() -> Result<Typefaces, String> {
        match std::env::var_os("LAYOUT_FONT_DIR") {
            Some(d) => {
                let dir = PathBuf::from(d);
                let p = |n: &str| dir.join(n).display().to_string();
                Self::from_paths(p("Roboto-Regular.ttf"), p("Roboto-Medium.ttf"))
            }
            None => Self::from_embedded(),
        }
    }

    /// Вшитые Roboto-Regular и Roboto-Medium: файлы не читаются.
    pub fn from_embedded() -> Result<Typefaces, String> {
        let face =
            |b: &[u8], n: &str| FontVec::try_from_vec(b.to_vec()).map_err(|_| format!("вшитый шрифт {n} повреждён"));
        Ok(Typefaces {
            metrics: Fonts::from_bytes(ROBOTO_REGULAR, ROBOTO_MEDIUM)?,
            regular: face(ROBOTO_REGULAR, "Roboto-Regular")?,
            bold: face(ROBOTO_MEDIUM, "Roboto-Medium")?,
            glyphs: HashMap::new(),
            regular_path: "вшито: Roboto-Regular.ttf".into(),
            bold_path: "вшито: Roboto-Medium.ttf".into(),
        })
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

#[cfg(test)]
mod tests {
    use super::*;
    use ab_glyph::Font;

    /// Вшитый набор разбирается из байтов (без файлов и без сети): обе гарнитуры на месте, это именно Roboto 400 и 500.
    #[test]
    fn embedded_roboto_parses_from_bytes() {
        assert!(
            ROBOTO_REGULAR.len() > 400_000 && ROBOTO_REGULAR.len() < 700_000,
            "размер Regular: {}",
            ROBOTO_REGULAR.len()
        );
        assert!(
            ROBOTO_MEDIUM.len() > 400_000 && ROBOTO_MEDIUM.len() < 700_000,
            "размер Medium: {}",
            ROBOTO_MEDIUM.len()
        );
        let weight = |b: &[u8]| ttf_parser::Face::parse(b, 0).expect("TrueType из вшитых байтов").weight().to_number();
        assert_eq!(weight(ROBOTO_REGULAR), 400);
        assert_eq!(weight(ROBOTO_MEDIUM), 500);
        let faces = Typefaces::from_embedded().expect("вшитые шрифты");
        // кириллица и латиница есть в обоих лицах: глиф не «пустой»
        for font in [&faces.regular, &faces.bold] {
            assert_ne!(font.glyph_id('A').0, 0);
            assert_ne!(font.glyph_id('Ж').0, 0);
        }
        // метрики раскладки построены из тех же байтов
        assert!(faces.metrics.width("Hello", 16.0, false) > 20.0);
        assert!(faces.metrics.width("Hello", 16.0, true) > 20.0);
        assert!(faces.regular_path.starts_with("вшито"), "путь для отчёта: {}", faces.regular_path);
    }
}
