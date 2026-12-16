//! Линейный и радиальный градиент в скруглённой коробке.

use super::cover::{put, Shape};
use super::raster::Canvas;
use crate::layout::Rect;
use crate::style::{Gradient, RSize, Radial};

/// Цвет градиента на расстоянии `t` от начала линии. Смешивание идёт с учётом прозрачности (premultiplied),
/// как в браузерах: переход в `transparent` не даёт серой каймы. Возвращает цвет 0xRRGGBB и непрозрачность 0..1.
fn color_at(stops: &[(f32, [u8; 4])], t: f32) -> (u32, f32) {
    let (a, b) = match stops.iter().position(|s| s.0 > t) {
        None => (stops[stops.len() - 1], stops[stops.len() - 1]),
        Some(0) => (stops[0], stops[0]),
        Some(i) => (stops[i - 1], stops[i]),
    };
    let k = if b.0 > a.0 { ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) } else { 1.0 };
    let (aa, ab) = (a.1[3] as f32 / 255.0, b.1[3] as f32 / 255.0);
    let alpha = aa + (ab - aa) * k;
    if alpha <= 0.0 {
        return (0, 0.0);
    }
    let ch = |i: usize| {
        let p = a.1[i] as f32 * aa + (b.1[i] as f32 * ab - a.1[i] as f32 * aa) * k;
        ((p / alpha).round().clamp(0.0, 255.0)) as u32
    };
    (ch(0) << 16 | ch(1) << 8 | ch(2), alpha)
}

impl Canvas<'_> {
    /// Градиент `g` внутри скруглённой коробки `r`.
    pub fn gradient(&mut self, r: Rect, rad: [f32; 4], g: &Gradient, alpha: f32, clip: Rect) {
        if let Some(rd) = &g.radial {
            return self.radial(r, rad, g, rd, alpha, clip);
        }
        let sc = self.sc;
        let shape = Shape::new(r, rad, sc);
        let (dx, dy) = g.direction(r.w, r.h);
        // длина линии градиента — проекция коробки на направление
        let len = (r.w * dx).abs() + (r.h * dy).abs();
        if len <= 0.0 {
            return;
        }
        let stops: Vec<(f32, [u8; 4])> = g.resolve(len).into_iter().map(|(p, c)| (p * sc, c)).collect();
        let (cx, cy) = ((shape.x0 + shape.x1) / 2.0, (shape.y0 + shape.y1) / 2.0);
        let half = len * sc / 2.0;
        let (ix0, ix1, iy0, iy1) = self.span(shape.x0, shape.y0, shape.x1, shape.y1, clip);
        for y in iy0..iy1 {
            let fy = y as f32 + 0.5;
            for x in ix0..ix1 {
                let fx = x as f32 + 0.5;
                let cov = shape.cov(fx, fy);
                if cov <= 0.0 {
                    continue;
                }
                let t = (fx - cx) * dx + (fy - cy) * dy + half;
                let (c, ca) = color_at(&stops, t);
                let a = cov * ca * alpha;
                if a > 0.0 {
                    put(&mut self.buf[(y * self.w + x) as usize], c, a);
                }
            }
        }
    }

    /// Радиальный градиент: центр и радиусы считаем по css-коробке (как в Chrome), цвет — по доле радиуса.
    fn radial(&mut self, r: Rect, rad: [f32; 4], g: &Gradient, rd: &Radial, alpha: f32, clip: Rect) {
        let sc = self.sc;
        let shape = Shape::new(r, rad, sc);
        let cx = r.x + rd.at[0].0 * r.w + rd.at[0].1;
        let cy = r.y + rd.at[1].0 * r.h + rd.at[1].1;
        // расстояния от центра до ближней и дальней стороны по каждой оси
        let (l, rt) = (cx - r.x, r.x + r.w - cx);
        let (t, b) = (cy - r.y, r.y + r.h - cy);
        let (nx, fx) = (l.min(rt), l.max(rt));
        let (ny, fy) = (t.min(b), t.max(b));
        let (rx, ry) = match (rd.circle, rd.size) {
            (_, RSize::Len(a, bb)) => (a, bb),
            // круг: один радиус; эллипс: по осям, у углов — с тем же соотношением сторон и через угол
            (true, RSize::ClosestSide) => (nx.min(ny), nx.min(ny)),
            (true, RSize::FarthestSide) => (fx.max(fy), fx.max(fy)),
            (true, RSize::ClosestCorner) => ((nx * nx + ny * ny).sqrt(), (nx * nx + ny * ny).sqrt()),
            (true, RSize::FarthestCorner) => ((fx * fx + fy * fy).sqrt(), (fx * fx + fy * fy).sqrt()),
            (false, RSize::ClosestSide) => (nx, ny),
            (false, RSize::FarthestSide) => (fx, fy),
            (false, RSize::ClosestCorner) => (nx * 2f32.sqrt(), ny * 2f32.sqrt()),
            (false, RSize::FarthestCorner) => (fx * 2f32.sqrt(), fy * 2f32.sqrt()),
        };
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let (ccx, ccy) = (cx * sc, cy * sc);
        let (rxp, ryp) = (rx * sc, ry * sc);
        let stops: Vec<(f32, [u8; 4])> = g.resolve(rx).into_iter().map(|(p, c)| (p * sc, c)).collect();
        let (ix0, ix1, iy0, iy1) = self.span(shape.x0, shape.y0, shape.x1, shape.y1, clip);
        for y in iy0..iy1 {
            let fyy = y as f32 + 0.5;
            for x in ix0..ix1 {
                let fxx = x as f32 + 0.5;
                let cov = shape.cov(fxx, fyy);
                if cov <= 0.0 {
                    continue;
                }
                // положение на градиенте: доля эллипса, умноженная на его размер вдоль оси
                let (u, v) = ((fxx - ccx) / rxp, (fyy - ccy) / ryp);
                let t = (u * u + v * v).sqrt() * rxp;
                let (c, ca) = color_at(&stops, t);
                let a = cov * ca * alpha;
                if a > 0.0 {
                    put(&mut self.buf[(y * self.w + x) as usize], c, a);
                }
            }
        }
    }
}
