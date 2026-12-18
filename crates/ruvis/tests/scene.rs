#![cfg(feature = "ui")]
use ruvis::ui::{Change, Error, Image, Ink, Scene, Visual, taffy::prelude::*};
fn at(x: f32, w: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(x),
            top: length(10.),
            right: auto(),
            bottom: auto(),
        },
        size: Size {
            width: length(w),
            height: length(20.),
        },
        ..Default::default()
    }
}
fn red() -> Visual {
    Visual::Panel(Ink::Rgb(0xff0000), 0.)
}
#[test]
fn reorder_is_atomic_and_keeps_handles() {
    use ruvis::ui::{Input, Role};
    let mut s = Scene::new(160, 80, 1.).unwrap();
    let r = s.root();
    let mut make = |x| s.append(r, at(x, 20.), red()).unwrap();
    let [first, a, b, c, last, dead] = [0., 25., 50., 75., 100., 125.].map(&mut make);
    s.remove(dead).unwrap();
    let child = s.append(first, at(0., 10.), red()).unwrap();
    let other = Scene::new(32, 32, 1.).unwrap().root();
    for (h, name) in [
        (first, "first"),
        (a, "A"),
        (b, "B"),
        (c, "C"),
        (last, "last"),
    ] {
        s.control(h, name, Role::Button).unwrap();
    }
    s.render().unwrap();
    s.dispatch(Input::Focus(first));
    s.render().unwrap();
    s.trace(128);
    let before = s.lifecycle_counts();
    s.reorder_children(a, &[]).unwrap();
    for bad in [
        &[first, b, a, last][..],
        &[first, c, b, c, last],
        &[first, c, b, child, last],
        &[first, c, b, other, last],
        &[first, c, b, dead, last],
    ] {
        assert!(s.reorder_children(r, bad).is_err());
        assert_eq!(s.focused(), Some(first));
    }
    assert_eq!(s.records().count(), 0);
    s.reorder_children(r, &[first, a, b, c, last]).unwrap();
    assert_eq!(s.render().unwrap().damage, None);
    let order = [first, c, b, a, last];
    s.reorder_children(r, &order).unwrap();
    s.render().unwrap();
    s.reorder_children(r, &order).unwrap();
    assert_eq!(s.render().unwrap().damage, None);
    assert_eq!(s.lifecycle_counts(), before);
    assert_eq!(s.focused(), Some(first));
    for h in [c, b, a, last] {
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(h));
    }
    s.keyed_list(child, &[], |_, _, _| Ok(())).unwrap();
    assert!(s.reorder_children(child, &[]).is_err());
    let popup = s.overlay(a, 10., 10., Visual::Empty, false, false).unwrap();
    assert!(
        s.reorder_children(r, &[popup, first, c, b, a, last])
            .is_err()
    );
}

#[test]
fn reorder_updates_overlap_and_hit() {
    use ruvis::ui::{Input, Role};
    let mut s = Scene::new(160, 80, 1.).unwrap();
    let r = s.root();
    let a = s.append(r, at(10., 20.), red()).unwrap();
    let b = s
        .append(r, at(10., 20.), Visual::Panel(Ink::Rgb(0xff), 0.))
        .unwrap();
    s.control(a, "A", Role::Button).unwrap();
    s.control(b, "B", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(18, 18), Some(b));
    assert_eq!(s.pixels()[18 * 160 + 18], 0xff);
    s.reorder_children(r, &[b, a]).unwrap();
    assert_eq!(
        s.render().unwrap().damage.unwrap().edges(),
        [10, 10, 30, 30]
    );
    assert_eq!(s.pixels()[18 * 160 + 18], 0xff0000);
    assert_eq!(s.hit_test(18, 18), Some(a));
    s.dispatch(Input::Down(18, 18));
    s.dispatch(Input::Up(18, 18));
    assert_eq!(s.focused(), Some(a));
}

#[test]
fn reorder_damages_visible_overflow_of_empty_parent() {
    let mut s = Scene::new(160, 80, 1.).unwrap();
    let p = s.append(s.root(), at(0., 0.), Visual::Empty).unwrap();
    s.set_overflow_visible(p, true, true).unwrap();
    let a = s.append(p, at(10., 20.), red()).unwrap();
    let b = s
        .append(p, at(10., 20.), Visual::Panel(Ink::Rgb(0xff), 0.))
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[28 * 160 + 18], 0xff);
    s.reorder_children(p, &[b, a]).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[28 * 160 + 18], 0xff0000);
}

#[test]
fn flex_in_grid() {
    let mut s = Scene::new(300, 100, 1.).unwrap();
    let r = s.root();
    s.apply(vec![Change::Layout(
        r,
        Box::new(Style {
            display: Display::Grid,
            grid_template_columns: vec![length(80.), fr(1.)],
            grid_template_rows: vec![fr(1.)],
            ..Default::default()
        }),
    )])
    .unwrap();
    s.append(r, Style::default(), Visual::Empty).unwrap();
    let row = s.append(r, Style::default(), Visual::Empty).unwrap();
    let item = s
        .append(
            row,
            Style {
                flex_grow: 1.,
                max_size: Size {
                    width: length(280.),
                    height: auto(),
                },
                ..Default::default()
            },
            red(),
        )
        .unwrap();
    for scale in [1, 2] {
        for width in [300, 500] {
            s.resize(width * scale, 100 * scale, scale as f32).unwrap();
            let first = s.render().unwrap();
            println!(
                "width {width}, scale {scale}, measurements {}",
                first.measurements
            );
            assert_eq!(
                s.bounds(item).unwrap().unwrap().edges(),
                [80, 0, width.min(360) as i32, 100].map(|x| x * scale as i32)
            );
            let idle = s.render().unwrap();
            assert_eq!(
                (
                    idle.measurements,
                    idle.rasterized,
                    idle.painted,
                    idle.damage
                ),
                (0, 0, 0, None)
            );
        }
    }
    assert_eq!(s.resize(1, 1, f32::NAN), Err(Error::Invalid));
}
#[test]
fn move_dispose_and_validate() {
    let mut s = Scene::new(150, 80, 1.).unwrap();
    let r = s.root();
    let a = s.append(r, at(10., 20.), red()).unwrap();
    let b = s
        .append(r, at(110., 30.), Visual::Panel(Ink::Accent, 0.))
        .unwrap();
    let c = s.append(b, at(0., 10.), red()).unwrap();
    s.render().unwrap();
    let count = s.measurements(c).unwrap();
    s.apply(vec![Change::Layout(a, Box::new(at(60., 20.)))])
        .unwrap();
    let stats = s.render().unwrap();
    assert_eq!(stats.damage.unwrap().edges(), [10, 10, 80, 30]);
    assert_eq!((stats.rasterized, stats.painted), (0, 1));
    assert_eq!(s.measurements(c).unwrap(), count);
    assert_eq!(s.pixels()[1510], 0xffffff);
    assert_eq!(s.pixels()[1560], 0xff0000);
    s.apply(vec![Change::Accent(0x55), Change::Accent(0x77)])
        .unwrap();
    let theme = s.render().unwrap();
    assert_eq!(theme.rasterized, 0); // Solid panels are filled directly.
    assert_eq!(theme.painted, 2);
    assert_eq!(theme.measurements, 0);
    assert_eq!(s.pixels()[1610], 0x77);
    s.remove(b).unwrap();
    assert_eq!(
        s.render().unwrap().damage.unwrap().edges(),
        [110, 10, 140, 30]
    );
    assert_eq!(s.pixels()[1610], 0xffffff);
    s.append(r, at(110., 30.), Visual::Empty).unwrap();
    s.render().unwrap();
    for h in [c, b, Scene::new(1, 1, 1.).unwrap().root()] {
        assert_eq!(
            s.apply(vec![Change::Accent(0), Change::Visual(h, red())]),
            Err(Error::Stale)
        );
        assert_eq!(s.accent(), 0x77);
    }
    assert!(s.render().unwrap().damage.is_none());
    assert!(s.remove(r).is_err());
}
#[test]
fn resource_clip_and_replace() {
    let mut s = Scene::new(100, 60, 1.).unwrap();
    let p = s.append(s.root(), at(10., 12.), Visual::Empty).unwrap();
    let svg=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="20" height="20" fill="red"/></svg>"#).unwrap();
    let child = s.append(p, at(0., 20.), Visual::Picture(svg)).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[2021], 0xff0000);
    assert_eq!(s.pixels()[2022], 0xffffff);
    assert_eq!(s.pixels()[3011], 0xffffff);
    let mut pix = resvg::tiny_skia::Pixmap::new(1, 1).unwrap();
    pix.fill(resvg::tiny_skia::Color::BLACK);
    let png = Image::png(&pix.encode_png().unwrap()).unwrap();
    s.apply(vec![Change::Visual(child, Visual::Picture(png))])
        .unwrap();
    assert_eq!(s.render().unwrap().rasterized, 1);
    assert_eq!(s.pixels()[2021], 0);
    assert!(Image::svg(b"?").is_err());
    assert!(Image::png(b"?").is_err());
}
#[test]
fn intrinsic_text_cache() {
    let mut s = Scene::new(500, 60, 1.).unwrap();
    let text = |v: &str| Visual::Text(v.into(), 18., 400, Ink::Accent);
    let h = s.append(s.root(), Style::default(), text("Hello")).unwrap();
    assert!(s.render().unwrap().measurements > 0);
    let width = s.bounds(h).unwrap().unwrap().edges()[2];
    assert!(s.pixels().iter().any(|&p| p != 0xffffff));
    s.apply(vec![Change::Accent(0xff0000)]).unwrap();
    assert_eq!(s.render().unwrap().measurements, 0);
    s.apply(vec![Change::Visual(h, text("Hello, world"))])
        .unwrap();
    assert!(s.render().unwrap().measurements > 0);
    assert!(s.bounds(h).unwrap().unwrap().edges()[2] > width);
    s.resize(1000, 120, 2.).unwrap();
    assert_eq!(s.render().unwrap().rasterized, 1);
}

use ruvis::ui::{Input, Role};
#[test]
fn reverse_order_capture_clip_and_cancel() {
    let mut s = Scene::new(120, 80, 1.).unwrap();
    let a = s.append(s.root(), at(0., 80.), red()).unwrap();
    let parent = s.append(s.root(), at(10., 12.), Visual::Empty).unwrap();
    let b = s.append(parent, at(0., 50.), Visual::Empty).unwrap();
    for h in [a, b] {
        s.control(h, "Control", Role::Button).unwrap();
    }
    s.render().unwrap();
    assert_eq!(s.hit_test(21, 21), Some(b));
    assert_eq!(s.hit_test(22, 21), Some(a));
    s.dispatch(Input::Down(21, 21));
    assert_eq!(s.captured(), Some(b));
    assert_eq!(s.dispatch(Input::Up(22, 21)), None);
    assert_eq!(s.captured(), None);
    s.dispatch(Input::Down(21, 21));
    s.dispatch(Input::Cancel);
    assert_eq!(s.dispatch(Input::Up(21, 21)), None);
    s.dispatch(Input::Down(21, 21));
    assert_eq!(s.dispatch(Input::Up(21, 21)), Some(b));
    assert_eq!(s.dispatch(Input::Up(21, 21)), None);
    s.dispatch(Input::Down(21, 21));
    s.remove(parent).unwrap();
    assert_eq!(s.captured(), None);
    assert_eq!(s.focused(), Some(a));
    assert_eq!(s.dispatch(Input::Click(b)), None);
    assert_eq!(s.hit_test(21, 21), Some(a));
}
#[test]
fn keyboard_focus_wrap_and_hidden_recovery() {
    let mut s = Scene::new(120, 80, 1.).unwrap();
    let a = s.append(s.root(), at(0., 20.), red()).unwrap();
    let b = s.append(s.root(), at(40., 20.), red()).unwrap();
    s.control(a, "First", Role::Button).unwrap();
    s.control(b, "Second", Role::Switch(true)).unwrap();
    s.render().unwrap();
    for (reverse, h) in [(true, b), (false, a), (false, b), (true, a)] {
        s.dispatch(Input::Tab(reverse));
        assert_eq!(s.dispatch(Input::Activate), Some(h));
    }
    assert_eq!(s.render().unwrap().measurements, 0);
    assert_eq!(s.pixels()[1200], s.accent());
    s.apply(vec![Change::Layout(
        a,
        Box::new(Style {
            display: Display::None,
            ..at(0., 20.)
        }),
    )])
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.focused(), Some(b));
    s.dispatch(Input::Blur);
    assert_eq!(s.dispatch(Input::Activate), None);
    s.remove(b).unwrap();
    s.dispatch(Input::Tab(true));
    assert_eq!(s.focused(), None);
}
