//! Покрытие точки фигурой (0..1) и смешивание цветов: общие мелочи для всех видов заливки.

use crate::layout::Rect;

pub(super) fn blend(dst: u32, src: u32, a: f32) -> u32 {
    let mix = |sh: u32| {
        let d = ((dst >> sh) & 255) as f32;
        let s = ((src >> sh) & 255) as f32;
        ((d + (s - d) * a).round() as u32) << sh
    };
    mix(16) | mix(8) | mix(0)
}

/// Положить цвет `c` с непрозрачностью `a` на точку `p`.
pub(super) fn put(p: &mut u32, c: u32, a: f32) {
    *p = if a >= 1.0 { c } else { blend(*p, c, a) };
}

/// Покрытие точки скруглением углов (0..1): в углу — расстояние до центра дуги, вне углов — 1.
/// Радиусы: левый-верхний, правый-верхний, правый-нижний, левый-нижний.
pub(super) fn corner_cov(fx: f32, fy: f32, x0: f32, y0: f32, x1: f32, y1: f32, rad: &[f32; 4]) -> f32 {
    let (mx, my) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let top = fy < my;
    let left = fx < mx;
    let rd = match (top, left) {
        (true, true) => rad[0],
        (true, false) => rad[1],
        (false, false) => rad[2],
        (false, true) => rad[3],
    };
    if rd <= 0.0 {
        return 1.0;
    }
    // центр дуги по каждой оси есть, только если точка ближе радиуса к краю
    let cx = if left { (fx < x0 + rd).then_some(x0 + rd) } else { (fx > x1 - rd).then_some(x1 - rd) };
    let cy = if top { (fy < y0 + rd).then_some(y0 + rd) } else { (fy > y1 - rd).then_some(y1 - rd) };
    match (cx, cy) {
        (Some(a), Some(b)) => {
            let d = ((fx - a).powi(2) + (fy - b).powi(2)).sqrt();
            (rd - d + 0.5).clamp(0.0, 1.0)
        }
        _ => 1.0,
    }
}

/// Покрытие точки скруглённым прямоугольником: края и углы со сглаживанием.
pub(super) fn rcov(fx: f32, fy: f32, x0: f32, y0: f32, x1: f32, y1: f32, rad: &[f32; 4]) -> f32 {
    let edge = (fx - x0 + 0.5).min(x1 - fx + 0.5).clamp(0.0, 1.0) * (fy - y0 + 0.5).min(y1 - fy + 0.5).clamp(0.0, 1.0);
    edge.min(corner_cov(fx, fy, x0, y0, x1, y1, rad))
}

/// Функция ошибок (приближение Абрамовица-Стегана, погрешность ~1e-7 хватает с запасом).
pub(super) fn erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.327_591_1 * x.abs());
    let poly = t * (0.254_829_6 + t * (-0.284_496_7 + t * (1.421_413_7 + t * (-1.453_152_1 + t * 1.061_405_4))));
    let y = 1.0 - poly * (-x * x).exp();
    if x >= 0.0 {
        y
    } else {
        -y
    }
}

/// Скруглённый прямоугольник в пикселях холста; радиусы уже ужаты так, чтобы дуги не заходили друг на друга.
#[derive(Clone, Copy)]
pub(super) struct Shape {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub rad: [f32; 4],
}

impl Shape {
    /// Фигура из прямоугольника в css-пикселях при масштабе `sc`.
    pub fn new(r: Rect, rad: [f32; 4], sc: f32) -> Shape {
        let (x0, y0, x1, y1) = (r.x * sc, r.y * sc, (r.x + r.w) * sc, (r.y + r.h) * sc);
        let half = ((x1 - x0) / 2.0).min((y1 - y0) / 2.0).max(0.0);
        Shape { x0, y0, x1, y1, rad: rad.map(|v| (v * sc).min(half).max(0.0)) }
    }
    /// Покрытие точки (с учётом сглаженных краёв).
    pub fn cov(&self, fx: f32, fy: f32) -> f32 {
        rcov(fx, fy, self.x0, self.y0, self.x1, self.y1, &self.rad)
    }
}
