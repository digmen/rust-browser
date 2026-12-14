//! Браузер: окно + живая страница.
//!
//! Страницу держит источник (`source`): сейчас это процесс движка jsvm в режиме `--serve`,
//! который присылает кадры (дерево страницы) и принимает щелчки, прокрутку и ход времени.
//! Окно строит раскладку кадра и рисует её.
//!
//! Модули:
//!   app      окно winit: события, состояние страницы, рисование кадра
//!   toolbar  полоса сверху: кнопки назад/вперёд/обновить и адресная строка (рисование, что под мышью)
//!   addressbar  правка текста адреса: курсор, выделение, вставка (без окна, с тестами)
//!   clipboard   буфер обмена (pbpaste/pbcopy)
//!   source   интерфейс «источник страницы» (подменяемый)
//!   engine   источник через процесс jsvm и текстовую трубу
//!   protocol текст протокола: разбор ответов движка, строки команд
//!   input    ввод: поля, клавиши, элемент под курсором
//!   loadbar  полоса загрузки
//!   overlay  сообщение поверх страницы (загрузка, ошибка)
//!   css_fetch / images / fonts  загрузка стилей, картинок, шрифтов
//!   url      разбор введённого адреса (адрес или поиск), мелкие операции с адресами
//!   testmode проверка без окна: `browser --test <адрес> [действия]`
mod addressbar;
mod app;
mod clipboard;
mod css_fetch;
mod engine;
mod fonts;
mod images;
mod input;
mod loadbar;
mod overlay;
mod protocol;
mod scenebuild;
mod selectmenu;
mod source;
mod testmode;
mod testreport;
mod toolbar;
mod url;
mod webfonts;

use std::path::PathBuf;
use winit::event_loop::EventLoop;

/// Размер окна и область просмотра страницы (css-пикселей).
pub const VIEWPORT: (f64, f64) = (1280.0, 800.0);

/// Папка данных браузера (кэш сети, шрифты, журнал движка, профиль загрузки).
/// Сеть хранит свой кэш в её подпапке `net`.
pub fn data_dir() -> PathBuf {
    let net = net::cache_dir();
    net.parent().map(PathBuf::from).unwrap_or(net)
}

/// Сообщает об ошибке запуска по-русски и выходит с кодом 1.
fn fail(msg: &str) {
    eprintln!("ОШИБКА: {msg}");
    std::process::exit(1);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("--test") {
        match args.get(2) {
            Some(url) => testmode::run(url, args[3..].to_vec()),
            None => eprintln!("использование: browser --test <адрес> [click:x,y text:… hover:x,y scroll:y wait:мс type:… key:… eval:… nav:адрес back forward reload]"),
        }
        return;
    }
    // как в адресной строке: можно написать и «example.com», и слова для поиска
    let url = args.get(1).map(|a| url::from_input(a)).filter(|u| !u.is_empty());
    let url = url.unwrap_or_else(|| "https://www.youtube.com/".into());
    let faces = match fonts::Typefaces::load() {
        Ok(f) => f,
        Err(e) => return fail(&e),
    };
    let event_loop = match EventLoop::<app::Ev>::with_user_event().build() {
        Ok(l) => l,
        Err(e) => return fail(&format!("не удалось подготовить окно: {e}")),
    };
    let mut app = app::App::new(event_loop.create_proxy(), url, faces);
    if let Err(e) = event_loop.run_app(&mut app) {
        fail(&format!("окно закрылось с ошибкой: {e}"));
    }
}
