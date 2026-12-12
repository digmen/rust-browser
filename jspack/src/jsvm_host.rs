// Связь движка со страницей: разбор HTML на лексемы, выполнение скриптов страницы, eval, new Function,
// выдача сохранённых файлов вместо сети. Подключается в jsvm.rs через include!.
// Дерево документа, события и объекты окна живут в jsvm_dom.js поверх этих вызовов.

// ---------- лексемы HTML ----------
// [1, имя, [атрибут, значение, ...], самозакрытый] начало тега; [2, имя] конец; [3, текст]; [4, комментарий]; [5, doctype]
const RAW_TEXT: &[&str] = &["script", "style", "xmp", "iframe", "noembed", "noframes", "noscript"];
const RC_DATA: &[&str] = &["textarea", "title"];

fn entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&", "lt" => "<", "gt" => ">", "quot" => "\"", "apos" => "'", "nbsp" => "\u{a0}", "copy" => "©", "reg" => "®", "trade" => "™",
        "hellip" => "…", "mdash" => "—", "ndash" => "–", "laquo" => "«", "raquo" => "»", "lsquo" => "‘", "rsquo" => "’", "ldquo" => "“", "rdquo" => "”",
        "bull" => "•", "middot" => "·", "times" => "×", "divide" => "÷", "deg" => "°", "plusmn" => "±", "para" => "¶", "sect" => "§", "euro" => "€",
        "pound" => "£", "yen" => "¥", "cent" => "¢", "shy" => "\u{ad}", "zwj" => "\u{200d}", "zwnj" => "\u{200c}", "lrm" => "\u{200e}", "rlm" => "\u{200f}",
        "thinsp" => "\u{2009}", "ensp" => "\u{2002}", "emsp" => "\u{2003}", "larr" => "←", "rarr" => "→", "uarr" => "↑", "darr" => "↓", "hearts" => "♥",
        _ => return None,
    })
}

fn decode_entities(s: &str) -> String {
    if !s.contains('&') { return s.to_string(); }
    let b = s.as_bytes(); let mut out = String::with_capacity(s.len()); let mut i = 0;
    while i < b.len() {
        if b[i] == b'&' {
            if b.get(i + 1) == Some(&b'#') {
                let (hex, st) = if matches!(b.get(i + 2), Some(b'x') | Some(b'X')) { (true, i + 3) } else { (false, i + 2) };
                let mut j = st; while j < b.len() && (if hex { b[j].is_ascii_hexdigit() } else { b[j].is_ascii_digit() }) { j += 1; }
                if j > st {
                    let n = u32::from_str_radix(&s[st..j], if hex { 16 } else { 10 }).unwrap_or(0xfffd);
                    let n = match n { 0 => 0xfffd, 0x80..=0x9f => [0x20ac, 0x81, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039, 0x152, 0x8d, 0x17d, 0x8f, 0x90, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0x9d, 0x17e, 0x178][(n - 0x80) as usize], n => n };
                    out.push(char::from_u32(n).unwrap_or('\u{fffd}'));
                    i = if b.get(j) == Some(&b';') { j + 1 } else { j }; continue;
                }
            } else {
                let mut j = i + 1; while j < b.len() && j - i < 12 && b[j].is_ascii_alphanumeric() { j += 1; }
                if let Some(e) = entity(&s[i + 1..j]) { if b.get(j) == Some(&b';') { out.push_str(e); i = j + 1; continue; } if matches!(&s[i + 1..j], "amp" | "lt" | "gt" | "quot" | "nbsp" | "copy" | "reg") { out.push_str(e); i = j; continue; } }
            }
        }
        let c = s[i..].chars().next().unwrap(); out.push(c); i += c.len_utf8();
    }
    out
}

enum Tok { Start(String, Vec<(String, String)>, bool), End(String), Text(String), Comment(String), Doctype(String) }

fn html_tokens(s: &str) -> Vec<Tok> {
    let b = s.as_bytes(); let n = b.len(); let mut out = Vec::new(); let mut i = 0; let mut text_from = 0;
    let flush = |out: &mut Vec<Tok>, from: usize, to: usize| if to > from { out.push(Tok::Text(decode_entities(&s[from..to]))) };
    while i < n {
        if b[i] != b'<' { i += 1; continue; }
        if s[i..].starts_with("<!--") {
            flush(&mut out, text_from, i);
            let e = s[i + 4..].find("-->").map_or(n, |x| i + 4 + x);
            out.push(Tok::Comment(s[i + 4..e].to_string())); i = (e + 3).min(n); text_from = i; continue;
        }
        if s[i..].starts_with("<!") || s[i..].starts_with("<?") {
            flush(&mut out, text_from, i);
            let e = s[i..].find('>').map_or(n, |x| i + x);
            let body = &s[i + 2..e];
            if body.len() >= 7 && body[..7].eq_ignore_ascii_case("doctype") { out.push(Tok::Doctype(body[7..].trim().to_string())) } else { out.push(Tok::Comment(body.to_string())) }
            i = (e + 1).min(n); text_from = i; continue;
        }
        let end = b.get(i + 1) == Some(&b'/');
        let st = if end { i + 2 } else { i + 1 };
        if !b.get(st).map_or(false, |c| c.is_ascii_alphabetic()) { i += 1; continue; }
        flush(&mut out, text_from, i);
        let mut j = st; while j < n && !matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'/' | b'>') { j += 1; }
        let name = s[st..j].to_ascii_lowercase();
        // атрибуты
        let mut attrs: Vec<(String, String)> = Vec::new(); let mut selfc = false;
        loop {
            while j < n && matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c') { j += 1; }
            if j >= n { break; }
            if b[j] == b'>' { j += 1; break; }
            if b[j] == b'/' { if b.get(j + 1) == Some(&b'>') { selfc = true; j += 2; break; } j += 1; continue; }
            let a0 = j; j += 1; while j < n && !matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'/' | b'>' | b'=') { j += 1; }
            let an = s[a0..j].to_ascii_lowercase();
            while j < n && matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c') { j += 1; }
            let mut av = String::new();
            if j < n && b[j] == b'=' {
                j += 1; while j < n && matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c') { j += 1; }
                if j < n && (b[j] == b'"' || b[j] == b'\'') { let q = b[j]; let v0 = j + 1; let e = s[v0..].find(q as char).map_or(n, |x| v0 + x); av = decode_entities(&s[v0..e]); j = (e + 1).min(n); }
                else { let v0 = j; while j < n && !matches!(b[j], b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'>') { j += 1; } av = decode_entities(&s[v0..j]); }
            }
            if !end && !attrs.iter().any(|(k, _)| *k == an) { attrs.push((an, av)); }
        }
        i = j; text_from = i;
        if end { out.push(Tok::End(name)); continue; }
        let raw = RAW_TEXT.contains(&name.as_str()); let rc = RC_DATA.contains(&name.as_str());
        out.push(Tok::Start(name.clone(), attrs, selfc));
        if (raw || rc) && !selfc {
            // текст до </имя
            let mut k = i; let close = loop {
                match s[k..].find("</") { None => break n, Some(x) => {
                    let p = k + x; let q = p + 2 + name.len();
                    if q <= n && s[p + 2..q].eq_ignore_ascii_case(&name) && b.get(q).map_or(true, |c| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' | b'/' | b'>')) { break p; }
                    k = p + 2;
                } }
            };
            if close > i { out.push(Tok::Text(if rc { decode_entities(&s[i..close]) } else { s[i..close].to_string() })); }
            if close < n { out.push(Tok::End(name)); i = s[close..].find('>').map_or(n, |x| close + x + 1); } else { i = n; }
            text_from = i;
        }
    }
    flush(&mut out, text_from, n);
    out
}

// ---------- обращения страницы к движку ----------
#[derive(Default)]
struct Host { comp: Option<Box<Comp>>, lazy: FxHashMap<u32, LazyInfo>, lazy_thr: u32, stat: Stat, files: FxHashMap<String, std::path::PathBuf>, live: bool, ok: usize, failed: Vec<String>, src_bytes: usize, t_compile: f64, t_exec: f64, t_fetch: f64, n_fetch: usize,
    net_tx: Option<std::sync::mpsc::Sender<(u32, Option<net::Resp>)>>, net_rx: Option<std::sync::mpsc::Receiver<(u32, Option<net::Resp>)>>, net_cbs: FxHashMap<u32, V>, net_id: u32, net_ready: Vec<(V, Option<net::Resp>)> }

impl VM {
    // ответ сети → [код, тело, [имя, значение…], адрес] или null
    fn resp_v(&mut self, r: Option<net::Resp>) -> V {
        let Some(r) = r else { return V::N };
        let h: Vec<V> = r.headers.iter().flat_map(|(k, v)| [V::S(k.as_str().into()), V::S(v.as_str().into())]).collect();
        arr(vec![V::F(r.status as f64), V::S(r.text().into()), arr(h), V::S(r.url.as_str().into())])
    }
    // отдать странице пришедшие ответы; wait — сколько можно ждать первого, если готовых нет
    fn net_poll(&mut self, wait: Option<std::time::Duration>) -> usize {
        let mut got: Vec<(V, Option<net::Resp>)> = std::mem::take(&mut self.host.net_ready);
        if let Some(rx) = &self.host.net_rx {
            if got.is_empty() { if let Some(w) = wait { if let Ok(x) = rx.recv_timeout(w) { if let Some(cb) = self.host.net_cbs.remove(&x.0) { got.push((cb, x.1)); } } } }
            while let Ok(x) = rx.try_recv() { if let Some(cb) = self.host.net_cbs.remove(&x.0) { got.push((cb, x.1)); } }
        }
        let n = got.len();
        if n > 0 { prog("net", self.host.net_cbs.len(), self.host.n_fetch); }
        for (cb, r) in got {
            let v = self.resp_v(r);
            if self.call_fn(&cb, V::U, vec![v]).is_none() { let e = self.exc.take().unwrap(); self.report(&e, "в ответе сети"); }
            self.drain_micro();
        }
        n
    }
    fn net_pending(&self) -> bool { !self.host.net_cbs.is_empty() || !self.host.net_ready.is_empty() }
    fn host_native(&mut self, n: Nat, this: V, args: &[V]) -> V {
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        match n {
            Nat::HostParse => {
                let s = self.to_str(&a(0));
                let toks = html_tokens(&s);
                let mut out = Vec::with_capacity(toks.len());
                for t in toks {
                    out.push(match t {
                        Tok::Start(nm, at, sc) => arr(vec![V::F(1.0), V::S(nm.into()), arr(at.into_iter().flat_map(|(k, v)| [V::S(k.into()), V::S(v.into())]).collect()), V::B(sc)]),
                        Tok::End(nm) => arr(vec![V::F(2.0), V::S(nm.into())]),
                        Tok::Text(t) => arr(vec![V::F(3.0), V::S(t.into())]),
                        Tok::Comment(t) => arr(vec![V::F(4.0), V::S(t.into())]),
                        Tok::Doctype(t) => arr(vec![V::F(5.0), V::S(t.into())]),
                    });
                }
                arr(out)
            }
            // выполнить текст как отдельный скрипт страницы; ошибка не выходит наружу, а печатается, как в консоли Chrome
            Nat::HostExec => {
                let src = self.to_str(&a(0)); let name = self.to_str(&a(1));
                if std::env::var("JSVM_TRACE").is_ok() { eprintln!("> {} ({} байт)", name, src.len()); }
                match self.run_source(&src, &name, false) {
                    Ok(_) => { self.host.ok += 1; V::B(true) }
                    Err(m) => { eprintln!("скрипт {} :: исключение: {}", name, m); self.host.failed.push(format!("{}: {}", name, m)); V::B(false) }
                }
            }
            // сохранённый ответ по адресу вместо сети: текст или null
            // ответ: [код, тело, [имя, значение, ...], адрес] или null при сетевой ошибке.
            // Сначала сохранённые файлы (режим записанной копии), затем настоящая сеть (режим --open).
            // fetch — ждать ответ; fetchAsync — запрос уходит в фоновый поток, ответ отдаёт цикл событий вызовом a(5)
            Nat::HostFetch | Nat::HostFetchAsync => {
                let url = self.to_str(&a(0)).to_string();
                let key = url.split('#').next().unwrap_or("").to_string();
                let cb = if n == Nat::HostFetchAsync { Some(a(5)) } else { None };
                let local: Option<Option<net::Resp>> = if let Some(p) = self.host.files.get(&key).cloned() {
                    Some(std::fs::read(p).ok().map(|b| net::Resp { status: 200, headers: vec![], body: b, url: key.clone() }))
                } else if !self.host.live { Some(None) } else { None };
                if let Some(r) = local {
                    let Some(cb) = cb else { return self.resp_v(r) };
                    self.host.net_ready.push((cb, r)); return V::U;
                }
                let method = match a(1) { V::U | V::N => "GET".to_string(), m => self.to_str(&m).to_string() };
                let mut hs: Vec<(String, String)> = Vec::new();
                if let V::A(x) = a(2) { let x = x.borrow().clone(); for c in x.chunks(2) { if c.len() == 2 { hs.push((self.to_str(&c[0]).to_string(), self.to_str(&c[1]).to_string())); } } }
                let body = match a(3) { V::U | V::N => None, b => Some(self.to_str(&b).to_string()) };
                let bin = matches!(a(4), V::B(true));
                let raw: Option<Vec<u8>> = body.as_ref().map(|b| if bin { b.chars().map(|c| c as u32 as u8).collect() } else { b.as_bytes().to_vec() });
                self.host.n_fetch += 1;
                if let Some(cb) = cb {
                    if self.host.net_rx.is_none() { let (tx, rx) = std::sync::mpsc::channel(); self.host.net_tx = Some(tx); self.host.net_rx = Some(rx); }
                    let tx = self.host.net_tx.clone().unwrap();
                    self.host.net_id += 1; let id = self.host.net_id; self.host.net_cbs.insert(id, cb);
                    let trace = std::env::var("NET_TIME").is_ok();
                    std::thread::spawn(move || {
                        let tf = Instant::now(); let r = net::request(&method, &key, &hs, raw.as_deref());
                        if trace { eprintln!("  сеть фоном {:.0} мс {}", tf.elapsed().as_secs_f64() * 1000.0, key.chars().take(90).collect::<String>()); }
                        let _ = tx.send((id, r));
                    });
                    prog("net", self.host.net_cbs.len(), self.host.n_fetch);
                    return V::U;
                }
                prog("fetch", 0, self.host.n_fetch);
                let tf = Instant::now(); let rq = net::request(&method, &key, &hs, raw.as_deref()); self.host.t_fetch += tf.elapsed().as_secs_f64() * 1000.0;
                if std::env::var("NET_TIME").is_ok() { eprintln!("  сеть {:.0} мс {}", tf.elapsed().as_secs_f64() * 1000.0, key.chars().take(90).collect::<String>()); }
                if let Some(r) = &rq { if r.status >= 400 && std::env::var("NET_LOG").is_ok() { eprintln!("  запрос {:?}\n  тело {}\n  ответ {}", hs, body.as_deref().unwrap_or("").chars().take(400).collect::<String>(), r.text().chars().take(300).collect::<String>()); } }
                self.resp_v(rq)
            }
            // вызвать конструктор на уже готовом объекте (обновление пользовательских элементов)
            Nat::HostConstruct => {
                let f = a(0); let th = a(1);
                let xs = match a(2) { V::A(x) => x.borrow().clone(), _ => Vec::new() };
                self.new_target = true; let k = xs.len(); self.st.extend(xs);
                self.invoke(f, th, k)
            }
            Nat::HostSetProto => { if let (V::O(o), p) = (&a(0), a(1)) { o.borrow_mut().proto = p; } a(0) }
            Nat::Eval => {
                let x = a(0);
                let V::S(src) = &x else { return x };
                match self.run_source(&src.clone(), "eval", true) { Ok(v) => v, Err(_) => V::U }
            }
            _ => { let _ = this; self.throw_err(1, "host") }
        }
    }

    // перевести и выполнить исходник; with_value — вернуть значение последнего выражения (для eval)
    fn run_source(&mut self, src: &str, _name: &str, with_value: bool) -> Result<V, String> {
        let Some(mut cp) = self.host.comp.take() else { self.throw_err(3, "eval is not available"); return Err("нет переводчика".into()) };
        let t0 = Instant::now();
        // большие скрипты переводятся лениво: тела функций разбираются при первом вызове (память и время загрузки)
        let thr = lazy_thr(src.len());
        if thr > 0 { self.host.lazy_thr = thr; cp.cur_src = Some(Rc::from(src)); cp.cur_shift = 0; }
        let Some(mut tree) = parse_tree_opt(src, thr, false) else {
            self.host.comp = Some(cp);
            if with_value { self.throw_err(3, "Invalid or unexpected token"); }
            return Err("SyntaxError: не разобрался".into());
        };
        let dbg_big = src.len() > 100_000 && *PROG_DBG.get_or_init(|| std::env::var("PROG_DBG").is_ok());
        if dbg_big { eprintln!("MEM script {} байт: после разбора в дерево: {}", src.len(), mem_line()); }
        let rk = " ev";
        if with_value {
            if let Some(body) = tree.get_mut("body").and_then(|b| b.as_array_mut()) {
                if let Some(last) = body.last_mut() {
                    if ty(last) == "ExpressionStatement" {
                        let e = last["expression"].take();
                        *last = json!({"type":"ExpressionStatement","expression":{"type":"AssignmentExpression","operator":"=","left":{"type":"Identifier","name":rk},"right":e}});
                    }
                }
            }
        }
        if !with_value { prog("compile", src.len(), self.host.ok + self.host.failed.len() + 1); }
        let mut stat = std::mem::take(&mut self.host.stat);
        let (pfid, top) = load_script(self, &mut cp, &tree, false, false, &mut stat);
        self.host.stat = stat; self.host.comp = Some(cp);
        if dbg_big { eprintln!("MEM script {} байт: после перевода (дерево ещё живо): {}", src.len(), mem_line()); }
        // большое дерево освобождаем в другом потоке, чтобы не ждать
        if src.len() > 50_000 { std::thread::spawn(move || drop(tree)); } else { drop(tree); }
        if dbg_big { eprintln!("MEM script {} байт: после освобождения дерева: {}", src.len(), mem_line()); }
        self.host.src_bytes += src.len(); self.host.t_compile += t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = Instant::now();
        let k = self.ks(rk);
        if with_value { let g = self.global.clone(); self.set_prop(&g, k, V::U); }
        // eval выполняется внутри чужого вызова: исключение нужно отдать вызывающему как есть
        let saved = self.exc.take();
        let r = exec_script_keep(self, pfid, &top);
        self.host.t_exec += t1.elapsed().as_secs_f64() * 1000.0;
        if !with_value { prog("run", self.host.src_bytes, self.host.ok + self.host.failed.len() + 1); }
        match r {
            None => { if saved.is_some() { self.exc = saved; } if with_value { let g = self.global.clone(); Ok(self.get_prop(&g, k)) } else { Ok(V::U) } }
            Some(e) => {
                let m = self.to_str(&e).to_string();
                if with_value { self.exc = Some(e); } else { self.exc = saved; }
                Err(m)
            }
        }
    }
}

// как exec_script, но отдаёт само исключение
fn exec_script_keep(vm: &mut VM, pfid: u32, top: &[(String, u32)]) -> Option<V> {
    let m = exec_script(vm, pfid, top);
    m.map(|_| vm.last_exc.take().unwrap_or(V::U))
}
