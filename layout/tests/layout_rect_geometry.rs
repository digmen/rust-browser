//! Этап 8A1: прямоугольники пяти абсолютных блоков из layout_rect_page.html совпадают с CSS (±1 px).
use layout::paint::build;

// (id, x, y, ширина, высота) — те же значения, что в layout_rect_page.html
const EXPECT: [(&str, f32, f32, f32, f32); 5] = [
    ("a", 10.0, 20.0, 100.0, 50.0),
    ("b", 200.0, 40.0, 80.0, 30.0),
    ("c", 0.0, 300.0, 300.0, 12.0),
    ("d", 500.0, 100.0, 64.0, 64.0),
    ("e", 123.0, 222.0, 333.0, 17.0),
];

#[test]
fn five_boxes_match_css() {
    let html = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/layout_rect_page.html")).unwrap();
    let page =
        layout::Page { dom: layout::html::parse(&html), list: Vec::new(), url: "http://test.local/".to_string() };
    let fonts = layout::layout::Fonts::load();
    let scene = build(&page, &fonts, 1100.0, 713.0, 1.0);
    for (id, x, y, w, h) in EXPECT {
        let idx = page.dom.iter().position(|n| n.attr("id") == Some(id)).expect("элемент есть в дереве");
        let r = scene
            .hits
            .iter()
            .find(|q| q.1 == idx)
            .map(|q| (q.2.x, q.2.y, q.2.w, q.2.h))
            .expect("у элемента есть коробка");
        assert!(
            (r.0 - x).abs() <= 1.0 && (r.1 - y).abs() <= 1.0 && (r.2 - w).abs() <= 1.0 && (r.3 - h).abs() <= 1.0,
            "{id}: ожидали {:?}, получили {:?}",
            (x, y, w, h),
            r
        );
    }
}
