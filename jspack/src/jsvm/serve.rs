// --serve: страница остаётся живой для окна браузера.
use super::*;

// --serve: страница остаётся живой для окна браузера. В stdout кадры «FRAME <байт>\n<json>\n», из stdin команды:
// click <jid> <x> <y> | scroll <y> | tick <мс> | quit
pub(super) fn serve(vm: &mut VM, h: &V) {
    use std::io::{BufRead, Write};
    let stdout = std::io::stdout();
    let mut last = 0u64;
    let mut emit = |vm: &mut VM, force: bool| {
        if !vm.out.is_empty() { eprint!("{}", vm.out); vm.out.clear(); }
        let k = vm.ks("frame"); let f = vm.get_prop(h, k);
        let r = vm.invoke(f, h.clone(), 0);
        if let Some(e) = vm.exc.take() { eprintln!("кадр не собран: {}", vm.to_str(&e)); return; }
        let txt = vm.to_str(&r).to_string();
        use std::hash::{Hash, Hasher}; let mut hs = std::collections::hash_map::DefaultHasher::new(); txt.hash(&mut hs); let hv = hs.finish();
        if !force && hv == last { return; }
        last = hv;
        let mut o = stdout.lock(); let _ = write!(o, "FRAME {}\n{}\n", txt.len(), txt); let _ = o.flush();
    };
    prog("frame", 0, 0);
    emit(vm, true);
    let stdin = std::io::stdin();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let p: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| p.get(i).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.0);
        let (call, argv, run_ms): (&str, Vec<V>, f64) = match p.first().copied() {
            Some("click") => ("click", vec![V::F(num(1)), V::F(num(2)), V::F(num(3))], 1500.0),
            Some("hover") => ("hover", vec![V::F(num(1)), V::F(num(2)), V::F(num(3))], 100.0),
            Some("scroll") => ("scrollTo", vec![V::F(num(1))], 300.0),
            Some("tick") => ("", vec![], num(1).max(16.0)),
            Some("type") => ("type", vec![V::S(line.splitn(2, ' ').nth(1).unwrap_or("").into())], 300.0),
            Some("key") => ("key", vec![V::S(p.get(1).copied().unwrap_or("").into())], 1500.0),
            Some("eval") => ("eval", vec![V::S(line.splitn(2, ' ').nth(1).unwrap_or("").into())], 16.0),
            Some("quit") | None => break,
            _ => continue,
        };
        if !call.is_empty() {
            let k = vm.ks(call); let f = vm.get_prop(h, k);
            let n = argv.len(); for a in argv { vm.st.push(a); }
            let r = vm.invoke(f, h.clone(), n);
            if let Some(e) = vm.exc.take() { eprintln!("{}: {}", call, vm.to_str(&e)); } else if call == "click" || call == "eval" { eprintln!("{}: {}", if call == "click" { "щелчок" } else { "eval" }, vm.to_str(&r)); }
        }
        vm.lp.limit = vm.lp.clock + run_ms;
        // после щелчка и клавиши страница обычно что-то запрашивает: подождать ответ, чтобы кадр был уже с ним
        vm.lp.net_wait = if call == "click" || call == "key" { 1500.0 } else { 0.0 };
        vm.event_loop();
        vm.lp.clock = vm.lp.clock.max(vm.lp.limit);
        emit(vm, call == "click" || call == "key");
        let mut o = std::io::stdout().lock(); let _ = o.write_all(b"DONE\n"); let _ = o.flush();
    }
}
