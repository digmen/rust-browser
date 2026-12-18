// Сериализатор ESTree, который строит дерево jtree::Value сразу, минуя промежуточную JSON-строку.
// Раньше арена oxc → JSON-строка (в ~5 раз больше исходника) → разбор serde → дерево: строка и дерево жили одновременно.
// Теперь листья (строки, числа) oxc по-прежнему пишет текстом, но в маленький буфер на одно значение, а структуры и массивы
// собираются прямо в Value.
use super::*;
use std::sync::Arc;
use oxc_data_structures::code_buffer::CodeBuffer;
use oxc_estree::{CompactFormatter, ConfigNoFixes, ESTree, ESTreeSpan, SequenceSerializer, Serializer, StructSerializer};

// Арена разбора, пока жив хоть один отложенный оператор: тело функции берёт операторы прямо из неё (см. jtree::Lazy).
// Allocator лежит в Box, чтобы его адрес не менялся: ссылки арены (Vec<'a>) указывают на него.
pub(super) struct Holder { _alloc: Box<Allocator>, _text: String }
static HEADS: std::sync::Mutex<Vec<(u32, u32, String)>> = std::sync::Mutex::new(Vec::new());
pub(super) fn big_heads() -> Vec<(u32, u32, String)> { let mut b = HEADS.lock().unwrap(); b.sort(); b.reverse(); b.truncate(8); std::mem::take(&mut *b) }
// Арену читает только один поток за раз (тот, что переводит скрипт); освобождается она там, где умер последний оператор.
impl Holder { pub(super) fn new(a: Box<Allocator>, t: String) -> Holder { Holder { _alloc: a, _text: t } } }
unsafe impl Send for Holder {}
unsafe impl Sync for Holder {}

// отложенный оператор: указатель на оператор в арене; сама арена живёт, пока жив Arc
struct Def { h: Arc<Holder>, p: *const oxc::ast::ast::Statement<'static>, thr: u32, sum: std::sync::OnceLock<Box<jtree::Summ>> }
unsafe impl Send for Def {}
unsafe impl Sync for Def {}
impl jtree::Lazy for Def {
    fn force(&self) -> Value {
        let mut ts = TS::new(); ts.holder = Some(self.h.clone()); ts.thr = self.thr; ts.fn_depth = 1;
        // SAFETY: арена жива (держит Arc), оператор в ней не меняется
        oxc_estree::ESTree::serialize(unsafe { &*self.p }, &mut ts);
        let v = ts.finish();
        jtree::clear_interned();
        v
    }
    fn dup(&self) -> Box<dyn jtree::Lazy> { Box::new(Def { h: self.h.clone(), p: self.p, thr: self.thr, sum: std::sync::OnceLock::new() }) }
    fn id(&self) -> usize { self.p as usize }
    fn summary(&self) -> &jtree::Summ {
        self.sum.get_or_init(|| Box::new(match summ_mode() {
            1 => summarize(&jtree::Lazy::force(self)),
            // SAFETY: арена жива (держит Arc), оператор в ней не меняется
            0 => summarize_ast(unsafe { &*self.p }),
            _ => {
                let tree = summarize(&jtree::Lazy::force(self));
                let ast = summarize_ast(unsafe { &*self.p });
                if let Some(d) = summ_diff(&ast, &tree) { eprintln!("SUMM РАЗНЫЕ: {}", d); panic!("SUMM РАЗНЫЕ: {}", d); }
                tree
            }
        }))
    }
}
pub(super) static DEFERRED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(super) struct TS { buf: CodeBuffer, fmt: CompactFormatter, res: Option<Value>, holder: Option<Arc<Holder>>, thr: u32, no_defer: u32, defer_next: bool, fn_depth: u32 }
impl TS {
    pub(super) fn new() -> TS { TS { buf: CodeBuffer::new(), fmt: <CompactFormatter as oxc_estree::Formatter>::new(), res: None, holder: None, thr: 0, no_defer: 0, defer_next: false, fn_depth: 0 } }
    // операторы тел функций от thr байт исходника откладываются (арена остаётся жить в holder)
    pub(super) fn deferring(h: Arc<Holder>, thr: u32) -> TS { let mut t = TS::new(); t.holder = Some(h); t.thr = thr; t }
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
    fn serialize_struct(self) -> TStruct<'s> { TStruct { ts: self, e: Vec::with_capacity(6), ty: None, dec: false, sp: None } }
    fn serialize_sequence(self) -> TSeq<'s> { let defer = std::mem::take(&mut self.defer_next) && self.holder.is_some() && self.no_defer == 0; TSeq { ts: self, v: Vec::new(), defer } }
    fn record_fix_path(&mut self) {}
    fn buffer_mut(&mut self) -> &mut CodeBuffer { &mut self.buf }
    fn buffer_and_formatter_mut(&mut self) -> (&mut CodeBuffer, &mut CompactFormatter) { (&mut self.buf, &mut self.fmt) }
}
pub(super) struct TStruct<'s> { ts: &'s mut TS, e: Vec<(jtree::Key, Value)>, ty: Option<jtree::Str>, dec: bool, sp: Option<([u32; 2], usize)> }
impl StructSerializer for TStruct<'_> {
    type Config = ConfigNoFixes;
    type Formatter = CompactFormatter;
    fn serialize_field<T: ESTree + ?Sized>(&mut self, key: &'static str, value: &T) {
        // тело функции (Concat2: директивы + операторы): операторы можно отложить
        // тело функции (Concat2) и блоки внутри него (обычный Vec): операторы откладываются; в глубине блоков try/if/for тоже
        let mut enter = false;
        if key == "body" && self.ts.holder.is_some() && self.ty.as_deref() == Some("BlockStatement") {
            let tn = std::any::type_name::<T>();
            if tn.contains("Concat2") { self.ts.defer_next = true; enter = true; }
            else if self.ts.fn_depth > 0 { self.ts.defer_next = true; }
        }
        if enter { self.ts.fn_depth += 1; }
        value.serialize(&mut *self.ts);
        if enter { self.ts.fn_depth -= 1; }
        let v = self.ts.take(matches!(key, "type" | "name"));
        // внутри классов и именованных функциональных выражений не откладываем (их разбирает самоссылка/класс по всему дереву)
        if key == "type" { if let Value::String(t) = &v { self.ty = Some(t.clone()); if matches!(&**t, "ClassDeclaration" | "ClassExpression") { self.ts.no_defer += 1; self.dec = true; } } }
        else if key == "id" && !v.is_null() && self.ty.as_deref() == Some("FunctionExpression") { self.ts.no_defer += 1; self.dec = true; }
        self.e.push((jtree::intern_static(key), v));
    }
    fn serialize_js_field<T: ESTree + ?Sized>(&mut self, key: &'static str, value: &T) { self.serialize_field(key, value) }
    fn serialize_ts_field<T: ESTree + ?Sized>(&mut self, _: &'static str, _: &T) {}
    fn serialize_span<S: ESTreeSpan>(&mut self, span: S) {
        // позиции нужны не каждому узлу: решаем в end(), когда известен тип; место в списке полей запоминаем
        self.sp = Some((span.range(), self.e.len()));
    }
    fn end(mut self) {
        let is_class = matches!(self.ty.as_deref(), Some("ClassDeclaration" | "ClassExpression"));
        let keep = self.ty.as_deref().map_or(true, jtree::keeps_span);
        if let Some((r, at)) = self.sp {
            if keep {
                self.e.insert(at, (jtree::intern_static("start"), Value::Number(r[0].into())));
                self.e.insert(at + 1, (jtree::intern_static("end"), Value::Number(r[1].into())));
            }
            // позиции у классов нужны для Function.prototype.toString; общие start/end у них отбрасываются, поэтому копия под другими ключами
            if is_class {
                self.e.push((jtree::intern_static("cstart"), Value::Number(r[0].into())));
                self.e.push((jtree::intern_static("cend"), Value::Number(r[1].into())));
            }
        }
        let dec = self.dec;
        let ts = self.ts; if dec { ts.no_defer -= 1; } ts.res = Some(jtree::Value::object_nospan(self.e));
    }
    fn include_ts_fields(&self) -> bool { false }
    fn ranges(&self) -> bool { false }
}
pub(super) struct TSeq<'s> { ts: &'s mut TS, v: Vec<Value>, defer: bool }
impl SequenceSerializer for TSeq<'_> {
    fn serialize_element<T: ESTree + ?Sized>(&mut self, value: &T) {
        // имя типа приходит вместе с параметрами времени жизни: oxc_ast::ast::js::Statement<'_>
        if self.defer && std::any::type_name::<T>().split('<').next().map_or(false, |n| n.ends_with("::Statement")) {
            use oxc::span::GetSpan;
            // SAFETY: T — это Statement (проверено по имени типа); указатель остаётся в арене
            let st = unsafe { &*(value as *const T as *const u8 as *const oxc::ast::ast::Statement<'static>) };
            let sp = st.span();
            if sp.end - sp.start >= self.ts.thr && !matches!(st, oxc::ast::ast::Statement::FunctionDeclaration(_)) {
                let h = self.ts.holder.clone().unwrap();
                DEFERRED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if sp.end - sp.start > 100_000 { let t = &self.ts.holder.as_ref().unwrap()._text; let a = sp.start as usize; let hd: String = t.get(a..(a + 90).min(t.len())).unwrap_or("").chars().map(|c| if c.is_control() { ' ' } else { c }).collect(); HEADS.lock().unwrap().push((sp.end - sp.start, sp.start, format!("{} | {}", hd, std::any::type_name_of_val(st)))); }
                self.v.push(Value::Deferred(Box::new(Def { h, p: st as *const _, thr: self.ts.thr, sum: std::sync::OnceLock::new() })));
                return;
            }
        }
        value.serialize(&mut *self.ts);
        let v = self.ts.take(false);
        self.v.push(v);
    }
    fn end(mut self) { self.ts.res = Some(Value::Array(self.v.into_boxed_slice())); }
}
