//! Подстановка var(--имя, запасное) и карта custom properties по предкам.
//!
//! Карта переменных элемента — это слой со СВОИМИ объявлениями поверх слоя предка (`VarScope`, общий через Rc).
//! Элемент без собственных `--*` объявлений просто берёт слой предка, без копирования. Так память растёт
//! на число объявлений, а не на «карта × узлы» (раньше каждый узел с `--*` копировал всю карту).

use std::collections::HashMap;
use std::rc::Rc;

/// Слой переменных одного элемента. `own`: собственные объявления; `None` — переменная снята подстановкой
/// (скрывает одноимённую переменную предка, как раньше удаление из карты).
#[derive(Default)]
pub struct VarScope {
    parent: Option<Rc<VarScope>>,
    own: HashMap<String, Option<String>>,
}

impl std::fmt::Debug for VarScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("VarScope")
    }
}

impl VarScope {
    /// Те же ли слои переменных (свой и все предковские).
    pub fn same(&self, o: &VarScope) -> bool {
        std::ptr::eq(self, o)
            || self.own == o.own
                && match (&self.parent, &o.parent) {
                    (Some(a), Some(b)) => a.same(b),
                    (None, None) => true,
                    _ => false,
                }
    }

    /// Новый слой поверх предка.
    pub fn child(parent: Rc<VarScope>, own: HashMap<String, Option<String>>) -> VarScope {
        VarScope { parent: Some(parent), own }
    }

    /// Значение переменной по цепочке слоёв; ближайший слой побеждает.
    fn lookup(&self, name: &str) -> Option<&str> {
        let mut cur = self;
        loop {
            if let Some(v) = cur.own.get(name) {
                return v.as_deref();
            }
            cur = cur.parent.as_deref()?;
        }
    }
}

/// Источник значений для `subst`: собственные сырые объявления элемента поверх карты предка.
pub struct Layer<'a> {
    pub raw: &'a HashMap<String, String>,
    pub base: &'a VarScope,
}

/// Общий вид для `subst`: найти значение переменной по имени.
pub trait Vars {
    fn var(&self, name: &str) -> Option<&str>;
}

impl Vars for VarScope {
    fn var(&self, name: &str) -> Option<&str> {
        self.lookup(name)
    }
}

impl Vars for Layer<'_> {
    fn var(&self, name: &str) -> Option<&str> {
        match self.raw.get(name) {
            Some(v) => Some(v.as_str()),
            None => self.base.lookup(name),
        }
    }
}

/// Собственный слой элемента: `var()` в его объявлениях раскрываются по сырым объявлениям элемента и карте предка.
/// `None` у записи — переменная не раскрылась и снимается (скрывает предка).
pub fn own_layer(raw: &HashMap<String, String>, base: &VarScope) -> HashMap<String, Option<String>> {
    let layer = Layer { raw, base };
    raw.iter()
        .map(|(k, v)| {
            let val = if v.contains("var(") { subst(v, &layer, 0) } else { Some(v.clone()) };
            (k.clone(), val)
        })
        .collect()
}

pub fn subst<V: Vars + ?Sized>(v: &str, vars: &V, depth: u32) -> Option<String> {
    if !v.contains("var(") {
        return Some(v.to_string());
    }
    if depth > 24 {
        return None;
    }
    let mut out = String::new();
    let mut rest = v;
    while let Some(p) = rest.find("var(") {
        out.push_str(&rest[..p]);
        let b = rest.as_bytes();
        let (mut i, mut d) = (p + 4, 1);
        while i < b.len() {
            if b[i] == b'(' {
                d += 1
            } else if b[i] == b')' {
                d -= 1;
                if d == 0 {
                    break;
                }
            }
            i += 1;
        }
        let inner = &rest[p + 4..i.min(rest.len())];
        let (name, fb) = match crate::css::split_top(inner, b',').as_slice() {
            [n] => (n.trim(), None),
            [n, ..] => (n.trim(), Some(inner[inner.find(',').unwrap() + 1..].trim())),
            _ => ("", None),
        };
        let got = vars.var(name).filter(|x| !x.trim().is_empty() || x.is_empty()).map(String::from);
        match got.or_else(|| fb.map(String::from)) {
            Some(x) => out.push_str(&subst(&x, vars, depth + 1)?),
            None => return None,
        }
        rest = &rest[(i + 1).min(rest.len())..];
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Vars for HashMap<String, String> {
        fn var(&self, name: &str) -> Option<&str> {
            self.get(name).map(String::as_str)
        }
    }

    /// Прежний способ: полная карта на элемент и раскрытие по её снимку.
    fn old_layer(raw: &HashMap<String, String>, base: &HashMap<String, String>) -> HashMap<String, String> {
        let mut m = base.clone();
        for (k, v) in raw {
            m.insert(k.clone(), v.clone());
        }
        let snap = m.clone();
        for (k, v) in raw {
            if v.contains("var(") {
                match subst(v, &snap, 0) {
                    Some(x) => {
                        m.insert(k.clone(), x);
                    }
                    None => {
                        m.remove(k);
                    }
                }
            }
        }
        m
    }

    fn raw(items: &[(&str, &str)]) -> HashMap<String, String> {
        items.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    /// Все имена, которые видны в цепочке слоёв, с их значениями.
    fn flat(s: &VarScope, names: &[&str]) -> Vec<Option<String>> {
        names.iter().map(|n| s.lookup(n).map(String::from)).collect()
    }

    #[test]
    fn слои_совпадают_с_прежней_картой() {
        let names = ["--a", "--b", "--c", "--d", "--e", "--f", "--zz", "--none"];
        let levels = [
            raw(&[("--a", "1px"), ("--b", "var(--a)"), ("--c", "var(--missing, 5px)"), ("--d", "var(--d)")]),
            raw(&[("--a", "2px"), ("--e", "var(--b) var(--zz)"), ("--c", "var(--a) x")]),
            raw(&[("--b", "  "), ("--f", "var(--b, red)"), ("--zz", "var(--none, var(--a))")]),
            raw(&[("--a", "var(--f)"), ("--none", "var(--e)")]),
        ];
        // две ветки от одного предка: слои не должны влиять друг на друга
        let mut old_map: HashMap<String, String> = HashMap::new();
        let mut scope = Rc::new(VarScope::default());
        for lv in &levels {
            old_map = old_layer(lv, &old_map);
            let own = own_layer(lv, &scope);
            scope = Rc::new(VarScope::child(scope, own));
            let want: Vec<Option<String>> = names.iter().map(|n| old_map.get(*n).cloned()).collect();
            assert_eq!(flat(&scope, &names), want);
        }
        let sib = raw(&[("--a", "9px")]);
        let own_sib = own_layer(&sib, &scope.clone());
        let sib_scope = VarScope::child(scope.clone(), own_sib);
        assert_eq!(sib_scope.lookup("--a"), Some("9px"));
        assert_eq!(scope.lookup("--a"), old_map.get("--a").map(String::as_str));
    }
}
