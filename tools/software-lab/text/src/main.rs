//! Identical linked scene, with and without optional paragraph support.
//! Time the existing public mutation + text measurement contract separately
//! from building and laying out a paragraph; these are different APIs.
use ruvis::ui::{Change, Ink, Scene, Style, Visual};
use std::{hint::black_box, time::Instant};
const CASES: [&str; 5] = [
    "AV office",
    "语言切换与换行",
    "abc العربية 123",
    "e\u{301}  🎙️",
    "first line\nsecond line",
];
fn main() {
    let mut scene = Scene::new(320, 160, 1.).unwrap();
    let visual = |s: &str| Visual::Text(s.into(), 16., 400, Ink::Rgb(0x112233));
    let h = scene
        .append(scene.root(), Style::default(), visual(CASES[0]))
        .unwrap();
    let labels = (0..500)
        .map(|i| format!("{} {i}", CASES[i % CASES.len()]))
        .collect::<Vec<_>>();
    for &value in &CASES {
        scene.apply(vec![Change::Visual(h, visual(value))]).unwrap();
        let b = scene.text_metrics(h, Some(120.)).unwrap();
        println!(
            "scene {value:?} width={} height={} baseline={}",
            b.width, b.height, b.baseline
        );
        let st = scene.render().unwrap();
        black_box((st, scene.pixels()));
    }
    let start = Instant::now();
    for value in &labels {
        scene.apply(vec![Change::Visual(h, visual(value))]).unwrap();
        black_box(scene.text_metrics(h, Some(120.)).unwrap());
    }
    println!("scene_500_us {}", start.elapsed().as_micros());
    #[cfg(feature = "paragraph")]
    {
        use skia_safe::{FontMgr, textlayout::*};
        let mut fonts = FontCollection::new();
        fonts.set_default_font_manager(FontMgr::new(), Some("Segoe UI"));
        let mut style = TextStyle::new();
        style.set_font_size(16.).set_font_families(&["Segoe UI"]);
        let mut ps = ParagraphStyle::new();
        ps.set_text_style(&style);
        let shape = |s: &str| {
            let mut builder = ParagraphBuilder::new(&ps, fonts.clone());
            builder.add_text(s);
            let mut p = builder.build();
            p.layout(120.);
            p
        };
        for &s in &CASES {
            let mut p = shape(s);
            println!(
                "paragraph {s:?} width={} height={} baseline={} lines={} missing={:?}",
                p.longest_line(),
                p.height(),
                p.alphabetic_baseline(),
                p.line_number(),
                p.unresolved_glyphs()
            );
            black_box(p.get_glyph_position_at_coordinate((30., 8.)));
        }
        let start = Instant::now();
        for text in &labels {
            black_box(shape(text));
        }
        println!("paragraph_500_us {}", start.elapsed().as_micros());
    }
}
