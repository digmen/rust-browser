//! Диагностика памяти (счётчики за флагом RB_MEMSTAT, см. tools/mem_diag/REPORT.md).
//! Библиотека только зовёт `mark` в ключевых местах; если хук не задан (по умолчанию), `mark` ничего не делает.
use std::sync::OnceLock;

static HOOK: OnceLock<fn(&'static str)> = OnceLock::new();

/// Задаёт приёмник меток (бинарь браузера ставит его при RB_MEMSTAT). Повторный вызов игнорируется.
pub fn set_hook(f: fn(&'static str)) {
    let _ = HOOK.set(f);
}

/// Метка фазы: «после разбора», «после каскада» и т.п. Без хука — пустая операция.
#[inline]
pub fn mark(label: &'static str) {
    if let Some(f) = HOOK.get() {
        f(label);
    }
}
