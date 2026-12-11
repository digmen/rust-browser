# Версии и этапы

Номер версии устроен как `0.1.0-alpha.1`: сначала **этап**, потом номер внутри этапа.

| Этап | Номера | Что значит | Когда переходим дальше |
|---|---|---|---|
| **alpha**: зарождение | `0.x.y-alpha.N` | Идёт исследование. Внутреннее устройство, формат сжатых команд и запуск могут поменяться в любой момент. Работает только то, что проверено опытами. | Переход в beta, когда выполнено всё из списка ниже |
| **beta**: устойчивые варианты | `0.x.y-beta.N` | Основное работает и не ломается от выпуска к выпуску. Формат сжатых команд меняется только с записью в журнале. Ищем и чиним ошибки. | Переход в релиз, когда выполнено всё из списка ниже |
| **релиз**: рабочий вариант | `1.0.0`, потом `1.x.y` | Браузер можно запустить и пользоваться им по инструкции из README. | — |

## Условие перехода alpha → beta

- Все 86 скриптов YouTube исполняются до конца без падений.
- Есть объекты браузера: `window`, `document`, дерево страницы, события, сеть.
- Главная страница YouTube открывается и отрисовывается.
- Все проверки сверки с Node.js и Chrome проходят.

## Условие перехода beta → релиз

- Видео на YouTube открывается и проигрывается.
- Поиск, переходы между страницами и прокрутка работают как в Chrome.
- Посторонний человек запускает браузер по инструкции без помощи автора.

## Как растут номера

- Внутри этапа: заметная веха (новая часть языка, новый объект браузера, большой выигрыш в скорости или памяти) → следующий номер: `alpha.1` → `alpha.2`.
- Средняя цифра (`0.1` → `0.2`) растёт, когда меняется формат сжатых команд и старые сжатые файлы больше не читаются.
- Каждая версия получает метку `vX.Y.Z-...` в git, выпуск на странице GitHub Releases и запись в [CHANGELOG.md](CHANGELOG.md).
- Выпуски alpha и beta на GitHub помечены как «Pre-release».

---

## Versioning (English)

Versions look like `0.1.0-alpha.1`. **alpha** (`0.x.y-alpha.N`): early research, anything may change. **beta** (`0.x.y-beta.N`): stable variants, the core works and stays working between releases. **release** (`1.0.0`+): a working browser usable from the README instructions.

alpha → beta: all 86 YouTube scripts run to completion; `window`, `document`, DOM, events and networking exist; the YouTube home page opens and renders; all Node.js/Chrome comparison checks pass.
beta → release: YouTube videos play; search, navigation and scrolling work as in Chrome; a newcomer can run it from the instructions alone.
