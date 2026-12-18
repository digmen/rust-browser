// Свой движок регулярных выражений JS: разбор шаблона в дерево и поиск с возвратами.
// Строка — UTF-16 (как в JS), индексы совпадений — в единицах UTF-16.
#![allow(dead_code)]

#[derive(Debug)]
enum Node {
    Empty,
    Char(u32),
    Any,
    Class(Box<Class>),
    Start, End, WordB(bool),
    Group(Box<Node>, Option<usize>),
    Seq(Vec<Node>),
    Alt(Vec<Node>),
    Rep { n: Box<Node>, min: u32, max: u32, greedy: bool, c0: usize, c1: usize },
    Back(usize),
    NamedBack(String),
    BackM(Vec<usize>),
    Look { n: Box<Node>, ahead: bool, neg: bool },
    Mod { n: Box<Node>, ic: Option<bool>, ml: Option<bool>, da: Option<bool> },
}

#[derive(Debug, Clone)]
struct Class { neg: bool, r: Vec<(u32, u32)>, ri: Option<Vec<(u32, u32)>> } // ri: набор для u+i (\w и \W с ſ и K)

pub struct Regex {
    root: Node,
    pub ncap: usize, // считая нулевую группу
    pub names: Vec<(String, usize)>,
    pub icase: bool, pub multiline: bool, pub dotall: bool, pub unicode: bool, pub global: bool, pub sticky: bool,
    first: Option<Vec<(u32, u32)>>, // каким может быть первый знак совпадения (для быстрого пропуска)
    fbm: u128, // то же для знаков 0..127 одним битовым полем: пропуск без обхода диапазонов
}

const SPACE: &[(u32, u32)] = &[(9, 13), (32, 32), (0xa0, 0xa0), (0x1680, 0x1680), (0x2000, 0x200a), (0x2028, 0x2029), (0x202f, 0x202f), (0x205f, 0x205f), (0x3000, 0x3000), (0xfeff, 0xfeff)];
const DIGIT: &[(u32, u32)] = &[(48, 57)];
const WORD: &[(u32, u32)] = &[(48, 57), (65, 90), (95, 95), (97, 122)];

fn normalize(r: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut r = r.to_vec(); r.sort();
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (a, b) in r { if let Some(l) = out.last_mut() { if a <= l.1.saturating_add(1) { l.1 = l.1.max(b); continue; } } out.push((a, b)); }
    out
}
fn intersect(a: &[(u32, u32)], b: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let (a, b) = (normalize(a), normalize(b)); let mut out = Vec::new();
    for &(x, y) in &a { for &(p, q) in &b { let lo = x.max(p); let hi = y.min(q); if lo <= hi { out.push((lo, hi)); } } }
    out
}
fn subtract(a: &[(u32, u32)], b: &[(u32, u32)]) -> Vec<(u32, u32)> {
    intersect(a, &negate(b))
}
fn negate(r: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut r = r.to_vec(); r.sort();
    let mut out = Vec::new(); let mut lo = 0u32;
    for (a, b) in r { if a > lo { out.push((lo, a - 1)); } lo = lo.max(b + 1); }
    if lo <= 0x10ffff { out.push((lo, 0x10ffff)); }
    out
}
fn in_ranges(r: &[(u32, u32)], c: u32) -> bool { r.iter().any(|&(a, b)| a <= c && c <= b) }

fn canon(c: u32, unicode: bool) -> u32 {
    // JS: без u — toUpperCase, если даёт один знак и не переводит не-ASCII в ASCII; с u — простое свёртывание (приближённо: строчная)
    let Some(ch) = char::from_u32(c) else { return c };
    if unicode {
        // простое свёртывание: строчная от прописной (ſ → s, ς → σ)
        let mut u = ch.to_uppercase(); let up = match (u.next(), u.next()) { (Some(x), None) => x, _ => ch };
        let mut l = up.to_lowercase(); let (Some(x), None) = (l.next(), l.next()) else { return c }; return x as u32;
    }
    let mut u = ch.to_uppercase();
    match (u.next(), u.next()) { (Some(x), None) => { let x = x as u32; if c >= 128 && x < 128 { c } else { x } } _ => c }
}

enum CsOp { Ch(u32), Set(Vec<(u32, u32)>, Vec<Vec<u32>>) }

struct P<'a> { s: &'a [char], i: usize, u: bool, v: bool, union_n: usize, wk: u8, ncap_total: usize, cap: usize, names: Vec<(String, usize)>, has_named: bool, scope: Vec<String> }

impl<'a> P<'a> {
    fn peek(&self) -> Option<char> { self.s.get(self.i).copied() }
    fn at(&self, k: usize) -> Option<char> { self.s.get(self.i + k).copied() }
    fn eat(&mut self, c: char) -> bool { if self.peek() == Some(c) { self.i += 1; true } else { false } }
    fn err<T>(&self, m: &str) -> Result<T, String> { Err(format!("{} в позиции {}", m, self.i)) }

    fn alt(&mut self) -> Result<Node, String> {
        // одинаковые имена групп допустимы только в разных ветках одной альтернации
        let base = self.scope.len(); let mut union: Vec<String> = Vec::new();
        let mut alts = vec![self.seq()?]; union.extend(self.scope.drain(base..));
        while self.eat('|') { alts.push(self.seq()?); union.extend(self.scope.drain(base..)); }
        self.scope.extend(union);
        Ok(if alts.len() == 1 { alts.pop().unwrap() } else { Node::Alt(alts) })
    }
    fn seq(&mut self) -> Result<Node, String> {
        let mut xs = Vec::new();
        while let Some(c) = self.peek() {
            if c == '|' || c == ')' { break; }
            let c0 = self.cap;
            let atom = self.atom()?;
            let quantifiable = !matches!(atom, Node::Start | Node::End | Node::WordB(_)) && !(self.u && matches!(atom, Node::Look { .. }));
            let atom = if quantifiable { self.quant(atom, c0)? } else { atom };
            match atom { Node::Seq(v) => xs.extend(v), a => xs.push(a) }
        }
        Ok(match xs.len() { 0 => Node::Empty, 1 => xs.pop().unwrap(), _ => Node::Seq(xs) })
    }
    fn num(&mut self) -> Option<u32> {
        let st = self.i; let mut v: u64 = 0;
        while let Some(d) = self.peek().and_then(|c| c.to_digit(10)) { v = (v * 10 + d as u64).min(u32::MAX as u64); self.i += 1; }
        if self.i == st { None } else { Some(v as u32) }
    }
    fn quant(&mut self, atom: Node, c0: usize) -> Result<Node, String> {
        let st = self.i;
        let (min, max) = match self.peek() {
            Some('*') => { self.i += 1; (0, u32::MAX) }
            Some('+') => { self.i += 1; (1, u32::MAX) }
            Some('?') => { self.i += 1; (0, 1) }
            Some('{') => {
                self.i += 1;
                match self.num() {
                    Some(a) => {
                        let b = if self.eat(',') { self.num().unwrap_or(u32::MAX) } else { a };
                        if !self.eat('}') { self.i = st; if self.u { return self.err("плохой квантификатор"); } return Ok(atom); }
                        if b < a { return self.err("квантификатор не по порядку"); }
                        (a, b)
                    }
                    None => { self.i = st; if self.u { return self.err("плохой квантификатор"); } return Ok(atom); }
                }
            }
            _ => return Ok(atom),
        };
        let greedy = !self.eat('?');
        Ok(Node::Rep { n: Box::new(atom), min, max, greedy, c0, c1: self.cap })
    }
    fn lit(&self, c: u32) -> Node {
        if !self.u && c > 0xffff { let c = c - 0x10000; Node::Seq(vec![Node::Char(0xd800 + (c >> 10)), Node::Char(0xdc00 + (c & 0x3ff))]) } else { Node::Char(c) }
    }
    fn atom(&mut self) -> Result<Node, String> {
        let c = self.peek().unwrap(); self.i += 1;
        Ok(match c {
            '^' => Node::Start, '$' => Node::End, '.' => Node::Any,
            '(' => {
                let n = if self.eat('?') {
                    match self.peek() {
                        Some(':') => { self.i += 1; let n = self.alt()?; Node::Group(Box::new(n), None) }
                        Some('=') | Some('!') => { let neg = self.peek() == Some('!'); self.i += 1; Node::Look { n: Box::new(self.alt()?), ahead: true, neg } }
                        Some('<') if matches!(self.at(1), Some('=') | Some('!')) => { let neg = self.at(1) == Some('!'); self.i += 2; Node::Look { n: Box::new(self.alt()?), ahead: false, neg } }
                        Some('<') => {
                            self.i += 1;
                            let name = self.group_name()?;
                            if self.scope.contains(&name) { return self.err("повтор имени группы"); }
                            self.scope.push(name.clone());
                            self.cap += 1; let idx = self.cap; self.names.push((name, idx));
                            Node::Group(Box::new(self.alt()?), Some(idx))
                        }
                        Some(c) if matches!(c, 'i' | 'm' | 's' | '-') => {
                            // модификаторы (?ims-ims:...)
                            let mut on = [false; 3]; let mut off = [false; 3]; let mut neg = false;
                            loop {
                                let Some(c) = self.peek() else { return self.err("нет закрывающей скобки") };
                                if c == ':' { self.i += 1; break; }
                                if c == '-' { if neg { return self.err("плохие модификаторы"); } neg = true; self.i += 1; continue; }
                                let k = match c { 'i' => 0, 'm' => 1, 's' => 2, _ => return self.err("плохие модификаторы") };
                                if on[k] || off[k] { return self.err("повтор модификатора"); }
                                if neg { off[k] = true; } else { on[k] = true; }
                                self.i += 1;
                            }
                            if !on.iter().chain(off.iter()).any(|&x| x) { return self.err("плохие модификаторы"); }
                            let g = |k: usize| if on[k] { Some(true) } else if off[k] { Some(false) } else { None };
                            let n = self.alt()?;
                            Node::Mod { n: Box::new(n), ic: g(0), ml: g(1), da: g(2) }
                        }
                        _ => return self.err("неизвестная группа"),
                    }
                } else { self.cap += 1; let idx = self.cap; Node::Group(Box::new(self.alt()?), Some(idx)) };
                if !self.eat(')') { return self.err("нет закрывающей скобки"); }
                n
            }
            ')' => return self.err("лишняя скобка"),
            '[' => if self.v { self.class_v()? } else { Node::Class(Box::new(self.class()?)) },
            '\\' => self.escape()?,
            '*' | '+' | '?' => return self.err("квантификатор без выражения"),
            '{' if self.u => return self.err("одинокая {"),
            '{' if self.brace_quant() => return self.err("квантификатор без выражения"),
            ']' | '}' if self.u => return self.err("одинокая скобка"),
            c => self.lit(c as u32),
        })
    }
    // после «{»: дальше идёт цельный квантификатор n}, n,} или n,m}
    fn brace_quant(&self) -> bool {
        let mut j = self.i; let n0 = j;
        while self.s.get(j).map_or(false, |c| c.is_ascii_digit()) { j += 1; }
        if j == n0 { return false; }
        if self.s.get(j) == Some(&',') { j += 1; while self.s.get(j).map_or(false, |c| c.is_ascii_digit()) { j += 1; } }
        self.s.get(j) == Some(&'}')
    }
    fn hex(&mut self, n: usize) -> Option<u32> {
        let mut v = 0; for k in 0..n { v = v * 16 + self.at(k)?.to_digit(16)?; } self.i += n; Some(v)
    }
    // имя группы после «<» до «>»: ID_Start ID_Continue*, допускает \uXXXX, \u{...} и суррогатные пары в любом режиме
    fn group_name(&mut self) -> Result<String, String> {
        let (ids, idc) = (uni_lookup("b:ID_Start").unwrap_or_default(), uni_lookup("b:ID_Continue").unwrap_or_default());
        let inr = |r: &Vec<(u32, u32)>, c: u32| r.iter().any(|&(a, b)| a <= c && c <= b);
        let mut name = String::new();
        loop {
            let Some(c) = self.peek() else { return self.err("плохое имя группы") };
            self.i += 1;
            if c == '>' { break; }
            let cp = if c == '\\' {
                if !self.eat('u') { return self.err("плохое имя группы"); }
                let save = self.u; self.u = true; let v = self.uesc(); self.u = save;
                match v { Some(v) => v, None => return self.err("плохое имя группы") }
            } else { c as u32 };
            let ok = match char::from_u32(cp) { None => false, Some(ch) => if name.is_empty() { ch == '$' || ch == '_' || inr(&ids, cp) } else { ch == '$' || ch == '\u{200c}' || ch == '\u{200d}' || inr(&idc, cp) } };
            if !ok { return self.err("плохое имя группы"); }
            name.push(char::from_u32(cp).unwrap());
        }
        if name.is_empty() { return self.err("плохое имя группы"); }
        Ok(name)
    }
    // \u: возвращает знак; в режиме u склеивает суррогатную пару и понимает \u{...}
    fn uesc(&mut self) -> Option<u32> {
        if self.u && self.peek() == Some('{') {
            let st = self.i; self.i += 1; let mut v: u32 = 0; let mut n = 0;
            while let Some(d) = self.peek().and_then(|c| c.to_digit(16)) { v = v.saturating_mul(16).saturating_add(d); self.i += 1; n += 1; }
            if n == 0 || !self.eat('}') || v > 0x10ffff { self.i = st; return None; }
            return Some(v);
        }
        let v = self.hex(4)?;
        if self.u && (0xd800..0xdc00).contains(&v) && self.peek() == Some('\\') && self.at(1) == Some('u') {
            let st = self.i; self.i += 2;
            if let Some(lo) = self.hex(4) { if (0xdc00..0xe000).contains(&lo) { return Some(0x10000 + ((v - 0xd800) << 10) + (lo - 0xdc00)); } }
            self.i = st;
        }
        Some(v)
    }
    // общая часть \-последовательностей вне и внутри класса; Err(ranges) — класс \d \w \s
    fn char_esc(&mut self, in_class: bool) -> Result<Result<u32, Vec<(u32, u32)>>, String> {
        let Some(c) = self.peek() else { return self.err("\\ в конце") };
        self.i += 1; self.wk = 0;
        Ok(Ok(match c {
            'd' => return Ok(Err(DIGIT.to_vec())), 'D' => return Ok(Err(negate(DIGIT))),
            'w' => { self.wk = 1; return Ok(Err(WORD.to_vec())) } 'W' => { self.wk = 2; return Ok(Err(negate(WORD))) }
            's' => return Ok(Err(SPACE.to_vec())), 'S' => return Ok(Err(negate(SPACE))),
            'n' => 10, 'r' => 13, 't' => 9, 'v' => 11, 'f' => 12,
            'c' => match self.peek() {
                Some(x) if x.is_ascii_alphabetic() || (in_class && !self.u && (x.is_ascii_digit() || x == '_')) => { self.i += 1; x as u32 % 32 }
                _ => { if self.u { return self.err("плохое \\c"); } self.i -= 1; '\\' as u32 }
            },
            'x' => match self.hex(2) { Some(v) => v, None => { if self.u { return self.err("плохое \\x"); } 'x' as u32 } },
            'u' => match self.uesc() { Some(v) => v, None => { if self.u { return self.err("плохое \\u"); } 'u' as u32 } },
            '0' if !self.peek().map_or(false, |d| d.is_ascii_digit()) => 0,
            '0'..='7' if !self.u => {
                // старое восьмеричное (вне класса сюда попадаем, только если это не ссылка на группу)
                let mut v = c.to_digit(8).unwrap();
                if let Some(d) = self.peek().and_then(|x| x.to_digit(8)) { v = v * 8 + d; self.i += 1;
                    if c <= '3' { if let Some(d) = self.peek().and_then(|x| x.to_digit(8)) { v = v * 8 + d; self.i += 1; } } }
                v
            }
            'p' | 'P' if self.u => {
                if !self.eat('{') { return self.err("плохое \\p"); }
                let st = self.i; while self.peek().map_or(false, |c| c != '}') { self.i += 1; }
                if self.peek() != Some('}') { return self.err("незакрытое \\p{"); }
                let name: String = self.s[st..self.i].iter().collect(); self.i += 1;
                let r = prop_ranges(&name).ok_or_else(|| format!("свойство \\p{{{}}} не поддержано", name))?;
                return Ok(Err(if c == 'P' { negate(&r) } else { r }));
            }
            'b' if in_class => 8,
            '-' if in_class => '-' as u32,
            c => {
                if self.u && !"^$\\.*+?()[]{}|/".contains(c) { return self.err("лишнее экранирование"); }
                c as u32
            }
        }))
    }
    fn escape(&mut self) -> Result<Node, String> {
        if self.v { if let Some((r, strs)) = self.str_prop()? { return Ok(self.set_node(false, r, strs)); } }
        match self.peek() {
            Some('b') => { self.i += 1; return Ok(Node::WordB(true)) }
            Some('B') => { self.i += 1; return Ok(Node::WordB(false)) }
            Some('1'..='9') => {
                let st = self.i; let n = self.num().unwrap() as usize;
                if n <= self.ncap_total { return Ok(Node::Back(n)); }
                if self.u { return self.err("ссылка на несуществующую группу"); }
                self.i = st;
                if matches!(self.peek(), Some('8') | Some('9')) { let c = self.peek().unwrap(); self.i += 1; return Ok(Node::Char(c as u32)); }
            }
            Some('k') if self.has_named || self.u => {
                self.i += 1;
                if !self.eat('<') { return self.err("плохое \\k"); }
                let name = self.group_name()?;
                return Ok(Node::NamedBack(name));
            }
            _ => {}
        }
        Ok(match self.char_esc(false)? { Ok(c) => self.lit(c), Err(r) => { let ri = self.walt(); Node::Class(Box::new(Class { neg: false, r, ri })) } })
    }
    // набор для \w / \W при u+i: слова включают ſ и K (канонизируются в s и k)
    fn walt(&self) -> Option<Vec<(u32, u32)>> {
        if !self.u || self.wk == 0 { return None; }
        let mut w = WORD.to_vec(); w.push((0x17f, 0x17f)); w.push((0x212a, 0x212a));
        Some(if self.wk == 1 { w } else { negate(&w) })
    }

    // класс с флагом v: вложенные классы, пересечение &&, вычитание --, строки \q{...}
    fn class_v(&mut self) -> Result<Node, String> {
        let neg = self.eat('^');
        let (r, strs) = self.cs_body()?;
        if neg && !strs.is_empty() { return self.err("отрицание класса со строками"); }
        Ok(self.set_node(neg, r, strs))
    }
    fn set_node(&self, neg: bool, r: Vec<(u32, u32)>, strs: Vec<Vec<u32>>) -> Node {
        let cl = Node::Class(Box::new(Class { neg, r, ri: None }));
        if strs.is_empty() { return cl; }
        let mut strs = strs; strs.sort_by(|a, b| b.len().cmp(&a.len()));
        let mut alts: Vec<Node> = Vec::new();
        let mut empty = false;
        for st in strs { if st.is_empty() { empty = true; } else { alts.push(Node::Seq(st.iter().map(|&c| self.lit(c)).collect())); } }
        alts.push(cl); if empty { alts.push(Node::Empty); }
        Node::Group(Box::new(Node::Alt(alts)), None)
    }
    // \p{Имя} со свойством строк (v): Some((знаки, строки)); \P со свойством строк — ошибка
    fn str_prop(&mut self) -> Result<Option<(Vec<(u32, u32)>, Vec<Vec<u32>>)>, String> {
        let st = self.i;
        let up = match self.peek() { Some('p') => false, Some('P') => true, _ => return Ok(None) };
        if self.at(1) != Some('{') { return Ok(None); }
        let mut j = self.i + 2; while j < self.s.len() && self.s[j] != '}' { j += 1; }
        if j >= self.s.len() { return Ok(None); }
        let name: String = self.s[self.i + 2..j].iter().collect();
        let Some(mut all) = emoji_strings(&name) else { return Ok(None) };
        if up { self.i = st; return self.err("\\P со свойством строк"); }
        self.i = j + 1;
        let mut r = Vec::new(); all.retain(|x| if x.len() == 1 { r.push((x[0], x[0])); false } else { true });
        Ok(Some((r, all)))
    }
    // тело класса до закрывающей ]; возвращает знаки (диапазоны) и строки длиной не 1
    fn cs_body(&mut self) -> Result<(Vec<(u32, u32)>, Vec<Vec<u32>>), String> {
        let mut r: Vec<(u32, u32)> = Vec::new(); let mut strs: Vec<Vec<u32>> = Vec::new();
        let mut op = 0u8; // 0 — объединение, 1 — &&, 2 — --
        let mut first = true;
        loop {
            match self.peek() { None => return self.err("класс не закрыт"), Some(']') => { self.i += 1; break; } _ => {} }
            if !first && self.peek() == Some('&') && self.at(1) == Some('&') {
                if op == 2 || (op == 0 && !first && self.cs_count_ops_union()) { return self.err("смешаны операции класса"); }
                if self.at(2) == Some('&') { return self.err("лишний &"); }
                op = 1; self.i += 2;
            } else if !first && self.peek() == Some('-') && self.at(1) == Some('-') {
                if op == 1 || (op == 0 && self.cs_count_ops_union()) { return self.err("смешаны операции класса"); }
                op = 2; self.i += 2;
            } else if op != 0 { return self.err("ждали && или --"); }
            let a = self.cs_operand()?;
            if op == 0 && self.peek() == Some('-') && self.at(1) != Some('-') {
                // диапазон a-b
                let CsOp::Ch(x) = a else { return self.err("класс в диапазоне") };
                self.i += 1;
                let CsOp::Ch(y) = self.cs_operand()? else { return self.err("класс в диапазоне") };
                if x > y { return self.err("диапазон не по порядку"); }
                r.push((x, y)); first = false; self.union_n += 2; continue;
            }
            let (ar, astr) = match a { CsOp::Ch(c) => (vec![(c, c)], Vec::new()), CsOp::Set(r, s) => (r, s) };
            if first || op == 0 { if first { self.union_n = 1; } else { self.union_n += 1; } r.extend(ar); for x in astr { if !strs.contains(&x) { strs.push(x); } } }
            else if op == 1 {
                r = intersect(&r, &ar);
                strs.retain(|x| astr.contains(x));
            } else {
                r = subtract(&r, &ar);
                strs.retain(|x| !astr.contains(x));
            }
            first = false;
        }
        // строки из одного знака — обычные знаки
        let mut out = Vec::new();
        for x in strs { if x.len() == 1 { r.push((x[0], x[0])); } else { out.push(x); } }
        r.sort(); 
        Ok((r, out))
    }
    fn cs_count_ops_union(&self) -> bool { self.union_n > 1 }
    fn cs_operand(&mut self) -> Result<CsOp, String> {
        let Some(c) = self.peek() else { return self.err("класс не закрыт") };
        if c == '[' {
            self.i += 1; let neg = self.eat('^');
            let saved = self.union_n; self.union_n = 0;
            let (r, strs) = self.cs_body()?; self.union_n = saved;
            if neg { if !strs.is_empty() { return self.err("отрицание класса со строками"); } return Ok(CsOp::Set(negate(&r), Vec::new())); }
            return Ok(CsOp::Set(r, strs));
        }
        if c == '\\' {
            self.i += 1;
            match self.peek() {
                Some('p') | Some('P') if self.v => {
                    if let Some((r, strs)) = self.str_prop()? { return Ok(CsOp::Set(r, strs)); }
                    self.i -= 1;
                    return match self.char_esc_at()? { Ok(c) => Ok(CsOp::Ch(c)), Err(rs) => Ok(CsOp::Set(rs, Vec::new())) };
                }
                Some('q') => {
                    self.i += 1; if !self.eat('{') { return self.err("плохое \\q"); }
                    let mut strs: Vec<Vec<u32>> = vec![Vec::new()];
                    loop {
                        match self.peek() {
                            None => return self.err("\\q не закрыт"),
                            Some('}') => { self.i += 1; break; }
                            Some('|') => { self.i += 1; strs.push(Vec::new()); }
                            _ => { let CsOp::Ch(ch) = self.cs_char()? else { unreachable!() }; strs.last_mut().unwrap().push(ch); }
                        }
                    }
                    let mut r = Vec::new(); let mut out: Vec<Vec<u32>> = Vec::new();
                    for x in strs { if x.len() == 1 { r.push((x[0], x[0])); } else if !out.contains(&x) { out.push(x); } }
                    return Ok(CsOp::Set(r, out));
                }
                Some(e) if "&-!#%,:;<=>@`~".contains(e) => { self.i += 1; return Ok(CsOp::Ch(e as u32)); }
                _ => { self.i -= 1; }
            }
            if self.at(1).map_or(false, |e| matches!(e, 'd' | 'D' | 'w' | 'W' | 's' | 'S' | 'p' | 'P')) {
                return match self.char_esc_at()? { Ok(c) => Ok(CsOp::Ch(c)), Err(rs) => { let ri = self.walt(); let _ = ri; Ok(CsOp::Set(rs, Vec::new())) } };
            }
            return match self.char_esc_at()? { Ok(c) => Ok(CsOp::Ch(c)), Err(rs) => Ok(CsOp::Set(rs, Vec::new())) };
        }
        self.cs_char()
    }
    fn char_esc_at(&mut self) -> Result<Result<u32, Vec<(u32, u32)>>, String> {
        self.i += 1; self.char_esc(true)
    }
    // одиночный знак внутри класса v (с экранированием)
    fn cs_char(&mut self) -> Result<CsOp, String> {
        let Some(c) = self.peek() else { return self.err("класс не закрыт") };
        if c == '\\' {
            self.i += 1;
            if let Some(e) = self.peek() { if "&-!#%,:;<=>@`~".contains(e) { self.i += 1; return Ok(CsOp::Ch(e as u32)); } }
            self.i -= 1;
            return match self.char_esc_at()? { Ok(c) => Ok(CsOp::Ch(c)), Err(_) => self.err("класс в \\q") };
        }
        if "()[]{}/-|".contains(c) { return self.err("знак надо экранировать"); }
        if self.at(1) == Some(c) && "&!#$%*+,.:;<=>?@^`~".contains(c) { return self.err("двойной знак препинания"); }
        self.i += 1; Ok(CsOp::Ch(c as u32))
    }
    fn class_atom(&mut self) -> Result<Result<u32, Vec<(u32, u32)>>, String> {
        let c = self.peek().ok_or("класс не закрыт")?; self.i += 1;
        if c == '\\' { return self.char_esc(true); }
        Ok(Ok(c as u32))
    }
    fn class(&mut self) -> Result<Class, String> {
        let neg = self.eat('^'); let mut r: Vec<(u32, u32)> = Vec::new(); let mut r2: Vec<(u32, u32)> = Vec::new(); let mut has_w = false;
        let add = |r: &mut Vec<(u32, u32)>, a: u32, b: u32, u: bool| {
            if !u && b > 0xffff { // без u знаки вне BMP — это пара суррогатов, каждая половина отдельно
                for c in [a, b] { if c > 0xffff { let c = c - 0x10000; r.push((0xd800 + (c >> 10), 0xd800 + (c >> 10))); r.push((0xdc00 + (c & 0x3ff), 0xdc00 + (c & 0x3ff))); } else { r.push((c, c)); } }
            } else { r.push((a, b)); }
        };
        loop {
            match self.peek() { None => return self.err("класс не закрыт"), Some(']') => { self.i += 1; break; } _ => {} }
            let a = self.class_atom()?;
            if self.peek() == Some('-') && self.at(1).map_or(false, |c| c != ']') {
                self.i += 1;
                let b = self.class_atom()?;
                match (a, b) {
                    (Ok(x), Ok(y)) => { if x > y { return self.err("диапазон не по порядку"); } add(&mut r, x, y, self.u); add(&mut r2, x, y, self.u); }
                    (a, b) => { if self.u { return self.err("класс в диапазоне"); }
                        for x in [a, Ok('-' as u32), b] { match x { Ok(c) => { add(&mut r, c, c, self.u); add(&mut r2, c, c, self.u); } Err(rs) => { r2.extend(rs.iter().copied()); r.extend(rs) } } } }
                }
            } else { match a { Ok(c) => { add(&mut r, c, c, self.u); add(&mut r2, c, c, self.u); } Err(rs) => { match self.walt() { Some(alt) => { has_w = true; r2.extend(alt); } None => r2.extend(rs.iter().copied()) } r.extend(rs); } } }
        }
        let ri = if has_w { Some(r2) } else { None };
        Ok(Class { neg, r, ri })
    }
}

// последовательности эмодзи (tools/gen_emoji_seq.py): наборы подряд, у набора число строк, у строки длина и знаки
static EMOJI_SEQ: &[u8] = include_bytes!("emoji_seq.bin");
fn emoji_strings(name: &str) -> Option<Vec<Vec<u32>>> {
    const NAMES: [&str; 6] = ["Basic_Emoji", "Emoji_Keycap_Sequence", "RGI_Emoji_Flag_Sequence", "RGI_Emoji_Modifier_Sequence", "RGI_Emoji_Tag_Sequence", "RGI_Emoji_ZWJ_Sequence"];
    let want: Vec<usize> = if name == "RGI_Emoji" { (0..6).collect() } else { vec![NAMES.iter().position(|&n| n == name)?] };
    let d = EMOJI_SEQ; let mut p = 0usize;
    let mut vi = || { let mut v = 0u32; let mut sh = 0; loop { let b = d[p]; p += 1; v |= ((b & 127) as u32) << sh; if b < 128 { return v; } sh += 7; } };
    let mut out = Vec::new();
    for k in 0..6 {
        let n = vi();
        for _ in 0..n { let l = vi(); let s: Vec<u32> = (0..l).map(|_| vi()).collect(); if want.contains(&k) { out.push(s); } }
    }
    Some(out)
}

// таблицы Юникода (tools/gen_uniprops.js): записи «длина, ключи через \n, 0, число диапазонов, диапазоны (длина-1, зазор) в varint»
static UNIPROPS: &[u8] = include_bytes!("uniprops.bin");
fn uni_lookup(key: &str) -> Option<Vec<(u32, u32)>> {
    let d = UNIPROPS; let mut at = 0usize;
    while at + 4 <= d.len() {
        let n = u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]) as usize; let body = &d[at + 4..at + 4 + n]; at += 4 + n;
        let z = body.iter().position(|&b| b == 0).unwrap();
        if !std::str::from_utf8(&body[..z]).unwrap().split('\n').any(|k| k == key) { continue; }
        let mut p = z + 1;
        let mut vi = || { let mut v = 0u32; let mut sh = 0; loop { let b = body[p]; p += 1; v |= ((b & 127) as u32) << sh; if b < 128 { return v; } sh += 7; } };
        let cnt = vi(); let mut out = Vec::with_capacity(cnt as usize); let mut prev = 0u32;
        for _ in 0..cnt { let a = prev + vi(); let b = a + vi(); out.push((a, b)); prev = b + 1; }
        return Some(out);
    }
    None
}
// \p{Имя} (общая категория или двоичное свойство) и \p{Имя=Значение} (General_Category, Script, Script_Extensions); имена точные, с учётом регистра
fn prop_ranges(name: &str) -> Option<Vec<(u32, u32)>> {
    match name.split_once('=') {
        None => uni_lookup(&format!("gc:{}", name)).or_else(|| uni_lookup(&format!("b:{}", name))),
        Some((n, v)) => { let t = match n { "General_Category" | "gc" => "gc", "Script" | "sc" => "sc", "Script_Extensions" | "scx" => "scx", _ => return None }; uni_lookup(&format!("{}:{}", t, v)) }
    }
}

fn count_caps(s: &[char]) -> (usize, bool) {
    let (mut n, mut named, mut i, mut in_cls) = (0, false, 0, false);
    while i < s.len() {
        match s[i] {
            '\\' => i += 1,
            '[' => in_cls = true, ']' => in_cls = false,
            '(' if !in_cls => {
                if s.get(i + 1) != Some(&'?') { n += 1 }
                else if s.get(i + 2) == Some(&'<') && !matches!(s.get(i + 3), Some('=') | Some('!')) { n += 1; named = true; }
            }
            _ => {}
        }
        i += 1;
    }
    (n, named)
}

// какие знаки могут начинать совпадение; None — любые (или пустое совпадение возможно)
fn first_set(n: &Node, icase: bool) -> Option<Vec<(u32, u32)>> {
    match n {
        Node::Char(c) => if icase {
            let ch = char::from_u32(*c)?; if !ch.is_ascii() || matches!(ch.to_ascii_lowercase(), 'k' | 's') { return None; }
            let (l, u) = (ch.to_ascii_lowercase() as u32, ch.to_ascii_uppercase() as u32); Some(vec![(l, l), (u, u)])
        } else { Some(vec![(*c, *c)]) },
        Node::Class(c) if !c.neg && !icase => Some(c.r.clone()),
        Node::Group(x, _) => first_set(x, icase),
        Node::Seq(xs) => {
            // первый не нулевой ширины; якоря и просмотры пропускаем
            for x in xs { match x { Node::Start | Node::End | Node::WordB(_) | Node::Look { .. } => continue, x => return first_set(x, icase) } }
            None
        }
        Node::Alt(xs) => { let mut r = Vec::new(); for x in xs { r.extend(first_set(x, icase)?); } Some(r) }
        Node::Rep { n, min, .. } if *min > 0 => first_set(n, icase),
        _ => None,
    }
}

impl Regex {
    pub fn new(pattern: &str, flags: &str) -> Result<Regex, String> {
        let mut f = [false; 8];
        for c in flags.chars() {
            let k = match c { 'g' => 0, 'i' => 1, 'm' => 2, 's' => 3, 'u' => 4, 'y' => 5, 'd' => 6, 'v' => 7, _ => return Err(format!("неизвестный флаг {}", c)) };
            if f[k] { return Err("повтор флага".into()); } f[k] = true;
        }
        if f[4] && f[7] { return Err("флаги u и v вместе".into()); }
        let s: Vec<char> = pattern.chars().collect();
        let (ncap_total, has_named) = count_caps(&s);
        let u = f[4] || f[7];
        let mut p = P { s: &s, i: 0, u, v: f[7], union_n: 0, wk: 0, ncap_total, cap: 0, names: Vec::new(), has_named, scope: Vec::new() };
        let mut root = p.alt()?;
        if p.i < s.len() { return p.err("лишняя скобка"); }
        let names = p.names;
        fn fix(n: &mut Node, names: &[(String, usize)]) -> Result<(), String> {
            match n {
                Node::NamedBack(nm) => { let v: Vec<usize> = names.iter().filter(|x| &x.0 == nm).map(|x| x.1).collect(); if v.is_empty() { return Err(format!("нет группы {}", nm)); } *n = if v.len() == 1 { Node::Back(v[0]) } else { Node::BackM(v) }; }
                Node::Group(x, _) | Node::Rep { n: x, .. } | Node::Look { n: x, .. } | Node::Mod { n: x, .. } => fix(x, names)?,
                Node::Seq(xs) | Node::Alt(xs) => for x in xs { fix(x, names)? },
                _ => {}
            }
            Ok(())
        }
        fix(&mut root, &names)?;
        let first = if f[5] { None } else { first_set(&root, f[1]) };
        Ok(Regex { root, ncap: p.cap + 1, names, icase: f[1], multiline: f[2], dotall: f[3], unicode: u, global: f[0], sticky: f[5], fbm: first.as_ref().map_or(0, |fs| (0..128u32).filter(|&c| in_ranges(fs, c)).fold(0u128, |a, c| a | (1u128 << c))), first })
    }

    // поиск с позиции start; результат — пары (начало, конец) для каждой группы
    pub fn exec<T: Unit>(&self, s: &[T], start: usize) -> Option<Vec<Option<(usize, usize)>>> {
        let mut m = M { re: self, s, caps: vec![usize::MAX; self.ncap * 2], steps: 0, ic: self.icase, ml: self.multiline, da: self.dotall, back: false };
        let mut st = start;
        while st <= s.len() {
            if let Some(fs) = &self.first {
                if !self.sticky {
                    let bm = self.fbm;
                    while st < s.len() {
                        let u = s[st].u();
                        if u < 128 { if (bm >> u) & 1 != 0 { break; } } else if in_ranges(fs, u) || (self.unicode && (0xd800..0xdc00).contains(&u)) { break; }
                        st += 1;
                    }
                    if st >= s.len() { return None; }
                }
            }
            for x in m.caps.iter_mut() { *x = usize::MAX; }
            let mut end = 0;
            if m.m(&self.root, st, &mut |_, j| { end = j; true }) {
                let mut out = vec![Some((st, end))];
                for g in 1..self.ncap { let (a, b) = (m.caps[2 * g], m.caps[2 * g + 1]); out.push(if a == usize::MAX { None } else { Some((a, b)) }); }
                return Some(out);
            }
            if self.sticky { return None; }
            st += if self.unicode && st + 1 < s.len() && (0xd800..0xdc00).contains(&s[st].u()) && (0xdc00..0xe000).contains(&s[st + 1].u()) { 2 } else { 1 };
        }
        None
    }
    pub fn size(&self) -> usize {
        fn sz(n: &Node) -> usize {
            std::mem::size_of::<Node>() + match n {
                Node::Class(c) => c.r.len() * 8 + 32,
                Node::Group(x, _) | Node::Rep { n: x, .. } | Node::Look { n: x, .. } | Node::Mod { n: x, .. } => sz(x),
                Node::Seq(xs) | Node::Alt(xs) => xs.iter().map(sz).sum(),
                _ => 0,
            }
        }
        sz(&self.root) + std::mem::size_of::<Regex>() + self.first.as_ref().map_or(0, |f| f.len() * 8)
    }
}

// строка поиска: байты (если строка ASCII — без перекладки) или UTF-16
pub trait Unit: Copy { fn u(self) -> u32; }
impl Unit for u8 { #[inline(always)] fn u(self) -> u32 { self as u32 } }
impl Unit for u16 { #[inline(always)] fn u(self) -> u32 { self as u32 } }
type K<'k, 'a, T> = &'k mut dyn FnMut(&mut M<'a, T>, usize) -> bool;

struct M<'a, T> { re: &'a Regex, s: &'a [T], caps: Vec<usize>, steps: u64, ic: bool, ml: bool, da: bool, back: bool }

fn line_term(c: u32) -> bool { matches!(c, 10 | 13 | 0x2028 | 0x2029) }
fn is_word(c: u32) -> bool { matches!(c, 48..=57 | 65..=90 | 95 | 97..=122) }

impl<'a, T: Unit> M<'a, T> {
    #[inline]
    fn at(&self, i: usize) -> Option<(u32, usize)> {
        let c = self.s.get(i)?.u();
        if self.re.unicode && (0xd800..0xdc00).contains(&c) {
            if let Some(&d) = self.s.get(i + 1) { let d = d.u(); if (0xdc00..0xe000).contains(&d) { return Some((0x10000 + ((c - 0xd800) << 10) + (d - 0xdc00), 2)); } }
        }
        Some((c, 1))
    }
    // знак перед позицией i (для просмотра назад)
    fn at_back(&self, i: usize) -> Option<(u32, usize)> {
        if i == 0 { return None; }
        let c = self.s.get(i - 1)?.u();
        if self.re.unicode && (0xdc00..0xe000).contains(&c) && i >= 2 {
            let h = self.s[i - 2].u();
            if (0xd800..0xdc00).contains(&h) { return Some((0x10000 + ((h - 0xd800) << 10) + (c - 0xdc00), 2)); }
        }
        Some((c, 1))
    }
    // один знак (узел ширины 1): совпал ли и какой длины
    fn one(&self, n: &Node, i: usize) -> Option<usize> {
        let (c, l) = if self.back { self.at_back(i)? } else { self.at(i)? };
        let ok = match n {
            Node::Char(x) => *x == c || (self.ic && canon(*x, self.re.unicode) == canon(c, self.re.unicode)),
            Node::Any => self.da || !line_term(c),
            Node::Class(cl) => {
                let rr = if self.ic && self.re.unicode { cl.ri.as_deref().unwrap_or(&cl.r) } else { &cl.r[..] };
                let mut hit = in_ranges(rr, c);
                if !hit && self.ic {
                    let k = canon(c, self.re.unicode);
                    hit = in_ranges(rr, k) || self.re.unicode && char::from_u32(c).map_or(false, |ch| ch.to_lowercase().all(|x| in_ranges(rr, x as u32)))
                        || rr.iter().any(|&(a, b)| b - a < 512 && (a..=b).any(|x| canon(x, self.re.unicode) == k));
                }
                hit != cl.neg
            }
            _ => unreachable!(),
        };
        if ok { Some(l) } else { None }
    }
    fn word_at(&self, i: isize) -> bool {
        if i < 0 || i as usize >= self.s.len() { return false; }
        let c = self.s[i as usize].u();
        is_word(c) || (self.ic && self.re.unicode && (c == 0x17f || c == 0x212a))
    }
    fn m(&mut self, n: &Node, i: usize, k: K<'_, 'a, T>) -> bool {
        self.steps += 1;
        match n {
            Node::Empty => k(self, i),
            Node::Char(_) | Node::Any | Node::Class(_) => match self.one(n, i) { Some(l) => k(self, if self.back { i - l } else { i + l }), None => false },
            Node::Start => if i == 0 || (self.ml && line_term(self.s[i - 1].u())) { k(self, i) } else { false },
            Node::End => if i == self.s.len() || (self.ml && line_term(self.s[i].u())) { k(self, i) } else { false },
            Node::WordB(want) => { let b = self.word_at(i as isize - 1) != self.word_at(i as isize); if b == *want { k(self, i) } else { false } }
            Node::Group(x, None) => self.m(x, i, k),
            Node::Group(x, Some(g)) => {
                let g = *g;
                self.m(x, i, &mut |me: &mut M<'a, T>, j| {
                    let old = (me.caps[2 * g], me.caps[2 * g + 1]);
                    if me.back { me.caps[2 * g] = j; me.caps[2 * g + 1] = i; } else { me.caps[2 * g] = i; me.caps[2 * g + 1] = j; }
                    if k(me, j) { return true; }
                    me.caps[2 * g] = old.0; me.caps[2 * g + 1] = old.1; false
                })
            }
            Node::Seq(xs) => self.seq(xs, i, k),
            Node::Alt(xs) => { for x in xs { if self.m(x, i, k) { return true; } } false }
            Node::Rep { n: x, min, max, greedy, c0, c1 } => {
                if !self.back && *c0 == *c1 && matches!(**x, Node::Char(_) | Node::Any | Node::Class(_)) { return self.rep_simple(x, *min, *max, *greedy, i, k); }
                self.rep(x, *min, *max, *greedy, *c0, *c1, 0, i, k)
            }
            Node::Back(g) => {
                let (a, b) = (self.caps[2 * g], self.caps[2 * g + 1]);
                if a == usize::MAX { return k(self, i); }
                let len = b - a;
                let st = if self.back { if i < len { return false; } i - len } else { if i + len > self.s.len() { return false; } i };
                let same = (0..len).all(|t| { let (x, y) = (self.s[a + t].u(), self.s[st + t].u()); x == y || (self.ic && canon(x, self.re.unicode) == canon(y, self.re.unicode)) });
                if same { k(self, if self.back { st } else { i + len }) } else { false }
            }
            Node::BackM(v) => {
                let g = v.iter().copied().find(|&g| self.caps[2 * g] != usize::MAX).unwrap_or(v[0]);
                self.m(&Node::Back(g), i, k)
            }
            Node::NamedBack(_) => unreachable!(),
            Node::Mod { n: x, ic, ml, da } => {
                let old = (self.ic, self.ml, self.da);
                self.ic = ic.unwrap_or(old.0); self.ml = ml.unwrap_or(old.1); self.da = da.unwrap_or(old.2);
                let r = self.m(x, i, &mut |me: &mut M<'a, T>, j| {
                    let inner = (me.ic, me.ml, me.da);
                    me.ic = old.0; me.ml = old.1; me.da = old.2;
                    let r = k(me, j);
                    me.ic = inner.0; me.ml = inner.1; me.da = inner.2;
                    r
                });
                self.ic = old.0; self.ml = old.1; self.da = old.2;
                r
            }
            Node::Look { n: x, ahead, neg } => {
                let saved = self.caps.clone();
                let was = self.back; self.back = !*ahead;
                let hit = self.m(x, i, &mut |_, _| true);
                self.back = was;
                if *neg { self.caps = saved; if hit { false } else { k(self, i) } }
                else if !hit { self.caps = saved; false }
                else if k(self, i) { true } else { self.caps = saved; false }
            }
        }
    }
    fn seq(&mut self, xs: &[Node], i: usize, k: K<'_, 'a, T>) -> bool {
        match xs.len() {
            0 => k(self, i),
            1 => self.m(&xs[0], i, k),
            _ if self.back => { let n = xs.len(); self.m(&xs[n - 1], i, &mut |me: &mut M<'a, T>, j| me.seq(&xs[..n - 1], j, k)) }
            _ => {
                // подряд идущие одиночные знаки проверяем без вложенных вызовов
                if matches!(xs[0], Node::Char(_) | Node::Any | Node::Class(_)) {
                    return match self.one(&xs[0], i) { Some(l) => self.seq(&xs[1..], i + l, k), None => false };
                }
                self.m(&xs[0], i, &mut |me: &mut M<'a, T>, j| me.seq(&xs[1..], j, k))
            }
        }
    }
    fn rep_simple(&mut self, x: &Node, min: u32, max: u32, greedy: bool, i: usize, k: K<'_, 'a, T>) -> bool {
        // повтор одного знака: позиции считаем подряд, без глубокой рекурсии
        let mut j = i;
        if greedy && !self.re.unicode {
            let lim = if max == u32::MAX { usize::MAX } else { i + max as usize };
            while j < lim && self.one(x, j).is_some() { j += 1; }
            if j - i < min as usize { return false; }
            let lo = i + min as usize;
            loop { if k(self, j) { return true; } if j == lo { return false; } j -= 1; }
        }
        let mut ends = vec![i];
        if greedy {
            while (ends.len() as u64 - 1) < max as u64 { match self.one(x, j) { Some(l) => { j += l; ends.push(j) } None => break } }
            if ((ends.len() - 1) as u32) < min { return false; }
            for t in (min as usize..ends.len()).rev() { if k(self, ends[t]) { return true; } }
            false
        } else {
            let mut cnt = 0u32;
            loop {
                if cnt >= min && k(self, j) { return true; }
                if cnt >= max { return false; }
                match self.one(x, j) { Some(l) => { j += l; cnt += 1 } None => return false }
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn rep(&mut self, x: &Node, min: u32, max: u32, greedy: bool, c0: usize, c1: usize, count: u32, i: usize, k: K<'_, 'a, T>) -> bool {
        let more = |me: &mut M<'a, T>, k: K<'_, 'a, T>| -> bool {
            if count >= max { return false; }
            let saved: Vec<usize> = me.caps[2 * (c0 + 1)..2 * (c1 + 1)].to_vec();
            for t in &mut me.caps[2 * (c0 + 1)..2 * (c1 + 1)] { *t = usize::MAX; }
            let r = me.m(x, i, &mut |me: &mut M<'a, T>, j| {
                if j == i && count >= min { return false; }
                me.rep(x, min, max, greedy, c0, c1, count.saturating_add(1), j, k)
            });
            if !r { me.caps[2 * (c0 + 1)..2 * (c1 + 1)].copy_from_slice(&saved); }
            r
        };
        if count < min { return more(self, k); }
        if greedy { more(self, k) || k(self, i) } else { k(self, i) || more(self, k) }
    }
}

pub fn utf16(s: &str) -> Vec<u16> { s.encode_utf16().collect() }
