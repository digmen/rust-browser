//! Сообщение поверх страницы: «Загрузка…» или ошибка, с переносом по словам.
use layout::layout::Rect;
use layout::paint::{Canvas, Glyphs, Txt};

use ab_glyph::FontVec;

/// Ширина одного знака при переносе (примерно, px).
const CHAR_W: f32 = 9.0;
/// Высота строки сообщения (px).
const LINE_H: f32 = 24.0;
const MARGIN: f32 = 24.0;
const ERROR_COLOR: [u8; 4] = [170, 40, 40, 255];
const NOTE_COLOR: [u8; 4] = [96, 96, 96, 255];

/// Рисует сообщение в левом верхнем углу. Ошибка — красным, первая строка жирным.
pub fn draw_status(cv: &mut Canvas, font: &FontVec, glyphs: &mut Glyphs, text: &str, is_error: bool, width: f32) {
    let per_line = (((width - 2.0 * MARGIN) / CHAR_W) as usize).max(20);
    for (n, line) in wrap(text, per_line).into_iter().enumerate() {
        let t = Txt {
            ls: 0.0,
            r: Rect { x: MARGIN, y: 20.0 + n as f32 * LINE_H, w: width, h: LINE_H },
            t: line,
            fs: 16.0,
            bold: is_error && n == 0,
            italic: false,
            mono: false,
            fam: 0,
            c: if is_error { ERROR_COLOR } else { NOTE_COLOR },
            a: 1.0,
            clip: Rect { x: 0.0, y: 0.0, w: 1e6, h: 1e6 },
            fixed: true,
        };
        cv.text(&t, 0.0, font, glyphs);
    }
}

/// Разбивает текст на строки не длиннее `width` знаков по границам слов.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + word.chars().count() <= width => {
                l.push(' ');
                l.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::wrap;

    #[test]
    fn wraps_on_words() {
        assert_eq!(wrap("aaa bbb ccc", 7), vec!["aaa bbb", "ccc"]);
        assert_eq!(wrap("", 7), Vec::<String>::new());
        assert_eq!(wrap("длинноеслово x", 3), vec!["длинноеслово", "x"]);
    }
}
