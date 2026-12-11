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
            (Command::Scroll(_), Command::Scroll(_))
                | (Command::Hover { .. }, Command::Hover { .. })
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
}

/// Открывает страницу. `sink` вызывается из потока источника для каждого события.
pub fn open(
    url: &str,
    viewport: (f64, f64),
    sink: impl Fn(Event) + Send + 'static,
) -> Result<Box<dyn PageSource>, String> {
    Ok(Box::new(crate::engine::PipeSource::start(
        url, viewport, sink,
    )?))
}
