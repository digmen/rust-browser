//! Проверка без окна: `browser --test <адрес> [действия…]`.
//!
//! Действия выполняются по порядку, после каждого печатается состояние страницы:
//!   click:x,y   text:Подстрока   hover:x,y   scroll:y   wait:мс   type:текст   key:Имя   eval:js
//!   nav:адрес   (разбор как в адресной строке: адрес или поиск)   back   forward   reload
//! Отладочные переменные окружения: PROG_DBG, BAR_DBG, BOX_DBG, PIX_DBG, IMG_DBG, TEXT_DBG, SVG_ASCII.
use crate::fonts::Typefaces;
use crate::input;
use crate::selectmenu;
use crate::loadbar::{draw_bar, Load, LOADING_COLOR};
use crate::protocol::Progress;
use crate::source::{self, Command, Event, PageSource};
use crate::testreport::show;
use crate::report_json;
use layout::paint::{Canvas, Scene, View};
use std::collections::HashMap;
use layout::Page;
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

fn dbg(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

pub fn run(url: &str, actions: Vec<String>, opts: report_json::Opts) {
    let t0 = Instant::now();
    // размер окна и dpr флагов --viewport и --dpr действуют на весь режим
    opts.apply();
    // картинки не качаются заново при каждой отрисовке (см. layout::paint::keep_loaded_bytes)
    layout::paint::keep_loaded_bytes(true);
    let loaded = if opts.bundled { Typefaces::load_bundled() } else { Typefaces::load() };
    let mut faces = match loaded {
        Ok(f) => f,
        Err(e) => {
            println!("{e}");
            return;
        }
    };
    println!("шрифт: {}", faces.regular_path);
    let (mut src, mut rx, mut page, asked) = open_page(url, &mut faces, t0);
    let mut scroll = 0.0f32;
    // прокрутка блоков с overflow (узел → смещение): колесо над ними (wheel:x,y,d)
    let mut boxes: HashMap<usize, f32> = HashMap::new();
    let mut scene = show(&page, &mut faces, &View { scroll, boxes: boxes.clone() });
    // история переходов, как у окна: назад, вперёд, обновить
    let mut current = if page.url.is_empty() { url.to_string() } else { page.url.clone() };
    // запись: адрес и прокрутка, с которой с него ушли (как у окна)
    let mut history: Vec<(String, f32)> = vec![];
    let mut forward: Vec<(String, f32)> = vec![];
    let mut restore = 0.0f32;
    // переходы страницы подряд с последнего действия пользователя (предел и защита от петли, как у окна)
    let mut chain: Vec<String> = vec![];
    let mut queue: VecDeque<String> = actions.into();
    // отчёт снимается после всех действий, когда страница «готова» (сеть и дерево успокоились)
    if opts.report.is_some() {
        queue.push_back(READY.to_string());
    }
    if let Some(n) = asked {
        queue.push_front(format!("auto:{n}"));
    }
    while let Some(action) = queue.pop_front() {
        if action == READY {
            let mut asked = None;
            wait_ready(&rx, &mut *src, &mut page, t0, &mut asked);
            // страница могла сменить адрес сама (ссылка, history.pushState): строка адреса следует за ней
            if !page.url.is_empty() && page.url != current {
                history.push((std::mem::replace(&mut current, page.url.clone()), scroll));
                forward.clear();
                println!("адресная строка: {current}");
            }
            scene = show(&page, &mut faces, &View { scroll, boxes: boxes.clone() });
            if let Some(n) = asked {
                // страница ушла дальше: выполняем переход и ждём готовности уже там
                queue.push_front(format!("auto:{n}"));
                queue.push_back(READY.to_string());
            }
            continue;
        }
        let user_action = action == "back"
            || action == "forward"
            || action == "reload"
            || ["nav:", "click:", "text:", "key:", "pick:"].iter().any(|p| action.starts_with(p));
        if user_action {
            chain.clear();
        }
        let target = if let Some(typed) = action.strip_prefix("nav:") {
            // адрес из строки (как в адресной строке): «#…» и «?…» — относительно открытой страницы
            let u = crate::url::from_input_on(&current, typed);
            if u.is_empty() {
                println!("переход: пустой адрес");
                continue;
            }
            println!("переход: «{typed}» → {u}");
            if u != current && u.split('#').next() == current.split('#').next() {
                // тот же документ, меняется только фрагмент: страницу не грузим, прокручиваем к якорю
                history.push((current.clone(), scroll));
                forward.clear();
                current = u.clone();
                println!("адресная строка: {current}");
                if let Some(frag) = u.split_once('#').map(|x| x.1.to_string()).filter(|f| !f.is_empty()) {
                    if let Some(y) = anchor_scroll(&frag, &page, &scene) {
                        scroll = y;
                    }
                } else {
                    scroll = 0.0;
                }
                scene = show(&page, &mut faces, &View { scroll, boxes: boxes.clone() });
                continue;
            }
            if u != current {
                history.push((current.clone(), scroll));
                forward.clear();
            }
            restore = 0.0;
            Some(u)
        } else if let Some(raw) = action.strip_prefix("auto:") {
            // страница сама перешла (скрипт или мета-обновление): как у окна, с пределом и защитой от петли;
            // «=» — замена записи истории (location.replace), новой записи нет
            let (replace, n) = crate::url::nav_request(raw);
            // отправка формы (POST) приходит со всем телом; для проверок берём только адрес
            let (nu, _) = source::parse_nav(n);
            let nu = nu.as_str();
            if !crate::url::openable(nu) {
                println!("переход на {nu} окно не открывает");
                continue;
            }
            if let Some(why) = crate::url::chain_problem(&chain, &current, nu) {
                println!("переход на {nu} остановлен: {why}");
                (src, rx, page) = failed(nu, &why);
                scene = show(&page, &mut faces, &View { scroll, boxes: boxes.clone() });
                continue;
            }
            chain.push(nu.to_string());
            if !replace {
                history.push((current.clone(), scroll));
                forward.clear();
            }
            restore = 0.0;
            println!("страница сама переходит{}: {nu}", if replace { " (замена записи)" } else { "" });
            Some(n.to_string())
        } else if action == "back" {
            let Some((u, y)) = history.pop() else {
                println!("назад: истории нет");
                continue;
            };
            forward.push((current.clone(), scroll));
            println!("назад: {u}");
            restore = y;
            Some(u)
        } else if action == "forward" {
            let Some((u, y)) = forward.pop() else {
                println!("вперёд: истории нет");
                continue;
            };
            history.push((current.clone(), scroll));
            restore = y;
            println!("вперёд: {u}");
            Some(u)
        } else if action == "reload" {
            println!("обновить: {current}");
            restore = scroll;
            Some(current.clone())
        } else {
            None
        };
        if let Some(u) = target {
            // прежний движок закрывается до запуска нового, как в окне
            drop(src);
            let (s, r, p, asked) = open_page(&u, &mut faces, t0);
            src = s;
            rx = r;
            page = p;
            scroll = restore;
            current = if page.url.is_empty() { u } else { page.url.clone() };
            println!("адресная строка: {current}");
            scene = show(&page, &mut faces, &View { scroll, boxes: boxes.clone() });
            if let Some(n) = asked {
                queue.push_front(format!("auto:{n}"));
            }
            continue;
        }
        let action = match action.strip_prefix("text:") {
            Some(t) => match click_on_text(&scene, t, scroll) {
                Some(a) => a,
                None => {
                    println!("текст «{t}» не найден");
                    continue;
                }
            },
            None => action,
        };
        if let Some(arg) = action.strip_prefix("wheel:") {
            let v: Vec<f32> = arg.split(',').filter_map(|p| p.trim().parse().ok()).collect();
            if v.len() == 3 {
                let (x, y, d) = (v[0], v[1], v[2]);
                match scene.wheel(x, y, scroll, d) {
                    Some((n, next)) => {
                        boxes.insert(n, next);
                        println!("колесо {x},{y}: блок {n} прокрутка {next:.0}");
                    }
                    None => {
                        scroll = (scroll + d).clamp(0.0, (scene.h - crate::viewport().1 as f32).max(0.0));
                        println!("колесо {x},{y}: страница {scroll:.0}");
                    }
                }
                scene = show(&page, &mut faces, &View { scroll, boxes: boxes.clone() });
                continue;
            }
        }
        if !perform(&action, &mut *src, &page, &scene, &mut scroll) {
            continue;
        }
        let mut asked = None;
        // движок пропал или не ответил: страница остаётся как была, следующие действия идут дальше (как в окне)
        wait_done(&rx, &mut *src, &mut page, t0, &mut asked);
        // страница сама сменила адрес (ссылка, history.pushState): строка адреса следует за ней
        let moved = !page.url.is_empty() && page.url != current;
        if moved {
            history.push((std::mem::replace(&mut current, page.url.clone()), scroll));
            forward.clear();
            println!("адресная строка: {current}");
        }
        // щелчок по ссылке: движок просит перейти, окно открывает адрес (как nav:)
        if let Some(n) = asked {
            queue.push_front(format!("auto:{n}"));
            continue;
        }
        scene = show(&page, &mut faces, &View { scroll, boxes: boxes.clone() });
        // переход на якорь (#раздел): прокрутка к элементу, как в окне
        if let Some(frag) = current.split_once('#').map(|(_, f)| f.to_string()).filter(|f| moved && !f.is_empty()) {
            if let Some(y) = anchor_scroll(&frag, &page, &scene) {
                scroll = y;
                scene = show(&page, &mut faces, &View { scroll, boxes: boxes.clone() });
            }
        }
    }
    if opts.report.is_some() {
        if let Err(e) = report_json::finish(&opts, &page, &current, &mut faces) {
            eprintln!("ОШИБКА: {e}");
            std::process::exit(1);
        }
    }
}

/// Служебное действие очереди: дождаться, пока страница «готова» (его кладёт сам режим отчёта).
const READY: &str = "report:ready";

/// Шаг ожидания готовности и пределы правила «страница готова»: сеть тиха не меньше 1 с,
/// дерево не менялось не меньше 500 мс, всего не дольше 15 с от начала открытия.
const READY_STEP_MS: u64 = 250;
const NET_QUIET: Duration = Duration::from_secs(1);
const DOM_QUIET: Duration = Duration::from_millis(500);
const READY_LIMIT: Duration = Duration::from_secs(15);

/// Ждёт готовности страницы короткими шагами движка (таймеры и запросы страницы идут), потом возвращается.
/// Причина записывается в отчёт: «quiet», «timeout» или «gone».
fn wait_ready(
    rx: &Receiver<Event>,
    src: &mut dyn PageSource,
    page: &mut Page,
    t0: Instant,
    asked: &mut Option<String>,
) {
    loop {
        let step = Instant::now();
        let (net, dom) = report_json::quiet_for();
        if net >= NET_QUIET && dom >= DOM_QUIET {
            report_json::set_ready("quiet");
            return;
        }
        if report_json::since_open() >= READY_LIMIT {
            report_json::set_ready("timeout");
            return;
        }
        src.submit(Command::Tick(READY_STEP_MS as u32));
        if !wait_done(rx, src, page, t0, asked) {
            report_json::set_ready("gone");
            return;
        }
        if asked.is_some() {
            return;
        }
        // источник без движка отвечает сразу: шаг всё равно длится столько же, чтобы время шло
        let spent = step.elapsed();
        if spent < Duration::from_millis(READY_STEP_MS) {
            std::thread::sleep(Duration::from_millis(READY_STEP_MS) - spent);
        }
    }
}

/// Якорь (#раздел): прокрутка к элементу с таким id, как в окне. `None` — прокрутку не меняем.
fn anchor_scroll(frag: &str, page: &Page, scene: &Scene) -> Option<f32> {
    match page.dom.iter().position(|x| x.attr("id") == Some(frag)) {
        Some(n) => match scene.ids.iter().find(|(i, _)| *i == n) {
            Some((_, y)) => {
                println!("якорь #{frag}: прокрутка {y:.0}");
                Some(*y)
            }
            None => {
                println!("якорь #{frag}: у элемента нет места на странице");
                None
            }
        },
        None => {
            println!("якорь #{frag}: элемента нет");
            None
        }
    }
}

/// Страница ошибки вместо страницы, которую не удалось открыть (как у окна): движка нет,
/// адрес и история не меняются, следующие действия продолжаются.
fn failed(url: &str, reason: &str) -> (Box<dyn PageSource>, Receiver<Event>, Page) {
    println!("не удалось открыть {url}: {reason}");
    let (_tx, rx) = channel::<Event>();
    (source::idle(), rx, source::error_frame(url, reason).page)
}

/// Открывает страницу заново (переход): новый движок, первый кадр, пробное наведение.
/// Ошибка открытия даёт страницу ошибки. `asked` — переход, который страница запросила сразу после первого кадра.
fn open_page(nav: &str, faces: &mut Typefaces, t0: Instant) -> (Box<dyn PageSource>, Receiver<Event>, Page, Option<String>) {
    // переход страницы может быть отправкой формы (POST): строка разбирается как в окне
    let (url, post) = source::parse_nav(nav);
    let url = url.as_str();
    let (tx, rx) = channel();
    report_json::mark_open();
    let mut src = match source::open(url, crate::viewport(), move |ev| {
        let _ = tx.send(ev);
    }, post.as_ref()) {
        Ok(s) => s,
        Err(e) => {
            let (s, r, p) = failed(url, &e);
            return (s, r, p, None);
        }
    };
    let (mut page, mut asked) = match first_frame(&rx, faces, t0) {
        Ok(p) => p,
        Err(why) => {
            let (s, r, p) = failed(url, &why);
            return (s, r, p, None);
        }
    };
    // мета-обновление первого кадра: как в окне, «=» — замена записи
    if asked.is_none() {
        if let Some((secs, to)) = crate::url::meta_refresh(&page.dom, &page.url) {
            if crate::url::openable(&to) {
                println!("обновление через {secs} с: {to}");
                if secs > 0.0 {
                    std::thread::sleep(Duration::from_secs_f64(secs.min(86_400.0)));
                }
                asked = Some(format!("={to}"));
            }
        }
    }
    src.set_idle();
    src.pump(0.0);
    wait_done(&rx, &mut *src, &mut page, t0, &mut asked);
    (src, rx, page, asked)
}

/// Ждёт первый кадр (он приходит без DONE), попутно показывая ход загрузки.
/// `Err` — причина, по которой страницы не будет (покажем страницу ошибки).
fn first_frame(rx: &Receiver<Event>, faces: &mut Typefaces, t0: Instant) -> Result<(Page, Option<String>), String> {
    let mut load = Load::default();
    let mut last_bar = 0u64;
    loop {
        match rx.recv_timeout(Duration::from_secs(180)) {
            Ok(Event::Frame(f)) => {
                report_json::note_frame(&f.title);
                println!(
                    "страница за {:.1} с: «{}» {} узлов {}",
                    t0.elapsed().as_secs_f64(),
                    f.title,
                    f.page.dom.len(),
                    f.url
                );
                // переход, который страница запросила уже при загрузке (скрипт), тоже нужно выполнить
                let asked = f.nav.iter().find(|n| *n != "reload").cloned();
                return Ok((f.page, asked));
            }
            Ok(Event::Gone) => return Err(crate::engine::failure_reason(None)),
            Ok(Event::Prog(p)) => {
                if dbg("PROG_DBG") {
                    println!("  ход {} мс: {} {} {}", p.ms, p.stage, p.a, p.b);
                }
                report_json::note_prog(&p);
                load.apply(&p);
                if dbg("BAR_DBG") && p.ms / 1000 > last_bar {
                    last_bar = p.ms / 1000;
                    check_bar(&mut load, &p, faces);
                }
            }
            Ok(_) => {}
            Err(_) => return Err("нет ответа".into()),
        }
    }
}

/// Проверка рисования полосы без окна: закрашенная доля и «чернила» подписи.
fn check_bar(load: &mut Load, p: &Progress, faces: &mut Typefaces) {
    let (w, h) = (1280usize, 200usize);
    let mut px = vec![0xffffffu32; w * h];
    let mut cv = Canvas { buf: &mut px, w: w as i32, h: h as i32, sc: 1.0 };
    draw_bar(&mut cv, load, Duration::from_millis(p.ms), 1.0, 1280.0, &faces.regular, &mut faces.glyphs);
    let filled = px[2 * w..3 * w].iter().filter(|&&c| c == LOADING_COLOR).count();
    let ink = px[40 * w..120 * w].iter().filter(|&&c| c != 0xffffff).count();
    println!(
        "  полоса на {} мс: закрашено {:.0}% · пикселей подписи {ink} · подпись: {} | {}",
        p.ms,
        filled as f64 * 100.0 / w as f64,
        load.stage,
        load.scripts
    );
}

/// Ждёт DONE, печатая кадры. `false` — движок пропал или не ответил.
/// Если источник перестал быть занятым без `DONE` (команду он не знает), тоже возвращается.
/// `asked` получает первый переход, который запросила страница (кроме «обновить»).
fn wait_done(
    rx: &Receiver<Event>,
    src: &mut dyn PageSource,
    page: &mut Page,
    t0: Instant,
    asked: &mut Option<String>,
) -> bool {
    let started = Instant::now();
    loop {
        if !src.is_busy() {
            return true;
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(Event::Frame(f)) => {
                report_json::note_frame(&f.title);
                println!(
                    "кадр {:.1} с: «{}» {} узлов {} переходы {:?}",
                    t0.elapsed().as_secs_f64(),
                    f.title,
                    f.url,
                    f.page.dom.len(),
                    f.nav
                );
                if let Some(n) = f.nav.iter().find(|n| *n != "reload") {
                    asked.get_or_insert_with(|| n.clone());
                }
                *page = f.page;
            }
            Ok(Event::Done) => {
                src.set_idle();
                return true;
            }
            Ok(Event::Gone) => {
                println!("движок остановился");
                return false;
            }
            Ok(Event::Prog(p)) => {
                report_json::note_prog(&p);
                if dbg("PROG_DBG") {
                    println!("  ход {} мс: {} {} {}", p.ms, p.stage, p.a, p.b);
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                src.pump(0.0);
                if started.elapsed() > Duration::from_secs(120) {
                    println!("нет ответа");
                    return false;
                }
            }
            Err(RecvTimeoutError::Disconnected) => return false,
        }
    }
}

/// `text:Строка` → щелчок по середине первой подходящей надписи.
fn click_on_text(scene: &Scene, text: &str, scroll: f32) -> Option<String> {
    let t = &scene.texts.iter().find(|x| x.2.t.contains(text))?.2;
    let y = t.r.y - if t.fixed { 0.0 } else { scroll } + t.r.h / 2.0;
    Some(format!("click:{},{}", t.r.x + t.r.w.min(40.0) / 2.0, y))
}

fn parse_xy(s: &str) -> Option<(f32, f32)> {
    let (a, b) = s.split_once(',')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// Выполняет действие теста. `false` — отправлять нечего (ничего не нашли или не поняли).
fn perform(action: &str, src: &mut dyn PageSource, page: &Page, scene: &Scene, scroll: &mut f32) -> bool {
    let describe = |n: usize| {
        let d = &page.dom[n];
        format!(
            "<{} id={:?} class={:?}>",
            d.tag,
            d.attr("id"),
            d.attr("class").map(|c| c.chars().take(60).collect::<String>())
        )
    };
    if let Some(xy) = action.strip_prefix("click:") {
        let Some((x, y)) = parse_xy(xy) else {
            return false;
        };
        let Some(n) = scene.hit(x, y, *scroll) else {
            println!("щелчок {x},{y}: пусто");
            return false;
        };
        let Some(jid) = input::jid_of(&page.dom, n) else {
            println!("щелчок {x},{y}: у элемента нет номера");
            return false;
        };
        println!("щелчок {x},{y}: {}", describe(n));
        src.submit(Command::Click { jid, x, y });
        // список выбора: печатаем пункты (номер:подпись, * — выбран); выбор — действием pick:номер_элемента,индекс[,м]
        if let Some(sel) = selectmenu::select_of(&page.dom, n) {
            let items: Vec<String> = layout::html::select_items(&page.dom, sel)
                .iter()
                .enumerate()
                .map(|(i, (l, on))| format!("{i}:{l}{}", if *on { "*" } else { "" }))
                .collect();
            println!("список {}: {}", input::jid_of(&page.dom, sel).unwrap_or(0), items.join(" | "));
        }
    } else if let Some(p) = action.strip_prefix("pick:") {
        let mut it = p.split(',');
        let (Some(el), Some(idx)) = (it.next(), it.next()) else {
            return false;
        };
        let toggle = it.next().is_some();
        src.submit(Command::Eval(format!("__rbSelect({el},{idx},{toggle})")));
    } else if let Some(xy) = action.strip_prefix("hover:") {
        let Some((x, y)) = parse_xy(xy) else {
            return false;
        };
        let Some(n) = scene.hit(x, y, *scroll) else {
            println!("наведение {x},{y}: пусто");
            return false;
        };
        let Some(jid) = input::jid_of(&page.dom, n) else {
            return false;
        };
        println!("наведение {x},{y}: {} курсор {:?}", describe(n), input::cursor_of(&page.dom, n));
        src.submit(Command::Hover { jid, x, y });
    } else if let Some(y) = action.strip_prefix("scroll:") {
        *scroll = y.parse().unwrap_or(0.0);
        src.submit(Command::Scroll(*scroll));
    } else if let Some(ms) = action.strip_prefix("wait:") {
        src.submit(Command::Tick(ms.parse().unwrap_or(16)));
    } else if let Some(t) = action.strip_prefix("type:") {
        src.submit(Command::Type(t.into()));
    } else if let Some(k) = action.strip_prefix("key:") {
        src.submit(Command::Key(k.into()));
    } else if let Some(js) = action.strip_prefix("eval:").or_else(|| action.strip_prefix("js:")) {
        src.submit(Command::Eval(js.into()));
    } else {
        println!("неизвестное действие {action}");
        return false;
    }
    true
}
