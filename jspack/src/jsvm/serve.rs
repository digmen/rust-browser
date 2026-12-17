// --serve: страница остаётся живой для окна браузера.
use super::*;

// движок запущен с окном (--serve): только тогда раскладка доступна через мост
pub(super) static SERVING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

// --serve: страница остаётся живой для окна браузера. В stdout кадры «FRAME <байт>\n<json>\n», из stdin команды:
// click <jid> <x> <y> | scroll <y> | tick <мс> | quit
pub(super) fn serve(vm: &mut VM, h: &V) {
    use std::io::Write;
    SERVING.store(true, std::sync::atomic::Ordering::Relaxed);
    let stdout = std::io::stdout();
    let mut last = 0u64;
    let mut emit = |vm: &mut VM, force: bool| {
        if !vm.out.is_empty() {
            eprint!("{}", vm.out);
            vm.out.clear();
        }
        let k = vm.ks("frame");
        let f = vm.get_prop(h, k);
        let r = vm.invoke(f, h.clone(), 0);
        if let Some(e) = vm.exc.take() {
            eprintln!("кадр не собран: {}", vm.to_str(&e));
            return;
        }
        let txt = vm.to_str(&r).to_string();
        use std::hash::{Hash, Hasher};
        let mut hs = std::collections::hash_map::DefaultHasher::new();
        txt.hash(&mut hs);
        let hv = hs.finish();
        if !force && hv == last {
            return;
        }
        last = hv;
        let mut o = stdout.lock();
        let _ = write!(o, "FRAME {}\n{}\n", txt.len(), txt);
        let _ = o.flush();
    };
    prog("frame", 0, 0);
    // WAKE до кадра: окно узнаёт, когда нужен первый такт, раньше первого кадра
    write_wake(vm);
    emit(vm, true);
    let stdin = std::io::stdin();
    loop {
        // без удержания замка stdin: пока команда идёт, движок сам читает ответы окна (раскладка)
        let mut raw = String::new();
        if stdin.read_line(&mut raw).unwrap_or(0) == 0 {
            break;
        }
        let line: String = raw.trim_end_matches(|c| c == '\n' || c == '\r').to_string();
        let p: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| p.get(i).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
        let (call, argv, run_ms): (&str, Vec<V>, f64) = match p.first().copied() {
            Some("click") => (
                "click",
                vec![V::F(num(1)), V::F(num(2)), V::F(num(3))],
                1500.0,
            ),
            Some("hover") => (
                "hover",
                vec![V::F(num(1)), V::F(num(2)), V::F(num(3))],
                100.0,
            ),
            Some("scroll") => ("scrollTo", vec![V::F(num(1))], 300.0),
            Some("tick") => ("", vec![], num(1).max(1.0)),
            Some("type") => (
                "type",
                vec![V::S(line.splitn(2, ' ').nth(1).unwrap_or("").into())],
                300.0,
            ),
            Some("key") => (
                "key",
                vec![V::S(p.get(1).copied().unwrap_or("").into())],
                1500.0,
            ),
            Some("eval") => (
                "eval",
                vec![V::S(line.splitn(2, ' ').nth(1).unwrap_or("").into())],
                16.0,
            ),
            Some("quit") | None => break,
            _ => continue,
        };
        if !call.is_empty() {
            let k = vm.ks(call);
            let f = vm.get_prop(h, k);
            let n = argv.len();
            for a in argv {
                vm.st.push(a);
            }
            let r = vm.invoke(f, h.clone(), n);
            if let Some(e) = vm.exc.take() {
                eprintln!("{}: {}", call, vm.to_str(&e));
            } else if call == "click" || call == "eval" {
                eprintln!(
                    "{}: {}",
                    if call == "click" {
                        "щелчок"
                    } else {
                        "eval"
                    },
                    vm.to_str(&r)
                );
            }
        }
        vm.lp.limit = vm.lp.clock + run_ms;
        // после щелчка и клавиши страница обычно что-то запрашивает: подождать ответ, чтобы кадр был уже с ним
        vm.lp.net_wait = if call == "click" || call == "key" {
            1500.0
        } else {
            0.0
        };
        let ran = vm.event_loop();
        vm.lp.clock = vm.lp.clock.max(vm.lp.limit);
        // такт, на котором страница ничего не выполнила, DOM не меняет: кадр сериализовать незачем
        if !(call.is_empty() && ran == 0) {
            emit(vm, call == "click" || call == "key");
        }
        write_wake(vm);
        let mut o = std::io::stdout().lock();
        let _ = o.write_all(b"DONE\n");
        let _ = o.flush();
    }
}

// Строка «WAKE <мс>» перед кадром или DONE: через сколько мс странице нужен следующий такт (-1 — не нужен).
// Старое окно такие строки пропускает (протокол читает только известные строки).
fn write_wake(vm: &VM) {
    use std::io::Write;
    let mut o = std::io::stdout().lock();
    let _ = write!(o, "WAKE {}\n", vm.wake_ms());
    let _ = o.flush();
}

// Запрос раскладки окну (мост геометрии, этап 8A1). Движок пишет «LAYOUT <байт>» и html документа,
// окно отвечает строками «<номер элемента>» и 11 чисел (x y w h, рамки верх-право-низ-лево, отступы снизу и справа,
// биты признаков — см. layout::paint::scene::GeoNode) и строкой «END».
// Вне --serve окна нет: None, и страница получает прежний ответ.
pub(super) static LAYOUT_RUNS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(super) type GeoBox = [f64; 11];
pub(super) fn layout_request(html: &str) -> Option<FxHashMap<u32, GeoBox>> {
    use std::io::Write;
    if !SERVING.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    {
        let mut o = std::io::stdout().lock();
        if write!(o, "LAYOUT {}\n{}\n", html.len(), html).is_err() || o.flush().is_err() {
            return None;
        }
    }
    let stdin = std::io::stdin();
    let mut map: FxHashMap<u32, GeoBox> = FxHashMap::default();
    loop {
        let mut raw = String::new();
        if stdin.read_line(&mut raw).unwrap_or(0) == 0 {
            return None;
        }
        let p: Vec<&str> = raw.split_whitespace().collect();
        if p.first() == Some(&"END") {
            break;
        }
        let Some(id) = p.first().and_then(|x| x.parse::<u32>().ok()) else {
            continue;
        };
        let v: Vec<f64> = p.iter().skip(1).filter_map(|x| x.parse().ok()).collect();
        if let Ok(b) = GeoBox::try_from(v) {
            map.insert(id, b);
        }
    }
    let n = LAYOUT_RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if std::env::var("GEO_TRACE").is_ok() {
        eprintln!("геометрия: пересчёт раскладки №{n}");
    }
    Some(map)
}
