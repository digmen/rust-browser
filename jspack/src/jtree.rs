// Компактное дерево разбора вместо serde_json::Value.
// serde_json::Value хранит каждый объект в BTreeMap: около 640 байт на узел только на «пустой» лист.
// У YouTube 900 тысяч узлов на скрипт — это 600+ МБ. Здесь объект — короткий вектор пар (ключ, значение),
// ключи — общие строки на всю программу (их десятки), позиции start/end оставлены только там, где они нужны
// (функции и их тела), поэтому узел занимает около 150–200 байт.
// API намеренно повторяет нужную часть serde_json::Value, чтобы переводчик (Comp) не менялся.
use serde::de::{self, DeserializeSeed, MapAccess, SeqAccess, Visitor};
use std::cell::RefCell;
use rustc_hash::{FxHashMap, FxHashSet};
use std::fmt;
use std::ops::{Index, IndexMut};

// Число — всегда f64 (как в JS): 8 байт вместо 16 у serde_json::Number, Value из-за этого помещается в 24 байта
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Number(f64);
impl Number {
    pub fn from_f64(f: f64) -> Option<Number> { if f.is_finite() { Some(Number(f)) } else { None } }
    pub fn as_f64(&self) -> Option<f64> { Some(self.0) }
    pub fn as_u64(&self) -> Option<u64> { let f = self.0; if f >= 0.0 && f < 1.8446744073709552e19 && f.fract() == 0.0 { Some(f as u64) } else { None } }
    pub fn as_i64(&self) -> Option<i64> { let f = self.0; if f >= -9.2233720368547758e18 && f < 9.2233720368547758e18 && f.fract() == 0.0 { Some(f as i64) } else { None } }
}
impl fmt::Display for Number {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if let Some(u) = self.as_u64() { if u < (1 << 53) { return write!(f, "{}", u); } }
        if let Some(i) = self.as_i64() { if i > -(1 << 53) { return write!(f, "{}", i); } }
        match serde_json::Number::from_f64(self.0) { Some(n) => write!(f, "{}", n), None => write!(f, "{}", self.0) }
    }
}
impl std::str::FromStr for Number { type Err = (); fn from_str(s: &str) -> Result<Number, ()> { s.parse::<f64>().map(Number).map_err(|_| ()) } }
impl From<u32> for Number { fn from(n: u32) -> Number { Number(n as f64) } }
impl From<u64> for Number { fn from(n: u64) -> Number { Number(n as f64) } }
impl From<i64> for Number { fn from(n: i64) -> Number { Number(n as f64) } }
impl serde::Serialize for Number {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if let Some(u) = self.as_u64() { if u < (1 << 53) { return s.serialize_u64(u); } }
        if let Some(i) = self.as_i64() { if i > -(1 << 53) { return s.serialize_i64(i); } }
        s.serialize_f64(self.0)
    }
}

// строки значений: общие (Arc<str>), одинаковые имена и типы узлов делят одно выделение
pub type Str = std::sync::Arc<str>;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value { #[default] Null, Bool(bool), Number(Number), String(Str), Array(Box<[Value]>), Object(Map), Deferred(Box<dyn Lazy>) }

// Отложенный оператор: большое тело функции не строится в дерево целиком. Оператор остаётся в арене разбора
// и превращается в обычное дерево по запросу (force), а после использования дерево сразу освобождается.
// Сводка (summary) нужна переводчику до самого перевода: имена, флаги this/arguments, порядок объявлений.
#[derive(Default, Debug)]
pub struct Summ {
    pub fnl: Vec<String>, pub blk: Vec<(String, u32)>, pub lex: Vec<(String, bool)>,
    pub flags: u8, pub flags_arrow: u8, pub hoist: Vec<(String, bool)>,
}
pub trait Lazy: Send + Sync {
    fn force(&self) -> Value;
    fn dup(&self) -> Box<dyn Lazy>;
    fn id(&self) -> usize;
    fn summary(&self) -> &Summ;
}
impl Clone for Box<dyn Lazy> { fn clone(&self) -> Self { self.dup() } }
impl PartialEq for Box<dyn Lazy> { fn eq(&self, o: &Self) -> bool { self.id() == o.id() } }
impl fmt::Debug for dyn Lazy { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("Deferred") } }

// ключ поля: ссылка на единственный на программу экземпляр имени (8 байт вместо 16)
pub type Key = &'static &'static str;
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Map(Box<[(Key, Value)]>);

thread_local! {
    // быстрое хеширование: эти таблицы спрашиваются на каждое поле каждого узла дерева
    static KEYS: RefCell<FxHashMap<Box<str>, Key>> = RefCell::new(Default::default());
    static STRS: RefCell<FxHashSet<Str>> = RefCell::new(Default::default());
}
// один экземпляр строки на каждое имя поля (type, name, body, …)
pub fn intern(s: &str) -> Key {
    KEYS.with(|k| {
        let mut k = k.borrow_mut();
        if let Some(&r) = k.get(s) { return r; }
        let st: &'static str = Box::leak(s.to_string().into_boxed_str());
        let r: Key = Box::leak(Box::new(st));
        k.insert(s.into(), r); r
    })
}
// то же для имён из исходника программы (&'static str): повторные обращения идут по адресу строки, без хеширования текста
thread_local! { static KC: [std::cell::Cell<(usize, usize, Option<Key>)>; 128] = const { [const { std::cell::Cell::new((0, 0, None)) }; 128] }; }
pub fn intern_static(s: &'static str) -> Key {
    let p = s.as_ptr() as usize;
    let i = (p ^ (p >> 7) ^ s.len()) & 127;
    KC.with(|c| {
        let e = c[i].get();
        if e.0 == p && e.1 == s.len() { if let Some(k) = e.2 { return k; } }
        let k = intern(s); c[i].set((p, s.len(), Some(k))); k
    })
}
// общая строка для значений, которые сильно повторяются (имена идентификаторов, типы узлов)
pub fn intern_str(s: &str) -> Str {
    STRS.with(|t| {
        let mut t = t.borrow_mut();
        if let Some(r) = t.get(s) { return r.clone(); }
        let r: Str = Str::from(s); t.insert(r.clone()); r
    })
}
// таблицу общих строк очищают после разбора скрипта: живые узлы держат свои ссылки сами
pub fn clear_interned() { STRS.with(|t| { let mut t = t.borrow_mut(); t.clear(); t.shrink_to(1 << 12); }); }
impl Value {
    pub fn str(s: &str) -> Value { Value::String(Str::from(s)) }
}

impl Map {
    pub fn new() -> Map { Map(Box::new([])) }
    pub fn from_vec(v: Vec<(Key, Value)>) -> Map { Map(v.into_boxed_slice()) }
    pub fn get(&self, k: &str) -> Option<&Value> { self.0.iter().find(|e| **e.0 == *k).map(|e| &e.1) }
    pub fn get_mut(&mut self, k: &str) -> Option<&mut Value> { self.0.iter_mut().find(|e| **e.0 == *k).map(|e| &mut e.1) }
    pub fn contains_key(&self, k: &str) -> bool { self.0.iter().any(|e| **e.0 == *k) }
    fn push(&mut self, k: Key, v: Value) { let mut x = std::mem::take(&mut self.0).into_vec(); x.push((k, v)); self.0 = x.into_boxed_slice(); }
    pub fn insert(&mut self, k: impl AsRef<str>, v: Value) -> Option<Value> {
        let k = k.as_ref();
        if let Some(x) = self.get_mut(k) { return Some(std::mem::replace(x, v)); }
        self.push(intern(k), v); None
    }
    pub fn remove(&mut self, k: &str) -> Option<Value> { let i = self.0.iter().position(|e| **e.0 == *k)?; let mut x = std::mem::take(&mut self.0).into_vec(); let r = x.remove(i).1; self.0 = x.into_boxed_slice(); Some(r) }
    pub fn values(&self) -> impl Iterator<Item = &Value> { self.0.iter().map(|e| &e.1) }
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut Value> { self.0.iter_mut().map(|e| &mut e.1) }
    pub fn iter(&self) -> impl Iterator<Item = (&&'static str, &Value)> { self.0.iter().map(|e| (e.0, &e.1)) }
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (&&'static str, &mut Value)> { self.0.iter_mut().map(|e| (e.0, &mut e.1)) }
    pub fn len(&self) -> usize { self.0.len() }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
}

static NULL: Value = Value::Null;

impl Value {
    // объект из готовых пар: у узлов, которым позиции не нужны, start/end выбрасываются
    // объект из пар, где start/end уже расставлены по правилу keeps_span (или их нет)
    pub fn object_nospan(v: Vec<(Key, Value)>) -> Value { Value::Object(Map(v.into_boxed_slice())) }
    pub fn object_from(mut v: Vec<(Key, Value)>) -> Value {
        let keep = match v.iter().find(|e| *e.0 == "type") { Some((_, Value::String(t))) => keeps_span(t), _ => true };
        if !keep { v.retain(|e| *e.0 != "start" && *e.0 != "end"); }
        Value::Object(Map(v.into_boxed_slice()))
    }
    pub fn get<I: Idx>(&self, i: I) -> Option<&Value> { i.get(self) }
    pub fn get_mut<I: Idx>(&mut self, i: I) -> Option<&mut Value> { i.get_mut(self) }
    pub fn as_str(&self) -> Option<&str> { if let Value::String(s) = self { Some(s) } else { None } }
    pub fn as_array(&self) -> Option<&[Value]> { if let Value::Array(a) = self { Some(a) } else { None } }
    pub fn as_array_mut(&mut self) -> Option<&mut Box<[Value]>> { if let Value::Array(a) = self { Some(a) } else { None } }
    pub fn as_object(&self) -> Option<&Map> { if let Value::Object(m) = self { Some(m) } else { None } }
    pub fn as_object_mut(&mut self) -> Option<&mut Map> { if let Value::Object(m) = self { Some(m) } else { None } }
    pub fn as_bool(&self) -> Option<bool> { if let Value::Bool(b) = self { Some(*b) } else { None } }
    pub fn as_f64(&self) -> Option<f64> { if let Value::Number(n) = self { n.as_f64() } else { None } }
    pub fn as_u64(&self) -> Option<u64> { if let Value::Number(n) = self { n.as_u64() } else { None } }
    pub fn as_i64(&self) -> Option<i64> { if let Value::Number(n) = self { n.as_i64() } else { None } }
    pub fn is_null(&self) -> bool { matches!(self, Value::Null) }
    pub fn is_string(&self) -> bool { matches!(self, Value::String(_)) }
    pub fn is_array(&self) -> bool { matches!(self, Value::Array(_)) }
    pub fn is_object(&self) -> bool { matches!(self, Value::Object(_)) }
    pub fn take(&mut self) -> Value { std::mem::take(self) }
    // сам узел; отложенный оператор строится заново (и освобождается, когда владелец отпустит)
    pub fn force(&self) -> std::borrow::Cow<'_, Value> {
        match self { Value::Deferred(d) => std::borrow::Cow::Owned(d.force()), _ => std::borrow::Cow::Borrowed(self) }
    }
}

pub trait Idx { fn get<'a>(&self, v: &'a Value) -> Option<&'a Value>; fn get_mut<'a>(&self, v: &'a mut Value) -> Option<&'a mut Value>; }
impl Idx for &str {
    fn get<'a>(&self, v: &'a Value) -> Option<&'a Value> { if let Value::Object(m) = v { m.get(self) } else { None } }
    fn get_mut<'a>(&self, v: &'a mut Value) -> Option<&'a mut Value> { if let Value::Object(m) = v { m.get_mut(self) } else { None } }
}
impl Idx for &String {
    fn get<'a>(&self, v: &'a Value) -> Option<&'a Value> { Idx::get(&self.as_str(), v) }
    fn get_mut<'a>(&self, v: &'a mut Value) -> Option<&'a mut Value> { Idx::get_mut(&self.as_str(), v) }
}
impl Idx for usize {
    fn get<'a>(&self, v: &'a Value) -> Option<&'a Value> { if let Value::Array(a) = v { a.get(*self) } else { None } }
    fn get_mut<'a>(&self, v: &'a mut Value) -> Option<&'a mut Value> { if let Value::Array(a) = v { a.get_mut(*self) } else { None } }
}

impl Index<&str> for Value { type Output = Value; fn index(&self, k: &str) -> &Value { Idx::get(&k, self).unwrap_or(&NULL) } }
impl Index<usize> for Value { type Output = Value; fn index(&self, i: usize) -> &Value { Idx::get(&i, self).unwrap_or(&NULL) } }
impl Index<&str> for Map { type Output = Value; fn index(&self, k: &str) -> &Value { self.get(k).unwrap_or(&NULL) } }
impl fmt::Display for Value { fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str(&serde_json::to_string(self).map_err(|_| fmt::Error)?) } }
// как у serde_json: запись по отсутствующему ключу создаёт его (null превращается в объект)
impl IndexMut<&str> for Value {
    fn index_mut(&mut self, k: &str) -> &mut Value {
        if self.is_null() { *self = Value::Object(Map::new()); }
        let Value::Object(m) = self else { panic!("индекс по строке у не-объекта") };
        if !m.contains_key(k) { m.push(intern(k), Value::Null); }
        m.get_mut(k).unwrap()
    }
}
impl IndexMut<usize> for Value {
    fn index_mut(&mut self, i: usize) -> &mut Value { match self { Value::Array(a) => &mut a[i], _ => panic!("индекс по числу у не-массива") } }
}

impl PartialEq<str> for Value { fn eq(&self, o: &str) -> bool { self.as_str() == Some(o) } }
impl PartialEq<&str> for Value { fn eq(&self, o: &&str) -> bool { self.as_str() == Some(*o) } }
impl PartialEq<String> for Value { fn eq(&self, o: &String) -> bool { self.as_str() == Some(o.as_str()) } }
impl PartialEq<Value> for &str { fn eq(&self, o: &Value) -> bool { o.as_str() == Some(*self) } }

// переход от serde_json::Value (для небольших «синтетических» узлов, которые переводчик собирает через json!)
impl From<serde_json::Value> for Value {
    fn from(v: serde_json::Value) -> Value {
        match v {
            serde_json::Value::Null => Value::Null,
            serde_json::Value::Bool(b) => Value::Bool(b),
            serde_json::Value::Number(n) => Value::Number(Number(n.as_f64().unwrap_or(0.0))),
            serde_json::Value::String(s) => Value::str(&s),
            serde_json::Value::Array(a) => Value::Array(a.into_iter().map(Value::from).collect()),
            serde_json::Value::Object(m) => Value::Object(Map(m.into_iter().map(|(k, v)| (intern(&k), Value::from(v))).collect())),
        }
    }
}
impl From<&str> for Value { fn from(s: &str) -> Value { Value::str(s) } }
impl From<String> for Value { fn from(s: String) -> Value { Value::str(&s) } }
impl From<bool> for Value { fn from(b: bool) -> Value { Value::Bool(b) } }
impl From<u32> for Value { fn from(n: u32) -> Value { Value::Number(n.into()) } }
impl From<Vec<Value>> for Value { fn from(a: Vec<Value>) -> Value { Value::Array(a.into_boxed_slice()) } }

// json! для внутренних узлов: строим обычным serde_json и переводим в компактный вид
macro_rules! json {
    ($($t:tt)*) => { $crate::jsvm::jtree::Value::from(serde_json::json!($($t)*)) };
}

impl serde::Serialize for Value {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::{SerializeMap, SerializeSeq};
        match self {
            Value::Null => s.serialize_unit(),
            Value::Bool(b) => s.serialize_bool(*b),
            Value::Number(n) => serde::Serialize::serialize(n, s),
            Value::String(x) => s.serialize_str(x),
            Value::Array(a) => { let mut q = s.serialize_seq(Some(a.len()))?; for x in a { q.serialize_element(x)?; } q.end() }
            Value::Object(m) => { let mut q = s.serialize_map(Some(m.len()))?; for (k, x) in m.iter() { q.serialize_entry(*k, x)?; } q.end() }
            Value::Deferred(d) => serde::Serialize::serialize(&d.force(), s),
        }
    }
}

// ---- чтение прямо из JSON в компактное дерево (без промежуточного serde_json::Value) ----
struct KeySeed;
impl<'de> DeserializeSeed<'de> for KeySeed {
    type Value = Key;
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Key, D::Error> { d.deserialize_str(self) }
}
impl<'de> Visitor<'de> for KeySeed {
    type Value = Key;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("ключ") }
    fn visit_str<E: de::Error>(self, s: &str) -> Result<Key, E> { Ok(intern(s)) }
}

// позиции start/end нужны только функциям и телу функции (см. ленивую компиляцию); остальным узлам они не нужны
pub fn keeps_span(t: &str) -> bool { matches!(t, "FunctionExpression" | "FunctionDeclaration" | "ArrowFunctionExpression" | "BlockStatement") }

struct V;
impl<'de> Visitor<'de> for V {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result { f.write_str("JSON") }
    fn visit_unit<E>(self) -> Result<Value, E> { Ok(Value::Null) }
    fn visit_none<E>(self) -> Result<Value, E> { Ok(Value::Null) }
    fn visit_bool<E>(self, b: bool) -> Result<Value, E> { Ok(Value::Bool(b)) }
    fn visit_i64<E>(self, n: i64) -> Result<Value, E> { Ok(Value::Number(n.into())) }
    fn visit_u64<E>(self, n: u64) -> Result<Value, E> { Ok(Value::Number(n.into())) }
    fn visit_f64<E: de::Error>(self, n: f64) -> Result<Value, E> { Number::from_f64(n).map(Value::Number).ok_or_else(|| E::custom("число не в JSON")) }
    fn visit_str<E>(self, s: &str) -> Result<Value, E> { Ok(Value::str(s)) }
    fn visit_string<E>(self, s: String) -> Result<Value, E> { Ok(Value::str(&s)) }
    fn visit_seq<A: SeqAccess<'de>>(self, mut a: A) -> Result<Value, A::Error> {
        let mut v = Vec::new();
        while let Some(x) = a.next_element::<Value>()? { v.push(x); }
        Ok(Value::Array(v.into_boxed_slice()))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut a: A) -> Result<Value, A::Error> {
        let mut v: Vec<(Key, Value)> = Vec::with_capacity(6);
        while let Some(k) = a.next_key_seed(KeySeed)? { v.push((k, a.next_value::<Value>()?)); }
        Ok(Value::object_from(v))
    }
}
impl<'de> serde::Deserialize<'de> for Value {
    fn deserialize<D: de::Deserializer<'de>>(d: D) -> Result<Value, D::Error> { d.deserialize_any(V) }
}
