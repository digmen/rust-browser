// Сборка сайта ЗАРАНЕЕ: разбор HTML, разбор CSS, каскад и наследование.
// Результат — готовое дерево узлов с посчитанными стилями (Rust-код в OUT_DIR).
// В запущенной программе нет ни парсера HTML, ни парсера CSS, ни JS-движка.
use std::{collections::HashMap, env, fs, path::Path};

#[derive(Clone)]
struct Sty {
    display: u8, // 0 block, 1 flex, 2 none
    bg: Option<u32>,
    color: u32,
    fs: f32,
    bold: bool,
    lh: f32,
    pad: [f32; 4],
    mar: [f32; 4],
    mar_auto: bool,
    width: f32,
    max_w: f32,
    radius: f32,
    gap: f32,
    justify: u8,
    align: u8,
    flex1: bool,
    center: bool,
    bw: f32,
    bc: u32,
    shrink: bool,
}

impl Sty {
    fn root() -> Sty {
        Sty {
            display: 0, bg: None, color: 0x000000, fs: 16.0, bold: false, lh: 1.15,
            pad: [0.0; 4], mar: [0.0; 4], mar_auto: false, width: -1.0, max_w: -1.0,
            radius: 0.0, gap: 0.0, justify: 0, align: 0, flex1: false, center: false,
            bw: 0.0, bc: 0, shrink: false,
        }
    }
    fn inherit(&self) -> Sty {
        let mut s = Sty::root();
        s.color = self.color;
        s.fs = self.fs;
        s.bold = self.bold;
        s.lh = self.lh;
        s.center = self.center;
        s
    }
}

struct El {
    tag: String,
    attrs: HashMap<String, String>,
    kids: Vec<usize>,
    parent: Option<usize>,
    text: Option<String>,
}

// ---------- HTML ----------

fn decode(s: &str) -> String {
    s.replace("&nbsp;", " ").replace("&mdash;", "—").replace("&copy;", "©")
        .replace("&laquo;", "«").replace("&raquo;", "»").replace("&lt;", "<")
        .replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parse_tag(inner: &str) -> (String, HashMap<String, String>) {
    let inner = inner.trim();
    let name_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
    let name = inner[..name_end].to_lowercase();
    let mut attrs = HashMap::new();
    let b = inner.as_bytes();
    let mut i = name_end;
    while i < b.len() {
        while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
        let ks = i;
        while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() { i += 1; }
        if ks == i { i += 1; continue; }
        let key = inner[ks..i].to_lowercase();
        let mut val = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q { i += 1; }
                val = inner[vs..i].to_string();
                i += 1;
            } else {
                let vs = i;
                while i < b.len() && !b[i].is_ascii_whitespace() { i += 1; }
                val = inner[vs..i].to_string();
            }
        }
        attrs.insert(key, decode(&val));
    }
    (name, attrs)
}

fn parse_html(src: &str) -> Vec<El> {
    let mut els = vec![El { tag: "#root".into(), attrs: HashMap::new(), kids: vec![], parent: None, text: None }];
    let mut stack = vec![0usize];
    let mut i = 0;
    while i < src.len() {
        let rest = &src[i..];
        if rest.starts_with("<!--") {
            i += rest.find("-->").map(|p| p + 3).unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with("<!") {
            i += rest.find('>').map(|p| p + 1).unwrap_or(rest.len());
            continue;
        }
        if rest.starts_with("</") {
            let end = rest.find('>').expect("незакрытый тег");
            let name = rest[2..end].trim().to_lowercase();
            if let Some(pos) = stack.iter().rposition(|&e| els[e].tag == name) {
                if pos > 0 { stack.truncate(pos); }
            }
            i += end + 1;
            continue;
        }
        if rest.starts_with('<') {
            let end = rest.find('>').expect("незакрытый тег");
            let mut inner = &rest[1..end];
            let self_close = inner.ends_with('/');
            if self_close { inner = &inner[..inner.len() - 1]; }
            let (name, attrs) = parse_tag(inner);
            i += end + 1;
            if name == "script" || name == "style" {
                let close = format!("</{}>", name);
                i += src[i..].find(&close).map(|p| p + close.len()).unwrap_or(src.len() - i);
                continue;
            }
            let parent = *stack.last().unwrap();
            let id = els.len();
            let void = matches!(name.as_str(), "meta" | "link" | "br" | "img" | "input" | "hr");
            els.push(El { tag: name, attrs, kids: vec![], parent: Some(parent), text: None });
            els[parent].kids.push(id);
            if !self_close && !void { stack.push(id); }
            continue;
        }
        let end = rest.find('<').unwrap_or(rest.len());
        let t = collapse_ws(&decode(&rest[..end]));
        if !t.is_empty() {
            let parent = *stack.last().unwrap();
            let id = els.len();
            els.push(El { tag: "#text".into(), attrs: HashMap::new(), kids: vec![], parent: Some(parent), text: Some(t) });
            els[parent].kids.push(id);
        }
        i += end;
    }
    els
}

// ---------- CSS ----------

#[derive(Default)]
struct Simple {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

struct Rule {
    chain: Vec<Simple>,
    spec: u32,
    order: usize,
    decls: Vec<(String, String)>,
}

fn parse_simple(s: &str) -> Simple {
    let mut out = Simple::default();
    let mut cur = String::new();
    let mut kind = 't';
    let flush = |kind: char, cur: &mut String, out: &mut Simple| {
        if !cur.is_empty() {
            match kind {
                '.' => out.classes.push(cur.clone()),
                '#' => out.id = Some(cur.clone()),
                _ => if cur != "*" { out.tag = Some(cur.to_lowercase()) },
            }
        }
        cur.clear();
    };
    for c in s.chars() {
        if c == '.' || c == '#' {
            flush(kind, &mut cur, &mut out);
            kind = c;
        } else {
            cur.push(c);
        }
    }
    flush(kind, &mut cur, &mut out);
    out
}

fn parse_decls(s: &str) -> Vec<(String, String)> {
    s.split(';').filter_map(|d| {
        let (k, v) = d.split_once(':')?;
        Some((k.trim().to_lowercase(), v.trim().to_string()))
    }).collect()
}

fn parse_css(src: &str) -> Vec<Rule> {
    let mut clean = String::new();
    let mut rest = src;
    while let Some(p) = rest.find("/*") {
        clean.push_str(&rest[..p]);
        rest = rest[p..].find("*/").map(|q| &rest[p + q + 2..]).unwrap_or("");
    }
    clean.push_str(rest);
    let mut rules = vec![];
    for block in clean.split('}') {
        let Some((sels, body)) = block.split_once('{') else { continue };
        let decls = parse_decls(body);
        for sel in sels.split(',') {
            let chain: Vec<Simple> = sel.split_whitespace().map(parse_simple).collect();
            if chain.is_empty() { continue; }
            let spec = chain.iter().map(|c| {
                c.id.is_some() as u32 * 10000 + c.classes.len() as u32 * 100 + c.tag.is_some() as u32
            }).sum();
            rules.push(Rule { chain, spec, order: rules.len(), decls: decls.clone() });
        }
    }
    rules
}

fn simple_match(el: &El, s: &Simple) -> bool {
    if el.text.is_some() { return false; }
    if let Some(t) = &s.tag { if &el.tag != t { return false; } }
    if let Some(id) = &s.id { if el.attrs.get("id") != Some(id) { return false; } }
    let cls: Vec<&str> = el.attrs.get("class").map(|c| c.split_whitespace().collect()).unwrap_or_default();
    s.classes.iter().all(|c| cls.contains(&c.as_str()))
}

fn rule_match(els: &[El], i: usize, chain: &[Simple]) -> bool {
    let (last, rest) = chain.split_last().unwrap();
    if !simple_match(&els[i], last) { return false; }
    let mut anc = els[i].parent;
    for s in rest.iter().rev() {
        loop {
            let Some(a) = anc else { return false };
            anc = els[a].parent;
            if simple_match(&els[a], s) { break; }
        }
    }
    true
}

fn color(v: &str) -> Option<u32> {
    let v = v.trim();
    if let Some(h) = v.strip_prefix('#') {
        let h = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect::<String>() } else { h.to_string() };
        return u32::from_str_radix(&h, 16).ok();
    }
    if let Some(inner) = v.strip_prefix("rgb(").and_then(|r| r.strip_suffix(')')) {
        let p: Vec<u32> = inner.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if p.len() == 3 { return Some(p[0] << 16 | p[1] << 8 | p[2]); }
    }
    match v { "white" => Some(0xffffff), "black" => Some(0), _ => None }
}

fn len(v: &str, fs: f32) -> Option<f32> {
    let v = v.trim();
    if let Some(n) = v.strip_suffix("px") { return n.parse().ok(); }
    if let Some(n) = v.strip_suffix("em") { return n.parse::<f32>().ok().map(|x| x * fs); }
    if v == "0" { return Some(0.0); }
    None
}

fn box4(v: &str, fs: f32) -> ([f32; 4], bool) {
    let parts: Vec<&str> = v.split_whitespace().collect();
    let vals: Vec<f32> = parts.iter().map(|p| len(p, fs).unwrap_or(0.0)).collect();
    let auto: Vec<bool> = parts.iter().map(|p| *p == "auto").collect();
    let idx: [usize; 4] = match vals.len() { 1 => [0, 0, 0, 0], 2 => [0, 1, 0, 1], 3 => [0, 1, 2, 1], _ => [0, 1, 2, 3] };
    if vals.is_empty() { return ([0.0; 4], false); }
    ([vals[idx[0]], vals[idx[1]], vals[idx[2]], vals[idx[3]]], auto[idx[1]] && auto[idx[3]])
}

// Возвращает true, если автор задал margin (тогда UA-отступы в em не нужны)
fn apply(s: &mut Sty, k: &str, v: &str, pfs: f32) -> bool {
    let side = |k: &str| match k.rsplit('-').next() { Some("top") => 0, Some("right") => 1, Some("bottom") => 2, _ => 3 };
    match k {
        "display" => match v {
            "flex" => s.display = 1,
            "none" => s.display = 2,
            "inline-block" | "inline" => { s.display = 0; s.shrink = true; }
            _ => { s.display = 0; s.shrink = false; }
        },
        "background" | "background-color" => s.bg = if v == "transparent" { None } else { color(v) },
        "color" => if let Some(c) = color(v) { s.color = c },
        "font-size" => if let Some(x) = len(v, pfs) { s.fs = x },
        "font-weight" => s.bold = matches!(v, "bold" | "600" | "700" | "800" | "900"),
        "line-height" => {
            if let Ok(x) = v.parse::<f32>() { s.lh = x } else if let Some(px) = len(v, s.fs) { s.lh = px / s.fs }
        }
        "padding" => s.pad = box4(v, s.fs).0,
        "padding-top" | "padding-right" | "padding-bottom" | "padding-left" => s.pad[side(k)] = len(v, s.fs).unwrap_or(0.0),
        "margin" => { let (m, a) = box4(v, s.fs); s.mar = m; s.mar_auto = a; return true; }
        "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => { s.mar[side(k)] = len(v, s.fs).unwrap_or(0.0); return true; }
        "width" => s.width = len(v, s.fs).unwrap_or(-1.0),
        "max-width" => s.max_w = len(v, s.fs).unwrap_or(-1.0),
        "border-radius" => s.radius = len(v, s.fs).unwrap_or(0.0),
        "border" => {
            s.bw = 0.0;
            if v != "none" && v != "0" {
                for p in v.split_whitespace() {
                    if let Some(x) = len(p, s.fs) { s.bw = x } else if let Some(c) = color(p) { s.bc = c }
                }
            }
        }
        "gap" => s.gap = len(v, s.fs).unwrap_or(0.0),
        "justify-content" => s.justify = match v { "center" => 1, "space-between" => 2, "flex-end" | "end" => 3, _ => 0 },
        "align-items" => s.align = match v { "flex-start" | "start" => 1, "center" => 2, _ => 0 },
        "flex" => s.flex1 = v.starts_with('1'),
        "text-align" => s.center = v == "center",
        _ => {}
    }
    false
}

// Стандартные стили браузера (UA stylesheet), только нужное
fn ua(tag: &str, s: &mut Sty) -> Option<f32> {
    match tag {
        "body" => { s.mar = [8.0; 4]; None }
        "h1" => { s.fs *= 2.0; s.bold = true; Some(0.67) }
        "h2" => { s.fs *= 1.5; s.bold = true; Some(0.83) }
        "h3" => { s.fs *= 1.17; s.bold = true; Some(1.0) }
        "p" => Some(1.0),
        "button" => {
            s.shrink = true; s.center = true; s.fs = 13.333; s.bold = false; s.lh = 1.15;
            s.pad = [1.0, 6.0, 1.0, 6.0]; s.bg = Some(0xefefef); s.bw = 2.0; s.bc = 0x767676; s.color = 0;
            None
        }
        "span" | "a" | "b" | "strong" | "em" => { s.shrink = true; None }
        _ => None,
    }
}

fn compute(els: &[El], rules: &[Rule], i: usize, parent: &Sty) -> Sty {
    let el = &els[i];
    let mut s = parent.inherit();
    let ua_em = ua(&el.tag, &mut s);
    let mut matched: Vec<&Rule> = rules.iter().filter(|r| rule_match(els, i, &r.chain)).collect();
    matched.sort_by_key(|r| (r.spec, r.order));
    let mut author_margin = false;
    for r in matched {
        for (k, v) in &r.decls { author_margin |= apply(&mut s, k, v, parent.fs); }
    }
    if let Some(inline) = el.attrs.get("style") {
        for (k, v) in parse_decls(inline) { author_margin |= apply(&mut s, &k, &v, parent.fs); }
    }
    if let (Some(e), false) = (ua_em, author_margin) { s.mar = [e * s.fs, 0.0, e * s.fs, 0.0]; }
    s
}

fn emit_sty(s: &Sty) -> String {
    format!(
        "S{{display:{},has_bg:{},bg:{},color:{},fs:{:?},bold:{},lh:{:?},pad:{:?},mar:{:?},mar_auto:{},width:{:?},max_w:{:?},radius:{:?},gap:{:?},justify:{},align:{},flex1:{},center:{},bw:{:?},bc:{},shrink:{}}}",
        s.display, s.bg.is_some(), s.bg.unwrap_or(0), s.color, s.fs, s.bold, s.lh, s.pad, s.mar, s.mar_auto,
        s.width, s.max_w, s.radius, s.gap, s.justify, s.align, s.flex1, s.center, s.bw, s.bc, s.shrink
    )
}

fn emit(els: &[El], rules: &[Rule], i: usize, parent: &Sty, out: &mut Vec<String>) -> usize {
    let el = &els[i];
    let me = out.len();
    out.push(String::new());
    if let Some(t) = &el.text {
        out[me] = format!(
            "N{{tag:\"#text\",id:\"\",action:\"\",text:{:?},kids:&[],s:{}}}",
            t, emit_sty(&parent.inherit())
        );
        return me;
    }
    let s = compute(els, rules, i, parent);
    let kids: Vec<usize> = el.kids.iter().map(|&k| emit(els, rules, k, &s, out)).collect();
    out[me] = format!(
        "N{{tag:{:?},id:{:?},action:{:?},text:\"\",kids:&{:?},s:{}}}",
        el.tag,
        el.attrs.get("id").cloned().unwrap_or_default(),
        el.attrs.get("data-action").cloned().unwrap_or_default(),
        kids, emit_sty(&s)
    );
    me
}

fn main() {
    println!("cargo:rerun-if-changed=site/index.html");
    println!("cargo:rerun-if-changed=site/style.css");
    let html = fs::read_to_string("site/index.html").unwrap();
    let css = fs::read_to_string("site/style.css").unwrap();
    let els = parse_html(&html);
    let rules = parse_css(&css);
    let html_el = els.iter().position(|e| e.tag == "html").unwrap_or(0);
    let body = els.iter().position(|e| e.tag == "body").expect("нет <body>");
    let html_sty = compute(&els, &rules, html_el, &Sty::root());
    let mut out = vec![];
    emit(&els, &rules, body, &html_sty, &mut out);
    // Фон body в Chrome растекается на всё окно
    let canvas = compute(&els, &rules, body, &html_sty).bg.unwrap_or(0xffffff);
    let code = format!(
        "pub static NODES: &[N] = &[\n{}\n];\npub const CANVAS_BG: u32 = {};\n",
        out.join(",\n"), canvas
    );
    let dest = Path::new(&env::var("OUT_DIR").unwrap()).join("site.rs");
    fs::write(dest, code).unwrap();
}
