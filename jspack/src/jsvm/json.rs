// JSON.parse и JSON.stringify.
use super::*;

pub(super) fn json_quote(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""), '\\' => out.push_str("\\\\"), '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"), '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}
impl VM {
    // ---------- JSON ----------
    pub(super) fn json_parse(&mut self, s: &str) -> V {
        let b = s.as_bytes(); let mut i = 0;
        match self.jp_val(b, &mut i, 0) {
            Some(v) => { while i < b.len() && b[i].is_ascii_whitespace() { i += 1; } if i == b.len() { v } else { self.throw_err(3, &format!("Unexpected non-whitespace character after JSON at position {}", i)) } }
            None => self.throw_err(3, &format!("Unexpected token in JSON at position {}", i)),
        }
    }
    pub(super) fn jp_str(&mut self, b: &[u8], i: &mut usize) -> Option<String> {
        *i += 1; let mut out: Vec<u16> = Vec::new(); let mut plain = String::new(); let mut wide = false;
        loop {
            let st = *i;
            while *i < b.len() && b[*i] != b'"' && b[*i] != b'\\' && b[*i] >= 0x20 { *i += 1; }
            let seg = std::str::from_utf8(&b[st..*i]).ok()?;
            if wide { out.extend(seg.encode_utf16()) } else { plain.push_str(seg) }
            if *i >= b.len() || b[*i] < 0x20 { return None; }
            if b[*i] == b'"' { *i += 1; return Some(if wide { String::from_utf16_lossy(&out) } else { plain }); }
            if !wide { wide = true; out.extend(plain.encode_utf16()); }
            *i += 1; let c = *b.get(*i)?; *i += 1;
            match c {
                b'"' => out.push(34), b'\\' => out.push(92), b'/' => out.push(47), b'b' => out.push(8), b'f' => out.push(12), b'n' => out.push(10), b'r' => out.push(13), b't' => out.push(9),
                b'u' => { let h = std::str::from_utf8(b.get(*i..*i + 4)?).ok()?; out.push(u16::from_str_radix(h, 16).ok()?); *i += 4; }
                _ => return None,
            }
        }
    }
    pub(super) fn jp_val(&mut self, b: &[u8], i: &mut usize, depth: usize) -> Option<V> {
        while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
        if depth > 5000 || *i >= b.len() { return None; }
        match b[*i] {
            b'{' => {
                *i += 1; let o = new_o(&self.pr.object, Kind::Plain);
                loop {
                    while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
                    if b.get(*i) == Some(&b'}') { *i += 1; return Some(o); }
                    if b.get(*i) != Some(&b'"') { return None; }
                    let k = self.jp_str(b, i)?; let k = self.ks(&k);
                    while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
                    if b.get(*i) != Some(&b':') { return None; } *i += 1;
                    let v = self.jp_val(b, i, depth + 1)?;
                    self.define_own(&o, k, v, false);
                    while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
                    match b.get(*i) { Some(b',') => { *i += 1; while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; } if b.get(*i) == Some(&b'}') { return None; } } Some(b'}') => {} _ => return None }
                }
            }
            b'[' => {
                *i += 1; let mut xs = Vec::new();
                loop {
                    while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
                    if b.get(*i) == Some(&b']') && xs.is_empty() { *i += 1; return Some(arr(xs)); }
                    xs.push(self.jp_val(b, i, depth + 1)?);
                    while *i < b.len() && b[*i].is_ascii_whitespace() { *i += 1; }
                    match b.get(*i) { Some(b',') => *i += 1, Some(b']') => { *i += 1; return Some(arr(xs)); } _ => return None }
                }
            }
            b'"' => self.jp_str(b, i).map(|s| V::S(s.into())),
            b't' if b[*i..].starts_with(b"true") => { *i += 4; Some(V::B(true)) }
            b'f' if b[*i..].starts_with(b"false") => { *i += 5; Some(V::B(false)) }
            b'n' if b[*i..].starts_with(b"null") => { *i += 4; Some(V::N) }
            b'-' | b'0'..=b'9' => {
                let st = *i; if b[*i] == b'-' { *i += 1; }
                if *i >= b.len() || !b[*i].is_ascii_digit() { return None; }
                if b[*i] == b'0' { *i += 1; } else { while *i < b.len() && b[*i].is_ascii_digit() { *i += 1; } }
                if b.get(*i) == Some(&b'.') { *i += 1; let d = *i; while *i < b.len() && b[*i].is_ascii_digit() { *i += 1; } if *i == d { return None; } }
                if matches!(b.get(*i), Some(b'e' | b'E')) { *i += 1; if matches!(b.get(*i), Some(b'+' | b'-')) { *i += 1; } let d = *i; while *i < b.len() && b[*i].is_ascii_digit() { *i += 1; } if *i == d { return None; } }
                std::str::from_utf8(&b[st..*i]).ok()?.parse().ok().map(V::F)
            }
            _ => None,
        }
    }
    // JSON.parse(текст, reviver): обход снизу вверх; undefined от reviver удаляет свойство (в массиве оставляет дыру)
    pub(super) fn json_revive(&mut self, holder: &V, key: V, reviver: &V) -> V {
        let val = self.get_elem(holder, &key);
        if self.exc.is_some() { return V::U; }
        match &val {
            V::A(a) => {
                let n = a.borrow().len();
                for i in 0..n {
                    let nv = self.json_revive(&val, V::F(i as f64), reviver);
                    if self.exc.is_some() { return V::U; }
                    if let Some(e) = a.borrow_mut().get_mut(i) { *e = if matches!(nv, V::U) { V::H } else { nv }; }
                }
            }
            V::O(_) => {
                for k in self.own_keys(&val, true) {
                    let ksv = V::S(self.keys[k as usize].clone());
                    let nv = self.json_revive(&val, ksv, reviver);
                    if self.exc.is_some() { return V::U; }
                    if let V::O(m) = &val {
                        if matches!(nv, V::U) { m.borrow_mut().props.remove_key(k); } else { self.define_own(&val, k, nv, false); }
                    }
                }
            }
            _ => {}
        }
        let k = if let V::F(_) = key { V::S(self.to_str(&key)) } else { key };
        self.call_fn(reviver, holder.clone(), vec![k, val]).unwrap_or(V::U)
    }
    pub(super) fn json_str(&mut self, v: V, key: &V, holder: &V, rep: &V, ind: &str, cur: &str, out: &mut String, depth: usize) -> bool {
        if depth >= 2000 {
            let p = match &v { V::A(a) => Rc::as_ptr(a) as *const u8 as usize, V::O(o) => Rc::as_ptr(o) as *const u8 as usize, _ => 0 };
            if depth == 2000 { self.json_mark = p; }
            else if p != 0 && p == self.json_mark { self.throw_err(1, "Converting circular structure to JSON"); return false; }
            if depth > 5000 { self.throw_err(2, "Maximum call stack size exceeded"); return false; }
        }
        let mut v = v;
        if matches!(v, V::O(_) | V::Big(_)) {
            let f = self.get_prop(&v, self.kk.tojson); if self.exc.is_some() { return false; }
            if callable(&f) { match self.call_fn(&f, v.clone(), vec![key.clone()]) { Some(r) => v = r, None => return false } }
        }
        if callable(rep) { match self.call_fn(rep, holder.clone(), vec![key.clone(), v.clone()]) { Some(r) => v = r, None => return false } }
        let prim = if let V::O(o) = &v { if let Some(p) = o.borrow().kind.prim() { Some(p.clone()) } else { None } } else { None }; if let Some(p) = prim { v = p; }
        match &v {
            V::N => out.push_str("null"), V::B(b) => out.push_str(if *b { "true" } else { "false" }),
            V::F(f) => if f.is_finite() { out.push_str(&num_str(*f)) } else { out.push_str("null") },
            V::S(s) => json_quote(s, out),
            V::Big(_) => { self.throw_err(1, "Do not know how to serialize a BigInt"); return false; }
            V::U | V::H | V::C(_) | V::Nat(_) | V::Sym(_) | V::Acc(_) => return false,
            V::O(o) if matches!(o.borrow().kind, Kind::Fn(_) | Kind::Bound(_) | Kind::NatD(..)) => return false,
            V::A(a) => {
                let items = a.borrow().clone();
                if items.is_empty() { out.push_str("[]"); return true; }
                let inner = format!("{}{}", cur, ind); out.push('[');
                for (i, x) in items.into_iter().enumerate() {
                    if i > 0 { out.push(',') } if !ind.is_empty() { out.push('\n'); out.push_str(&inner); }
                    let x = if matches!(x, V::Acc(_) | V::H) { let r = self.get_elem(&v, &V::F(i as f64)); if self.exc.is_some() { return false; } r } else { x };
                    if !self.json_str(x, &V::S(i.to_string().into()), &v, rep, ind, &inner, out, depth + 1) { if self.exc.is_some() { return false; } out.push_str("null"); }
                }
                if !ind.is_empty() { out.push('\n'); out.push_str(cur); } out.push(']');
            }
            _ => {
                let mut keys = self.own_keys(&v, true);
                // JSON.stringify(x, [«список ключей»]): остаются только названные ключи, в порядке списка
                if let V::A(w) = rep {
                    let allow: Vec<Rc<str>> = w.borrow().iter().map(|x| self.to_str(x)).collect();
                    keys = allow.iter().map(|s| self.ks(s)).filter(|k| keys.contains(k)).collect();
                }
                let inner = format!("{}{}", cur, ind); out.push('{'); let mut first = true;
                for k in keys {
                    let x = self.get_prop(&v, k); if self.exc.is_some() { return false; }
                    let mark = out.len();
                    if !first { out.push(',') } if !ind.is_empty() { out.push('\n'); out.push_str(&inner); }
                    let ksv = V::S(self.keys[k as usize].clone()); json_quote(&self.keys[k as usize].clone(), out); out.push(':'); if !ind.is_empty() { out.push(' ') }
                    if self.json_str(x, &ksv, &v, rep, ind, &inner, out, depth + 1) { first = false; } else { if self.exc.is_some() { return false; } out.truncate(mark); }
                }
                if !first && !ind.is_empty() { out.push('\n'); out.push_str(cur); } out.push('}');
            }
        }
        true
    }

}
