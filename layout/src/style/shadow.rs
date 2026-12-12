//! `box-shadow`: список теней, внешних и внутренних (`inset`).

use super::values::{parse_color, parse_len, Ctx};
use super::Val;

/// Одна тень: смещение, размытие (`blur` — как в css, сигма гаусса вдвое меньше), растяжение и цвет.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: [u8; 4],
    /// внутренняя тень (`inset`): рисуется внутри рамки поверх фона
    pub inset: bool,
}

/// Разбирает значение `box-shadow`. `cur` — текущий цвет текста (для тени без цвета и `currentcolor`).
pub fn parse(v: &str, c: &Ctx, cur: [u8; 4]) -> Vec<Shadow> {
    let v = v.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("none") {
        return vec![];
    }
    let mut out = vec![];
    for part in crate::css::split_top(v, b',') {
        let mut nums: Vec<f32> = vec![];
        let mut color = None;
        let mut inset = false;
        for tok in crate::css::split_top(part.trim(), b' ').into_iter().map(str::trim).filter(|t| !t.is_empty()) {
            if tok.eq_ignore_ascii_case("inset") {
                inset = true;
            } else if let Some(Val::Px(x)) = parse_len(tok, c) {
                nums.push(x);
            } else if let Some(col) = parse_color(tok, cur) {
                color = Some(col);
            }
        }
        if nums.len() < 2 {
            continue;
        }
        let color = color.unwrap_or(cur);
        if color[3] == 0 {
            continue;
        }
        out.push(Shadow {
            x: nums[0],
            y: nums[1],
            blur: nums.get(2).copied().unwrap_or(0.0).max(0.0),
            spread: nums.get(3).copied().unwrap_or(0.0),
            color,
            inset,
        });
    }
    out
}
