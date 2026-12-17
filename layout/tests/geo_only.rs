//! Геометрия без рисования (`build_geo`) и кэш стилей дают те же коробки, что полная сборка сцены.
use layout::paint::{build, build_geo};

const PAGE: &str = r#"<html><head><style>
.s { position: sticky; top: 10px }
.f { position: fixed; top: 5px; left: 7px }
.h { display: none }
.o { overflow-y: scroll; height: 50px }
.bg { background: #eee; padding: 3px; border: 2px solid red }
</style></head><body>
<div class="bg" id="a" style="width: 300px"><p class="s" id="b">x</p><span class="f" id="c">y</span>
<div class="h" id="d">z</div><div class="o" id="e"><p>1</p><p>2</p><p>3</p><p>4</p><p>5</p><p>6</p></div>
<p id="g">tail</p></div>
<div style="height: 1500px"></div><p class="s" id="k">sticky2</p>
</body></html>"#;

fn page(html: &str) -> layout::Page {
    layout::Page { dom: layout::html::parse(html), list: Vec::new(), url: "http://test.local/".to_string() }
}

fn xywh(r: Option<layout::layout::Rect>) -> Option<(f32, f32, f32, f32)> {
    r.map(|q| (q.x, q.y, q.w, q.h))
}

#[test]
fn geo_only_matches_full_scene() {
    let fonts = layout::layout::Fonts::load();
    for (w, h) in [(1100.0f32, 713.0f32), (400.0, 300.0)] {
        let p = page(PAGE);
        let full = build(&p, &fonts, w, h, 1.0);
        let mut cache = layout::StyleCache::new();
        let sheet = cache.get(&p, &layout::css::Env { vw: w, vh: h, dpr: 1.0 });
        let geo = build_geo(&p, &fonts, w, h, 1.0, sheet);
        assert_eq!(full.geo.len(), geo.geo.len());
        for (i, (a, b)) in full.geo.iter().zip(geo.geo.iter()).enumerate() {
            assert_eq!(xywh(a.rect), xywh(b.rect), "коробка, узел {i}");
            assert_eq!(a.border, b.border, "рамка, узел {i}");
            assert_eq!(a.pad_end, b.pad_end, "отступы, узел {i}");
            assert_eq!(a.flags, b.flags, "биты, узел {i}");
        }
    }
}

#[test]
fn cache_follows_style_change() {
    let fonts = layout::layout::Fonts::load();
    let env = layout::css::Env { vw: 800.0, vh: 600.0, dpr: 1.0 };
    let mut cache = layout::StyleCache::new();
    let before = "<style>.x{width:100px;height:10px}</style><div id=\"q\" class=\"x\"></div>";
    let after = "<style>.x{width:200px;height:10px}</style><div id=\"q\" class=\"x\"></div>";
    for html in [before, after, before] {
        let p = page(html);
        let full = build(&p, &fonts, 800.0, 600.0, 1.0);
        let sheet = cache.get(&p, &env);
        let geo = build_geo(&p, &fonts, 800.0, 600.0, 1.0, sheet);
        let idx = p.dom.iter().position(|n| n.attr("id") == Some("q")).expect("узел q");
        let w_full = full.geo[idx].rect.map(|r| r.w);
        let w_geo = geo.geo[idx].rect.map(|r| r.w);
        assert_eq!(w_full, w_geo);
        assert_eq!(w_geo, Some(if html == after { 200.0 } else { 100.0 }));
    }
}
