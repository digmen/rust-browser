// Ленивые функции: у больших тел остаётся заглушка, тело разбирается заново при первом вызове.
use super::*;

// порог выноса тел: JSVM_LAZY=1 — все функции (для проверки), 0 — выключено, иначе только скрипты от 20 КБ, функции от 48 байт
pub(super) fn lazy_thr(len: usize) -> u32 {
    match std::env::var("JSVM_LAZY").as_deref() { Ok("1") => 1, Ok("0") => 0, Ok(n) if n.parse::<u32>().is_ok() => n.parse().unwrap(), _ => if len >= 20_000 { 48 } else { 0 } }
}

// ---- ленивые функции ----
// Тела больших функций не переводятся в дерево сразу: от них остаётся заглушка (параметры, имя, границы в исходнике),
// а само тело разбирается заново при первом вызове. Метка лежит в границах тела: старший бит конца и три бита флагов в начале.
pub(super) const LZ_BIT: u32 = 1 << 31;
// метка заглушки: Some(флаги this/arguments/new.target как у scan_fn)
pub(super) fn lz_mark(node: &Value) -> Option<u8> {
    let b = node.get("body")?; let e = b.get("end")?.as_u64()?;
    if e & LZ_BIT as u64 == 0 { return None; }
    Some(((b.get("start")?.as_u64()? >> 28) & 7) as u8)
}
// что тело берёт у внешней функции (this, arguments, new.target) и есть ли в нём super
#[derive(Default)]
pub(super) struct Fl { pub(super) f: u8, pub(super) sup: bool }
impl<'a> oxc::ast_visit::VisitMut<'a> for Fl {
    fn visit_function(&mut self, _: &mut oxc::ast::ast::Function<'a>, _: oxc::syntax::scope::ScopeFlags) {}
    fn visit_this_expression(&mut self, _: &mut oxc::ast::ast::ThisExpression) { self.f |= 4 }
    fn visit_super(&mut self, _: &mut oxc::ast::ast::Super) { self.f |= 4 | 2; self.sup = true }
    fn visit_identifier_reference(&mut self, it: &mut oxc::ast::ast::IdentifierReference<'a>) { if it.name.as_str() == "arguments" { self.f |= 1 } else if it.name.as_str() == "eval" { self.f |= 7 } }
    fn visit_new_target(&mut self, _: &mut oxc::ast::ast::NewTarget) { self.f |= 2 }
}
pub(super) static STUB_BYTES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub(super) struct Stubber { pub(super) thr: u32, pub(super) no_stub: u32, pub(super) skip_next: bool, pub(super) why: [(u64, u64); 4], pub(super) pre: Vec<(u32, u8)>, pub(super) hits: usize, pub(super) hit_at: Vec<u32>, pub(super) rng: Vec<(u32, u32)> }
pub(super) fn fnlike(e: &oxc::ast::ast::Expression) -> bool {
    use oxc::ast::ast::Expression as E;
    match e { E::FunctionExpression(_) | E::ArrowFunctionExpression(_) => true, E::ParenthesizedExpression(p) => fnlike(&p.expression),
        E::StaticMemberExpression(m) => fnlike(&m.object), _ => false }
}
impl Stubber {
    // тело уже вырезано предразбором (в нём одни пробелы): ставим метку по записанным флагам
    fn pre_mark(&mut self, b: &mut oxc::ast::ast::FunctionBody) -> bool {
        if self.pre.is_empty() { return false; }
        let Ok(k) = self.pre.binary_search_by_key(&b.span.start, |x| x.0) else { return false };
        let f = self.pre[k].1;
        b.span.start |= (f as u32) << 28; b.span.end |= LZ_BIT; b.statements.clear(); self.hits += 1; self.hit_at.push(b.span.start & 0x0FFF_FFFF);
        true
    }
    // вынести тело, если оно достаточно большое
    pub(super) fn cut(&mut self, b: &mut oxc::ast::ast::FunctionBody) -> Option<u8> {
        if b.span.end - b.span.start < self.thr { return None; }
        let mut c = Fl::default(); oxc::ast_visit::VisitMut::visit_function_body(&mut c, b);
        if c.sup { return None; }
        if !self.pre.is_empty() { self.rng.push((b.span.start, b.span.end)); }
        STUB_BYTES.fetch_add((b.span.end - b.span.start) as u64, std::sync::atomic::Ordering::Relaxed);
        b.span.start |= (c.f as u32) << 28; b.span.end |= LZ_BIT; b.statements.clear();
        Some(c.f)
    }
}
impl<'a> oxc::ast_visit::VisitMut<'a> for Stubber {
    fn visit_call_expression(&mut self, it: &mut oxc::ast::ast::CallExpression<'a>) {
        // сразу вызываемая функция выполнится тут же — откладывать нечего
        if fnlike(&it.callee) { self.skip_next = true; }
        oxc::ast_visit::walk_mut::walk_call_expression(self, it);
    }
    fn visit_function(&mut self, it: &mut oxc::ast::ast::Function<'a>, fl: oxc::syntax::scope::ScopeFlags) {
        if let Some(b) = it.body.as_mut() { if self.pre_mark(b) { return; } }
        let skip = std::mem::take(&mut self.skip_next);
        // у именованного выражения имя видно внутри (self_ref), внутри него ничего не откладываем
        let named = it.r#type == oxc::ast::ast::FunctionType::FunctionExpression && it.id.is_some();
        if let Some(b) = it.body.as_ref() { let n = (b.span.end - b.span.start) as u64; if n >= self.thr as u64 { let w = if skip { 0 } else if self.no_stub > 0 { 1 } else if named { 2 } else { 3 }; if w < 3 { self.why[w].0 += 1; self.why[w].1 += n; } } }
        if !skip && self.no_stub == 0 && !named {
            if let Some(b) = it.body.as_mut() { if self.cut(b).is_some() { return; } self.why[3].0 += 1; self.why[3].1 += (b.span.end - b.span.start) as u64; }
        }
        if named { self.no_stub += 1; }
        oxc::ast_visit::walk_mut::walk_function(self, it, fl);
        if named { self.no_stub -= 1; }
    }
    fn visit_arrow_function_expression(&mut self, it: &mut oxc::ast::ast::ArrowFunctionExpression<'a>) {
        if let oxc::ast::ast::ArrowFunctionBody::FunctionBody(b) = &mut it.body { if self.pre_mark(b) { return; } }
        let skip = std::mem::take(&mut self.skip_next);
        if !skip && self.no_stub == 0 {
            if let oxc::ast::ast::ArrowFunctionBody::FunctionBody(b) = &mut it.body { if self.cut(b).is_some() { return; } }
        }
        oxc::ast_visit::walk_mut::walk_arrow_function_expression(self, it);
    }
    fn visit_class(&mut self, it: &mut oxc::ast::ast::Class<'a>) {
        self.no_stub += 1; oxc::ast_visit::walk_mut::walk_class(self, it); self.no_stub -= 1;
    }
}
