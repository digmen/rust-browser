// Режимы запуска бинаря jsvm: скрипты страницы (--page), загрузка страницы (--load/--open), одиночная программа.
// Разбор аргументов — в cli.rs, здесь только выбор режима и его тело.
use super::*;

// Стек главного потока: рекурсивный разбор и вызовы JS глубоко уходят в Rust-стек
pub(super) const STACK_MAIN: usize = 1 << 30;

pub(super) fn main() {
    std::thread::Builder::new().stack_size(STACK_MAIN).spawn(run).unwrap().join().unwrap();
}

pub(super) fn js_files(dir: &str) -> Vec<std::path::PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x == "js")).collect();
    files.sort(); files
}

pub(super) fn run() {
    let args = Args::from_env();
    let plain = args.flag("--plain"); let nofuse = args.flag("--nofuse");
    let reps: usize = args.opt("--reps").map_or(1, |x| x.parse().unwrap());
    let mut vm = new_vm();
    let mut cp = Comp::default();
    let mut st = Stat::default();
    if let Some(dir) = args.opt("--page") { return page_scripts(&mut vm, &mut cp, &mut st, &dir, plain, nofuse); }
    // --load <папка>: записанная копия; --open <адрес>: живая страница из сети
    if let Some(dir) = args.opt("--load") { return open_page(&mut vm, cp, &args, &dir, false); }
    if let Some(url) = args.opt("--open") { return open_page(&mut vm, cp, &args, &url, true); }
    if let Some(path) = args.opt("--module") { return module_main(&mut vm, cp, &args, &path); }
    program(&mut vm, &mut cp, &mut st, &args, plain, nofuse, reps);
}

// Режим страницы: скрипты по порядку, каждый переводится, когда до него дошла очередь, и сразу выполняется
fn page_scripts(vm: &mut VM, cp: &mut Comp, st: &mut Stat, dir: &str, plain: bool, nofuse: bool) {
    let t0 = Instant::now(); let (mut ok, mut fail, mut bytes) = (0, 0, 0usize);
    for f in js_files(dir) {
        let src = std::fs::read_to_string(&f).unwrap(); bytes += src.len();
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let Some(tree) = parse_tree(&src) else { eprintln!("{} :: не разобрался", name); fail += 1; continue };
        let tc = Instant::now();
        let (pfid, top) = load_script(vm, cp, &tree, plain, nofuse, st);
        let tl = tc.elapsed().as_secs_f64() * 1000.0; let tr = Instant::now();
        let r = exec_script(vm, pfid, &top);
        let te = tr.elapsed().as_secs_f64() * 1000.0;
        match r { None => { ok += 1; eprintln!("{} {} :: перевод {:.0} мс, выполнение {:.0} мс", name, src.len(), tl, te) }
            Some(m) => { fail += 1; eprintln!("{} {} :: перевод {:.0} мс, выполнение {:.0} мс, исключение: {}", name, src.len(), tl, te, m) } }
    }
    let n = vm.event_loop();
    print!("{}", vm.out);
    eprintln!("страница: скриптов без ошибок {}, с ошибкой {}, исходник {} байт, всего {:.0} мс; задач из очереди {}", ok, fail, bytes, t0.elapsed().as_secs_f64() * 1000.0, n);
    eprintln!("размер: поток+правила {:.2} МБ, таблица команд {:.2} МБ", st.comp_bytes as f64 / 1e6, st.ins_bytes as f64 / 1e6);
}

// Загрузка страницы: HTML разбирается в дерево, скрипты выполняются по ходу разбора, как в Chrome.
// `live` — адрес из сети, иначе папка с записанной копией.
fn open_page(vm: &mut VM, mut cp: Comp, args: &Args, dir: &str, live: bool) {
    let t0 = Instant::now();
    if args.flag("--serve") { PROG_T0.get_or_init(Instant::now); PROG_ON.store(true, std::sync::atomic::Ordering::Relaxed); }
    // мост геометрии (8A1): скрипты страницы выполняются до serve(), поэтому флаг ставим здесь
    if args.flag("--serve") { super::serve::SERVING.store(true, std::sync::atomic::Ordering::Relaxed); }
    let (html, page_url) = if live {
        // причина ошибки — последняя строка журнала: окно показывает её на странице ошибки
        // отправка формы: --post-type «тип тела» и --post-body «тело» (POST); иначе обычный переход по адресу
        let post = args.opt("--post-type").map(|ct| (ct, args.opt("--post-body").unwrap_or_default()));
        let r = match &post {
            Some((ct, b)) => net::request_checked("POST", &dir, &[("content-type".to_string(), ct.clone())], Some(b.as_bytes())),
            None => net::navigate(&dir),
        };
        let r = match r {
            Ok(r) => r,
            Err(why) => { eprintln!("{why}"); std::process::exit(2) }
        };
        if r.status >= 400 { eprintln!("сервер ответил ошибкой {}", r.status); std::process::exit(3) }
        let ct = r.header("content-type").unwrap_or("").to_ascii_lowercase();
        if !ct.is_empty() && !ct.starts_with("text/html") && !ct.starts_with("application/xhtml") {
            eprintln!("сайт прислал файл ({}), а не веб-страницу", ct.split(';').next().unwrap_or(""));
            std::process::exit(4)
        }
        vm.host.live = true;
        (r.text(), r.url.clone())
    } else {
        let html = std::fs::read_to_string(format!("{}/page.html", dir)).expect("нет page.html");
        let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{}/meta.json", dir)).unwrap()).unwrap();
        let page_url = args.opt("--url").unwrap_or_else(|| meta[0]["url"].as_str().unwrap_or("about:blank").to_string());
        for m in meta.as_array().unwrap() {
            let u = m["url"].as_str().unwrap_or(""); if u == page_url || !u.starts_with("http") { continue; }
            vm.host.files.insert(u.split('#').next().unwrap().to_string(), std::path::PathBuf::from(format!("{}/{:03}.js", dir, m["f"].as_u64().unwrap())));
        }
        (html, page_url)
    };
    let tn = t0.elapsed().as_secs_f64() * 1000.0;
    if live { eprintln!("страница скачана: {} байт за {:.0} мс", html.len(), tn); }
    prog("page", html.len(), 0);
    vm.host.comp = Some(Box::new(std::mem::take(&mut cp)));
    let g = vm.global.clone();
    let h = boot_dom(vm, args);
    let tp = t0.elapsed().as_secs_f64() * 1000.0;
    prog("prelude", 0, 0);
    let kl = vm.ks("load"); let f = vm.get_prop(&h, kl);
    vm.st.push(V::S(html.as_str().into())); vm.st.push(V::S(page_url.as_str().into()));
    vm.invoke(f, h.clone(), 2);
    if let Some(e) = vm.exc.take() { eprintln!("загрузка оборвалась: {}", vm.to_str(&e)); }
    let tl = t0.elapsed().as_secs_f64() * 1000.0;
    vm.lp.net_wait = 5000.0;
    let n = vm.event_loop();
    // --after file.js: свой код после загрузки (проверки состояния страницы)
    if let Some(p) = args.opt("--after") { if let Err(m) = vm.run_source(&std::fs::read_to_string(&p).unwrap(), "after", false) { eprintln!("--after: {}", m); } vm.event_loop(); }
    if args.flag("--serve") { serve(vm, &h); cc_flush(); return; } // окно закрыто командой quit: дописать кэш кода и выйти
    let kr = vm.ks("report"); let f = vm.get_prop(&h, kr);
    let rep = vm.invoke(f, h.clone(), 0);
    vm.miss_attach(&rep);
    let kj = vm.ks("JSON"); let js = vm.get_prop(&g, kj);
    let ks = vm.ks("stringify"); let fs = vm.get_prop(&js, ks);
    vm.st.push(rep); vm.st.push(V::N); vm.st.push(V::F(1.0));
    let txt = vm.invoke(fs, js, 3); let txt = vm.to_str(&txt).to_string();
    mem_dbg("end"); if *PROG_DBG.get_or_init(|| std::env::var("PROG_DBG").is_ok()) { eprintln!("MEM {}", vma_report()); eprintln!("MEM sizes: {}", vm.dbg_sizes()); vm.census(); }
    print!("{}", vm.out);
    if let Some(p) = args.opt("--report") { std::fs::write(p, &txt).unwrap(); }
    eprintln!("страница: объекты браузера {:.0} мс, разбор и скрипты {:.0} мс, всего {:.0} мс; скриптов без ошибок {}, с ошибкой {}; задач из очереди {}; исходник {} байт, перевод {:.0} мс, выполнение {:.0} мс, сеть {:.0} мс за {} запросов",
        tp, tl - tp, t0.elapsed().as_secs_f64() * 1000.0, vm.host.ok, vm.host.failed.len(), n, vm.host.src_bytes, vm.host.t_compile, vm.host.t_exec, vm.host.t_fetch, vm.host.n_fetch);
    eprintln!("  перевод по шагам, мс: разбор {} · в JSON {} · из JSON {} · команды {} · сжатие {}", PT[0].load(std::sync::atomic::Ordering::Relaxed) / 1000, PT[1].load(std::sync::atomic::Ordering::Relaxed) / 1000, PT[2].load(std::sync::atomic::Ordering::Relaxed) / 1000, PT[3].load(std::sync::atomic::Ordering::Relaxed) / 1000, PT[4].load(std::sync::atomic::Ordering::Relaxed) / 1000);
    cc_flush();
    if cc_stat_on() { eprintln!("{}", cc_stat_line()); }
    for f in &vm.host.failed { eprintln!("  ошибка: {}", f.chars().take(200).collect::<String>()); }
}

// Модули объектов браузера jspack/src/jsvm/dom/NN_*.js в порядке имён. Склейка идёт при компиляции (concat! над include_str!):
// в рантайме строка не копируется.
const DOM_JS: &str = concat!(
    include_str!("dom/01_core_nodes.js"),
    include_str!("dom/02_html_elements.js"),
    include_str!("dom/03_html_document.js"),
    include_str!("dom/04_storage_streams.js"),
    include_str!("dom/05_bodies_messages.js"),
    include_str!("dom/06_media_perf.js"),
    include_str!("dom/07_scripts_load.js"),
);

// Объекты браузера (DOM_JS) и мост __host: общий кусок для загрузки страницы и режима программы с --dom
fn boot_dom(vm: &mut VM, args: &Args) -> V {
    let g = vm.global.clone();
    let h = new_o(&vm.pr.object, Kind::Plain);
    for (k, n) in [("parse", Nat::HostParse), ("exec", Nat::HostExec), ("execModule", Nat::HostExecModule), ("importMap", Nat::HostImportMap), ("fetch", Nat::HostFetch), ("fetchAsync", Nat::HostFetchAsync), ("construct", Nat::HostConstruct), ("setProto", Nat::HostSetProto)] { let kk = vm.ks(k); vm.set_prop(&h, kk, V::Nat(n)); }
    let (vw, vh) = args.opt("--viewport").and_then(|v| { let (a, b) = v.split_once('x')?; Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?)) }).unwrap_or((1100.0, 713.0));
    for (k, x) in [("vw", vw), ("vh", vh), ("dpr", 1.0)] { let kk = vm.ks(k); vm.set_prop(&h, kk, V::F(x)); }
    let kh = vm.ks("__host"); vm.set_prop(&g, kh, h.clone());
    let ke = vm.ks("eval"); vm.set_prop(&g, ke, V::Nat(Nat::Eval));
    if let Err(m) = vm.run_source(DOM_JS, "prelude", false) { eprintln!("объекты браузера не поднялись: {}", m); print!("{}", vm.out); std::process::exit(1); }
    // мост геометрии (8A1): функция раскладки только в режиме окна; без неё bridge оставляет прежнее поведение
    if args.flag("--serve") { let kl = vm.ks("__layoutRect"); vm.set_prop(&g, kl, V::Nat(Nat::HostLayoutRect)); }
    if let Err(m) = vm.run_source(include_str!("geometry_bridge.js"), "geometry", false) { eprintln!("мост геометрии не поднялся: {}", m); }
    if let Err(m) = vm.run_source(include_str!("dom_geometry.js"), "geometry8b", false) { eprintln!("геометрия JS не поднялась: {}", m); }
    h
}

// Одиночная программа: перевод, замеры сжатия и (повторные) прогоны; `--with` подгружает ещё и скрипты страницы для статистики
fn program(vm: &mut VM, cp: &mut Comp, st: &mut Stat, args: &Args, plain: bool, nofuse: bool, reps: usize) {
let prog = args.positional();
let psrc = std::fs::read_to_string(prog).unwrap();
let lz = std::env::var("JSVM_LAZY").map_or(false, |v| v == "1");
if lz { vm.host.lazy_thr = 1; cp.cur_src = Some(Rc::from(psrc.as_str())); cp.cur_shift = 0; cp.slice = true; }
else { cp.cur_src = Some(Rc::from(psrc.as_str())); cp.cur_shift = 0; cp.slice = false; }
if psrc.len() < 4_000_000 { EARLY.store(true, std::sync::atomic::Ordering::Relaxed); }
// JSVM_DEFER_STRESS=1 — проверка отложенных операторов на тестах: ничего не выносим в заглушки, откладываем всё от JSVM_DEFER байт (JSVM_DEFER_SRC=0 — для любых размеров)
let stress = std::env::var("JSVM_DEFER_STRESS").map_or(false, |v| v == "1");
DEFER_OK.store(stress, std::sync::atomic::Ordering::Relaxed);
let pt = parse_tree_opt(&psrc, if lz { 1 } else if stress { 1 << 30 } else { 0 }, false);
DEFER_OK.store(false, std::sync::atomic::Ordering::Relaxed);
let Some(v) = pt else { eprintln!("необработанное исключение: SyntaxError: {}", LAST_ERR.lock().unwrap()); std::process::exit(1); };
EARLY.store(false, std::sync::atomic::Ordering::Relaxed);
cp.ukey = if cc_check() { cc_key(&psrc, 0) } else { 0 };
let (pfid, top) = load_script(vm, cp, &v, plain, nofuse, st);
cp.ukey = 0;
drop(v); cp.cur_src = None; cp.slice = false; mem_dbg("loaded");
if !cp.bad.is_empty() || !cp.unsup.is_empty() { eprintln!("предупреждение: не поддержано: {:?} {:?}", cp.bad, cp.unsup); }
let (mut src_bytes, mut yt_nodes, mut yt_files) = (0usize, 0usize, 0usize);
if let Some(dir) = args.opt("--with") {
    for f in js_files(&dir) {
        let src = std::fs::read_to_string(&f).unwrap();
        if let Some(v) = parse_tree(&src) { src_bytes += src.len(); yt_nodes += count_nodes(&v); yt_files += 1; load_script(vm, cp, &v, plain, nofuse, st); }
    }
}
if let Some(p) = args.opt("--regex-dump") { std::fs::write(p, cp.regexes.join("\n")).unwrap(); }
if lz || args.flag("--dom") { vm.host.comp = Some(Box::new(std::mem::take(cp))); }
if args.flag("--dom") { boot_dom(vm, args); }
let mut best = f64::MAX;
for _ in 0..reps {
    vm.out.clear();
    let t0 = Instant::now();
    if let Some(m) = exec_script(vm, pfid, &top) { print!("{}", vm.out); eprintln!("необработанное исключение: {}", m); std::process::exit(1); }
    vm.event_loop();
    best = best.min(t0.elapsed().as_secs_f64() * 1000.0);
}
mem_dbg("end"); if *PROG_DBG.get_or_init(|| std::env::var("PROG_DBG").is_ok()) { eprintln!("MEM {}", vma_report()); }
print!("{}", vm.out);
eprintln!("ms {:.1}  ({}; команд программы {}, всего команд {}, видов команд {}, правил {}, глубина {}, байт без сжатия {}, сжато {})",
    best, if plain { "без сжатия" } else { "из сжатого" }, st.prog_ins, st.all_ins, st.kinds, st.rules, st.depth, st.plain_bytes, st.comp_bytes);
let str_bytes: usize = cp.strs.iter().map(|s| s.len() + 1).sum::<usize>() + cp.consts.iter().map(|k| match k { KC::F(_) | KC::Big(_) => 8, KC::S(s) => s.len() + 1 }).sum::<usize>();
eprintln!("размер: поток+правила {:.2} МБ, таблица команд {:.2} МБ, строки и числа {:.2} МБ, итого {:.2} МБ",
    st.comp_bytes as f64 / 1e6, st.ins_bytes as f64 / 1e6, str_bytes as f64 / 1e6, (st.comp_bytes + st.ins_bytes + str_bytes) as f64 / 1e6);
if yt_files > 0 {
    let bad: usize = cp.bad_nodes;
    let mut b: Vec<_> = cp.bad.iter().collect(); b.sort_by(|x, y| y.1.cmp(x.1));
    eprintln!("YouTube: файлов {}, исходник {} байт, узлов {}, не переведено узлов {} ({:.1}%), чаще всего: {:?}",
        yt_files, src_bytes, yt_nodes, bad, 100.0 * bad as f64 / yt_nodes.max(1) as f64, &b[..b.len().min(12)]);
    let mut u: Vec<_> = cp.unsup.iter().collect(); u.sort_by(|x, y| y.1.cmp(x.1));
    eprintln!("переведено, но исполнитель ещё не умеет: {} мест: {:?}", cp.unsup_nodes, &u[..u.len().min(15)]);
}
}

// Режим модуля: `--module <путь|адрес> [--prelude a.js,b.js] [--dom]`.
// Сначала обычные скрипты (обвязка test262), потом граф модулей с главным модулем, потом очередь задач.
fn module_main(vm: &mut VM, cp: Comp, args: &Args, path: &str) {
    vm.host.comp = Some(Box::new(cp));
    if args.flag("--dom") { boot_dom(vm, args); }
    if let Some(list) = args.opt("--prelude") {
        for f in list.split(',').filter(|x| !x.is_empty()) {
            let src = std::fs::read_to_string(f).unwrap();
            if let Err(m) = vm.run_source(&src, "prelude", false) { print!("{}", vm.out); eprintln!("необработанное исключение: {}", m); std::process::exit(1); }
        }
    }
    let r = vm.mod_main(path);
    if let Err(e) = r { print!("{}", vm.out); let m = vm.to_str(&e).to_string(); eprintln!("необработанное исключение: {}", m); std::process::exit(1); }
    vm.event_loop();
    print!("{}", vm.out);
    if let Some(e) = vm.exc.take() { eprintln!("необработанное исключение: {}", vm.to_str(&e)); std::process::exit(1); }
}
