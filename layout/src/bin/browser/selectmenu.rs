//! Выпадающий список `<select>`: меню поверх страницы. Выбор мышью или стрелками и Enter,
//! Escape закрывает. Значение уходит в страницу командой `__rbSelect` (см. dom.js).
use crate::source::Command;
use ab_glyph::FontVec;
use layout::html::{select_items, Node};
use layout::layout::Rect;
use layout::paint::{Canvas, Glyphs, Txt};

/// Высота пункта (px).
pub const ITEM_H: f32 = 26.0;
/// Отступ внутри рамки меню сверху и снизу (px).
const PAD: f32 = 4.0;
const FONT: f32 = 15.0;
const MIN_W: f32 = 160.0;
const BORDER_C: u32 = 0xbdc1c6;
const BG_C: u32 = 0xffffff;
const SELECTED_C: u32 = 0xe8f0fe;
const HOVER_C: u32 = 0x1a73e8;
const TEXT_C: [u8; 4] = [32, 33, 36, 255];
const HOVER_TEXT_C: [u8; 4] = [255, 255, 255, 255];

pub struct Item {
    pub label: String,
    pub selected: bool,
}

/// Открытое меню: пункты списка и подсвеченный пункт; `rect` — в координатах окна.
pub struct Menu {
    /// номер элемента списка в движке
    pub jid: u32,
    /// `<select multiple>`: щелчок переключает пункт и меню остаётся открытым
    pub multiple: bool,
    pub items: Vec<Item>,
    pub hl: usize,
    pub rect: Rect,
}

/// Сам `<select>` или ближайший предок (до четырёх уровней), если узел внутри списка.
pub fn select_of(dom: &[Node], node: usize) -> Option<usize> {
    let mut i = node;
    for _ in 0..4 {
        if dom[i].tag == "select" {
            return Some(i);
        }
        if dom[i].parent == i {
            return None;
        }
        i = dom[i].parent;
    }
    None
}

impl Menu {
    /// Меню для списка `sel` (узел дерева), на месте `rect` (окно). `None`, если пунктов нет.
    pub fn open(dom: &[Node], sel: usize, jid: u32, rect: Rect) -> Option<Menu> {
        let raw = select_items(dom, sel);
        if raw.is_empty() {
            return None;
        }
        let hl = raw.iter().position(|x| x.1).unwrap_or(0);
        let items = raw.into_iter().map(|(label, selected)| Item { label, selected }).collect();
        let multiple = dom[sel].attr("multiple").is_some();
        let mut m = Menu { jid, multiple, items, hl, rect: Rect { h: 0.0, ..rect } };
        m.rect.h = m.height();
        Some(m)
    }

    pub fn height(&self) -> f32 {
        self.items.len() as f32 * ITEM_H + 2.0 * PAD
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        let r = self.rect;
        x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
    }

    /// Номер пункта под точкой (окна), если точка над пунктом.
    pub fn item_at(&self, x: f32, y: f32) -> Option<usize> {
        if !self.contains(x, y) {
            return None;
        }
        let k = ((y - self.rect.y - PAD) / ITEM_H).floor();
        (k >= 0.0 && (k as usize) < self.items.len()).then_some(k as usize)
    }

    /// Стрелка вверх (-1) или вниз (+1): подсветка сдвигается и не выходит за список.
    pub fn step(&mut self, delta: i32) {
        let last = self.items.len().saturating_sub(1) as i32;
        self.hl = (self.hl as i32 + delta).clamp(0, last) as usize;
    }

    /// Команда странице: выбрать пункт `idx`.
    pub fn pick_cmd(&self, idx: usize) -> Command {
        Command::Eval(format!("__rbSelect({},{},{})", self.jid, idx, self.multiple))
    }

    /// Рисует рамку, пункты и подсветку (координаты окна).
    pub fn draw(&self, cv: &mut Canvas, font: &FontVec, glyphs: &mut Glyphs) {
        let r = self.rect;
        let clip = Rect { x: 0.0, y: 0.0, w: 1e6, h: 1e6 };
        cv.rrect(r, [4.0; 4], BORDER_C, 1.0, clip);
        cv.rrect(Rect { x: r.x + 1.0, y: r.y + 1.0, w: r.w - 2.0, h: r.h - 2.0 }, [3.0; 4], BG_C, 1.0, clip);
        for (i, it) in self.items.iter().enumerate() {
            let y = r.y + PAD + i as f32 * ITEM_H;
            let hot = i == self.hl;
            if hot {
                cv.rrect(Rect { x: r.x + 4.0, y, w: r.w - 8.0, h: ITEM_H }, [3.0; 4], HOVER_C, 1.0, clip);
            } else if it.selected {
                cv.rrect(Rect { x: r.x + 4.0, y, w: r.w - 8.0, h: ITEM_H }, [3.0; 4], SELECTED_C, 1.0, clip);
            }
            let t = Txt {
                ls: 0.0,
                r: Rect { x: r.x + 12.0, y: y + (ITEM_H - FONT) / 2.0 - 2.0, w: r.w - 24.0, h: ITEM_H },
                t: it.label.clone(),
                fs: FONT,
                bold: it.selected,
                italic: false,
                mono: false,
                fam: 0,
                c: if hot { HOVER_TEXT_C } else { TEXT_C },
                a: 1.0,
                clip,
                fixed: true,
            };
            cv.text(&t, 0.0, font, glyphs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(n: usize) -> Menu {
        let items = (0..n).map(|i| Item { label: format!("п{i}"), selected: i == 1 }).collect();
        let rect = Rect { x: 10.0, y: 100.0, w: 200.0, h: 0.0 };
        let mut m = Menu { jid: 7, multiple: false, items, hl: 1, rect };
        m.rect.h = m.height();
        m
    }

    #[test]
    fn items_are_hit_by_row_and_step_stays_inside() {
        let mut m = menu(3);
        assert_eq!(m.item_at(20.0, 100.0 + PAD + 1.0), Some(0));
        assert_eq!(m.item_at(20.0, 100.0 + PAD + ITEM_H + 1.0), Some(1));
        assert_eq!(m.item_at(20.0, 99.0), None);
        assert_eq!(m.item_at(9.0, 110.0), None);
        m.step(5);
        assert_eq!(m.hl, 2);
        m.step(-9);
        assert_eq!(m.hl, 0);
    }

    #[test]
    fn pick_sends_select_call_with_jid_index_and_mode() {
        let mut m = menu(2);
        m.multiple = true;
        match m.pick_cmd(1) {
            Command::Eval(js) => assert_eq!(js, "__rbSelect(7,1,true)"),
            _ => panic!("ждали Eval"),
        }
    }
}
