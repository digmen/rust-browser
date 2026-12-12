//! Фильтр Блума по предкам: быстро отсекает правила вида `.a .b span`, у которых среди предков элемента
//! заведомо нет `.a` или `.b`. Ложные срабатывания возможны (тогда правило проверяется полностью), ложных отказов нет.

use super::{Complex, S};

const WORDS: usize = 16;

/// Множество «ключей» (тег, id, класс) всех предков элемента.
#[derive(Clone, Copy, Default)]
pub struct Bloom([u64; WORDS]);

/// Ключ простого селектора: хэш (FNV-1a) вида и имени.
fn key(kind: u8, name: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64 ^ kind as u64;
    for b in name.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// Два бита на ключ: из разных частей хэша.
fn bits(k: u64) -> [(usize, u64); 2] {
    let at = |v: u64| ((v as usize >> 6) % WORDS, 1u64 << (v & 63));
    [at(k), at(k >> 20)]
}

impl Bloom {
    pub fn add(&mut self, k: u64) {
        for (w, m) in bits(k) {
            self.0[w] |= m;
        }
    }
    /// Добавить свои ключи элемента: тег, id и классы.
    pub fn add_node(&mut self, nd: &crate::html::Node) {
        self.add(key(b'T', &nd.tag));
        if !nd.id.is_empty() {
            self.add(key(b'I', &nd.id));
        }
        for c in &nd.classes {
            self.add(key(b'C', c));
        }
    }
    pub fn has_all(&self, keys: &[u64]) -> bool {
        keys.iter().all(|&k| bits(k).iter().all(|&(w, m)| self.0[w] & m != 0))
    }
}

/// Ключи, которые обязаны встретиться среди предков элемента: теги, id и классы всех составных частей селектора,
/// связанных с ним через «потомок» или «ребёнок» (части перед `+` и `~` — соседи, не предки, но их собственные
/// предки — всё равно предки элемента).
pub fn ancestor_keys(sel: &Complex) -> Box<[u64]> {
    let mut out = vec![];
    for i in 1..sel.parts.len() {
        if !matches!(sel.combs[i - 1], b' ' | b'>') {
            continue;
        }
        for s in &sel.parts[i - 1] {
            match s {
                S::Tag(t) => out.push(key(b'T', t)),
                S::Id(v) => out.push(key(b'I', v)),
                S::Class(v) => out.push(key(b'C', v)),
                _ => {}
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out.into_boxed_slice()
}
