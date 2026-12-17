// Сводка об отложенном операторе прямо по дереву разбора oxc, без построения jtree::Value.
// Раньше оператор строился в дерево дважды: ради сводки (имена, this/arguments, порядок объявлений) и ради перевода.
// Правила здесь те же, что в compile_scope::summarize; JSVM_SUMM=check сверяет оба способа и падает при расхождении,
// JSVM_SUMM=tree — прежний способ через дерево.
use super::*;
use oxc::ast::ast::*;
use oxc::ast_visit::{walk, Visit};

#[derive(Default)]
struct Walk {
    fnl: FxHashSet<String>,
    blk: FxHashMap<String, u32>,
    hoist: Vec<(String, bool)>,
    // выше по дереву объявление, внутрь которого обход имён не заходит
    decls_off: u32,
    // выше по дереву let/const, внутрь которого обход порядка объявлений не заходит
    hoist_off: u32,
    // внутри стрелочной функции: имена принадлежат ей, нужны только флаги
    arrow: u32,
    // внутри стрелки или цикла: this оттуда учитывается и в обычных флагах
    nested: u32,
    common: u8,
    this_any: bool,
    this_nested: bool,
    super_any: bool,
    super_nested: bool,
}
impl Walk {
    fn ident(&mut self, n: &str) {
        if n == "arguments" { self.common |= 1 } else if n == "eval" { self.common |= 7 }
    }
    fn block_name(&mut self, n: &str) {
        *self.blk.entry(n.to_string()).or_insert(0) += 1;
    }
}
// те же имена и тот же порядок, что у astutil::pat_names
fn names<'b>(p: &'b BindingPattern<'_>, out: &mut Vec<&'b str>) {
    match p {
        BindingPattern::BindingIdentifier(i) => out.push(i.name.as_str()),
        BindingPattern::ObjectPattern(o) => {
            for x in &o.properties { names(&x.value, out); }
            if let Some(r) = &o.rest { names(&r.argument, out); }
        }
        BindingPattern::ArrayPattern(a) => {
            for x in &a.elements { if let Some(x) = x.as_binding_pattern() { names(x, out); } }
            if let Some(r) = &a.rest { names(&r.argument, out); }
        }
        BindingPattern::AssignmentPattern(a) => names(&a.left, out),
    }
}
impl<'a> Visit<'a> for Walk {
    fn visit_identifier_name(&mut self, it: &IdentifierName<'a>) { self.ident(it.name.as_str()) }
    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) { self.ident(it.name.as_str()) }
    fn visit_binding_identifier(&mut self, it: &BindingIdentifier<'a>) { self.ident(it.name.as_str()) }
    fn visit_label_identifier(&mut self, it: &LabelIdentifier<'a>) { self.ident(it.name.as_str()) }
    fn visit_this_expression(&mut self, _: &ThisExpression) {
        self.this_any = true;
        if self.nested > 0 { self.this_nested = true; }
    }
    fn visit_super(&mut self, _: &Super) {
        self.super_any = true;
        if self.nested > 0 { self.super_nested = true; }
    }
    fn visit_new_target(&mut self, _: &NewTarget) { self.common |= 2 }
    // обычная функция: сама объявляет только своё имя, внутрь не смотрим
    fn visit_function(&mut self, it: &Function<'a>, _: oxc::syntax::scope::ScopeFlags) {
        if self.arrow > 0 || it.r#type != FunctionType::FunctionDeclaration { return; }
        let Some(id) = &it.id else { return };
        if self.decls_off == 0 { self.fnl.insert(id.name.to_string()); }
        if self.hoist_off == 0 { self.hoist.push((id.name.to_string(), true)); }
    }
    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        // тело вынесено в заглушку: флаги записаны в границах тела (см. lazy::lz_mark)
        if let ArrowFunctionBody::FunctionBody(b) = &it.body {
            if b.span.end & LZ_BIT != 0 { self.common |= ((b.span.start >> 28) & 7) as u8; return; }
        }
        self.arrow += 1; self.nested += 1; self.decls_off += 1; self.hoist_off += 1;
        walk::walk_arrow_function_expression(self, it);
        self.arrow -= 1; self.nested -= 1; self.decls_off -= 1; self.hoist_off -= 1;
    }
    fn visit_variable_declaration(&mut self, it: &VariableDeclaration<'a>) {
        let var = it.kind == VariableDeclarationKind::Var;
        if self.decls_off == 0 {
            let mut ns = Vec::new();
            for d in &it.declarations { names(&d.id, &mut ns); }
            for n in ns { if var { self.fnl.insert(n.to_string()); } else { self.block_name(n); } }
        }
        self.decls_off += 1;
        if !var { self.hoist_off += 1; }
        walk::walk_variable_declaration(self, it);
        self.decls_off -= 1;
        if !var { self.hoist_off -= 1; }
    }
    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        if self.hoist_off == 0 {
            let mut ns = Vec::new(); names(&it.id, &mut ns);
            self.hoist.extend(ns.into_iter().map(|n| (n.to_string(), false)));
        }
        walk::walk_variable_declarator(self, it);
    }
    fn visit_class(&mut self, it: &Class<'a>) {
        let decl = it.r#type == ClassType::ClassDeclaration;
        if decl {
            if self.decls_off == 0 { if let Some(id) = &it.id { self.block_name(id.name.as_str()); } }
            self.decls_off += 1;
        }
        walk::walk_class(self, it);
        if decl { self.decls_off -= 1; }
    }
    fn visit_catch_clause(&mut self, it: &CatchClause<'a>) {
        if self.decls_off == 0 {
            if let Some(p) = &it.param {
                let mut ns = Vec::new(); names(&p.pattern, &mut ns);
                for n in ns { self.block_name(n); }
            }
        }
        walk::walk_catch_clause(self, it);
    }
    fn visit_for_statement(&mut self, it: &ForStatement<'a>) { self.nested += 1; walk::walk_for_statement(self, it); self.nested -= 1; }
    fn visit_for_in_statement(&mut self, it: &ForInStatement<'a>) { self.nested += 1; walk::walk_for_in_statement(self, it); self.nested -= 1; }
    fn visit_for_of_statement(&mut self, it: &ForOfStatement<'a>) { self.nested += 1; walk::walk_for_of_statement(self, it); self.nested -= 1; }
    fn visit_while_statement(&mut self, it: &WhileStatement<'a>) { self.nested += 1; walk::walk_while_statement(self, it); self.nested -= 1; }
    fn visit_do_while_statement(&mut self, it: &DoWhileStatement<'a>) { self.nested += 1; walk::walk_do_while_statement(self, it); self.nested -= 1; }
}
pub(super) fn summarize_ast(s: &Statement) -> jtree::Summ {
    let mut sm = jtree::Summ::default();
    // let/const/class прямо этим оператором: они учитываются как лексические, в остальные списки не идут
    let mut top_lex = false;
    match s {
        Statement::VariableDeclaration(d) if d.kind != VariableDeclarationKind::Var => {
            top_lex = true;
            let c = d.kind == VariableDeclarationKind::Const;
            let mut ns = Vec::new();
            for x in &d.declarations { names(&x.id, &mut ns); }
            sm.lex = ns.into_iter().map(|n| (n.to_string(), c)).collect();
        }
        Statement::ClassDeclaration(k) => {
            top_lex = true;
            if let Some(id) = &k.id { sm.lex.push((id.name.to_string(), false)); }
        }
        _ => {}
    }
    let mut w = Walk::default();
    w.visit_statement(s);
    if !top_lex { sm.fnl = w.fnl.into_iter().collect(); sm.blk = w.blk.into_iter().collect(); }
    sm.hoist = w.hoist;
    let tn = if w.this_nested { 4 } else { 0 };
    let ta = if w.this_any { 4 } else { 0 };
    sm.flags = w.common | tn | if w.super_any { 2 | if w.super_nested { 4 } else { 0 } } else { 0 };
    sm.flags_arrow = w.common | ta | if w.super_any { 6 } else { 0 };
    sm
}
// какой способ: 0 — по дереву разбора, 1 — через jtree::Value, 2 — оба со сверкой
pub(super) fn summ_mode() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| match std::env::var("JSVM_SUMM").as_deref() { Ok("tree") => 1, Ok("check") => 2, _ => 0 })
}
// расхождение двух способов; порядок в fnl и blk не важен (это множества)
pub(super) fn summ_diff(a: &jtree::Summ, b: &jtree::Summ) -> Option<String> {
    let sorted = |v: &[String]| { let mut v = v.to_vec(); v.sort(); v };
    let pairs = |v: &[(String, u32)]| { let mut v = v.to_vec(); v.sort(); v };
    if a.lex != b.lex { return Some(format!("lex {:?} ≠ {:?}", a.lex, b.lex)); }
    if sorted(&a.fnl) != sorted(&b.fnl) { return Some(format!("fnl {:?} ≠ {:?}", a.fnl, b.fnl)); }
    if pairs(&a.blk) != pairs(&b.blk) { return Some(format!("blk {:?} ≠ {:?}", a.blk, b.blk)); }
    if a.flags != b.flags || a.flags_arrow != b.flags_arrow { return Some(format!("flags {}/{} ≠ {}/{}", a.flags, a.flags_arrow, b.flags, b.flags_arrow)); }
    if a.hoist != b.hoist { return Some(format!("hoist {:?} ≠ {:?}", a.hoist, b.hoist)); }
    None
}
