// Сериализатор ESTree, который строит дерево jtree::Value сразу, минуя промежуточную JSON-строку.
// Раньше арена oxc → JSON-строка (в ~5 раз больше исходника) → разбор serde → дерево: строка и дерево жили одновременно.
// Теперь листья (строки, числа) oxc по-прежнему пишет текстом, но в маленький буфер на одно значение, а структуры и массивы
// собираются прямо в Value.
use super::*;
use oxc_data_structures::code_buffer::CodeBuffer;
use oxc_estree::{CompactFormatter, ConfigNoFixes, ESTree, ESTreeSpan, SequenceSerializer, Serializer, StructSerializer};

pub(super) struct TS { buf: CodeBuffer, fmt: CompactFormatter, res: Option<Value> }
impl TS {
    pub(super) fn new() -> TS { TS { buf: CodeBuffer::new(), fmt: <CompactFormatter as oxc_estree::Formatter>::new(), res: None } }
    // результат последнего serialize: либо готовая структура/массив, либо лист из буфера
    fn take(&mut self, shared: bool) -> Value {
        if let Some(v) = self.res.take() { return v; }
        let b = std::mem::replace(&mut self.buf, CodeBuffer::new());
        leaf(&b.into_string(), shared)
    }
    pub(super) fn finish(mut self) -> Value { self.take(false) }
}
fn leaf(s: &str, shared: bool) -> Value {
    match s.as_bytes().first() {
        Some(b'"') => {
            let inner = &s[1..s.len() - 1];
            if !inner.contains('\\') { return Value::String(if shared { jtree::intern_str(inner) } else { jtree::Str::from(inner) }); }
            let t = fix_surrogates(s.to_string());
            serde_json::from_str::<String>(&t).map(|x| Value::str(&x)).unwrap_or_else(|_| Value::str(inner))
        }
        Some(b't') => Value::Bool(true),
        Some(b'f') => Value::Bool(false),
        Some(b'n') => Value::Null,
        _ => {
            if let Ok(n) = s.parse::<u64>() { return Value::Number(n.into()); }
            s.parse::<f64>().ok().and_then(jtree::Number::from_f64).map(Value::Number).unwrap_or(Value::Null)
        }
    }
}
impl<'s> Serializer for &'s mut TS {
    type Formatter = CompactFormatter;
    type StructSerializer = TStruct<'s>;
    type SequenceSerializer = TSeq<'s>;
    fn include_ts_fields(&self) -> bool { false }
    fn ranges(&self) -> bool { false }
    fn serialize_struct(self) -> TStruct<'s> { TStruct { ts: self, e: Vec::with_capacity(6) } }
    fn serialize_sequence(self) -> TSeq<'s> { TSeq { ts: self, v: Vec::new() } }
    fn record_fix_path(&mut self) {}
    fn buffer_mut(&mut self) -> &mut CodeBuffer { &mut self.buf }
    fn buffer_and_formatter_mut(&mut self) -> (&mut CodeBuffer, &mut CompactFormatter) { (&mut self.buf, &mut self.fmt) }
}
pub(super) struct TStruct<'s> { ts: &'s mut TS, e: Vec<(jtree::Key, Value)> }
impl StructSerializer for TStruct<'_> {
    type Config = ConfigNoFixes;
    type Formatter = CompactFormatter;
    fn serialize_field<T: ESTree + ?Sized>(&mut self, key: &'static str, value: &T) {
        value.serialize(&mut *self.ts);
        let v = self.ts.take(matches!(key, "type" | "name"));
        self.e.push((jtree::intern(key), v));
    }
    fn serialize_js_field<T: ESTree + ?Sized>(&mut self, key: &'static str, value: &T) { self.serialize_field(key, value) }
    fn serialize_ts_field<T: ESTree + ?Sized>(&mut self, _: &'static str, _: &T) {}
    fn serialize_span<S: ESTreeSpan>(&mut self, span: S) {
        let r = span.range();
        self.e.push((jtree::intern("start"), Value::Number(r[0].into())));
        self.e.push((jtree::intern("end"), Value::Number(r[1].into())));
    }
    fn end(mut self) {
        // позиции у классов нужны для Function.prototype.toString; общие start/end у них отбрасываются, поэтому копия под другими ключами
        if self.e.iter().any(|e| *e.0 == "type" && matches!(&e.1, Value::String(t) if &**t == "ClassDeclaration" || &**t == "ClassExpression")) {
            let g = |k: &str| self.e.iter().find(|e| *e.0 == k).map(|e| e.1.clone());
            if let (Some(s), Some(e)) = (g("start"), g("end")) { self.e.push((jtree::intern("cstart"), s)); self.e.push((jtree::intern("cend"), e)); }
        }
        let ts = self.ts; ts.res = Some(jtree::Value::object_from(self.e));
    }
    fn include_ts_fields(&self) -> bool { false }
    fn ranges(&self) -> bool { false }
}
pub(super) struct TSeq<'s> { ts: &'s mut TS, v: Vec<Value> }
impl SequenceSerializer for TSeq<'_> {
    fn serialize_element<T: ESTree + ?Sized>(&mut self, value: &T) {
        value.serialize(&mut *self.ts);
        let v = self.ts.take(false);
        self.v.push(v);
    }
    fn end(mut self) { self.ts.res = Some(Value::Array(self.v.into_boxed_slice())); }
}
