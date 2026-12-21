//! Переходник для замера Blitz теми же мерками, что и наш браузер.
//! Копируется в examples/ чужого репозитория Blitz и там собирается (см. .github/workflows/blitz-test.yml).
//! Запуск: probe <file:// адрес> --report-json <файл> --viewport WxH --dpr N [--selector S ...]; PNG пишется в PIX_OUT.
use anyrender::{AntiAliasing, PaintScene as _, render_to_buffer};
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{BaseDocument, DocumentConfig, util::Color};
use blitz_html::HtmlDocument;
use blitz_net::Provider;
use blitz_paint::paint_scene;
use blitz_traits::shell::{ColorScheme, Viewport};
use peniko::Fill;
use peniko::kurbo::Rect;
use std::{fmt::Write as _, sync::Arc, time::Instant};

fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => {}
            c => o.push(c),
        }
    }
    o
}

#[tokio::main]
async fn main() {
    let t0 = Instant::now();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (mut url, mut out, mut vp, mut dpr) = (String::new(), String::new(), (1280u32, 800u32), 1.0f32);
    let mut sels: Vec<String> = vec![];
    let mut i = 0;
    while i < a.len() {
        match a[i].as_str() {
            "--report-json" => { out = a[i + 1].clone(); i += 2; }
            "--viewport" => {
                let (w, h) = a[i + 1].split_once('x').unwrap();
                vp = (w.parse().unwrap(), h.parse().unwrap());
                i += 2;
            }
            "--dpr" => { dpr = a[i + 1].parse().unwrap(); i += 2; }
            "--selector" => { sels.push(a[i + 1].clone()); i += 2; }
            s => { url = s.to_string(); i += 1; }
        }
    }
    let parsed = reqwest::Url::parse(&url).expect("адрес");
    let html = String::from_utf8_lossy(&std::fs::read(parsed.to_file_path().unwrap()).unwrap()).into_owned();

    let net = Arc::new(Provider::new(None));
    let (pw, ph) = ((vp.0 as f32 * dpr) as u32, (vp.1 as f32 * dpr) as u32);
    let mut document = HtmlDocument::from_markup(
        &html,
        DocumentConfig {
            base_url: Some(url.clone()),
            net_provider: Some(Arc::clone(&net) as _),
            viewport: Some(Viewport::new(pw, ph, dpr, ColorScheme::Light)),
            ..Default::default()
        },
    );
    loop {
        document.resolve_at_time_origin();
        if net.is_empty() { break; }
    }
    document.as_mut().resolve_at_time_origin();
    let load_ms = t0.elapsed().as_millis();

    let doc: &BaseDocument = document.as_ref();
    let root = doc.root_element().final_layout();
    let doc_h = root.size.height.max(root.content_size.height);
    let doc_w = root.size.width.max(root.content_size.width);

    let mut j = String::new();
    write!(j, "{{\"url_final\":\"{}\",\"title\":\"\",\"doc_h\":{:.2},\"doc_w\":{:.2},\"nodes\":1,\"load_ms\":{},\"selectors\":{{", esc(&url), doc_h, doc_w, load_ms).unwrap();
    for (si, s) in sels.iter().enumerate() {
        if si > 0 { j.push(','); }
        let ids = doc.query_selector_all(s).map(|v| v.to_vec()).unwrap_or_default();
        write!(j, "\"{}\":{{\"count\":{},\"rects\":[", esc(s), ids.len()).unwrap();
        for (ri, id) in ids.iter().take(50).enumerate() {
            if ri > 0 { j.push(','); }
            let n = doc.get_node(*id).unwrap();
            let p = n.absolute_position(0.0, 0.0);
            let sz = n.final_layout().size;
            let tag = n.element_data().map(|e| e.name.local.to_string()).unwrap_or_default();
            write!(j, "{{\"tag\":\"{}\",\"x\":{:.2},\"y\":{:.2},\"w\":{:.2},\"h\":{:.2}}}", esc(&tag), p.x, p.y, sz.width, sz.height).unwrap();
        }
        j.push_str("]}");
    }
    j.push_str("},\"text_first_viewport\":[],\"js_errors\":[],\"net\":{\"requests\":0}}");
    std::fs::write(&out, j).unwrap();

    if let Ok(png_path) = std::env::var("PIX_OUT") {
        let buffer = render_to_buffer::<VelloCpuImageRenderer, _>(
            |scene| {
                scene.fill(Fill::NonZero, Default::default(), Color::WHITE, Default::default(),
                    &Rect::new(0.0, 0.0, pw as f64, ph as f64), AntiAliasing::Enabled);
                paint_scene(scene, document.as_mut(), 1.0, pw, ph, 0, 0);
            },
            pw, ph,
        );
        let f = std::fs::File::create(png_path).unwrap();
        let mut enc = png::Encoder::new(f, pw, ph);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&buffer).unwrap();
        w.finish().unwrap();
    }
}
