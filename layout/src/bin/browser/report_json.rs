//! Машинный отчёт режима `--test`: `browser --test <адрес> [действия] --report-json файл.json`.
//!
//! Один JSON с числами, которые можно сравнивать с таким же отчётом Chrome (`tools/accept/chrome_ref.mjs`).
//! Текстовый отчёт режима `--test` не меняется. Поля:
//!   url_final            адрес страницы после всех переходов и действий
//!   title                заголовок (document.title, пробелы схлопнуты)
//!   nodes                элементов в дереве (без текста и комментариев)
//!   doc_h, doc_w         высота и ширина документа в css-px (как scrollHeight/scrollWidth у html)
//!   first_frame_ms       от начала открытия страницы до первого кадра (время, между прогонами меняется)
//!   load_ms              до последнего изменения сети или дерева (время, между прогонами меняется)
//!   selectors            по каждому селектору: count и rects (до 50 коробок border-box в координатах страницы,
//!                        для элемента без коробки нули, как у getBoundingClientRect у display:none)
//!   text_first_viewport  надписи первого экрана (прокрутка 0): t, x, y, w, h
//!   ink_bands            не белых точек в полосах по 50 css-px первого экрана (кадр с картинками)
//!   img                  total (тегов img), visible (с адресом на первом экране), decoded, ink_px
//!   js_errors            строки об исключениях скриптов из журнала движка (до 50)
//!   net                  requests (запросов страницы к сети по ходу загрузки), pending (не пришло к концу),
//!                        ready («quiet» страница готова, «timeout» не успокоилась за 15 с, «gone» движок пропал)
//!
//! Правило «страница готова» (то же для Chrome): сеть тиха не меньше 1 с и дерево не менялось не меньше 500 мс,
//! но не дольше 15 с от начала открытия.
//!
//! Флаги режима: `--report-json файл`, `--viewport ШxВ` (css-px, по умолчанию 1280x800), `--dpr N` (масштаб кадра),
//! `--fonts bundled` (Roboto из `layout/tests/fonts`, одинаковый на любой машине), `--selector css` (можно повторять).
use crate::fonts::Typefaces;
use crate::protocol::Progress;
use crate::testreport::Measured;
use layout::css::{parse_complex, split_top, Dom};
use layout::layout::Rect;
use layout::paint::Scene;
use layout::Page;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Селекторы по умолчанию, если `--selector` не задан.
pub const DEFAULT_SELECTORS: [&str; 11] = ["h1", "h2", "h3", "p", "a", "img", "button", "input", "li", "table", "form"];

/// Сколько прямоугольников хранится по каждому селектору.
const MAX_RECTS: usize = 50;
/// Сколько надписей первого экрана попадает в отчёт.
const MAX_TEXTS: usize = 3000;
/// Сколько строк об ошибках скриптов и какой они длины.
const MAX_ERRORS: usize = 50;
const MAX_ERROR_LEN: usize = 300;

/// Флаги режима отчёта.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Opts {
    pub report: Option<String>,
    pub viewport: Option<(u32, u32)>,
    pub dpr: Option<f32>,
    pub bundled: bool,
    pub selectors: Vec<String>,
}

impl Opts {
    /// Отделяет флаги от действий теста. Флаг и его значение — два аргумента или один через «=».
    /// Незнакомые аргументы остаются действиями.
    pub fn parse(args: &[String]) -> Result<(Opts, Vec<String>), String> {
        let mut o = Opts::default();
        let mut actions = vec![];
        let mut it = args.iter();
        while let Some(a) = it.next() {
            let (name, inline) = match a.split_once('=') {
                Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
                _ => (a.as_str(), None),
            };
            if !matches!(name, "--report-json" | "--viewport" | "--dpr" | "--fonts" | "--selector") {
                actions.push(a.clone());
                continue;
            }
            let value = match inline {
                Some(v) => v,
                None => it.next().cloned().ok_or_else(|| format!("у флага {name} нет значения"))?,
            };
            match name {
                "--report-json" => o.report = Some(value),
                "--viewport" => o.viewport = Some(parse_viewport(&value)?),
                "--dpr" => {
                    let d: f32 = value.parse().map_err(|_| format!("--dpr: «{value}» не число"))?;
                    if !(d > 0.0 && d <= 8.0) {
                        return Err(format!("--dpr: нужно число от 0 до 8, получено {value}"));
                    }
                    o.dpr = Some(d);
                }
                "--fonts" => match value.as_str() {
                    "bundled" => o.bundled = true,
                    "system" => o.bundled = false,
                    _ => return Err(format!("--fonts: умею «bundled» и «system», получено «{value}»")),
                },
                _ => o.selectors.push(value),
            }
        }
        Ok((o, actions))
    }

    /// Применяет размер области просмотра и dpr ко всему режиму `--test`.
    pub fn apply(&self) {
        let (w, h) = self.viewport.unwrap_or((crate::VIEWPORT.0 as u32, crate::VIEWPORT.1 as u32));
        crate::set_test_view(w, h, self.dpr.unwrap_or(1.0));
    }

    /// Селекторы отчёта: заданные флагами или стандартный набор.
    pub fn selector_list(&self) -> Vec<String> {
        if self.selectors.is_empty() {
            DEFAULT_SELECTORS.iter().map(|s| s.to_string()).collect()
        } else {
            self.selectors.clone()
        }
    }
}

fn parse_viewport(s: &str) -> Result<(u32, u32), String> {
    let bad = || format!("--viewport: нужно ШИРИНАxВЫСОТА (например 1280x800), получено «{s}»");
    let (w, h) = s.split_once(['x', 'X', '×']).ok_or_else(bad)?;
    let (w, h): (u32, u32) = (w.trim().parse().map_err(|_| bad())?, h.trim().parse().map_err(|_| bad())?);
    if !(1..=16384).contains(&w) || !(1..=16384).contains(&h) {
        return Err(bad());
    }
    Ok((w, h))
}

// ---- что происходило при загрузке страницы (для времени, сети и правила «страница готова») ----

#[derive(Default)]
struct State {
    opened: Option<Instant>,
    first_frame: Option<Instant>,
    last_net: Option<Instant>,
    last_dom: Option<Instant>,
    pending: usize,
    requests: usize,
    title: String,
    /// движок jsvm работал (пришёл ход загрузки): только тогда его журнал относится к этой странице
    engine: bool,
    ready: &'static str,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    let mut g = STATE.lock().ok()?;
    g.as_mut().map(f)
}

/// Начало открытия страницы: счёт времени и сети идёт заново.
pub fn mark_open() {
    if let Ok(mut g) = STATE.lock() {
        *g = Some(State { opened: Some(Instant::now()), ready: "n/a", ..State::default() });
    }
}

/// Ход загрузки от движка: обращения страницы к сети.
pub fn note_prog(p: &Progress) {
    with_state(|s| {
        s.engine = true;
        if p.stage == "net" || p.stage == "fetch" {
            s.last_net = Some(Instant::now());
            s.requests = s.requests.max(p.b);
            s.pending = if p.stage == "net" { p.a } else { 0 };
        }
    });
}

/// Пришёл кадр: дерево страницы изменилось.
pub fn note_frame(title: &str) {
    with_state(|s| {
        let now = Instant::now();
        s.first_frame.get_or_insert(now);
        s.last_dom = Some(now);
        s.title = title.to_string();
    });
}

/// Сколько прошло с последнего обращения к сети (0, пока есть неполученные ответы) и с последнего изменения дерева.
pub fn quiet_for() -> (Duration, Duration) {
    with_state(|s| {
        let now = Instant::now();
        let since = |t: Option<Instant>| match t.or(s.opened) {
            Some(x) => now.saturating_duration_since(x),
            None => Duration::ZERO,
        };
        let net = if s.pending > 0 { Duration::ZERO } else { since(s.last_net) };
        (net, since(s.last_dom))
    })
    .unwrap_or((Duration::from_secs(3600), Duration::from_secs(3600)))
}

/// Сколько прошло с начала открытия страницы.
pub fn since_open() -> Duration {
    with_state(|s| s.opened.map(|t| t.elapsed())).flatten().unwrap_or(Duration::ZERO)
}

/// Записывает, чем кончилось ожидание: «quiet», «timeout» или «gone».
pub fn set_ready(reason: &'static str) {
    with_state(|s| s.ready = reason);
}

/// Время и сеть для отчёта.
pub struct Snap {
    pub first_frame_ms: Option<f64>,
    pub load_ms: Option<f64>,
    pub title: String,
    pub engine: bool,
    pub net: Value,
}

pub fn snapshot() -> Snap {
    let got = with_state(|s| {
        let ms =
            |t: Instant| s.opened.map(|o| (t.saturating_duration_since(o).as_secs_f64() * 10_000.0).round() / 10.0);
        let last = [s.first_frame, s.last_net, s.last_dom].into_iter().flatten().max();
        Snap {
            first_frame_ms: s.first_frame.and_then(ms),
            load_ms: last.and_then(ms),
            title: s.title.clone(),
            engine: s.engine,
            net: json!({"requests": s.requests, "pending": s.pending, "ready": s.ready}),
        }
    });
    got.unwrap_or(Snap {
        first_frame_ms: None,
        load_ms: None,
        title: String::new(),
        engine: false,
        net: json!({"requests": 0, "pending": 0, "ready": "n/a"}),
    })
}

// ---- сборка отчёта ----

/// Всё, из чего складывается отчёт.
pub struct Facts<'a> {
    pub url_final: &'a str,
    pub title: &'a str,
    pub page: &'a Page,
    /// сцена с прокруткой 0
    pub scene: &'a Scene,
    pub measured: &'a Measured,
    /// область просмотра в css-px
    pub vw: f32,
    pub vh: f32,
    pub selectors: &'a [String],
    pub first_frame_ms: Option<f64>,
    pub load_ms: Option<f64>,
    pub js_errors: Vec<String>,
    pub net: Value,
}

/// Число с двумя знаками после запятой (чтобы отчёт не зависел от хвостов f32).
fn r2(v: f32) -> f64 {
    if v.is_finite() {
        ((v as f64) * 100.0).round() / 100.0
    } else {
        0.0
    }
}

fn rect_json(r: Rect) -> Value {
    json!({"x": r2(r.x), "y": r2(r.y), "w": r2(r.w), "h": r2(r.h)})
}

fn opt_ms(v: Option<f64>) -> Value {
    v.map_or(Value::Null, |x| json!(x))
}

/// Пробелы подряд и по краям убраны, как у document.title.
pub fn norm_title(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Текст первого элемента `<title>` в дереве (если движок заголовок не прислал).
pub fn dom_title(page: &Page) -> String {
    let Some(t) = page.dom.iter().find(|d| d.tag == "title") else {
        return String::new();
    };
    norm_title(&t.kids.iter().map(|&k| page.dom[k].text.as_str()).collect::<String>())
}

/// Ширина документа: не меньше окна, дальше всего ушедший вправо видимый край коробки (с учётом обрезки предков).
fn doc_width(scene: &Scene, vw: f32) -> f32 {
    scene.hits.iter().filter(|h| !h.3).map(|h| (h.2.x + h.2.w).min(h.4.x + h.4.w)).fold(vw, f32::max)
}

fn selectors_json(page: &Page, scene: &Scene, selectors: &[String]) -> Value {
    // первая коробка каждого элемента
    let mut boxes: HashMap<usize, Rect> = HashMap::new();
    for h in &scene.hits {
        boxes.entry(h.1).or_insert(h.2);
    }
    let dom = Dom { n: &page.dom };
    let mut out = Map::new();
    for sel in selectors {
        let pieces = split_top(sel, b',');
        let parsed: Vec<_> = pieces.iter().filter_map(|p| parse_complex(p.trim())).filter(|x| x.2 == 0).collect();
        // как у Chrome: один непонятный кусок портит весь селектор
        let valid = !pieces.is_empty() && parsed.len() == pieces.len();
        let mut count = 0usize;
        let mut rects: Vec<Value> = vec![];
        if valid {
            for e in 0..page.dom.len() {
                if page.dom[e].is_el() && page.dom[e].pseudo == 0 && parsed.iter().any(|x| dom.matches(&x.0, e)) {
                    count += 1;
                    if rects.len() < MAX_RECTS {
                        rects.push(rect_json(boxes.get(&e).copied().unwrap_or_default()));
                    }
                }
            }
        } else {
            eprintln!("селектор «{sel}» не разобран, в отчёте count 0");
        }
        out.insert(sel.clone(), json!({"count": count, "rects": rects}));
    }
    Value::Object(out)
}

fn texts_json(scene: &Scene, vh: f32) -> Value {
    let list: Vec<Value> = scene
        .texts
        .iter()
        .map(|t| &t.2)
        .filter(|t| t.r.y < vh && t.r.y + t.r.h > 0.0 && !t.t.trim().is_empty())
        .take(MAX_TEXTS)
        .map(|t| json!({"t": t.t, "x": r2(t.r.x), "y": r2(t.r.y), "w": r2(t.r.w), "h": r2(t.r.h)}))
        .collect();
    Value::Array(list)
}

/// Собирает отчёт. Чистая функция: время и сеть приходят готовыми.
pub fn build(f: &Facts) -> Value {
    json!({
        "url_final": f.url_final,
        "title": norm_title(f.title),
        "nodes": f.page.dom.iter().filter(|d| d.is_el() && d.pseudo == 0).count(),
        "doc_h": r2(f.scene.h.max(f.vh)),
        "doc_w": r2(doc_width(f.scene, f.vw)),
        "first_frame_ms": opt_ms(f.first_frame_ms),
        "load_ms": opt_ms(f.load_ms),
        "selectors": selectors_json(f.page, f.scene, f.selectors),
        "text_first_viewport": texts_json(f.scene, f.vh),
        "ink_bands": f.measured.ink_bands,
        "img": {
            "total": f.measured.img_total,
            "visible": f.measured.img_visible,
            "decoded": f.measured.img_decoded,
            "ink_px": f.measured.img_ink_px,
        },
        "js_errors": f.js_errors,
        "net": f.net,
        "memstat": if crate::memstat::on() { crate::memstat::section(f.page) } else { serde_json::Value::Null },
    })
}

/// Строки журнала движка об исключениях скриптов (до 50, каждая до 300 знаков).
pub fn engine_errors(log: &str) -> Vec<String> {
    log.lines()
        .filter(|l| l.contains(":: исключение:") || l.starts_with("Uncaught") || l.starts_with("кадр не собран"))
        .take(MAX_ERRORS)
        .map(|l| l.chars().take(MAX_ERROR_LEN).collect())
        .collect()
}

/// Рисует первый экран, собирает отчёт и пишет его в файл `opts.report`.
pub fn finish(opts: &Opts, page: &Page, url: &str, faces: &mut Typefaces) -> Result<(), String> {
    let path = opts.report.as_deref().ok_or("файл отчёта не задан")?;
    let scene = crate::testreport::scene_at_top(page, faces);
    let measured = crate::testreport::measure(page, &scene, faces);
    let snap = snapshot();
    let js_errors = if snap.engine {
        engine_errors(&std::fs::read_to_string(crate::engine::log_path()).unwrap_or_default())
    } else {
        vec![]
    };
    let title = if snap.title.is_empty() { dom_title(page) } else { snap.title.clone() };
    let (vw, vh) = crate::viewport();
    let selectors = opts.selector_list();
    let report = build(&Facts {
        url_final: url,
        title: &title,
        page,
        scene: &scene,
        measured: &measured,
        vw: vw as f32,
        vh: vh as f32,
        selectors: &selectors,
        first_frame_ms: snap.first_frame_ms,
        load_ms: snap.load_ms,
        js_errors,
        net: snap.net,
    });
    let text = serde_json::to_string_pretty(&report).map_err(|e| format!("отчёт не собрался: {e}"))?;
    std::fs::write(path, text + "\n").map_err(|e| format!("не записать отчёт {path}: {e}"))?;
    println!("отчёт записан: {path}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flags_are_split_from_actions() {
        let (o, acts) = Opts::parse(&args(&[
            "scroll:100",
            "--report-json",
            "out.json",
            "--viewport=800x600",
            "--dpr",
            "2",
            "--fonts",
            "bundled",
            "--selector",
            "h1, h2",
            "wait:50",
        ]))
        .unwrap();
        assert_eq!(acts, args(&["scroll:100", "wait:50"]));
        assert_eq!(o.report.as_deref(), Some("out.json"));
        assert_eq!(o.viewport, Some((800, 600)));
        assert_eq!(o.dpr, Some(2.0));
        assert!(o.bundled);
        assert_eq!(o.selectors, args(&["h1, h2"]));
        assert_eq!(o.selector_list(), args(&["h1, h2"]));
    }

    #[test]
    fn bad_flags_are_errors() {
        assert!(Opts::parse(&args(&["--viewport", "abc"])).is_err());
        assert!(Opts::parse(&args(&["--viewport", "0x600"])).is_err());
        assert!(Opts::parse(&args(&["--dpr", "-1"])).is_err());
        assert!(Opts::parse(&args(&["--fonts", "arial"])).is_err());
        assert!(Opts::parse(&args(&["--report-json"])).is_err());
        let (o, acts) = Opts::parse(&args(&["click:1,2"])).unwrap();
        assert_eq!(o, Opts::default());
        assert_eq!(acts, args(&["click:1,2"]));
        assert_eq!(o.selector_list().len(), DEFAULT_SELECTORS.len());
    }

    #[test]
    fn viewport_accepts_cross_sign() {
        assert_eq!(parse_viewport("1280×800"), Ok((1280, 800)));
        assert_eq!(parse_viewport("390X844"), Ok((390, 844)));
    }

    #[test]
    fn title_is_normalized() {
        assert_eq!(norm_title("  Один \n  два\t"), "Один два");
        let page = Page {
            dom: layout::html::parse("<html><head><title> Привет \n мир </title></head><body></body></html>"),
            list: vec![],
            url: String::new(),
        };
        assert_eq!(dom_title(&page), "Привет мир");
    }

    #[test]
    fn engine_log_errors_are_picked() {
        let log = "PROG x\nскрипт a.js :: исключение: TypeError: x\nobычная строка\nUncaught Error: boom\n";
        assert_eq!(engine_errors(log), args(&["скрипт a.js :: исключение: TypeError: x", "Uncaught Error: boom"]));
        let long = format!("Uncaught {}", "я".repeat(1000));
        assert_eq!(engine_errors(&long)[0].chars().count(), MAX_ERROR_LEN);
    }

    /// Отчёт по готовому дереву: поля на месте, два сбора подряд дают одно и то же.
    #[test]
    fn report_is_complete_and_repeatable() {
        let html = "<!DOCTYPE html><html><head><title> Тест  страницы </title></head><body style=\"margin:0\">\
            <h1>Заголовок</h1><p class=\"a\">Текст абзаца</p><p class=\"a\">Второй абзац</p>\
            <div style=\"width:2000px;height:10px;background:#ccc\"></div>\
            <div style=\"display:none\"><p>скрыт</p></div></body></html>";
        let page = Page { dom: layout::html::parse(html), list: vec![], url: "file:///t.html".into() };
        let mut faces = Typefaces::load_bundled().expect("шрифты из layout/tests/fonts");
        let selectors = args(&["p", "p.a", "h1, h2", "div p", "nosuch", "p::before", "[["]);
        let make = |faces: &mut Typefaces| {
            let scene = crate::testreport::scene_at_top(&page, faces);
            let measured = crate::testreport::measure(&page, &scene, faces);
            build(&Facts {
                url_final: "file:///t.html",
                title: &dom_title(&page),
                page: &page,
                scene: &scene,
                measured: &measured,
                vw: 1280.0,
                vh: 800.0,
                selectors: &selectors,
                first_frame_ms: Some(1.5),
                load_ms: Some(2.5),
                js_errors: vec![],
                net: json!({"requests": 0, "pending": 0, "ready": "quiet"}),
            })
        };
        let (a, b) = (make(&mut faces), make(&mut faces));
        assert_eq!(a, b, "два сбора подряд должны совпасть");
        for k in [
            "url_final",
            "title",
            "nodes",
            "doc_h",
            "doc_w",
            "first_frame_ms",
            "load_ms",
            "selectors",
            "text_first_viewport",
            "ink_bands",
            "img",
            "js_errors",
            "net",
        ] {
            assert!(a.get(k).is_some(), "нет поля {k}");
        }
        assert_eq!(a["title"], "Тест страницы");
        assert_eq!(a["url_final"], "file:///t.html");
        // html, head, title, body, h1, p, p, div, div, p
        assert_eq!(a["nodes"], 10);
        assert!(a["doc_h"].as_f64().unwrap() >= 800.0);
        assert_eq!(a["doc_w"].as_f64().unwrap(), 2000.0, "блок шире окна растит документ");
        assert_eq!(a["selectors"]["p"]["count"], 3);
        assert_eq!(a["selectors"]["p.a"]["count"], 2);
        assert_eq!(a["selectors"]["h1, h2"]["count"], 1);
        assert_eq!(a["selectors"]["div p"]["count"], 1);
        assert_eq!(a["selectors"]["nosuch"]["count"], 0);
        assert_eq!(a["selectors"]["p::before"]["count"], 0);
        assert_eq!(a["selectors"]["[["]["count"], 0);
        let rects = a["selectors"]["p"]["rects"].as_array().unwrap();
        assert_eq!(rects.len(), 3);
        assert!(rects[0]["w"].as_f64().unwrap() > 0.0, "у видимого абзаца есть коробка");
        assert_eq!(rects[2]["w"].as_f64().unwrap(), 0.0, "у скрытого нули");
        let texts = a["text_first_viewport"].as_array().unwrap();
        assert!(texts.iter().any(|t| t["t"].as_str().is_some_and(|s| s.contains("Заголовок"))));
        assert!(!texts.iter().any(|t| t["t"].as_str().is_some_and(|s| s.contains("скрыт"))));
        let bands = a["ink_bands"].as_array().unwrap();
        assert_eq!(bands.len(), 16, "800 px = 16 полос по 50");
        assert!(bands.iter().any(|b| b.as_u64().unwrap() > 0), "на первом экране есть чернила");
        assert_eq!(a["img"]["total"], 0);
        // без ограничений на число: не больше 50 коробок
        assert!(rects.len() <= MAX_RECTS);
    }

    fn run_twice(url: &str, name: &str) -> (Value, Value) {
        let mut out = vec![];
        for i in 0..2 {
            let path = std::env::temp_dir().join(format!("rb-report-{}-{name}-{i}.json", std::process::id()));
            let opts = Opts { report: Some(path.display().to_string()), bundled: true, ..Opts::default() };
            crate::testmode::run(url, vec![], opts);
            let text = std::fs::read_to_string(&path).expect("отчёт записан");
            let _ = std::fs::remove_file(&path);
            let mut v: Value = serde_json::from_str(&text).expect("отчёт — валидный JSON");
            for k in ["first_frame_ms", "load_ms"] {
                v.as_object_mut().unwrap().remove(k);
            }
            out.push(v);
        }
        (out.remove(0), out.remove(0))
    }

    /// Прогоны целиком, как из командной строки: локальный текстовый файл (без движка) и страница из
    /// layout/tests/pages через движок jsvm (если он собран рядом). Два прогона совпадают, кроме времени.
    #[test]
    fn two_runs_match_except_time() {
        let root = env!("CARGO_MANIFEST_DIR");
        let (a, b) = run_twice(&format!("file://{root}/src/bin/browser/testdata/report.txt"), "txt");
        assert_eq!(a, b);
        assert_eq!(a["title"], "report.txt");
        assert_eq!(a["net"]["ready"], "quiet");
        assert!(a["nodes"].as_u64().unwrap() > 3);
        let jsvm = std::path::Path::new(root).join("../jspack/target/release/jsvm");
        if std::env::var_os("RB_JSVM").is_some() || jsvm.is_file() {
            let (a, b) = run_twice(&format!("file://{root}/tests/pages/a.html"), "page");
            assert_eq!(a, b);
            assert_eq!(a["title"], "Тест");
            assert_eq!(a["net"]["ready"], "quiet");
            assert_eq!(a["selectors"]["h1"]["count"], 1);
            assert_eq!(a["js_errors"], json!([]));
        } else {
            println!("движок jsvm не найден, прогон страницы через движок пропущен");
        }
    }
}
