// jsvm: JS переводится в короткие команды исполнения (ячейки вместо имён, переходы по меткам),
// команды сжимаются Re-Pair и выполняются прямо из сжатого потока: курсор = место + стек недочитанных правил.
// Правила не пересекают начало функции и метки перехода, поэтому переход = поставить курсор в начало метки.
//
// Все модули ниже — дочерние: общие типы и функции видны им через `use super::*`,
// поэтому здесь только список модулей и общие импорты.
#![allow(unused_imports)]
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

mod alloc; mod prog;
mod parse; mod lazy;
mod ins; mod astutil; mod loopfn;
mod compile; mod compile_class; mod compile_stmt; mod compile_expr;
mod install;
mod value; mod convert; mod arith; mod vm; mod object; mod iter; mod array; mod json;
mod nat; mod native; mod setup; mod strings; mod collections; mod exec; mod regex;
mod async_loop; mod typed; mod date; mod generators;
mod html; mod host; mod session; mod serve; mod modes;

use alloc::*;
use prog::*;
use parse::*;
use lazy::*;
use ins::*;
use astutil::*;
use loopfn::*;
use compile::*;
use compile_class::*;
use compile_stmt::*;
use compile_expr::*;
use install::*;
use value::*;
use convert::*;
use arith::*;
use vm::*;
use object::*;
use iter::*;
use array::*;
use json::*;
use nat::*;
use native::*;
use setup::*;
use strings::*;
use collections::*;
use exec::*;
use regex::*;
use async_loop::*;
use typed::*;
use date::*;
use generators::*;
use html::*;
use host::*;
use session::*;
use serve::*;
use modes::*;

pub fn start() { main() }
