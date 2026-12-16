//! Верхняя полоса окна: кнопки «назад», «вперёд», «обновить» и адресная строка.
//! Всё рисуется кодом: стрелки и круг из линий, без картинок и новых зависимостей.
use crate::addressbar::AddressBar;
use crate::fonts::Typefaces;
use layout::layout::Rect;
use layout::paint::{Canvas, Txt};

/// Высота полосы (css-пикселей). Страница начинается ниже.
pub const TOOLBAR_H: f32 = 40.0;
const BTN: f32 = 32.0;
const BTN_Y: f32 = 4.0;
const BTN_X: [f32; 3] = [8.0, 44.0, 80.0];
const FIELD_X: f32 = 120.0;
const FIELD_Y: f32 = 5.0;
const FIELD_H: f32 = 30.0;
const FIELD_MARGIN_R: f32 = 12.0;
/// отступ текста от края поля
const PAD: f32 = 14.0;
pub const FONT: f32 = 15.0;
const HINT_FONT: f32 = 13.0;

const BG: u32 = 0xf1f3f4;
const LINE: u32 = 0xdadce0;
const FIELD_BORDER: u32 = 0xdadce0;
const FIELD_BORDER_FOCUS: u32 = 0x1a73e8;
const WHITE: u32 = 0xffffff;
const HOVER_BG: u32 = 0xdfe1e5;
const SELECTION: u32 = 0xb3d4fc;
const TEXT: [u8; 4] = [32, 33, 36, 255];
const HINT: [u8; 4] = [95, 99, 104, 255];
const ICON: [u8; 4] = [80, 84, 90, 255];
const ICON_OFF: [u8; 4] = [189, 193, 198, 255];

/// Что находится под мышью в полосе.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Back,
    Forward,
    Reload,
    Field,
}

/// Что полоса показывает кроме адреса.
pub struct State {
    pub can_back: bool,
    pub can_forward: bool,
    /// страница ещё грузится
    pub loading: bool,
    /// кнопка или поле под мышью
    pub hover: Option<Hit>,
}

pub fn button_rect(h: Hit) -> Rect {
    let i = match h {
        Hit::Back => 0,
        Hit::Forward => 1,
        _ => 2,
    };
    Rect { x: BTN_X[i], y: BTN_Y, w: BTN, h: BTN }
}

/// Поле адреса при ширине окна `width`.
pub fn field_rect(width: f32) -> Rect {
    Rect { x: FIELD_X, y: FIELD_Y, w: (width - FIELD_X - FIELD_MARGIN_R).max(60.0), h: FIELD_H }
}

/// Начало текста в поле по горизонтали.
pub fn text_origin(width: f32) -> f32 {
    field_rect(width).x + PAD
}

fn inner_width(width: f32) -> f32 {
    field_rect(width).w - 2.0 * PAD
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h
}

/// Что под точкой (x, y) окна, если она в полосе.
pub fn hit(x: f32, y: f32, width: f32) -> Option<Hit> {
    if !(0.0..TOOLBAR_H).contains(&y) {
        return None;
    }
    for h in [Hit::Back, Hit::Forward, Hit::Reload] {
        if inside(button_rect(h), x, y) {
            return Some(h);
        }
    }
    inside(field_rect(width), x, y).then_some(Hit::Field)
}

/// Рисует полосу на холсте, высота которого равна высоте полосы.
/// Для длинного адреса подбирает сдвиг текста (`addr.scroll_x`), чтобы курсор был виден.
pub fn draw(cv: &mut Canvas, st: &State, addr: &mut AddressBar, url: &str, width: f32, faces: &mut Typefaces) {
    let all = Rect { x: 0.0, y: 0.0, w: 1e6, h: 1e6 };
    cv.buf.fill(BG);
    let row = cv.w.max(0) as usize;
    let n = cv.buf.len();
    if row > 0 && n >= row {
        cv.buf[n - row..].fill(LINE);
    }

    for (h, enabled) in [(Hit::Back, st.can_back), (Hit::Forward, st.can_forward), (Hit::Reload, true)] {
        let r = button_rect(h);
        if enabled && st.hover == Some(h) {
            cv.rrect(r, [BTN / 2.0; 4], HOVER_BG, 1.0, all);
        }
        let col = if enabled { ICON } else { ICON_OFF };
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        match h {
            Hit::Back => {
                cv.stroke(&[(cx + 7.0, cy), (cx - 7.0, cy)], 2.0, col, 1.0, all);
                cv.stroke(&[(cx - 1.0, cy - 6.0), (cx - 7.0, cy), (cx - 1.0, cy + 6.0)], 2.0, col, 1.0, all);
            }
            Hit::Forward => {
                cv.stroke(&[(cx - 7.0, cy), (cx + 7.0, cy)], 2.0, col, 1.0, all);
                cv.stroke(&[(cx + 1.0, cy - 6.0), (cx + 7.0, cy), (cx + 1.0, cy + 6.0)], 2.0, col, 1.0, all);
            }
            _ => {
                let (arc, head) = reload_icon(cx, cy);
                cv.stroke(&arc, 2.0, col, 1.0, all);
                cv.stroke(&head, 2.0, col, 1.0, all);
            }
        }
    }

    // поле адреса: рамка (синяя в фокусе) и белая заливка
    let f = field_rect(width);
    let border = if addr.focused { FIELD_BORDER_FOCUS } else { FIELD_BORDER };
    cv.rrect(f, [FIELD_H / 2.0; 4], border, 1.0, all);
    let inner = Rect { x: f.x + 1.0, y: f.y + 1.0, w: f.w - 2.0, h: f.h - 2.0 };
    cv.rrect(inner, [FIELD_H / 2.0 - 1.0; 4], WHITE, 1.0, all);

    let shown = if addr.focused { addr.text() } else { url.to_string() };
    let hint = (st.loading && !addr.focused).then_some("Загрузка…");
    let hint_w = hint.map_or(0.0, |h| faces.metrics.width(h, HINT_FONT, false) + 12.0);
    let inner_w = inner_width(width) - hint_w;
    let width_of = |faces: &Typefaces, chars: usize| {
        let s: String = shown.chars().take(chars).collect();
        faces.metrics.width(&s, FONT, false)
    };
    if addr.focused {
        let caret_x = width_of(&*faces, addr.cursor());
        let text_w = width_of(&*faces, usize::MAX);
        addr.fit(caret_x, text_w, inner_w - 2.0);
    }
    let scroll = if addr.focused { addr.scroll_x } else { 0.0 };
    let x0 = text_origin(width) - scroll;
    let clip = Rect { x: text_origin(width) - 2.0, y: f.y, w: inner_w + 4.0, h: f.h };

    if let Some((a, b)) = addr.selection().filter(|_| addr.focused) {
        let (xa, xb) = (width_of(&*faces, a), width_of(&*faces, b));
        let r = Rect { x: x0 + xa, y: f.y + 5.0, w: xb - xa, h: f.h - 10.0 };
        cv.rrect(r, [0.0; 4], SELECTION, 1.0, clip);
    }
    let text = Txt {
        ls: 0.0,
        r: Rect { x: x0, y: f.y, w: width_of(&*faces, usize::MAX) + 4.0, h: f.h },
        t: shown.clone(),
        fs: FONT,
        bold: false,
        italic: false,
        mono: false,
        fam: 0,
        c: TEXT,
        a: 1.0,
        clip,
        fixed: true,
    };
    cv.text(&text, 0.0, &faces.regular, &mut faces.glyphs);
    if addr.focused && addr.selection().is_none() {
        let cx = x0 + width_of(&*faces, addr.cursor());
        let r = Rect { x: cx, y: f.y + 6.0, w: 1.0, h: f.h - 12.0 };
        cv.rrect(r, [0.0; 4], rgb_of(TEXT), 1.0, clip);
    }
    if let Some(h) = hint {
        let t = Txt {
            ls: 0.0,
            r: Rect { x: f.x + f.w - PAD - hint_w + 12.0, y: f.y, w: hint_w, h: f.h },
            t: h.to_string(),
            fs: HINT_FONT,
            bold: false,
            italic: false,
            mono: false,
            fam: 0,
            c: HINT,
            a: 1.0,
            clip: all,
            fixed: true,
        };
        cv.text(&t, 0.0, &faces.regular, &mut faces.glyphs);
    }
}

fn rgb_of(c: [u8; 4]) -> u32 {
    layout::paint::rgb(c)
}

/// Значок «обновить»: дуга почти в целый круг и стрелка на её конце.
fn reload_icon(cx: f32, cy: f32) -> (Vec<(f32, f32)>, [(f32, f32); 3]) {
    let r = 7.0f32;
    let (start, end) = (-45.0f32.to_radians(), 225.0f32.to_radians());
    let steps = 24;
    let arc: Vec<(f32, f32)> = (0..=steps)
        .map(|i| {
            let a = start + (end - start) * i as f32 / steps as f32;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect();
    // на конце дуги идём в сторону роста угла: направление (-sin, cos)
    let tip = (cx + r * end.cos(), cy + r * end.sin());
    let dir = (-end.sin(), end.cos());
    let perp = (-dir.1, dir.0);
    let back = 4.5f32;
    let side = 3.5f32;
    let tip = (tip.0 + dir.0 * 1.5, tip.1 + dir.1 * 1.5);
    let head = [
        (tip.0 - dir.0 * back + perp.0 * side, tip.1 - dir.1 * back + perp.1 * side),
        tip,
        (tip.0 - dir.0 * back - perp.0 * side, tip.1 - dir.1 * back - perp.1 * side),
    ];
    (arc, head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_buttons_and_field() {
        let w = 1280.0;
        assert_eq!(hit(20.0, 20.0, w), Some(Hit::Back));
        assert_eq!(hit(60.0, 20.0, w), Some(Hit::Forward));
        assert_eq!(hit(100.0, 20.0, w), Some(Hit::Reload));
        assert_eq!(hit(400.0, 20.0, w), Some(Hit::Field));
        assert_eq!(hit(400.0, 1.0, w), None);
        assert_eq!(hit(400.0, 41.0, w), None);
        assert_eq!(hit(w - 2.0, 20.0, w), None);
    }

    #[test]
    fn field_never_collapses() {
        assert!(field_rect(50.0).w >= 60.0);
    }

    #[test]
    fn reload_icon_points_are_finite() {
        let (arc, head) = reload_icon(10.0, 10.0);
        assert!(arc.iter().chain(head.iter()).all(|p| p.0.is_finite() && p.1.is_finite()));
        assert_eq!(arc.len(), 25);
    }
}
