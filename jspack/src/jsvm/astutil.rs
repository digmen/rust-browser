// Мелкие помощники по дереву разбора и конструкторы узлов.
use super::*;

pub(super) fn ty(v: &Value) -> &str { v.get("type").and_then(|t| t.as_str()).unwrap_or("") }
pub(super) fn is_fn(t: &str) -> bool { matches!(t, "FunctionExpression" | "FunctionDeclaration" | "ArrowFunctionExpression") }
// упоминает ли тело функции-выражения её собственное имя (и не перекрыто ли оно параметром)
pub(super) fn self_ref(f: &Value) -> bool {
    let n = match f["id"]["name"].as_str() { Some(n) => n, None => return false };
    if f["params"].as_array().map_or(false, |ps| ps.iter().any(|p| p["name"].as_str() == Some(n))) { return false; }
    fn walk(v: &Value, n: &str) -> bool {
        match v {
            Value::Object(m) => {
                if m.get("type").and_then(|t| t.as_str()) == Some("Identifier") && m.get("name").and_then(|x| x.as_str()) == Some(n) { return true; }
                m.iter().any(|(k, x)| *k != "id" && walk(x, n))
            }
            Value::Array(xs) => xs.iter().any(|x| walk(x, n)),
            Value::Deferred(_) => walk(&v.force(), n),
            _ => false,
        }
    }
    walk(&f["body"], n)
}
pub(super) fn count_nodes(v: &Value) -> usize {
    match v { Value::Object(m) => (m.contains_key("type") as usize) + m.values().map(count_nodes).sum::<usize>(),
        Value::Array(xs) => xs.iter().map(count_nodes).sum(), Value::Deferred(_) => count_nodes(&v.force()), _ => 0 }
}
pub(super) fn lit_n(n: u32) -> Value { json!({"type":"Literal","value":n,"raw":n.to_string()}) }
pub(super) fn ident(n: &str) -> Value { json!({"type":"Identifier","name":n}) }
pub(super) fn idx(o: &str, i: u32) -> Value { json!({"type":"MemberExpression","object":ident(o),"property":lit_n(i),"computed":true,"optional":false}) }
pub(super) fn lit_s(x: &str) -> Value { json!({"type":"Literal","value":x,"raw":serde_json::to_string(x).unwrap()}) }
pub(super) fn tru(v: &Value) -> bool { *v == Value::Bool(true) }
pub(super) fn pat_names<'v>(p: &'v Value, out: &mut Vec<&'v str>) {
    match ty(p) {
        "Identifier" => if let Some(n) = p["name"].as_str() { out.push(n) },
        "ObjectPattern" => for x in p["properties"].as_array().unwrap() { if ty(x) == "RestElement" { pat_names(&x["argument"], out) } else { pat_names(&x["value"], out) } },
        "ArrayPattern" => for x in p["elements"].as_array().unwrap() { if !x.is_null() { pat_names(x, out) } },
        "AssignmentPattern" => pat_names(&p["left"], out),
        "RestElement" => pat_names(&p["argument"], out),
        _ => {}
    }
}

// имя для показа: без служебных символов приватного ключа ("\u{1}#x\u{2}3" -> "#x")
pub(super) fn pdisp(s: &str) -> String { s.trim_start_matches('\u{1}').split('\u{2}').next().unwrap_or("").to_string() }
