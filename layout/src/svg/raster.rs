//! Закраска фигур svg в картинку: сканлайн с 16 подстроками на пиксель, точное покрытие по горизонтали, nonzero и evenodd.

use super::geom::Pt;
use super::{Shape, Svg};
use crate::paint::Img;

/// Подстрок на пиксель по вертикали (по горизонтали покрытие считается точно).
const S: usize = 16;

/// Ребро ломаной: (x0, y0, x1, y1) в пикселях картинки.
type Edge = (f32, f32, f32, f32);

/// Рёбра всех контуров фигуры в пикселях картинки (горизонтальные отброшены).
fn edges(sh: &Shape, k: f32, ox: f32, oy: f32) -> Vec<Edge> {
    let mut out = vec![];
    for poly in &sh.polys {
        let p: Vec<Pt> = poly.iter().map(|&(x, y)| (x * k + ox, y * k + oy)).collect();
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if a.1 != b.1 {
                out.push((a.0, a.1, b.0, b.1));
            }
        }
    }
    out
}

/// Накопить покрытие одной строки пикселей `y` в `cov` (доля закрашенной площади пикселя, 0..1).
fn cover_row(edges: &[Edge], y: u32, w: usize, evenodd: bool, xs: &mut Vec<(f32, i32)>, cov: &mut [f32]) {
    cov.iter_mut().for_each(|c| *c = 0.0);
    for sy in 0..S {
        let fy = y as f32 + (sy as f32 + 0.5) / S as f32;
        xs.clear();
        for e in edges {
            let (y0, y1) = (e.1.min(e.3), e.1.max(e.3));
            if fy < y0 || fy >= y1 {
                continue;
            }
            let t = (fy - e.1) / (e.3 - e.1);
            xs.push((e.0 + t * (e.2 - e.0), if e.3 > e.1 { 1 } else { -1 }));
        }
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        let mut wind = 0;
        for j in 0..xs.len() - 1 {
            wind += xs[j].1;
            let inside = if evenodd { (j + 1) % 2 == 1 } else { wind != 0 };
            if !inside {
                continue;
            }
            // отрезок [a, b) по горизонтали: точное покрытие пикселей
            let (a, b) = (xs[j].0.max(0.0), xs[j + 1].0.min(w as f32));
            if b <= a {
                continue;
            }
            for x in a.floor() as usize..(b.ceil() as usize).min(w) {
                let (l, r) = ((x as f32).max(a), ((x + 1) as f32).min(b));
                if r > l {
                    cov[x] += (r - l) / S as f32;
                }
            }
        }
    }
}

/// Нарисовать svg в картинку w×h пикселей (viewBox вписан с сохранением пропорций, по центру).
pub fn raster(svg: &Svg, w: u32, h: u32) -> Img {
    let (w, h) = (w.clamp(1, 4096), h.clamp(1, 4096));
    let mut px = vec![0u32; (w * h) as usize];
    let mut al = vec![0u8; (w * h) as usize];
    let [vx, vy, vw, vh] = svg.vb;
    let k = (w as f32 / vw).min(h as f32 / vh);
    let (ox, oy) = ((w as f32 - vw * k) / 2.0 - vx * k, (h as f32 - vh * k) / 2.0 - vy * k);
    let mut cov = vec![0f32; w as usize];
    let mut xs: Vec<(f32, i32)> = vec![];
    for sh in &svg.shapes {
        let edges = edges(sh, k, ox, oy);
        if edges.is_empty() {
            continue;
        }
        let ymin = edges.iter().map(|e| e.1.min(e.3)).fold(f32::MAX, f32::min).floor().max(0.0) as u32;
        let ymax = edges.iter().map(|e| e.1.max(e.3)).fold(f32::MIN, f32::max).ceil().min(h as f32) as u32;
        for y in ymin..ymax {
            cover_row(&edges, y, w as usize, sh.evenodd, &mut xs, &mut cov);
            for x in 0..w as usize {
                let c = cov[x].min(1.0) * sh.alpha;
                if c > 0.0 {
                    let i = y as usize * w as usize + x;
                    over(&mut px[i], &mut al[i], sh.color, c);
                }
            }
        }
    }
    Img { w, h, px, al }
}

/// Наложить цвет `color` с непрозрачностью `c` на точку (цвет и альфа хранятся отдельно).
fn over(px: &mut u32, al: &mut u8, color: u32, c: f32) {
    let da = *al as f32 / 255.0;
    let oa = c + da * (1.0 - c);
    let mix = |sh: u32| {
        let s = ((color >> sh) & 255) as f32;
        let d = ((*px >> sh) & 255) as f32;
        (((s * c + d * da * (1.0 - c)) / oa).round() as u32) << sh
    };
    *px = mix(16) | mix(8) | mix(0);
    *al = (oa * 255.0).round() as u8;
}
