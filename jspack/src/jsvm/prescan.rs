// Предразбор: ещё до oxc находим тела функций, которые Stubber всё равно вынесет в заглушки, и заменяем их содержимое
// пробелами (длина и смещения те же). Арена oxc не держит эти тела вовсе: на больших скриптах это большая часть арены.
// Работает консервативно: любая неясность (кавычка без пары, лишняя скобка) — None, и скрипт разбирается целиком, как раньше.
// Условия выноса те же, что у Stubber: тело от thr байт; не вызывается сразу; не внутри класса и не внутри именованного
// функционального выражения; без super и приватных имён. Генераторы не трогаем (их вынесет сам Stubber после разбора).

pub(super) static LAST: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
pub(super) struct Pre { pub(super) text: String, pub(super) cuts: Vec<(u32, u8)> }

#[derive(Clone, Copy, PartialEq)]
enum P { Sof, Id, Kw, Val, Pun(u8), Pp, Cl(u8) }

// k: 0 скобка, 1 class, 2 шаблон ${, 3 параметры функции, 4 тело функции
#[derive(Clone, Copy)]
struct Fr { k: u8, close: u8, start: u32, rec: u32, flags: u8, bad: bool, arrow: bool, cand: bool, decl: bool, named: bool, isgen: bool, ne: bool, grp: bool, meth: bool }
impl Fr { fn new(k: u8, close: u8) -> Fr { Fr { k, close, start: 0, rec: 0, flags: 0, bad: false, arrow: false, cand: false, decl: false, named: false, isgen: false, ne: false, grp: false, meth: false } } }

fn is_id(c: u8) -> bool { c.is_ascii_alphanumeric() || c == b'_' || c == b'$' || c >= 0x80 }
fn decl_ctx(p: P) -> bool { matches!(p, P::Sof | P::Pun(b';') | P::Pun(b'{') | P::Cl(b'}')) }
fn kw_regex(w: &[u8]) -> bool { matches!(w, b"return" | b"typeof" | b"instanceof" | b"in" | b"of" | b"new" | b"delete" | b"void" | b"throw" | b"case" | b"do" | b"else" | b"yield" | b"await") }
// флаги this/arguments/new.target (и «плохой» признак: super, #имя) уходят во все охватывающие тела до ближайшей обычной функции
fn mark(st: &mut [Fr], f: u8, bad: bool) {
    for fr in st.iter_mut().rev() {
        match fr.k {
            4 => { fr.flags |= f; if bad { fr.bad = true; } if !fr.arrow { break; } }
            1 if bad => break,
            _ => {}
        }
    }
}
// продолжение шаблона с позиции i: Some(true) — встретили ${, Some(false) — шаблон закончился
fn scan_tpl(b: &[u8], i: &mut usize) -> Option<bool> {
    loop {
        if *i >= b.len() { return None; }
        match b[*i] {
            b'\\' => *i += 2,
            b'`' => { *i += 1; return Some(false); }
            b'$' if b.get(*i + 1) == Some(&b'{') => { *i += 2; return Some(true); }
            _ => *i += 1,
        }
    }
}

// конец директив в начале тела [from, end): с этого места тело можно затирать
fn prologue_end(b: &[u8], from: usize, end: usize) -> usize {
    let mut keep = from; let mut p = from;
    loop {
        while p < end && (b[p] == b' ' || (9..=13).contains(&b[p])) { p += 1; }
        if p >= end || (b[p] != b'\'' && b[p] != b'"') { return keep; }
        let q = b[p]; let mut j = p + 1;
        while j < end && b[j] != q { if b[j] == b'\\' { j += 1; } else if b[j] == b'\n' { return keep; } j += 1; }
        if j >= end { return keep; }
        j += 1;
        let mut m = j; while m < end && (b[m] == b' ' || b[m] == b'\t') { m += 1; }
        if m >= end { return end; }
        match b[m] {
            b';' => { keep = m + 1; p = m + 1; }
            b'\n' | b'\r' => {
                let mut k = m; while k < end && (b[k] == b' ' || (9..=13).contains(&b[k])) { k += 1; }
                if k < end && b".([+-*/,?=<>&|^%:`".contains(&b[k]) { return keep; }
                keep = j; p = j;
            }
            _ => return keep,
        }
    }
}

pub(super) fn prescan(src: &str, thr: u32) -> Option<Pre> {
    let b = src.as_bytes(); let n = b.len();
    let mut st: Vec<Fr> = Vec::new();
    let mut recs: Vec<(u32, u32, u8)> = Vec::new();
    let mut nocut = 0u32;
    let mut prev = P::Sof;
    let mut pend: Option<(u32, u32, u8, u32)> = None; // начало, конец, флаги, число записей до открытия
    let mut fns: Option<(bool, bool, bool)> = None; // после `function`: (место объявления, есть имя, генератор)
    let mut after_params: Option<(bool, bool, bool)> = None;
    let mut arrow_next = false;
    let mut class_pend: Option<usize> = None;
    let mut lw = (0usize, 0usize); // последнее слово
    let mut pn = 0u8; // 1: только что `new`, 2: `new .`
    let mut i = 0usize;
    while i < n {
        let c = b[i];
        LAST.store(i, std::sync::atomic::Ordering::Relaxed);
        if c == b' ' || (9..=13).contains(&c) { i += 1; continue; }
        if c == b'/' && i + 1 < n {
            if b[i + 1] == b'/' { while i < n && b[i] != b'\n' { i += 1; } continue; }
            if b[i + 1] == b'*' { i += 2; loop { if i + 1 >= n { return None; } if b[i] == b'*' && b[i + 1] == b'/' { i += 2; break; } i += 1; } continue; }
        }
        // решение о теле, закрывшемся перед этим токеном: сразу вызываемое не выносим
        if c != b')' {
            if let Some((s, e, f, rec)) = pend.take() {
                let called = c == b'(' || (c == b'.' && !(i + 1 < n && b[i + 1].is_ascii_digit()));
                if !called { recs.truncate(rec as usize); recs.push((s, e, f)); }
            }
        }
        let an = std::mem::take(&mut arrow_next);
        let ap = after_params.take();
        let fs = fns.take();
        let mut npn = 0u8;
        match c {
            b'\'' | b'"' => {
                i += 1;
                loop {
                    if i >= n { return None; }
                    let d = b[i];
                    if d == b'\\' { if b.get(i + 1) == Some(&b'\r') && b.get(i + 2) == Some(&b'\n') { i += 3 } else { i += 2 } continue; }
                    if d == c { i += 1; break; }
                    if d == b'\n' { return None; }
                    i += 1;
                }
                prev = P::Val;
            }
            b'`' => {
                i += 1;
                if scan_tpl(b, &mut i)? { st.push(Fr::new(2, b'}')); prev = P::Pun(b'$'); } else { prev = P::Val; }
            }
            b'0'..=b'9' | b'.' if c != b'.' || b.get(i + 1).map_or(false, |d| d.is_ascii_digit()) => {
                let hex = c == b'0' && matches!(b.get(i + 1), Some(b'x' | b'X'));
                i += 1;
                while i < n {
                    let d = b[i];
                    if d.is_ascii_alphanumeric() || d == b'_' || d == b'.' { i += 1; }
                    else if (d == b'+' || d == b'-') && !hex && matches!(b[i - 1], b'e' | b'E') { i += 1; }
                    else { break; }
                }
                prev = P::Val;
            }
            c if is_id(c) => {
                let s = i; while i < n && is_id(b[i]) { i += 1; }
                let w = &b[s..i]; lw = (s, i);
                if prev == P::Pun(b'.') {
                    if pn == 2 && w == b"target" { mark(&mut st, 2, false); }
                    prev = P::Id;
                } else {
                    match w {
                        b"function" => { fns = Some((decl_ctx(prev), false, false)); prev = P::Pun(b'k'); }
                        b"class" => { class_pend = Some(st.len()); prev = P::Kw; }
                        b"this" => { mark(&mut st, 4, false); prev = P::Id; }
                        b"arguments" => { mark(&mut st, 1, false); prev = P::Id; }
                        b"super" => { mark(&mut st, 4, true); prev = P::Id; }
                        b"new" => { npn = 1; prev = P::Kw; }
                        _ => {
                            if let Some((d, nm, g)) = fs { if !nm { fns = Some((d, true, g)); } }
                            prev = if kw_regex(w) { P::Kw } else { P::Id };
                        }
                    }
                }
            }
            b'/' => {
                if matches!(prev, P::Sof | P::Kw | P::Pun(_) | P::Cl(b'}')) {
                    i += 1; let mut cls = false;
                    loop {
                        if i >= n { return None; }
                        let d = b[i];
                        if d == b'\\' { i += 2; continue; }
                        if d == b'\n' { return None; }
                        if d == b'[' { cls = true; } else if d == b']' { cls = false; } else if d == b'/' && !cls { i += 1; break; }
                        i += 1;
                    }
                    while i < n && is_id(b[i]) { i += 1; }
                    prev = P::Val;
                } else { i += 1; prev = P::Pun(b'/'); }
            }
            b'(' => {
                let mut f = Fr::new(0, b')');
                if let Some((d, nm, g)) = fs { f.k = 3; f.decl = d; f.named = nm; f.isgen = g; }
                else {
                    f.grp = !matches!(prev, P::Id | P::Val | P::Cl(b')') | P::Cl(b']'));
                    // `имя(...) {` — метод (кроме if/for/while/switch/catch/with)
                    f.meth = (prev == P::Id && !matches!(&b[lw.0..lw.1], b"if" | b"for" | b"while" | b"switch" | b"catch" | b"with")) || prev == P::Cl(b']');
                }
                st.push(f); i += 1; prev = P::Pun(b'(');
            }
            b')' => {
                let f = st.pop()?; if f.close != b')' { return None; }
                if f.k == 3 { after_params = Some((f.decl, f.named, f.isgen)); } else if f.meth { after_params = Some((false, false, false)); }
                // скобка вызова (а не группировки) сразу после тела: это аргумент, вызова самой функции нет
                if !f.grp { if let Some((s, e, fl, rec)) = pend.take() { recs.truncate(rec as usize); recs.push((s, e, fl)); } }
                i += 1; prev = P::Cl(b')');
            }
            b'[' => { st.push(Fr::new(0, b']')); i += 1; prev = P::Pun(b'['); }
            b']' => { let f = st.pop()?; if f.close != b']' { return None; } i += 1; prev = P::Cl(b']'); }
            b'{' => {
                let top = st.len();
                if let Some((d, nm, g)) = ap {
                    let mut f = Fr::new(4, b'}');
                    f.start = i as u32; f.rec = recs.len() as u32;
                    f.ne = nm && !d; f.decl = nm && d;
                    f.cand = !g && nocut == 0 && !f.ne;
                    if f.ne { nocut += 1; }
                    st.push(f);
                } else if an {
                    let mut f = Fr::new(4, b'}');
                    f.start = i as u32; f.rec = recs.len() as u32; f.arrow = true; f.cand = nocut == 0;
                    st.push(f);
                } else if class_pend == Some(top) {
                    class_pend = None; nocut += 1; st.push(Fr::new(1, b'}'));
                } else { st.push(Fr::new(0, b'}')); }
                i += 1; prev = P::Pun(b'{');
            }
            b'}' => {
                let f = st.pop()?;
                i += 1;
                if f.k == 2 {
                    if scan_tpl(b, &mut i)? { st.push(Fr::new(2, b'}')); prev = P::Pun(b'$'); } else { prev = P::Val; }
                } else {
                    if f.close != b'}' { return None; }
                    if f.k == 1 { nocut -= 1; }
                    if f.k == 4 {
                        if f.ne { nocut -= 1; }
                        let end = i as u32;
                        if f.cand && !f.bad && end - f.start >= thr {
                            if f.decl { recs.truncate(f.rec as usize); recs.push((f.start, end, f.flags)); }
                            else { pend = Some((f.start, end, f.flags, f.rec)); }
                        }
                    }
                    prev = P::Cl(b'}');
                }
            }
            b'=' if b.get(i + 1) == Some(&b'>') => { arrow_next = true; i += 2; prev = P::Pun(b'>'); }
            b'*' => { if let Some((d, nm, _)) = fs { fns = Some((d, nm, true)); } i += 1; prev = P::Pun(b'*'); }
            b'+' | b'-' if b.get(i + 1) == Some(&c) => { i += 2; prev = P::Pp; }
            b'.' => {
                if b.get(i + 1) == Some(&b'.') && b.get(i + 2) == Some(&b'.') { i += 3; prev = P::Pun(b'e'); }
                else { if pn == 1 { npn = 2; } i += 1; prev = P::Pun(b'.'); }
            }
            b'#' => { mark(&mut st, 0, true); i += 1; prev = P::Pun(b'#'); }
            _ => { i += 1; prev = P::Pun(c); }
        }
        pn = npn;
    }
    if let Some((s, e, f, rec)) = pend.take() { recs.truncate(rec as usize); recs.push((s, e, f)); }
    if !st.is_empty() { return None; }
    let mut v = b.to_vec();
    // директивы в начале тела ('use strict') остаются: по ним заглушка узнаёт строгий режим
    for &(s, e, _) in &recs { let from = prologue_end(b, s as usize + 1, e as usize - 1); for x in &mut v[from..e as usize - 1] { *x = b' '; } }
    let text = String::from_utf8(v).ok()?;
    Some(Pre { text, cuts: recs.iter().map(|&(s, _, f)| (s, f)).collect() })
}
