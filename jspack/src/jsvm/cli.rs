// Разбор аргументов командной строки: флаги и пары «--имя значение».
// Позиционный аргумент (файл программы) — первый после имени бинаря.
pub(super) struct Args(Vec<String>);

impl Args {
    pub(super) fn from_env() -> Args { Args(std::env::args().collect()) }
    pub(super) fn flag(&self, f: &str) -> bool { self.0.iter().any(|a| a == f) }
    pub(super) fn opt(&self, f: &str) -> Option<String> { self.0.iter().position(|a| a == f).map(|i| self.0[i + 1].clone()) }
    pub(super) fn positional(&self) -> &str { &self.0[1] }
}
