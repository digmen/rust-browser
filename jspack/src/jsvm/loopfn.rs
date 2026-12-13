// let/const в теле цикла, пойманные замыканием, переводятся как маленькая функция на каждый проход.
use super::*;

// ---- переменные цикла заново на каждый проход ----
// let/const внутри цикла, которые ловят замыкания, в Chrome свои на каждом проходе.
// Здесь переменные живут на уровне функции, поэтому тело такого цикла переводится
// как маленькая стрелочная функция, вызываемая на каждом проходе.
pub(super) fn any_closure(v: &Value) -> bool {
    match v { Value::Object(m) => { let t = ty(v); if is_fn(t) || t == "ClassExpression" || t == "ClassDeclaration" { return true; } m.values().any(any_closure) }
        Value::Array(xs) => xs.iter().any(any_closure), Value::Deferred(_) => any_closure(&v.force()), _ => false }
}
pub(super) fn has_block_decl(v: &Value) -> bool {
    match v { Value::Object(m) => { let t = ty(v); if is_fn(t) { return false; } if t == "VariableDeclaration" && v["kind"] != "var" { return true; } if t == "ClassDeclaration" { return true; } m.values().any(has_block_decl) }
        Value::Array(xs) => xs.iter().any(has_block_decl), Value::Deferred(_) => has_block_decl(&v.force()), _ => false }
}
// break/continue/return тела меняются на возврат кода: [код, значение, переменные...]
// 1 break, 2 continue, 3 return, 4 break к внешней метке, 5 continue к внешней метке
pub(super) struct Rw<'a> {
    pub(super) vars: &'a [String],
    pub(super) own: Option<String>,
    pub(super) inner: Vec<String>,
    pub(super) outer: Vec<(bool, String)>,
    pub(super) ok: bool,
}
pub(super) fn rw_body(v: &mut Value, in_loop: bool, in_switch: bool, c: &mut Rw) {
    let vars = c.vars;
    let mk = |code: u32, val: Value| { let mut el = vec![lit_n(code), val]; for x in vars { el.push(ident(x)); } json!({"type":"ReturnStatement","argument":{"type":"ArrayExpression","elements":el}}) };
    let t = ty(v).to_string();
    match t.as_str() {
        _ if is_fn(&t) => return,
        "BreakStatement" | "ContinueStatement" => {
            let brk = t == "BreakStatement";
            match v["label"]["name"].as_str().map(|x| x.to_string()) {
                None => { if brk && !in_loop && !in_switch { *v = mk(1, Value::Null) } else if !brk && !in_loop { *v = mk(2, Value::Null) } }
                Some(l) if c.inner.contains(&l) => {}
                Some(l) if c.own.as_deref() == Some(l.as_str()) => { *v = mk(if brk { 1 } else { 2 }, Value::Null) }
                Some(l) => { if !c.outer.contains(&(brk, l.clone())) { c.outer.push((brk, l.clone())); } *v = mk(if brk { 4 } else { 5 }, lit_s(&l)) }
            }
            return
        }
        "ReturnStatement" => { let a = if v["argument"].is_null() { ident("undefined") } else { v["argument"].clone() }; *v = mk(3, a); return }
        "LabeledStatement" => {
            let l = v["label"]["name"].as_str().unwrap_or("").to_string(); c.inner.push(l);
            rw_body(&mut v["body"], in_loop, in_switch, c); c.inner.pop(); return
        }
        "Super" | "YieldExpression" | "AwaitExpression" | "MetaProperty" | "ClassDeclaration" | "ClassExpression" | "FunctionDeclaration" => { c.ok = false; return }
        "VariableDeclaration" if v["kind"] == "var" => { c.ok = false; return }
        "Identifier" if v["name"] == "arguments" => { c.ok = false; return }
        _ => {}
    }
    let lp = in_loop || matches!(t.as_str(), "ForStatement" | "WhileStatement" | "DoWhileStatement" | "ForInStatement" | "ForOfStatement");
    let sw = in_switch || t == "SwitchStatement";
    match v { Value::Object(m) => for (_, x) in m.iter_mut() { rw_body(x, lp, sw, c); if !c.ok { return } },
        Value::Array(xs) => for x in xs.iter_mut() { rw_body(x, in_loop, in_switch, c); if !c.ok { return } },
        Value::Deferred(_) => { *v = v.force().into_owned(); rw_body(v, in_loop, in_switch, c); }
        _ => {} }
}
