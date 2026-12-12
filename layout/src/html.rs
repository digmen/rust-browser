// Разбор HTML, который выдаёт jsvm (сериализация живого дерева страницы), в плоский массив узлов.
#[derive(Clone)]
pub struct Node {
    pub tag: String, // "#document", "#text" или имя элемента в нижнем регистре
    pub attrs: Vec<(String, String)>,
    pub text: String,
    pub parent: usize,
    pub kids: Vec<usize>,
    pub id: String,
    pub classes: Vec<String>,
    /// 0 — обычный узел; 1 — `::before`, 2 — `::after` (создаются при раскладке, в разбор html не попадают)
    pub pseudo: u8,
}

impl Node {
    pub fn new(tag: &str, parent: usize) -> Node {
        Node {
            tag: tag.into(),
            attrs: vec![],
            text: String::new(),
            parent,
            kids: vec![],
            id: String::new(),
            classes: vec![],
            pseudo: 0,
        }
    }
    pub fn is_el(&self) -> bool {
        !self.tag.starts_with('#')
    }
    pub fn attr(&self, n: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == n).map(|a| a.1.as_str())
    }
}

/// Пункты выпадающего списка `<select>` `sel`: текст каждого `<option>` (в том числе внутри `<optgroup>`) и признак «выбран».
pub fn select_items(dom: &[Node], sel: usize) -> Vec<(String, bool)> {
    fn text_of(dom: &[Node], n: usize, out: &mut String) {
        for &k in &dom[n].kids {
            if dom[k].tag == "#text" {
                out.push_str(&dom[k].text);
            } else {
                text_of(dom, k, out);
            }
        }
    }
    let mut items = vec![];
    let mut stack: Vec<usize> = dom[sel].kids.iter().rev().copied().collect();
    while let Some(i) = stack.pop() {
        match dom[i].tag.as_str() {
            "option" => {
                let mut t = String::new();
                text_of(dom, i, &mut t);
                items.push((t.split_whitespace().collect::<Vec<_>>().join(" "), dom[i].attr("selected").is_some()));
            }
            "optgroup" => stack.extend(dom[i].kids.iter().rev().copied()),
            _ => {}
        }
    }
    items
}

/// Надпись закрытого списка: выбранный пункт, а если такого нет — первый.
pub fn select_label(dom: &[Node], sel: usize) -> String {
    let items = select_items(dom, sel);
    items.iter().find(|x| x.1).or(items.first()).map(|x| x.0.clone()).unwrap_or_default()
}

const VOID: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track", "wbr", "param",
    "keygen",
];
const RAW: &[&str] = &["script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes", "plaintext"];

pub fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        o.push_str(&rest[..p]);
        rest = &rest[p..];
        let end = rest[1..].find(|c: char| c == ';' || c == '&' || c == '<' || c.is_whitespace()).map(|e| e + 1);
        if let Some(e) = end.filter(|&e| rest.as_bytes().get(e) == Some(&b';') && e < 12) {
            let name = &rest[1..e];
            let ch = if let Some(n) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                u32::from_str_radix(n, 16).ok().and_then(char::from_u32)
            } else if let Some(n) = name.strip_prefix('#') {
                n.parse().ok().and_then(char::from_u32)
            } else {
                match name {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some('\u{a0}'),
                    "middot" => Some('·'),
                    "bull" => Some('•'),
                    "hellip" => Some('…'),
                    "mdash" => Some('—'),
                    "ndash" => Some('–'),
                    "copy" => Some('©'),
                    "laquo" => Some('«'),
                    "raquo" => Some('»'),
                    _ => None,
                }
            };
            if let Some(c) = ch {
                o.push(c);
                rest = &rest[e + 1..];
                continue;
            }
        }
        o.push('&');
        rest = &rest[1..];
    }
    o.push_str(rest);
    o
}

pub fn parse(s: &str) -> Vec<Node> {
    let mut nodes = vec![Node::new("#document", 0)];
    let mut stack = vec![0usize];
    let b = s.as_bytes();
    let n = b.len();
    let mut i = 0;
    let lower = |x: &str| x.to_ascii_lowercase();
    while i < n {
        if b[i] == b'<' {
            if s[i..].starts_with("<!--") {
                i = s[i + 4..].find("-->").map(|p| i + 4 + p + 3).unwrap_or(n);
                continue;
            }
            if s[i..].starts_with("<!") || s[i..].starts_with("<?") {
                i = s[i..].find('>').map(|p| i + p + 1).unwrap_or(n);
                continue;
            }
            if s[i..].starts_with("</") {
                let e = s[i..].find('>').map(|p| i + p).unwrap_or(n);
                let name = lower(s[i + 2..e].trim());
                if let Some(pos) = stack.iter().rposition(|&k| nodes[k].tag == name) {
                    if pos > 0 {
                        stack.truncate(pos);
                    }
                }
                i = (e + 1).min(n);
                continue;
            }
            if i + 1 < n && b[i + 1].is_ascii_alphabetic() {
                let mut j = i + 1;
                while j < n && !b[j].is_ascii_whitespace() && b[j] != b'>' && b[j] != b'/' {
                    j += 1;
                }
                let tag = lower(&s[i + 1..j]);
                let mut attrs = vec![];
                let mut self_close = false;
                loop {
                    while j < n && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j >= n {
                        break;
                    }
                    if b[j] == b'>' {
                        j += 1;
                        break;
                    }
                    if b[j] == b'/' {
                        if j + 1 < n && b[j + 1] == b'>' {
                            self_close = true;
                            j += 2;
                            break;
                        }
                        j += 1;
                        continue;
                    }
                    let a0 = j;
                    while j < n
                        && !b[j].is_ascii_whitespace()
                        && b[j] != b'='
                        && b[j] != b'>'
                        && !(b[j] == b'/' && j + 1 < n && b[j + 1] == b'>')
                    {
                        j += 1;
                    }
                    let an = lower(&s[a0..j]);
                    while j < n && b[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    let mut av = String::new();
                    if j < n && b[j] == b'=' {
                        j += 1;
                        while j < n && b[j].is_ascii_whitespace() {
                            j += 1;
                        }
                        if j < n && (b[j] == b'"' || b[j] == b'\'') {
                            let q = b[j];
                            let v0 = j + 1;
                            j = v0;
                            while j < n && b[j] != q {
                                j += 1;
                            }
                            av = decode(&s[v0..j.min(n)]);
                            j += 1;
                        } else {
                            let v0 = j;
                            while j < n && !b[j].is_ascii_whitespace() && b[j] != b'>' {
                                j += 1;
                            }
                            av = decode(&s[v0..j]);
                        }
                    }
                    if !an.is_empty() {
                        attrs.push((an, av));
                    }
                }
                let parent = *stack.last().unwrap();
                let id = nodes.len();
                let mut nd = Node::new(&tag, parent);
                nd.attrs = attrs;
                nodes.push(nd);
                nodes[parent].kids.push(id);
                i = j;
                if self_close || VOID.contains(&tag.as_str()) {
                    continue;
                }
                if RAW.contains(&tag.as_str()) {
                    let close = format!("</{}", tag);
                    let low = &s[i..];
                    let e = find_ci(low, &close).map(|p| i + p).unwrap_or(n);
                    if e > i {
                        let t =
                            if tag == "textarea" || tag == "title" { decode(&s[i..e]) } else { s[i..e].to_string() };
                        let tid = nodes.len();
                        let mut tn = Node::new("#text", id);
                        tn.text = t;
                        nodes.push(tn);
                        nodes[id].kids.push(tid);
                    }
                    i = s[e..].find('>').map(|p| e + p + 1).unwrap_or(n);
                    continue;
                }
                stack.push(id);
                continue;
            }
        }
        let mut e = s.as_bytes()[i + 1..].iter().position(|&c| c == b'<').map(|p| i + 1 + p).unwrap_or(n);
        if e <= i {
            e = n;
        }
        let t = decode(&s[i..e]);
        let parent = *stack.last().unwrap();
        if let Some(&last) = nodes[parent].kids.last() {
            if nodes[last].tag == "#text" {
                nodes[last].text.push_str(&t);
                i = e;
                continue;
            }
        }
        let tid = nodes.len();
        let mut tn = Node::new("#text", parent);
        tn.text = t;
        nodes.push(tn);
        nodes[parent].kids.push(tid);
        i = e;
    }
    for nd in nodes.iter_mut() {
        if let Some(v) = nd.attr("id") {
            nd.id = v.to_string();
        }
        if let Some(v) = nd.attr("class") {
            nd.classes = v.split_ascii_whitespace().map(String::from).collect();
        }
    }
    nodes
}

fn find_ci(h: &str, needle: &str) -> Option<usize> {
    let hb = h.as_bytes();
    let nb = needle.as_bytes();
    if nb.len() > hb.len() {
        return None;
    }
    (0..=hb.len() - nb.len()).find(|&i| hb[i..i + nb.len()].eq_ignore_ascii_case(nb))
}
