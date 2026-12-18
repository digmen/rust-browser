// Хозяин страницы: обращения dom.js к движку, загрузка скриптов, сеть, eval.
use super::*;

// после перевода скрипта такого размера (байт) возвращаем освобождённую память ОС
pub(super) const TRIM_MIN: usize = 100_000;

// ---------- обращения страницы к движку ----------
#[derive(Default)]
pub(super) struct Host {
    pub(super) comp: Option<Box<Comp>>,
    pub(super) lazy: FxHashMap<u32, LazyInfo>,
    // исходный текст классов по номеру функции-конструктора (для toString)
    pub(super) fn_text: FxHashMap<u32, Rc<str>>,
    pub(super) lazy_thr: u32,
    pub(super) stat: Stat,
    pub(super) files: FxHashMap<String, std::path::PathBuf>,
    pub(super) live: bool,
    pub(super) ok: usize,
    pub(super) failed: Vec<String>,
    pub(super) src_bytes: usize,
    pub(super) t_compile: f64,
    pub(super) t_exec: f64,
    pub(super) t_fetch: f64,
    pub(super) n_fetch: usize,
    pub(super) net_tx: Option<std::sync::mpsc::Sender<(u32, Option<net::Resp>)>>,
    pub(super) net_rx: Option<std::sync::mpsc::Receiver<(u32, Option<net::Resp>)>>,
    pub(super) net_cbs: FxHashMap<u32, V>,
    pub(super) net_id: u32,
    pub(super) net_ready: Vec<(V, Option<net::Resp>)>,
    pub(super) mods: Mods,
    // мост геометрии (8A1): хэш html, по которому посчитана раскладка, и прямоугольники элементов
    pub(super) geo_key: Option<u64>,
    /// номер сериализации документа, для которой уже проверен кэш раскладки
    pub(super) geo_serial: u64,
    pub(super) geo: FxHashMap<u32, super::serve::GeoBox>,
}

impl VM {
    // Function.prototype.toString: у классов исходный текст, у остальных функций заглушка
    pub(super) fn fn_to_string(&self, f: &V) -> Str {
        if let V::C(c) = f {
            if let Some(t) = self.host.fn_text.get(&c.fid) {
                return t.as_ref().into();
            }
        }
        "function () { [native code] }".into()
    }
    // ответ сети → [код, тело, [имя, значение…], адрес] или null
    pub(super) fn resp_v(&mut self, r: Option<net::Resp>) -> V {
        let Some(r) = r else { return V::N };
        let h: Vec<V> = r
            .headers
            .iter()
            .flat_map(|(k, v)| [V::S(k.as_str().into()), V::S(v.as_str().into())])
            .collect();
        // текст нужен скриптам и стилям; у больших двоичных ответов (видео, картинки) его не строим: тело отдаётся байтами в пятом элементе
        let ct = r.header("content-type").unwrap_or("").to_ascii_lowercase();
        let textual = ct.is_empty()
            || ct.starts_with("text/")
            || [
                "json",
                "javascript",
                "ecmascript",
                "xml",
                "html",
                "svg",
                "x-www-form",
            ]
            .iter()
            .any(|k| ct.contains(k));
        let text = if textual || r.body.len() <= (1 << 20) {
            r.text()
        } else {
            String::new()
        };
        let buf = self.new_buf(r.body);
        arr(vec![
            V::F(r.status as f64),
            V::S(text.into()),
            arr(h),
            V::S(r.url.as_str().into()),
            buf,
        ])
    }
    // отдать странице пришедшие ответы; wait — сколько можно ждать первого, если готовых нет
    pub(super) fn net_poll(&mut self, wait: Option<std::time::Duration>) -> usize {
        let mut got: Vec<(V, Option<net::Resp>)> = std::mem::take(&mut self.host.net_ready);
        if let Some(rx) = &self.host.net_rx {
            if got.is_empty() {
                if let Some(w) = wait {
                    if let Ok(x) = rx.recv_timeout(w) {
                        if let Some(cb) = self.host.net_cbs.remove(&x.0) {
                            got.push((cb, x.1));
                        }
                    }
                }
            }
            while let Ok(x) = rx.try_recv() {
                if let Some(cb) = self.host.net_cbs.remove(&x.0) {
                    got.push((cb, x.1));
                }
            }
        }
        let n = got.len();
        if n > 0 {
            prog("net", self.host.net_cbs.len(), self.host.n_fetch);
        }
        for (cb, r) in got {
            let v = self.resp_v(r);
            if self.call_fn(&cb, V::U, vec![v]).is_none() {
                let e = self.exc.take().unwrap();
                self.report(&e, "в ответе сети");
            }
            self.drain_micro();
        }
        n
    }
    // PROG_DBG=1: размеры таблиц движка одной строкой
    pub(super) fn dbg_sizes(&self) -> String {
        let (nseq, nrules, nins) = self.segs.iter().fold((0, 0, 0), |a, c| {
            (a.0 + c.seq.len(), a.1 + c.rules.len(), a.2 + c.ins.len())
        });
        let (cs, cn, cf) = self.host.comp.as_ref().map_or((0, 0, 0), |c| {
            (c.strs.len(), c.consts.len(), c.fn_base + c.fns.len())
        });
        format!(
            "размеры: Obj {} Kind {} V {} MapData {}; ключей {} констант {} функций {} (в переводчике: имён {} констант {} функций {}) отложенных {} кусков {} seq {} правил {} команд {}",
            std::mem::size_of::<Obj>(),
            std::mem::size_of::<Kind>(),
            std::mem::size_of::<V>(),
            std::mem::size_of::<MapData>(),
            self.keys.len(),
            self.consts.len(),
            self.fns.len(),
            cs,
            cn,
            cf,
            self.host.lazy.len(),
            self.segs.len(),
            nseq,
            nrules,
            nins
        )
    }
    pub(super) fn net_pending(&self) -> bool {
        !self.host.net_cbs.is_empty() || !self.host.net_ready.is_empty()
    }
    // раскладка окна для одного элемента (мост геометрии, синхронно). Кэш — до смены html документа
    // (хэш html — версия DOM): пока DOM не менялся, раскладку у окна не просим.
    pub(super) fn layout_rect(&mut self, jid: &V, html: &V, serial: &V) -> V {
        use std::hash::{Hash, Hasher};
        let id = match jid {
            V::F(x) => *x as u32,
            _ => return V::N,
        };
        if !matches!(html, V::S(_)) {
            return V::N;
        }
        // тот же номер сериализации — тот же html: не копируем и не хэшируем весь документ на каждый вызов
        let serial = match serial {
            V::F(x) => *x as u64,
            _ => 0,
        };
        if serial == 0 || self.host.geo_serial != serial {
            let s = self.to_str(html).to_string();
            let mut hs = std::collections::hash_map::DefaultHasher::new();
            s.hash(&mut hs);
            let key = hs.finish();
            if self.host.geo_key != Some(key) {
                let Some(map) = super::serve::layout_request(&s) else {
                    return V::N;
                };
                self.host.geo = map;
                self.host.geo_key = Some(key);
            }
            self.host.geo_serial = serial;
        }
        match self.host.geo.get(&id) {
            None => V::N,
            // [x, y, w, h, top, left, right, bottom, рамки t r b l, отступы снизу и справа, признаки]
            Some(g) => {
                let [x, y, w, h, bt, br, bb, bl, pb, pr, flags] = *g;
                arr([x, y, w, h, y, x, x + w, y + h, bt, br, bb, bl, pb, pr, flags].into_iter().map(V::F).collect())
            }
        }
    }

    pub(super) fn host_native(&mut self, n: Nat, this: V, args: &[V]) -> V {
        let a = |i: usize| args.get(i).cloned().unwrap_or(V::U);
        match n {
            Nat::HostParse => {
                let s = self.to_str(&a(0));
                let toks = html_tokens(&s);
                let mut out = Vec::with_capacity(toks.len());
                for t in toks {
                    out.push(match t {
                        Tok::Start(nm, at, sc) => arr(vec![
                            V::F(1.0),
                            V::S(nm.into()),
                            arr(at
                                .into_iter()
                                .flat_map(|(k, v)| [V::S(k.into()), V::S(v.into())])
                                .collect()),
                            V::B(sc),
                        ]),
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
                let src = self.to_str(&a(0));
                let name = self.to_str(&a(1));
                if std::env::var("JSVM_TRACE").is_ok() {
                    eprintln!("> {} ({} байт)", name, src.len());
                }
                match self.run_source(&src, &name, false) {
                    Ok(_) => {
                        self.host.ok += 1;
                        V::B(true)
                    }
                    Err(m) => {
                        eprintln!("скрипт {} :: исключение: {}", name, m);
                        self.host.failed.push(format!("{}: {}", name, m));
                        V::B(false)
                    }
                }
            }
            // скрипт type=module: (ключ, текст или null — тогда файл по адресу, имя); ошибка печатается, как у обычного скрипта
            Nat::HostExecModule => {
                let key = self.to_str(&a(0)).to_string();
                let text = match a(1) {
                    V::S(t) => Some(t.to_string()),
                    _ => None,
                };
                if std::env::var("JSVM_TRACE").is_ok() {
                    eprintln!("> модуль {}", key);
                }
                match self.mod_run_page(&key, text) {
                    Ok(()) => {
                        self.host.ok += 1;
                        V::B(true)
                    }
                    Err(e) => {
                        let m = self.to_str(&e).to_string();
                        eprintln!("модуль {} :: исключение: {}", key, m);
                        self.host.failed.push(format!("{}: {}", key, m));
                        V::B(false)
                    }
                }
            }
            // <script type=importmap>: (текст, адрес страницы)
            Nat::HostImportMap => {
                let t = self.to_str(&a(0)).to_string();
                let b = self.to_str(&a(1)).to_string();
                V::B(self.mod_importmap(&t, &b))
            }
            // сохранённый ответ по адресу вместо сети: текст или null
            // ответ: [код, тело, [имя, значение, ...], адрес] или null при сетевой ошибке.
            // Сначала сохранённые файлы (режим записанной копии), затем настоящая сеть (режим --open).
            // fetch — ждать ответ; fetchAsync — запрос уходит в фоновый поток, ответ отдаёт цикл событий вызовом a(5)
            Nat::HostFetch | Nat::HostFetchAsync => {
                let url = self.to_str(&a(0)).to_string();
                let key = url.split('#').next().unwrap_or("").to_string();
                let cb = if n == Nat::HostFetchAsync {
                    Some(a(5))
                } else {
                    None
                };
                let local: Option<Option<net::Resp>> =
                    if let Some(p) = self.host.files.get(&key).cloned() {
                        Some(std::fs::read(p).ok().map(|b| net::Resp {
                            status: 200,
                            headers: vec![],
                            body: b,
                            url: key.clone(),
                        }))
                    } else if !self.host.live {
                        Some(None)
                    } else {
                        None
                    };
                if let Some(r) = local {
                    let Some(cb) = cb else { return self.resp_v(r) };
                    self.host.net_ready.push((cb, r));
                    return V::U;
                }
                let method = match a(1) {
                    V::U | V::N => "GET".to_string(),
                    m => self.to_str(&m).to_string(),
                };
                let mut hs: Vec<(String, String)> = Vec::new();
                if let V::A(x) = a(2) {
                    let x = x.borrow().clone();
                    for c in x.chunks(2) {
                        if c.len() == 2 {
                            hs.push((
                                self.to_str(&c[0]).to_string(),
                                self.to_str(&c[1]).to_string(),
                            ));
                        }
                    }
                }
                let body = match a(3) {
                    V::U | V::N => None,
                    b => Some(self.to_str(&b).to_string()),
                };
                let bin = matches!(a(4), V::B(true));
                let raw: Option<Vec<u8>> = body.as_ref().map(|b| {
                    if bin {
                        b.chars().map(|c| c as u32 as u8).collect()
                    } else {
                        b.as_bytes().to_vec()
                    }
                });
                self.host.n_fetch += 1;
                if let Some(cb) = cb {
                    if self.host.net_rx.is_none() {
                        let (tx, rx) = std::sync::mpsc::channel();
                        self.host.net_tx = Some(tx);
                        self.host.net_rx = Some(rx);
                    }
                    let tx = self.host.net_tx.clone().unwrap();
                    self.host.net_id += 1;
                    let id = self.host.net_id;
                    self.host.net_cbs.insert(id, cb);
                    let trace = std::env::var("NET_TIME").is_ok();
                    std::thread::spawn(move || {
                        let tf = Instant::now();
                        let r = net::request(&method, &key, &hs, raw.as_deref());
                        if trace {
                            eprintln!(
                                "  сеть фоном {:.0} мс {}",
                                tf.elapsed().as_secs_f64() * 1000.0,
                                key.chars().take(90).collect::<String>()
                            );
                        }
                        let _ = tx.send((id, r));
                    });
                    prog("net", self.host.net_cbs.len(), self.host.n_fetch);
                    return V::U;
                }
                prog("fetch", 0, self.host.n_fetch);
                let tf = Instant::now();
                let rq = net::request(&method, &key, &hs, raw.as_deref());
                self.host.t_fetch += tf.elapsed().as_secs_f64() * 1000.0;
                if std::env::var("NET_TIME").is_ok() {
                    eprintln!(
                        "  сеть {:.0} мс {}",
                        tf.elapsed().as_secs_f64() * 1000.0,
                        key.chars().take(90).collect::<String>()
                    );
                }
                if let Some(r) = &rq {
                    if r.status >= 400 && std::env::var("NET_LOG").is_ok() {
                        eprintln!(
                            "  запрос {:?}\n  тело {}\n  ответ {}",
                            hs,
                            body.as_deref()
                                .unwrap_or("")
                                .chars()
                                .take(400)
                                .collect::<String>(),
                            r.text().chars().take(300).collect::<String>()
                        );
                    }
                }
                self.resp_v(rq)
            }
            // вызвать конструктор на уже готовом объекте (обновление пользовательских элементов)
            Nat::HostConstruct => {
                let f = a(0);
                let th = a(1);
                let xs = match a(2) {
                    V::A(x) => x.borrow().clone(),
                    _ => Vec::new(),
                };
                self.new_target = true;
                let k = xs.len();
                self.st.extend(xs);
                self.invoke(f, th, k)
            }
            Nat::HostSetProto => {
                if let (V::O(o), p) = (&a(0), a(1)) {
                    o.borrow_mut().proto = p;
                }
                a(0)
            }
            Nat::Eval => {
                let x = a(0);
                let V::S(src) = &x else { return x };
                match self.run_source(&src.clone(), "eval", true) {
                    Ok(v) => v,
                    Err(_) => V::U,
                }
            }
            // мост геометрии (8A1): (номер элемента, html документа) → [x, y, w, h, top, left, right, bottom], нули без коробки, null неизвестен
            Nat::HostLayoutRect => self.layout_rect(&a(0), &a(1), &a(2)),
            _ => {
                let _ = this;
                self.throw_err(1, "host")
            }
        }
    }

    // перевести и выполнить исходник; with_value — вернуть значение последнего выражения (для eval)
    pub(super) fn run_source(
        &mut self,
        src: &str,
        _name: &str,
        with_value: bool,
    ) -> Result<V, String> {
        let Some(mut cp) = self.host.comp.take() else {
            self.throw_err(3, "eval is not available");
            return Err("нет переводчика".into());
        };
        let t0 = Instant::now();
        // большие скрипты переводятся лениво: тела функций разбираются при первом вызове (память и время загрузки)
        let thr = lazy_thr(src.len());
        if thr > 0 {
            self.host.lazy_thr = thr;
            cp.cur_src = Some(Rc::from(src));
            cp.cur_shift = 0;
            cp.slice = true;
        } else {
            cp.cur_src = Some(Rc::from(src));
            cp.cur_shift = 0;
            cp.slice = false;
        }
        let ee = EVAL_EARLY.swap(
            with_value || _name == "Function",
            std::sync::atomic::Ordering::Relaxed,
        );
        EVAL_GLOBAL.store(
            if _name == "Function" {
                2
            } else if with_value {
                1
            } else {
                0
            },
            std::sync::atomic::Ordering::Relaxed,
        );
        DEFER_OK.store(
            !with_value && _name != "Function",
            std::sync::atomic::Ordering::Relaxed,
        );
        // кэш кода: готовый перевод страницы с прошлого открытия (только обычные скрипты)
        let uk = if !with_value && _name != "Function" && cc_any() && src.len() >= CC_MIN {
            cc_key(src, thr)
        } else {
            0
        };
        let mut hit: Option<(u32, Vec<(String, u32)>)> = None;
        if uk != 0 && !cc_check() {
            if let Some(u) = cc_load(uk, src) {
                let lc = LinkCtx {
                    src: cp.cur_src.clone().unwrap_or_else(|| Rc::from("")),
                    slice: cp.slice,
                    old: Vec::new(),
                };
                hit = link(self, &mut cp, &u, &lc);
            }
        }
        let pt = if hit.is_some() {
            Some(Value::Null)
        } else {
            parse_tree_opt(src, thr, false)
        };
        DEFER_OK.store(false, std::sync::atomic::Ordering::Relaxed);
        EVAL_GLOBAL.store(0, std::sync::atomic::Ordering::Relaxed);
        EVAL_EARLY.store(ee, std::sync::atomic::Ordering::Relaxed);
        let Some(mut tree) = pt else {
            self.host.comp = Some(cp);
            if with_value {
                self.throw_err(3, "Invalid or unexpected token");
            }
            return Err("SyntaxError: не разобрался".into());
        };
        let dbg_big =
            src.len() > 100_000 && *PROG_DBG.get_or_init(|| std::env::var("PROG_DBG").is_ok());
        if dbg_big {
            eprintln!(
                "MEM script {} байт: после разбора в дерево: {}",
                src.len(),
                mem_line()
            );
        }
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
        if !with_value {
            prog(
                "compile",
                src.len(),
                self.host.ok + self.host.failed.len() + 1,
            );
        }
        let mut stat = std::mem::take(&mut self.host.stat);
        let (pfid, top) = if let Some(h) = hit {
            h
        } else {
            cp.ukey = uk;
            let r = load_script(self, &mut cp, &tree, false, false, &mut stat);
            cp.ukey = 0;
            r
        };
        cp.cur_src = None;
        cp.slice = false;
        self.host.stat = stat;
        self.host.comp = Some(cp);
        if dbg_big {
            eprintln!(
                "MEM script {} байт: после перевода (дерево ещё живо): {}",
                src.len(),
                mem_line()
            );
        }
        // большое дерево освобождаем в другом потоке, чтобы не ждать
        // для крупных скриптов ждём освобождения: чужие потоки возвращают блоки хозяину лениво, а trim_memory должен их увидеть
        if src.len() > 50_000 {
            let h = std::thread::spawn(move || drop(tree));
            if src.len() >= TRIM_MIN {
                let _ = h.join();
            }
        } else {
            drop(tree);
        }
        if dbg_big {
            eprintln!(
                "MEM script {} байт: после освобождения дерева: {}",
                src.len(),
                mem_line()
            );
        }
        if src.len() >= TRIM_MIN {
            trim_memory();
            if dbg_big {
                eprintln!("MEM script {} байт: после trim: {}", src.len(), mem_line());
            }
        }
        self.host.src_bytes += src.len();
        self.host.t_compile += t0.elapsed().as_secs_f64() * 1000.0;
        let t1 = Instant::now();
        let k = self.ks(rk);
        if with_value {
            let g = self.global.clone();
            self.set_prop(&g, k, V::U);
        }
        // eval выполняется внутри чужого вызова: исключение нужно отдать вызывающему как есть
        let saved = self.exc.take();
        let r = exec_script_keep(self, pfid, &top);
        self.host.t_exec += t1.elapsed().as_secs_f64() * 1000.0;
        // выполнение больших скриптов оставляет после себя разобранные заново тела и временные значения
        if src.len() >= TRIM_MIN {
            trim_memory();
        }
        if !with_value {
            prog(
                "run",
                self.host.src_bytes,
                self.host.ok + self.host.failed.len() + 1,
            );
        }
        match r {
            None => {
                if saved.is_some() {
                    self.exc = saved;
                }
                if with_value {
                    let g = self.global.clone();
                    Ok(self.get_prop(&g, k))
                } else {
                    Ok(V::U)
                }
            }
            Some(e) => {
                let m = self.to_str(&e).to_string();
                if with_value {
                    self.exc = Some(e);
                } else {
                    self.exc = saved;
                }
                Err(m)
            }
        }
    }
}

// как exec_script, но отдаёт само исключение
pub(super) fn exec_script_keep(vm: &mut VM, pfid: u32, top: &[(String, u32)]) -> Option<V> {
    let m = exec_script(vm, pfid, top);
    m.map(|_| vm.last_exc.take().unwrap_or(V::U))
}
