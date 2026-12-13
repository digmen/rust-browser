// Модули ES (import/export): загрузка графа, связывание привязок, выполнение.
// По мотивам Boa (MIT): core/engine/src/module/source.rs и module/mod.rs — порядок разрешения экспортов
// (ResolveExport, GetExportedNames), связывания и выполнения по ECMA-262 §16.2.1.5–16.2.1.6.
// Устройство своё: у каждого модуля кадр верхней функции живёт в vm.scripts, привязка импорта — ячейка со ссылкой
// на ячейку экспортёра (живая привязка, читается командой ImpGet), пространство имён — объект с геттерами ModGet.
// Верхний await: тело модуля идёт сопрограммой, ожидание — прогоном цикла событий (последовательно, не по спецификации).
// JSON-модули, importmap и скрипты type=module страницы — здесь же (mod_rkey, mod_importmap, mod_run_page).
use super::*;

// запись о модуле в реестре
pub(super) struct ModRec {
    pub(super) key: String,
    // запросы (import ... from 'x') в порядке появления и загруженные по ним модули
    pub(super) reqs: Vec<String>,
    pub(super) deps: Vec<usize>,
    // (локальное имя, номер запроса, имя у экспортёра; None = пространство имён)
    pub(super) imports: Vec<(String, usize, Option<String>)>,
    // (имя наружу, локальное имя)
    pub(super) locals: Vec<(String, String)>,
    // (имя наружу, номер запроса, имя у экспортёра; None = пространство имён)
    pub(super) indirect: Vec<(String, usize, Option<String>)>,
    pub(super) stars: Vec<usize>,
    pub(super) pfid: u32,
    pub(super) top: FxHashMap<String, u32>,
    pub(super) sid: u32,
    // 0 не связан, 1 связывается, 2 связан, 3 выполняется, 4 выполнен, 5 ошибка
    pub(super) status: u8,
    pub(super) err: Option<V>,
    pub(super) idx: usize,
    pub(super) anc: usize,
    pub(super) ns: Option<V>,
    pub(super) meta: Option<V>,
    // в теле есть await / for await вне функций (top-level await)
    pub(super) tla: bool,
}
#[derive(Default)]
pub(super) struct Mods {
    pub(super) list: Vec<ModRec>, pub(super) by_key: FxHashMap<String, usize>,
    // importmap страницы: imports и scopes (префикс области, список «имя → адрес»); адреса уже приведены к ключам
    pub(super) imports: Vec<(String, String)>, pub(super) scopes: Vec<(String, Vec<(String, String)>)>,
}

// результат ResolveExport
#[derive(Clone, PartialEq)]
pub(super) enum Res { Null, Ambig, Bind(usize, Option<String>) }

// что вынул из дерева prep_module
#[derive(Default)]
struct ModInfo {
    reqs: Vec<String>,
    imports: Vec<(String, usize, Option<String>)>,
    locals: Vec<(String, String)>,
    indirect: Vec<(String, usize, Option<String>)>,
    stars: Vec<usize>,
    tla: bool,
}

// await или for await вне вложенных функций
fn has_tla(v: &Value) -> bool {
    match v {
        Value::Object(m) => {
            match m.get("type").and_then(|t| t.as_str()) {
                Some("AwaitExpression") => return true,
                Some("ForOfStatement") if m.get("await") == Some(&Value::Bool(true)) => return true,
                Some(t) if is_fn(t) => return false,
                _ => {}
            }
            m.values().any(has_tla)
        }
        Value::Array(xs) => xs.iter().any(has_tla),
        _ => false,
    }
}

// запрос JSON-модуля хранится как «адрес + метка»; тот же адрес с меткой — отдельный модуль в реестре
const JSON_MARK: &str = "\0json";

// import ... with { type: 'json' }
fn import_json(s: &Value) -> bool {
    for f in ["attributes", "assertions", "with"] {
        if let Some(xs) = s[f].as_array() {
            if xs.iter().any(|a| name_of(&a["key"]) == "type" && a["value"]["value"].as_str() == Some("json")) { return true; }
        }
    }
    false
}

fn name_of(v: &Value) -> String { v["name"].as_str().or_else(|| v["value"].as_str()).unwrap_or("").to_string() }
fn req_idx(mi: &mut ModInfo, r: &str) -> usize {
    match mi.reqs.iter().position(|x| x == r) { Some(i) => i, None => { mi.reqs.push(r.to_string()); mi.reqs.len() - 1 } }
}

// Дерево модуля → дерево обычной программы: import-объявления убираются (их привязки заводит переводчик),
// export-объявления превращаются в обычные, а список экспортов и запросов возвращается отдельно.
fn prep_module(tree: &mut Value) -> ModInfo {
    let mut mi = ModInfo::default();
    let body = tree["body"].take();
    let Value::Array(stmts) = body else { return mi };
    let mut out: Vec<Value> = Vec::with_capacity(stmts.len());
    // export { a as b } без from: решаем после, когда известны все импорты
    let mut raw: Vec<(String, String)> = Vec::new();
    for mut s in stmts.into_vec() {
        let t = ty(&s).to_string();
        match t.as_str() {
            "ImportDeclaration" => {
                let mut r = s["source"]["value"].as_str().unwrap_or("").to_string();
                if import_json(&s) { r.push_str(JSON_MARK); }
                let ri = req_idx(&mut mi, &r);
                if let Some(sps) = s["specifiers"].as_array() {
                    for sp in sps {
                        let local = sp["local"]["name"].as_str().unwrap_or("").to_string();
                        let nm = match ty(sp) { "ImportSpecifier" => Some(name_of(&sp["imported"])), "ImportDefaultSpecifier" => Some("default".to_string()), _ => None };
                        mi.imports.push((local, ri, nm));
                    }
                }
            }
            "ExportNamedDeclaration" => {
                if !s["source"].is_null() {
                    let r = s["source"]["value"].as_str().unwrap_or("").to_string();
                    let ri = req_idx(&mut mi, &r);
                    if let Some(sps) = s["specifiers"].as_array() {
                        for sp in sps { mi.indirect.push((name_of(&sp["exported"]), ri, Some(name_of(&sp["local"])))); }
                    }
                } else if !s["declaration"].is_null() {
                    let d = s["declaration"].take();
                    let mut names: Vec<String> = Vec::new();
                    if ty(&d) == "VariableDeclaration" {
                        for x in d["declarations"].as_array().unwrap_or(&[]) { let mut ns: Vec<&str> = Vec::new(); pat_names(&x["id"], &mut ns); names.extend(ns.into_iter().map(|n| n.to_string())); }
                    } else if let Some(n) = d["id"]["name"].as_str() { names.push(n.to_string()); }
                    for n in names { mi.locals.push((n.clone(), n)); }
                    out.push(d);
                } else if let Some(sps) = s["specifiers"].as_array() {
                    for sp in sps { raw.push((name_of(&sp["exported"]), name_of(&sp["local"]))); }
                }
            }
            "ExportDefaultDeclaration" => {
                let mut d = s["declaration"].take();
                let dt = ty(&d).to_string();
                if dt == "FunctionDeclaration" || dt == "ClassDeclaration" {
                    let own = d["id"]["name"].as_str().map(|n| n.to_string());
                    let nm = match own { Some(n) => n, None => { d["id"] = ident("*default*"); "*default*".to_string() } };
                    mi.locals.push(("default".to_string(), nm));
                    out.push(d);
                } else {
                    mi.locals.push(("default".to_string(), "*default*".to_string()));
                    out.push(json!({"type":"VariableDeclaration","kind":"const","declarations":[{"type":"VariableDeclarator","id":ident("*default*"),"init":d}]}));
                }
            }
            "ExportAllDeclaration" => {
                let r = s["source"]["value"].as_str().unwrap_or("").to_string();
                let ri = req_idx(&mut mi, &r);
                if s["exported"].is_null() { mi.stars.push(ri); } else { mi.indirect.push((name_of(&s["exported"]), ri, None)); }
            }
            _ => out.push(s),
        }
    }
    // export { x }, где x — привязка импорта: косвенный экспорт (для import * as x это пространство имён того модуля, ECMA-262 ParseModule)
    for (e, l) in raw {
        let f = mi.imports.iter().find(|i| i.0 == l).cloned();
        match f {
            Some((_, ri, nm)) => mi.indirect.push((e, ri, nm)),
            _ => mi.locals.push((e, l)),
        }
    }
    mi.tla = out.iter().any(has_tla);
    tree["body"] = Value::from(out);
    mi
}

// ---------- адреса ----------
fn norm_path(p: &str) -> String {
    let abs = p.starts_with('/');
    let mut out: Vec<&str> = Vec::new();
    for seg in p.split('/') {
        match seg {
            "" | "." => {}
            ".." => { if matches!(out.last(), Some(l) if *l != "..") { out.pop(); } else if !abs { out.push(".."); } }
            s => out.push(s),
        }
    }
    let j = out.join("/");
    if abs { format!("/{}", j) } else { j }
}
fn is_url(s: &str) -> bool { s.starts_with("http://") || s.starts_with("https://") }

// ключ модуля по запросу из base: путь или адрес без служебных частей
pub(super) fn mod_key(base: &str, spec: &str) -> Result<String, String> {
    if is_url(spec) { return Ok(spec.split('#').next().unwrap_or("").to_string()); }
    if is_url(base) {
        let se = base.find("://").unwrap_or(0);
        let after = se + 3;
        let oe = base[after..].find('/').map_or(base.len(), |i| after + i);
        let origin = &base[..oe];
        if spec.starts_with("//") { return Ok(format!("{}:{}", &base[..se], spec)); }
        let bp = base[oe..].split(|c| c == '?' || c == '#').next().unwrap_or("");
        let dir = match bp.rfind('/') { Some(i) => &bp[..=i], None => "/" };
        let spec = spec.split('#').next().unwrap_or("");
        let (sp, q) = match spec.find('?') { Some(i) => (&spec[..i], &spec[i..]), None => (spec, "") };
        let p = if sp.starts_with('/') { sp.to_string() } else if sp.starts_with("./") || sp.starts_with("../") { format!("{}{}", dir, sp) } else { return Err(format!("Failed to resolve module specifier '{}'", spec)) };
        return Ok(format!("{}{}{}", origin, norm_path(&p), q));
    }
    // файловый путь: «голое» имя понимаем как относительное
    let dir = match base.rfind('/') { Some(i) => &base[..=i], None => "" };
    let p = if spec.starts_with('/') { spec.to_string() } else { format!("{}{}", dir, spec) };
    Ok(norm_path(&p))
}

// ключ по запросу, который может нести метку JSON
fn mod_req_key(base: &str, r: &str) -> Result<String, String> {
    match r.strip_suffix(JSON_MARK) { Some(sp) => mod_key(base, sp).map(|k| k + JSON_MARK), None => mod_key(base, r) }
}

// подстановка по таблице importmap: точное имя или префикс с «/» на конце
fn imap_find(tab: &[(String, String)], spec: &str) -> Option<String> {
    let mut best: Option<(&str, &str)> = None;
    for (k, v) in tab {
        if k == spec { return Some(v.clone()); }
        if k.ends_with('/') && spec.starts_with(k.as_str()) && best.map_or(true, |b| k.len() > b.0.len()) { best = Some((k.as_str(), v.as_str())); }
    }
    best.filter(|b| b.1.ends_with('/')).map(|b| format!("{}{}", b.1, &spec[b.0.len()..]))
}

impl VM {
    // запрос из base → ключ модуля с учётом importmap (сначала подходящая область scopes, потом imports) и метки JSON
    fn mod_rkey(&self, base: &str, r: &str) -> Result<String, String> {
        let (sp, mark) = match r.strip_suffix(JSON_MARK) { Some(x) => (x, JSON_MARK), None => (r, "") };
        let m = &self.host.mods;
        if !m.imports.is_empty() || !m.scopes.is_empty() {
            let mut sc: Vec<&(String, Vec<(String, String)>)> = m.scopes.iter().filter(|s| base.starts_with(s.0.as_str())).collect();
            sc.sort_by_key(|s| std::cmp::Reverse(s.0.len()));
            for s in sc { if let Some(k) = imap_find(&s.1, sp) { return Ok(k + mark); } }
            if let Some(k) = imap_find(&m.imports, sp) { return Ok(k + mark); }
        }
        mod_req_key(base, r)
    }

    // <script type=importmap>: разобрать JSON и запомнить таблицы; адреса считаются от адреса страницы. false — неверный JSON
    pub(super) fn mod_importmap(&mut self, text: &str, base: &str) -> bool {
        let Ok(v) = serde_json::from_str::<Value>(text) else { return false };
        let conv = |o: &Value| -> Vec<(String, String)> {
            let mut out = Vec::new();
            if let Some(m) = o.as_object() {
                for (k, a) in m.iter() {
                    let k: &str = k;
                    let Some(a) = a.as_str() else { continue };
                    let kk = if k.starts_with("./") || k.starts_with("../") || k.starts_with('/') || is_url(k) { match mod_key(base, k) { Ok(x) => x, Err(_) => continue } } else { k.to_string() };
                    let Ok(mut aa) = mod_key(base, a) else { continue };
                    if a.ends_with('/') && !aa.ends_with('/') { aa.push('/'); }
                    let kk = if k.ends_with('/') && !kk.ends_with('/') { kk + "/" } else { kk };
                    out.push((kk, aa));
                }
            }
            out
        };
        let mut imp = conv(&v["imports"]);
        let mut scopes = Vec::new();
        if let Some(m) = v["scopes"].as_object() {
            for (k, o) in m.iter() { let k: &str = k; if let Ok(mut pfx) = mod_key(base, k) { if k.ends_with('/') && !pfx.ends_with('/') { pfx.push('/'); } scopes.push((pfx, conv(o))); }
            }
        }
        self.host.mods.imports.append(&mut imp); self.host.mods.scopes.append(&mut scopes);
        true
    }

    // скрипт страницы type=module: загрузить, связать, выполнить (ключ — адрес файла или «адрес#inline-N»)
    pub(super) fn mod_run_page(&mut self, key: &str, text: Option<String>) -> Result<(), V> {
        let m = self.mod_load(key, text)?;
        self.mod_link(m)?;
        self.mod_evaluate(m)
    }

    // ---------- загрузка ----------
    fn mod_source(&mut self, key: &str) -> Result<String, String> {
        if let Some(p) = self.host.files.get(key).cloned() { return std::fs::read_to_string(&p).map_err(|e| format!("Failed to load module {}: {}", key, e)); }
        if is_url(key) {
            if !self.host.live { return Err(format!("Failed to fetch module {}", key)); }
            return match net::get(key) { Some(r) if r.status < 400 => Ok(r.text()), _ => Err(format!("Failed to fetch module {}", key)) };
        }
        std::fs::read_to_string(key).map_err(|e| format!("Cannot find module '{}': {}", key, e))
    }

    // перевести текст модуля в команды, завести его кадр; зависимости ещё не загружены
    fn mod_compile(&mut self, key: &str, src: &str, id: usize) -> Result<ModRec, V> {
        let Some(mut cp) = self.host.comp.take() else { return Err(self.make_err(3, "modules are not available")) };
        MODULE.store(true, std::sync::atomic::Ordering::Relaxed);
        let pt = parse_tree_opt(src, 0, false);
        MODULE.store(false, std::sync::atomic::Ordering::Relaxed);
        let Some(mut tree) = pt else {
            self.host.comp = Some(cp);
            let m = LAST_ERR.lock().unwrap().clone();
            return Err(self.make_err(3, &m));
        };
        let mi = prep_module(&mut tree);
        let lex: Vec<String> = lex_decls(tree["body"].as_array().unwrap_or(&[])).into_iter().map(|x| x.0).collect();
        cp.force_strict = true; cp.mod_imports = mi.imports.iter().map(|i| i.0.clone()).collect(); cp.mod_id = Some(id as u32);
        cp.cur_src = None; cp.slice = false;
        let mut stat = std::mem::take(&mut self.host.stat);
        let (pfid, top) = load_script(self, &mut cp, &tree, false, false, &mut stat);
        cp.force_strict = false; cp.mod_id = None;
        self.host.stat = stat; self.host.comp = Some(cp);
        drop(tree);
        let top: FxHashMap<String, u32> = top.into_iter().collect();
        // кадр модуля: let/const/class до выполнения в «зоне недоступности»
        let nslots = self.fns[pfid as usize].nslots as usize;
        let mut slots = vec![V::U; nslots];
        for n in &lex { if let Some(&sl) = top.get(n) { slots[sl as usize] = V::S(TDZ_MARK.into()); } }
        let sid = self.scripts.len() as u32;
        self.scripts.push(Rc::new(Frame { s: UnsafeCell::new(slots), up: None, this: V::U }));
        Ok(ModRec { key: key.to_string(), reqs: mi.reqs, deps: Vec::new(), imports: mi.imports, locals: mi.locals, indirect: mi.indirect, stars: mi.stars,
            pfid, top, sid, status: 0, err: None, idx: 0, anc: 0, ns: None, meta: None, tla: mi.tla })
    }

    // загрузить модуль и всё, что он запрашивает (с циклами: модуль заносится в реестр до загрузки зависимостей)
    pub(super) fn mod_load(&mut self, key: &str, text: Option<String>) -> Result<usize, V> {
        if let Some(&i) = self.host.mods.by_key.get(key) { return Ok(i); }
        let src = match text { Some(t) => t, None => {
            // JSON-модуль: файл остаётся как есть, а модуль — «export default JSON.parse(текст)»
            let (real, json) = match key.strip_suffix(JSON_MARK) { Some(k) => (k, true), None => (key, false) };
            match self.mod_source(real) {
                Ok(s) => if json { format!("export default JSON.parse({});", serde_json::to_string(s.trim_start_matches('\u{feff}')).unwrap_or_default()) } else { s },
                Err(m) => return Err(self.make_err(1, &m)),
            }
        } };
        let id = self.host.mods.list.len();
        let rec = self.mod_compile(key, &src, id)?;
        self.host.mods.list.push(rec);
        self.host.mods.by_key.insert(key.to_string(), id);
        let reqs = self.host.mods.list[id].reqs.clone();
        for r in reqs {
            let step = match self.mod_rkey(key, &r) { Ok(k) => self.mod_load(&k, None), Err(m) => Err(self.make_err(1, &m)) };
            match step {
                Ok(d) => self.host.mods.list[id].deps.push(d),
                Err(e) => {
                    self.host.mods.by_key.remove(key);
                    let rec = &mut self.host.mods.list[id]; rec.status = 5; rec.err = Some(e.clone());
                    return Err(e);
                }
            }
        }
        Ok(id)
    }

    // ---------- разрешение экспортов ----------
    pub(super) fn mod_slot(&self, m: usize, name: &str) -> Option<u32> { self.host.mods.list[m].top.get(name).copied() }

    // ResolveExport: куда указывает экспорт name модуля m
    pub(super) fn mod_resolve_export(&self, m: usize, name: &str, set: &mut Vec<(usize, String)>) -> Res {
        if set.iter().any(|(x, n)| *x == m && n == name) { return Res::Null; }
        set.push((m, name.to_string()));
        let r = &self.host.mods.list[m];
        if let Some((_, l)) = r.locals.iter().find(|x| x.0 == name) { return Res::Bind(m, Some(l.clone())); }
        if let Some((_, req, imp)) = r.indirect.iter().find(|x| x.0 == name) {
            let d = r.deps[*req];
            return match imp { None => Res::Bind(d, None), Some(i) => self.mod_resolve_export(d, i, set) };
        }
        if name == "default" { return Res::Null; }
        let mut star = Res::Null;
        for &s in &r.stars {
            let d = r.deps[s];
            match self.mod_resolve_export(d, name, set) {
                Res::Ambig => return Res::Ambig,
                Res::Null => {}
                b => { if star == Res::Null { star = b; } else if star != b { return Res::Ambig; } }
            }
        }
        star
    }

    // GetExportedNames
    fn mod_exported(&self, m: usize, set: &mut Vec<usize>) -> Vec<String> {
        if set.contains(&m) { return Vec::new(); }
        set.push(m);
        let r = &self.host.mods.list[m];
        let mut out: Vec<String> = r.locals.iter().map(|x| x.0.clone()).chain(r.indirect.iter().map(|x| x.0.clone())).collect();
        for &s in &r.stars {
            let d = r.deps[s];
            for nm in self.mod_exported(d, set) { if nm != "default" && !out.contains(&nm) { out.push(nm); } }
        }
        out
    }

    // объект пространства имён модуля: без прототипа, нерасширяемый, имена по порядку, значения читаются у экспортёра
    pub(super) fn mod_namespace(&mut self, n: usize) -> V {
        if let Some(v) = &self.host.mods.list[n].ns { return v.clone(); }
        let ns = new_o(&V::N, Kind::Plain);
        self.host.mods.list[n].ns = Some(ns.clone());
        let mut names = self.mod_exported(n, &mut Vec::new());
        names.sort(); names.dedup();
        for nm in names {
            let r = self.mod_resolve_export(n, &nm, &mut Vec::new());
            let k = self.ks(&nm);
            let v = match r {
                Res::Bind(n2, Some(b)) => match self.mod_slot(n2, &b) {
                    Some(sl) => { let s2 = self.host.mods.list[n2].sid; V::Acc(Rc::new((V::Nat(Nat::ModGet(s2, sl)), V::U))) }
                    None => continue,
                },
                Res::Bind(n2, None) => self.mod_namespace(n2),
                _ => continue,
            };
            self.define_own(&ns, k, v, false);
            if let V::O(o) = &ns { o.borrow_mut().set_flag(k, NC_BIT, true); }
        }
        let kt = self.kk.tostringtag;
        self.define_own(&ns, kt, V::S("Module".into()), true);
        if let V::O(o) = &ns { let mut o = o.borrow_mut(); o.set_flag(kt, RO_BIT, true); o.set_flag(kt, NC_BIT, true); o.hidden.push(NOEXT); }
        ns
    }

    // ---------- связывание ----------
    // InitializeEnvironment: проверить экспорты и заполнить ячейки импортов ссылками на ячейки экспортёров
    fn mod_init_env(&mut self, m: usize) -> Result<(), V> {
        let (deps, indirect, imports, sid) = { let r = &self.host.mods.list[m]; (r.deps.clone(), r.indirect.clone(), r.imports.clone(), r.sid) };
        for (_, req, imp) in &indirect {
            if let Some(i) = imp {
                let n = deps[*req];
                let msg = match self.mod_resolve_export(n, i, &mut Vec::new()) {
                    Res::Bind(..) => continue,
                    Res::Ambig => format!("The requested module '{}' contains conflicting star exports for name '{}'", self.host.mods.list[n].key, i),
                    Res::Null => format!("The requested module '{}' does not provide an export named '{}'", self.host.mods.list[n].key, i),
                };
                return Err(self.make_err(3, &msg));
            }
        }
        for (local, req, nm) in &imports {
            let n = deps[*req];
            let val: V = match nm {
                None => self.mod_namespace(n),
                Some(nm) => match self.mod_resolve_export(n, nm, &mut Vec::new()) {
                    Res::Null => { let msg = format!("The requested module '{}' does not provide an export named '{}'", self.host.mods.list[n].key, nm); return Err(self.make_err(3, &msg)); }
                    Res::Ambig => { let msg = format!("The requested module '{}' contains conflicting star exports for name '{}'", self.host.mods.list[n].key, nm); return Err(self.make_err(3, &msg)); }
                    Res::Bind(n2, None) => self.mod_namespace(n2),
                    Res::Bind(n2, Some(b)) => match self.mod_slot(n2, &b) {
                        Some(sl) => { let s2 = self.host.mods.list[n2].sid; V::Acc(Rc::new((V::Nat(Nat::GSlot(s2, sl)), V::Nat(Nat::GSlotSet(s2, sl))))) }
                        None => V::U,
                    },
                },
            };
            if let Some(sl) = self.mod_slot(m, local) { unsafe { (&mut *self.scripts[sid as usize].s.get())[sl as usize] = val; } }
        }
        Ok(())
    }

    fn mod_link_inner(&mut self, m: usize, stack: &mut Vec<usize>) -> Result<(), V> {
        if self.host.mods.list[m].status != 0 { return Ok(()); }
        self.host.mods.list[m].status = 1; stack.push(m);
        let deps = self.host.mods.list[m].deps.clone();
        for d in deps { self.mod_link_inner(d, stack)?; }
        self.mod_init_env(m)?;
        self.mod_exec(m, false)?;
        self.host.mods.list[m].status = 2;
        Ok(())
    }
    // Link: при ошибке все модули, тронутые этим вызовом, возвращаются в «не связан»
    pub(super) fn mod_link(&mut self, m: usize) -> Result<(), V> {
        let mut stack = Vec::new();
        match self.mod_link_inner(m, &mut stack) {
            Ok(()) => Ok(()),
            Err(e) => { for x in stack { self.host.mods.list[x].status = 0; } Err(e) }
        }
    }

    // ---------- выполнение ----------
    // запуск кадра модуля; eval = false: только пролог (создание функций-объявлений при связывании), true: тело
    fn mod_exec(&mut self, m: usize, eval: bool) -> Result<(), V> {
        let (pfid, sid, mr, tla) = { let r = &self.host.mods.list[m]; (r.pfid, r.sid, r.top.get(" mr").copied(), r.tla) };
        if !eval && mr.is_none() { return Ok(()); }
        let frame = self.scripts[sid as usize].clone();
        if eval { if let Some(sl) = mr { unsafe { (&mut *frame.s.get())[sl as usize] = V::B(true); } } }
        let sl = unsafe { (*frame.s.get()).as_mut_ptr() };
        let saved = self.exc.take();
        if eval && tla {
            // top-level await: тело идёт сопрограммой, ждём её обещание здесь (микрозадачи и таймеры гоняем сами)
            let p = self.gen_make_mod(pfid, frame.clone());
            let r = self.mod_wait(&p);
            self.exc = saved;
            return r;
        }
        let _ = self.run(pfid, sl, None, &V::U, Some(&frame));
        let e = self.exc.take(); self.exc = saved;
        match e { Some(e) => Err(e), None => Ok(()) }
    }

    // блокирующее ожидание обещания тела модуля с top-level await (виртуальное время, как в цикле событий)
    fn mod_wait(&mut self, p: &V) -> Result<(), V> {
        let Some(pr) = prom_of(p) else { return Ok(()) };
        pr.borrow_mut().handled = true;
        let limit_ms: f64 = if self.lp.limit > 0.0 { self.lp.limit } else { std::env::var("JSVM_VTIME").ok().and_then(|x| x.parse().ok()).unwrap_or(10000.0) };
        let mut tasks = 0usize;
        let cap = Instant::now() + std::time::Duration::from_millis((self.lp.net_wait as u64).max(400));
        loop {
            self.drain_micro();
            if pr.borrow().state != 0 { break; }
            if self.net_pending() { self.net_poll(None); self.drain_micro(); if pr.borrow().state != 0 { break; } }
            match self.timer_pick(limit_ms).filter(|_| tasks <= 200_000) {
                Some(i) => { self.timer_run(i); tasks += 1; }
                None => {
                    let now = Instant::now();
                    if self.net_pending() && now < cap { self.net_poll(Some(cap - now)); continue; }
                    break;
                }
            }
        }
        let (st, val) = { let mut b = pr.borrow_mut(); b.handled = true; (b.state, b.val.clone()) };
        match st {
            1 => Ok(()),
            2 => Err(val),
            _ => Err(self.make_err(1, "top-level await: обещание модуля так и не завершилось")),
        }
    }

    // InnerModuleEvaluation без верхнего await: зависимости по порядку, затем тело; ошибка отмечает всё, что на стеке
    fn mod_eval_inner(&mut self, m: usize, stack: &mut Vec<usize>, index: &mut usize) -> Result<(), V> {
        match self.host.mods.list[m].status {
            3 | 4 => return Ok(()),
            5 => return Err(self.host.mods.list[m].err.clone().unwrap_or(V::U)),
            _ => {}
        }
        { let r = &mut self.host.mods.list[m]; r.status = 3; r.idx = *index; r.anc = *index; *index += 1; }
        stack.push(m);
        let deps = self.host.mods.list[m].deps.clone();
        for d in deps {
            self.mod_eval_inner(d, stack, index)?;
            if self.host.mods.list[d].status == 3 {
                let a = self.host.mods.list[d].anc;
                let r = &mut self.host.mods.list[m]; r.anc = r.anc.min(a);
            }
        }
        self.mod_exec(m, true)?;
        if self.host.mods.list[m].anc == self.host.mods.list[m].idx {
            loop {
                let x = stack.pop().unwrap();
                self.host.mods.list[x].status = 4;
                if x == m { break; }
            }
        }
        Ok(())
    }
    pub(super) fn mod_evaluate(&mut self, m: usize) -> Result<(), V> {
        let mut stack = Vec::new(); let mut index = 0usize;
        match self.mod_eval_inner(m, &mut stack, &mut index) {
            Ok(()) => Ok(()),
            Err(e) => {
                for x in stack { let r = &mut self.host.mods.list[x]; r.status = 5; r.err = Some(e.clone()); }
                Err(e)
            }
        }
    }

    // import(): загрузить, связать, выполнить; результат — пространство имён
    pub(super) fn mod_import(&mut self, base: &str, spec: &str) -> Result<V, V> {
        let key = match self.mod_rkey(base, spec) { Ok(k) => k, Err(m) => return Err(self.make_err(1, &m)) };
        let m = self.mod_load(&key, None)?;
        self.mod_link(m)?;
        self.mod_evaluate(m)?;
        Ok(self.mod_namespace(m))
    }

    // import.meta модуля: один объект без прототипа, url — ключ модуля
    pub(super) fn mod_meta(&mut self, id: usize) -> V {
        let Some(r) = self.host.mods.list.get(id) else { return V::U };
        if let Some(m) = &r.meta { return m.clone(); }
        let url = r.key.clone();
        let m = new_o(&V::N, Kind::Plain);
        let ku = self.ks("url"); self.set_prop(&m, ku, V::S(url.as_str().into()));
        self.host.mods.list[id].meta = Some(m.clone());
        m
    }

    // загрузить, связать и выполнить главный модуль по пути (режим --module)
    pub(super) fn mod_main(&mut self, path: &str) -> Result<usize, V> {
        let key = if is_url(path) { path.to_string() } else { norm_path(path) };
        let m = self.mod_load(&key, None)?;
        self.mod_link(m)?;
        self.mod_evaluate(m)?;
        Ok(m)
    }
}
