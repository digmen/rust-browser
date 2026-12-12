//! Автопроверка вёрстки без окна и без скриншотов: страница + файл ожиданий `<имя>.expect`.
//!
//! Страница раскладывается и рисуется в буфер пикселей, затем каждая строка ожиданий проверяется числами.
//! Строки файла (пустые и начинающиеся с `#` пропускаются; цвет — `rrggbb`):
//!
//! ```text
//! box   <селектор> x y w h        рамочная коробка элемента (как getBoundingClientRect), допуск 1 px
//! px    x y цвет                  цвет точки, допуск 3 по каналу
//! lum   x y мин макс              яркость точки (среднее каналов 0..255) в пределах; для размытых теней
//! fill  x y w h цвет              вся область одного цвета
//! count x y w h цвет мин макс     сколько точек этого цвета в области
//! ink   x y w h мин макс          сколько точек отличается от фона холста
//! lines <селектор> n              сколько строк текста внутри элемента
//! text  <селектор> <подстрока>    текст внутри элемента содержит подстроку
//! ```

use crate::css::{Dom, Env};
use crate::layout::{Fonts, L};
use crate::paint::{self, Canvas, Images};
use crate::{style, Page};
use ab_glyph::FontVec;
use std::collections::HashMap;

/// Результат раскладки и рисования страницы: то, что проверяют строки ожиданий.
pub struct Rendered {
    /// дерево вместе с узлами ::before/::after (первые узлы — как в странице)
    pub dom: Vec<crate::html::Node>,
    pub rects: Vec<Option<crate::layout::Rect>>,
    pub texts: Vec<crate::layout::TextFrag>,
    pub buf: Vec<u32>,
    pub w: usize,
    pub h: usize,
    pub canvas: u32,
}

/// Разложить страницу в окне `vw`×`vh` и нарисовать в буфер.
pub fn render(page: &Page, vw: f32, vh: f32) -> Rendered {
    let fonts = Fonts::load();
    let env = Env { vw, vh, dpr: 1.0 };
    let (sheet, _) = crate::sheet(page, &env);
    let dom = style::with_pseudo(&page.dom, &sheet);
    let st = style::compute_all(&dom, &sheet, &env);
    let mut l = L::new(&dom, &st, &fonts, vw, vh);
    l.base = page.url.clone();
    l.run();
    let (rects, texts) = (l.rects.clone(), std::mem::take(&mut l.texts));
    drop(l);
    let scene = paint::build(page, &fonts, vw, vh, 1.0);
    let mut imgs: Images = HashMap::new();
    for it in &scene.items {
        if let Some(u) = &it.2.src {
            if let Some(im) = paint::load_img(u) {
                imgs.insert(u.clone(), im);
            }
        }
    }
    let font = |p: &str| FontVec::try_from_vec(std::fs::read(p).unwrap()).unwrap();
    let (fr, fb) =
        (font("/System/Library/Fonts/Supplemental/Arial.ttf"), font("/System/Library/Fonts/Supplemental/Arial Bold.ttf"));
    let (w, h) = (vw as usize, vh as usize);
    let mut buf = vec![0u32; w * h];
    let mut cache = HashMap::new();
    Canvas { buf: &mut buf, w: w as i32, h: h as i32, sc: 1.0 }.paint_with(&scene, 0.0, &fr, &fb, &mut cache, &imgs);
    Rendered { dom: dom.into_owned(), rects, texts, buf, w, h, canvas: scene.canvas }
}

fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim_start_matches('#'), 16).ok()
}

fn near(a: u32, b: u32, tol: i32) -> bool {
    [16, 8, 0].iter().all(|s| (((a >> s) & 255) as i32 - ((b >> s) & 255) as i32).abs() <= tol)
}

/// Прогнать строки ожиданий; вернёт (прошло, не прошло, отчёт построчно).
pub fn run_spec(page: &Page, r: &Rendered, spec: &str) -> (usize, usize, Vec<String>) {
    let d = Dom { n: &r.dom };
    let (mut ok, mut bad) = (0, 0);
    let mut report = vec![];
    for line in spec.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let t: Vec<&str> = line.split_whitespace().collect();
        let nums = |from: usize, n: usize| -> Option<Vec<f32>> {
            let v: Vec<f32> = t.get(from..from + n)?.iter().filter_map(|x| x.parse().ok()).collect();
            (v.len() == n).then_some(v)
        };
        let region = |from: usize| -> Option<(usize, usize, usize, usize)> {
            let v = nums(from, 4)?;
            let (x, y) = (v[0].max(0.0) as usize, v[1].max(0.0) as usize);
            Some((x, y, (x + v[2] as usize).min(r.w), (y + v[3] as usize).min(r.h)))
        };
        let pixels = |(x0, y0, x1, y1): (usize, usize, usize, usize)| {
            (y0..y1).flat_map(move |y| (x0..x1).map(move |x| (x, y)))
        };
        // результат: Ok(()) или объяснение, чем не совпало
        let res: Result<(), String> = match t.first().copied() {
            Some("box") if t.len() == 6 => (|| {
                let e = d.query(t[1]).ok_or_else(|| "селектор не нашёл элемент".to_string())?;
                let want = nums(2, 4).ok_or("плохие числа")?;
                let got = r.rects[e].ok_or_else(|| "у элемента нет коробки".to_string())?;
                let g = [got.x, got.y, got.w, got.h];
                if g.iter().zip(&want).all(|(a, b)| (a - b).abs() <= 1.0) {
                    Ok(())
                } else {
                    Err(format!("есть {:.1} {:.1} {:.1} {:.1}", g[0], g[1], g[2], g[3]))
                }
            })(),
            Some("px") if t.len() == 4 => (|| {
                let v = nums(1, 2).ok_or("плохие числа")?;
                let want = hex(t[3]).ok_or("плохой цвет")?;
                let got = r.buf[v[1] as usize * r.w + v[0] as usize] & 0xffffff;
                if near(got, want, 3) { Ok(()) } else { Err(format!("есть {got:06x}")) }
            })(),
            Some("lum") if t.len() == 5 => (|| {
                let v = nums(1, 4).ok_or("плохие числа")?;
                let c = r.buf[v[1] as usize * r.w + v[0] as usize];
                let ch = |s: u32| ((c >> s) & 255) as f32;
                let lum = (ch(16) + ch(8) + ch(0)) / 3.0;
                if lum >= v[2] && lum <= v[3] { Ok(()) } else { Err(format!("яркость {lum:.0}")) }
            })(),
            Some("fill") if t.len() == 6 => (|| {
                let want = hex(t[5]).ok_or("плохой цвет")?;
                let reg = region(1).ok_or("плохие числа")?;
                let wrong = pixels(reg).filter(|&(x, y)| !near(r.buf[y * r.w + x] & 0xffffff, want, 3)).count();
                if wrong == 0 { Ok(()) } else { Err(format!("не того цвета точек: {wrong}")) }
            })(),
            Some("count") if t.len() == 8 => (|| {
                let want = hex(t[5]).ok_or("плохой цвет")?;
                let reg = region(1).ok_or("плохие числа")?;
                let (lo, hi): (usize, usize) = (t[6].parse().map_err(|_| "мин")?, t[7].parse().map_err(|_| "макс")?);
                let n = pixels(reg).filter(|&(x, y)| near(r.buf[y * r.w + x] & 0xffffff, want, 3)).count();
                if (lo..=hi).contains(&n) { Ok(()) } else { Err(format!("точек {n}")) }
            })(),
            Some("ink") if t.len() == 7 => (|| {
                let reg = region(1).ok_or("плохие числа")?;
                let (lo, hi): (usize, usize) = (t[5].parse().map_err(|_| "мин")?, t[6].parse().map_err(|_| "макс")?);
                let n = pixels(reg).filter(|&(x, y)| r.buf[y * r.w + x] & 0xffffff != r.canvas).count();
                if (lo..=hi).contains(&n) { Ok(()) } else { Err(format!("точек {n}")) }
            })(),
            Some("lines") if t.len() == 3 => (|| {
                let e = d.query(t[1]).ok_or_else(|| "селектор не нашёл элемент".to_string())?;
                let want: usize = t[2].parse().map_err(|_| "число")?;
                let inside = |mut n: usize| loop {
                    if n == e {
                        return true;
                    }
                    if r.dom[n].parent == n {
                        return false;
                    }
                    n = r.dom[n].parent;
                };
                let mut ys: Vec<i32> =
                    r.texts.iter().filter(|f| inside(f.node)).map(|f| (f.y * 2.0).round() as i32).collect();
                ys.sort();
                ys.dedup();
                if ys.len() == want { Ok(()) } else { Err(format!("строк {}", ys.len())) }
            })(),
            Some("text") if t.len() >= 3 => (|| {
                let e = d.query(t[1]).ok_or_else(|| "селектор не нашёл элемент".to_string())?;
                let want = t[2..].join(" ");
                let all: String = r
                    .texts
                    .iter()
                    .filter(|f| {
                        let mut n = f.node;
                        while n != e && r.dom[n].parent != n {
                            n = r.dom[n].parent;
                        }
                        n == e
                    })
                    .map(|f| f.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ");
                if all.contains(&want) { Ok(()) } else { Err(format!("текст «{all}»")) }
            })(),
            _ => Err("не понял строку".to_string()),
        };
        match res {
            Ok(()) => {
                ok += 1;
                report.push(format!("  ok    {line}"));
            }
            Err(why) => {
                bad += 1;
                report.push(format!("  FAIL  {line}  -> {why}"));
            }
        }
    }
    (ok, bad, report)
}

/// Проверить страницу `file` по файлу ожиданий рядом (`.expect`). Печатает отчёт, возвращает число несовпадений.
pub fn check_file(file: &str, vw: f32, vh: f32, verbose: bool) -> usize {
    let html = std::fs::read_to_string(file).expect("страница не читается");
    let abs = std::fs::canonicalize(file).map(|p| p.display().to_string()).unwrap_or_else(|_| file.to_string());
    let page = Page { dom: crate::html::parse(&html), list: vec![], url: format!("file://{abs}") };
    let spec = std::fs::read_to_string(file.replace(".html", ".expect")).unwrap_or_default();
    let rendered = render(&page, vw, vh);
    let (ok, bad, report) = run_spec(&page, &rendered, &spec);
    let name = std::path::Path::new(file).file_stem().and_then(|s| s.to_str()).unwrap_or(file);
    println!("{} {name}: прошло {ok}, не прошло {bad}", if bad == 0 { "ПРОШЛО  " } else { "НЕ ПРОШЛО" });
    if verbose || bad > 0 {
        for l in report.iter().filter(|l| verbose || l.contains("FAIL")) {
            println!("{l}");
        }
    }
    bad
}

/// Печатает коробки всех элементов страницы строками `индекс тег x y w h` — для сравнения с Chrome
/// (в Chrome то же даёт перебор querySelectorAll('*') и getBoundingClientRect).
pub fn dump_file(file: &str, vw: f32, vh: f32) {
    let html = std::fs::read_to_string(file).expect("страница не читается");
    let abs = std::fs::canonicalize(file).map(|p| p.display().to_string()).unwrap_or_else(|_| file.to_string());
    let page = Page { dom: crate::html::parse(&html), list: vec![], url: format!("file://{abs}") };
    let r = render(&page, vw, vh);
    let mut i = 0;
    for (e, nd) in page.dom.iter().enumerate() {
        if !nd.is_el() {
            continue;
        }
        if let Some(b) = r.rects[e] {
            println!("{i} {} {:.1} {:.1} {:.1} {:.1}", nd.tag, b.x, b.y, b.w, b.h);
        }
        i += 1;
    }
}
