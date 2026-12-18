// jsvm: JS переводится в короткие команды исполнения (ячейки вместо имён, переходы по меткам),
// команды сжимаются Re-Pair и выполняются прямо из сжатого потока: курсор = место + стек недочитанных правил.
// Правила не пересекают начало функции и метки перехода, поэтому переход = поставить курсор в начало метки.
//
// Все модули ниже — дочерние: общие типы и функции видны им через `use super::*`,
// поэтому здесь только список модулей и общие импорты.
use oxc::allocator::Allocator;
use oxc::parser::Parser;
use oxc::span::SourceType;
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{RefCell, UnsafeCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

#[path = "../jsre.rs"] mod jsre;
// компактное дерево разбора (замена serde_json::Value, см. jtree.rs); макрос json! — оттуда же
#[macro_use] #[path = "../jtree.rs"] mod jtree;
use jtree::Value;

mod thinstr; mod alloc; mod prog; mod census; mod gc;
mod parse; mod treeser; mod summ_ast;
mod prescan; mod lazy;
mod ins; mod astutil; mod loopfn;
mod compile; mod compile_scope; mod compile_class; mod compile_stmt; mod compile_expr;
mod install; mod codecache;
mod value; mod convert; mod arith; mod bigint; mod vm; mod object; mod iter; mod iterator_helpers; mod array; mod json;
mod nat; mod native; mod setup; mod strings; mod collections; mod exec; mod regex; mod regexp_proto;
mod direct_eval;
mod dispose;
mod proxy; mod cycles; mod async_loop; mod typed; mod date; mod generators;
mod html; mod host; mod session; mod serve; mod cli; mod modes; mod modules;

use thinstr::*;
use alloc::*;
use prog::*;
use parse::*;
use lazy::*;
use summ_ast::*;
use ins::*;
use astutil::*;
use loopfn::*;
use compile::*;
use compile_scope::*;
use install::*;
use codecache::*;
use value::*;
use convert::*;
use arith::*;
use bigint::*;
use proxy::*;
use vm::*;
use iter::*;
use nat::*;
use setup::*;
use strings::*;
use collections::*;
use regex::*;
use async_loop::*;
use typed::*;
use date::*;
use generators::*;
use html::*;
use host::*;
use session::*;
use serve::*;
use cli::*;
use modes::*;
use modules::*;

pub fn start() { no_huge_pages(); main() }
