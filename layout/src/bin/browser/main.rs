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
//!   report_json  машинный отчёт `--report-json файл.json` (флаги --viewport, --dpr, --fonts, --selector)
mod addressbar;
mod app;
mod clipboard;
mod css_fetch;
mod engine;
mod fonts;
mod geometry;
mod images;
mod input;
mod loadbar;
mod memstat;
mod overlay;
mod protocol;
mod report_json;
mod scenebuild;
mod selectmenu;
mod source;
mod testmode;
mod testreport;
mod toolbar;
mod url;
mod webfonts;

use std::path::PathBuf;

#[global_allocator]
static GLOBAL: memstat::Counting = memstat::Counting;
use std::sync::atomic::{AtomicU32, Ordering};
use winit::event_loop::EventLoop;

/// Размер окна и область просмотра страницы (css-пикселей).
pub const VIEWPORT: (f64, f64) = (1280.0, 800.0);

// Размер окна и масштаб режима `--test` (флаги --viewport, --dpr); 0 — не задано, берётся VIEWPORT и 1.0.
static TEST_W: AtomicU32 = AtomicU32::new(0);
static TEST_H: AtomicU32 = AtomicU32::new(0);
static TEST_DPR: AtomicU32 = AtomicU32::new(0);

/// Задаёт размер области просмотра (css-пиксели) и dpr для режима `--test`.
pub fn set_test_view(w: u32, h: u32, dpr: f32) {
    TEST_W.store(w, Ordering::Relaxed);
    TEST_H.store(h, Ordering::Relaxed);
    TEST_DPR.store(dpr.to_bits(), Ordering::Relaxed);
}

/// Область просмотра для режима `--test`: заданная флагом `--viewport` или `VIEWPORT`.
pub fn viewport() -> (f64, f64) {
    match (TEST_W.load(Ordering::Relaxed), TEST_H.load(Ordering::Relaxed)) {
        (w, h) if w > 0 && h > 0 => (w as f64, h as f64),
        _ => VIEWPORT,
    }
}

/// Масштаб экрана для режима `--test`: флаг `--dpr` или 1.
pub fn test_dpr() -> f32 {
    match f32::from_bits(TEST_DPR.load(Ordering::Relaxed)) {
        d if d > 0.0 => d,
        _ => 1.0,
    }
}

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
    memstat::init();
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("--test") {
        match args.get(2) {
            Some(url) => match report_json::Opts::parse(&args[3..]) {
                Ok((opts, actions)) => testmode::run(url, actions, opts),
                Err(e) => fail(&e),
            },
            None => eprintln!("использование: browser --test <адрес> [click:x,y text:… hover:x,y scroll:y wait:мс type:… key:… eval:… nav:адрес back forward reload] [--report-json файл.json --viewport ШxВ --dpr N --fonts bundled --selector css]"),
        }
        return;
    }
    // постоянные куки живут между запусками (в режиме --test диск не трогаем)
    net::cookies::use_disk();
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
