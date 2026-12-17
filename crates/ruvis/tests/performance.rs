#![cfg(feature = "ui")]
use ruvis::ui::{Change, Ink, Scene, Visual, taffy::prelude::*};

fn panel(rgb: u32) -> Visual {
    Visual::Panel(Ink::Rgb(rgb), 0.)
}
fn tile(x: f32) -> Style {
    let mut s = Style {
        position: Position::Absolute,
        size: Size {
            width: length(20.),
            height: length(20.),
        },
        ..Default::default()
    };
    s.inset.left = length(x);
    s.inset.top = length(0.);
    s
}

#[test]
fn separated_writes_leave_the_middle_untouched() {
    let mut s = Scene::new(300, 80, 1.).unwrap();
    s.apply(vec![Change::Visual(s.root(), panel(0x356789))])
        .unwrap();
    let mut nodes = Vec::new();
    for x in [0., 120., 240.] {
        nodes.push(s.append(s.root(), tile(x), panel(0)).unwrap());
    }
    s.render().unwrap();
    assert_eq!(s.pixel_bytes(), 300 * 80 * 4);
    s.apply(vec![
        Change::Visual(nodes[0], panel(0xff0000)),
        Change::Visual(nodes[2], panel(0xff)),
    ])
    .unwrap();
    let stats = s.render().unwrap();
    assert_eq!(stats.regions.len(), 2);
    assert_eq!(stats.rasterized, 0);
    assert_eq!(stats.painted, 4);
    assert_eq!(s.pixels()[0], 0xff0000);
    assert_eq!(s.pixels()[120], 0);
    assert_eq!(s.pixels()[240], 0xff);
    assert_eq!(s.pixels()[200], 0x356789);
    s.apply(vec![
        Change::Visual(nodes[0], panel(0xff0000)),
        Change::Layout(nodes[2], Box::new(tile(240.))),
    ])
    .unwrap();
    let stats = s.render().unwrap();
    assert!(stats.regions.is_empty());
    assert_eq!(stats.measurements, 0);
}
#[test]
fn fragmented_damage_is_bounded_and_matches_full_repaint() {
    let mut s = Scene::new(800, 40, 1.).unwrap();
    let nodes: Vec<_> = (0..30)
        .map(|i| s.append(s.root(), tile(25. * i as f32), panel(0)).unwrap())
        .collect();
    s.render().unwrap();
    s.apply(
        nodes
            .iter()
            .map(|&h| Change::Visual(h, panel(0x345678)))
            .collect(),
    )
    .unwrap();
    let stats = s.render().unwrap();
    assert!((1..=16).contains(&stats.regions.len()));
    for (i, r) in stats.regions.iter().enumerate() {
        assert!(
            stats
                .regions
                .iter()
                .skip(i + 1)
                .all(|o| o.intersection(*r).is_none())
        );
    }
    let pixels = s.pixels().to_vec();
    s.apply(vec![Change::Visual(s.root(), panel(0xffffff))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels(), pixels);
}
#[test]
fn cached_text_preserves_metrics_and_releases_hidden_layers() {
    let mut s = Scene::new(400, 80, 1.).unwrap();
    let text = |color| Visual::Text("Caption".to_owned(), 16., 400, Ink::Rgb(color));
    let h = s.append(s.root(), Style::default(), text(0)).unwrap();
    s.render().unwrap();
    let (shapes, glyphs) = s.text_cache_entries();
    assert_eq!(shapes, 1);
    assert!(glyphs > 0);
    let before = s.pixels().to_vec();
    s.apply(vec![Change::Visual(h, text(0x993399))]).unwrap();
    let stats = s.render().unwrap();
    assert_eq!(stats.measurements, 0);
    assert_eq!(s.text_cache_entries(), (shapes, glyphs));
    assert_ne!(before, s.pixels());
    let bytes = s.pixel_bytes();
    s.apply(vec![Change::Layout(
        h,
        Box::new(Style {
            display: Display::None,
            ..Default::default()
        }),
    )])
    .unwrap();
    s.render().unwrap();
    assert!(s.pixel_bytes() < bytes);
    for i in 0..50 {
        s.apply(vec![
            Change::Layout(h, Box::default()),
            Change::Visual(h, Visual::Text(format!("Row {i}"), 16., 400, Ink::Accent)),
        ])
        .unwrap();
        s.render().unwrap();
    }
    assert!(s.text_cache_entries().0 <= 32);
}
#[test]
fn fractional_text_translation_reuses_raster_and_keeps_clip() {
    let mut s = Scene::new(150, 80, 1.25).unwrap();
    let text = Visual::Text("Wide text".into(), 14., 600, Ink::Rgb(0));
    let h = s.append(s.root(), tile(0.), text.clone()).unwrap();
    s.render().unwrap();
    s.apply(vec![Change::Layout(h, Box::new(tile(3.)))])
        .unwrap();
    assert_eq!(s.render().unwrap().rasterized, 0);
    let mut other = Scene::new(150, 80, 1.25).unwrap();
    other.append(other.root(), tile(3.), text).unwrap();
    other.render().unwrap();
    assert_eq!(s.pixels(), other.pixels());
}

#[test]
fn shrinking_after_scale_change_clips_retired_damage() {
    let mut s = Scene::new(640, 460, 1.).unwrap();
    let mut style = tile(196.);
    style.size = Size {
        width: length(624.),
        height: length(420.),
    };
    style.inset.top = length(20.);
    s.append(s.root(), style, Visual::Panel(Ink::Rgb(0x234567), 5.))
        .unwrap();
    for (w, k) in [(640, 1), (640, 2), (840, 1), (840, 2), (320, 1), (160, 1)] {
        let (width, height) = (w * k, 460 * k);
        s.resize(width, height, k as f32).unwrap();
        let stats = s.render().unwrap();
        assert_eq!(s.pixels().len(), (width * height) as usize);
        assert_eq!(
            stats.damage.unwrap().edges(),
            [0, 0, width as i32, height as i32]
        );
        assert_eq!(stats.regions, vec![stats.damage.unwrap()]);
        assert_eq!(s.pixels()[0], 0xffffff);
        if w > 196 {
            assert_eq!(s.pixels()[((40 * k) * width + 210 * k) as usize], 0x234567)
        }
        assert!(s.render().unwrap().damage.is_none());
    }
}
