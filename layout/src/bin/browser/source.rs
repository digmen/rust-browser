//! «Источник страницы»: всё, что окну нужно от того, кто держит живую страницу.
//!
//! Сейчас источник — процесс движка с текстовой трубой (`engine::PipeSource`). Окно знает
//! только этот интерфейс: загрузить адрес, получать кадры и ход загрузки, отправлять ввод.
//! Когда слой страницы станет библиотекой без трубы, достаточно написать новую реализацию
//! `PageSource` и подставить её в `open`; остальное окно не меняется.
use crate::protocol::Progress;
use layout::Page;

/// Ввод пользователя и ход времени, которые окно отдаёт странице.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Click {
        jid: u32,
        x: f32,
        y: f32,
    },
    /// мышь над элементом (страница получает mouseover/mouseenter/mouseout/mouseleave)
    Hover {
        jid: u32,
        x: f32,
        y: f32,
    },
    Scroll(f32),
    /// прошло столько миллисекунд (таймеры и анимации страницы)
    Tick(u32),
    Type(String),
    Key(String),
    Eval(String),
}

impl Command {
    /// Две такие команды подряд можно заменить последней (важна только свежая прокрутка/позиция мыши).
    pub fn replaces(&self, older: &Command) -> bool {
        matches!(
            (self, older),
            (Command::Scroll(_), Command::Scroll(_)) | (Command::Hover { .. }, Command::Hover { .. })
        )
    }
}

/// Кадр страницы, готовый для раскладки: дерево разобрано, стили скачаны.
pub struct Frame {
    pub page: Page,
    pub title: String,
    pub url: String,
    /// переходы, которые страница запросила; «reload» — перезагрузка
    pub nav: Vec<String>,
}

/// То, что источник сообщает окну (из любого потока).
pub enum Event {
    Frame(Frame),
    /// команда выполнена, источник готов к следующей
    Done,
    Prog(Progress),
    /// источник закончил работу: завершился или упал
    Gone,
}

pub trait PageSource {
    /// Отдаёт ввод странице (если она занята, ставит в очередь).
    fn submit(&mut self, cmd: Command);
    /// Вызывается из цикла окна: передаёт накопленное, новую позицию прокрутки и ход времени.
    fn pump(&mut self, scroll: f32);
    /// Источник ответил на команду (или прислал первый кадр): можно слать следующую.
    fn set_idle(&mut self);
    /// Код завершения, если источник уже закончился.
    fn exit_code(&mut self) -> Option<i32>;
    /// Источник ещё выполняет отправленную команду.
    fn is_busy(&self) -> bool;
    /// Через сколько пора сделать следующий ход времени (None — не нужен или источник занят).
    fn next_wake(&self) -> Option<std::time::Duration> {
        None
    }
}

/// Открывает страницу. `sink` вызывается из потока источника для каждого события.
/// Локальный текст и картинку показываем сами, без движка. Если движок не запустился,
/// возвращается `Err`: окно покажет страницу ошибки (см. `error_frame`).
/// Тело отправки формы методом POST: тип тела и сами данные.
#[derive(Clone, Debug, PartialEq)]
pub struct Post {
    pub ctype: String,
    pub body: String,
}

/// Переход, который запросила страница: строка из движка. Обычный адрес, либо
/// «POST», адрес, тип тела и тело (каждое с новой строки; тело идёт до конца строки).
pub fn parse_nav(s: &str) -> (String, Option<Post>) {
    let mut it = s.splitn(4, '\n');
    if it.next() != Some("POST") {
        return (s.to_string(), None);
    }
    match (it.next(), it.next(), it.next()) {
        (Some(url), Some(ctype), Some(body)) => (url.to_string(), Some(Post { ctype: ctype.to_string(), body: body.to_string() })),
        _ => (s.to_string(), None),
    }
}

pub fn open(
    url: &str,
    viewport: (f64, f64),
    sink: impl Fn(Event) + Send + 'static,
    post: Option<&Post>,
) -> Result<Box<dyn PageSource>, String> {
    if post.is_none() {
        if let Some(f) = local_document(url) {
            sink(Event::Frame(f));
            return Ok(Box::new(Still));
        }
    }
    Ok(Box::new(crate::engine::PipeSource::start(url, viewport, sink, post)?))
}

/// Источник без движка: документ готов сразу, команды ему не нужны.
struct Still;

/// Пустой источник (страница ошибки открыта без движка): ничего не делает и не занят.
pub fn idle() -> Box<dyn PageSource> {
    Box::new(Still)
}

impl PageSource for Still {
    fn submit(&mut self, _cmd: Command) {}
    fn pump(&mut self, _scroll: f32) {}
    fn set_idle(&mut self) {}
    fn exit_code(&mut self) -> Option<i32> {
        None
    }
    fn is_busy(&self) -> bool {
        false
    }
}

/// Кадр из готового html (без движка и без сети, кроме картинок).
pub fn document_frame(url: &str, title: &str, html: &str) -> Frame {
    Frame {
        page: Page { dom: layout::html::parse(html), list: vec![], url: url.to_string() },
        title: title.to_string(),
        url: url.to_string(),
        nav: vec![],
    }
}

/// Страница ошибки: текст по-русски, адрес и причина. Окно показывает её вместо страницы,
/// которую не удалось открыть; история при этом не меняется.
pub fn error_frame(url: &str, reason: &str) -> Frame {
    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>Не удалось открыть страницу</title></head>\
         <body style=\"margin:0;padding:48px;font-family:sans-serif;color:#202124\">\
         <h1 style=\"font-size:26px;font-weight:normal;margin:0 0 16px\">Не удалось открыть страницу</h1>\
         <p style=\"margin:0 0 12px;color:#5f6368\">{}</p>\
         <p style=\"margin:0 0 12px;font-size:16px\"><b>Причина:</b> {}</p>\
         <p style=\"margin:0;color:#5f6368\">Проверьте адрес и подключение к интернету. Чтобы повторить, нажмите кнопку обновления в верхней панели или F5.</p>\
         </body></html>",
        esc(url),
        esc(reason)
    );
    document_frame(url, "Не удалось открыть страницу", &html)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Локальный текстовый файл или картинка: показываем их сами. `None` — файл (или адрес) отдаёт движок.
fn local_document(url: &str) -> Option<Frame> {
    let path = net::file_path(url)?;
    let mime = net::mime_of(&path);
    let text = mime.starts_with("text/plain") || mime == "application/json";
    if !text && !mime.starts_with("image/") {
        return None;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match net::request_checked("GET", url, &[], None) {
        Err(why) => Some(error_frame(url, &why)),
        Ok(r) if text => {
            let html = format!(
                "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{}</title></head>\
                 <body style=\"margin:8px\"><pre style=\"white-space:pre-wrap;margin:0;font-family:monospace\">{}</pre></body></html>",
                esc(&name),
                esc(&r.text())
            );
            Some(document_frame(url, &name, &html))
        }
        Ok(_) => {
            // картинку грузит окно по адресу file://, как и картинки страницы (путь без процентов)
            let src = format!("file://{}", path.display());
            let html = format!(
                "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>{}</title></head>\
                 <body style=\"margin:0;background:#525659\"><img src=\"{}\"></body></html>",
                esc(&name),
                esc(&src)
            );
            Some(document_frame(url, &name, &html))
        }
    }
}
