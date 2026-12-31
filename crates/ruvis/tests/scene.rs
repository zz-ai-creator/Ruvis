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
    let pix = Image::from_rgba8(1, 1, &[0, 0, 0, 255]).unwrap();
    let png = Image::png(&pix.encode_bitmap(ruvis::ui::canvas::Encoding::Png).unwrap()).unwrap();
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

#[test]
fn clipped_subtree_reentry_matches_full_collection() {
    use ruvis::ui::{Handle, Input, Role};
    fn sample(prune: bool) -> Vec<SceneFrame> {
        let mut s = Scene::new(128, 72, 1.).unwrap();
        s.set_render_timing(true);
        s.set_collection_pruning(prune);
        let view = s.root();
        s.set_scroll_y(view, true).unwrap();
        let mut col = Style {
            flex_direction: FlexDirection::Column,
            ..Default::default()
        };
        col.overflow.y = taffy::Overflow::Hidden;
        s.apply(vec![Change::Layout(view, Box::new(col))]).unwrap();
        let mut handles = vec![view];
        let mut buttons = vec![];
        for i in 0..20 {
            let mut row = Style {
                flex_shrink: 0.,
                ..Default::default()
            };
            row.size.height = length(24.);
            let h = s.append(view, row, Visual::Empty).unwrap();
            let mut style = Style::default();
            style.size.width = percent(1.);
            let b = s
                .append(h, style, Visual::Panel(Ink::Rgb(i * 1024), 0.))
                .unwrap();
            s.control(b, format!("Button {i}"), Role::Button).unwrap();
            let t = s
                .append(
                    b,
                    Style::default(),
                    Visual::Text(format!("Row {i}"), 12., 400, Ink::Rgb(0xffffff)),
                )
                .unwrap();
            handles.extend([h, b, t]);
            buttons.push(b);
        }
        let mut frames = vec![];
        for (i, offset) in [0., 1., 24., 25., 408., 407., 408., 0., 1., 0.]
            .into_iter()
            .enumerate()
        {
            match i {
                1 => {
                    s.dispatch(Input::Down(12, 12));
                }
                3 => {
                    s.dispatch(Input::Up(12, 12));
                    s.dispatch(Input::Tab(false));
                }
                4 => {
                    s.anchored_popup(buttons[1], 12., red()).unwrap();
                }
                5 => {
                    let t = handles[3];
                    s.apply(vec![Change::Visual(
                        t,
                        Visual::Text("Edited".into(), 13., 600, Ink::Rgb(0xffffff)),
                    )])
                    .unwrap();
                    s.resize(160, 90, 1.25).unwrap();
                }
                6 => {
                    s.set_outer_outline(buttons[0], Some((2., Ink::Rgb(0xff0000))))
                        .unwrap();
                }
                7 => {
                    s.resize(240, 144, 2.).unwrap();
                }
                8 => {
                    s.dispatch(Input::Tab(true));
                }
                _ => {}
            }
            s.scroll_to(view, offset).unwrap();
            let stats = s.render().unwrap();
            if prune && i == 1 {
                assert_eq!(stats.culled_roots, 16);
                assert_eq!(stats.collected, 1 + 20 + 4 * 2);
            }
            if i >= 4 {
                assert!(s.active_popup().is_none());
            }
            if i == 4 {
                assert_eq!(s.scroll_range(view).unwrap().1, 408.);
            }
            let id = |h: Handle| handles.iter().position(|v| *v == h).unwrap();
            let snapshot = SceneFrame {
                draws: s
                    .display_list()
                    .iter()
                    .map(|d| (id(d.node), d.bounds, d.clip))
                    .collect(),
                geometry: handles
                    .iter()
                    .map(|&h| (s.bounds(h).unwrap(), s.layout_bounds(h).unwrap()))
                    .collect(),
                hit: s.hit_test(8, 12).map(id),
                focus: s.focused().map(id),
                capture: s.captured().map(id),
                scroll: s.scroll_range(view).unwrap(),
                regions: stats.regions,
                pixels: s.pixels().to_vec(),
            };
            s.apply(vec![
                Change::Visual(view, red()),
                Change::Visual(view, Visual::Empty),
            ])
            .unwrap();
            s.render().unwrap();
            assert!(s.pixels() == snapshot.pixels, "damage step {i}");
            frames.push(snapshot);
        }
        frames
    }
    assert!(sample(false) == sample(true));
}

#[derive(PartialEq)]
struct SceneFrame {
    draws: Vec<(usize, ruvis::Rect, ruvis::Rect)>,
    geometry: Vec<(Option<ruvis::Rect>, Option<[f32; 4]>)>,
    hit: Option<usize>,
    focus: Option<usize>,
    capture: Option<usize>,
    scroll: (f64, f64),
    regions: Vec<ruvis::Rect>,
    pixels: Vec<u32>,
}

#[test]
fn invisible_parent_prunes_visible_overflow_leaf() {
    let mut s = Scene::new(120, 60, 1.).unwrap();
    s.set_render_timing(true);
    let parent = s.append(s.root(), at(130., 40.), Visual::Empty).unwrap();
    let mut position = at(-115., 20.);
    position.inset.top = length(0.);
    let leaf = s.append(parent, position, red()).unwrap();
    s.set_overflow_visible(leaf, true, true).unwrap();
    s.render().unwrap();
    s.resize(120, 61, 1.).unwrap();
    assert_eq!(s.render().unwrap().culled_roots, 1);
    s.set_overflow_visible(parent, true, true).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[15 * 120 + 17], 0xff0000);
}

#[test]
fn visible_overflow_rechecks_negative_extent_on_resize() {
    for scale in [1., 1.25, 2.] {
        let render = |prune| {
            let mut s = Scene::new(120, 60, scale).unwrap();
            s.set_render_timing(true);
            s.set_collection_pruning(prune);
            let parent = s.append(s.root(), at(130., 40.), Visual::Empty).unwrap();
            let inner = s.append(parent, at(2., 20.), Visual::Empty).unwrap();
            s.set_overflow_visible(parent, true, true).unwrap();
            s.set_overflow_visible(inner, true, true).unwrap();
            s.append(inner, at(-10., 20.), red()).unwrap();
            let mut frames = Vec::new();
            for w in [120, 119, 128, 160, 120, 119] {
                let px = (w as f32 * scale).round() as u32;
                s.resize(px, (60. * scale) as u32, scale).unwrap();
                let stats = s.render().unwrap();
                if prune && w == 119 {
                    assert_eq!(stats.culled_roots, 1);
                }
                if w == 128 {
                    assert!(s.pixels().contains(&0xff0000));
                }
                frames.push(s.pixels().to_vec());
            }
            frames
        };
        assert_eq!(render(true), render(false));
    }
}

#[test]
fn clipped_branches_revalidate_when_paint_and_geometry_change() {
    use ruvis::ui::{Affine, Shadow};
    let mut s = Scene::new(120, 60, 1.).unwrap();
    s.set_render_timing(true);
    let parent = s.append(s.root(), at(130., 40.), Visual::Empty).unwrap();
    let mut position = at(-120., 30.);
    position.inset.top = length(0.);
    let leaf = s.append(parent, position.clone(), red()).unwrap();
    s.render().unwrap();
    let step = |s: &mut Scene, x: f32| {
        s.apply(vec![Change::Layout(parent, Box::new(at(x, 40.)))])
            .unwrap();
        s.render().unwrap()
    };
    s.resize(120, 61, 1.).unwrap();
    assert_eq!(s.render().unwrap().culled_roots, 1);
    s.set_overflow_visible(parent, true, true).unwrap();
    step(&mut s, 132.);
    assert_eq!(s.pixels()[15 * 120 + 17], 0xff0000);
    s.set_overflow_visible(parent, false, false).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[15 * 120 + 17], 0xffffff);
    s.resize(120, 62, 1.).unwrap();
    assert_eq!(s.render().unwrap().culled_roots, 1);
    s.set_transform(
        leaf,
        Affine {
            translate: [8., 0.],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(s.render().unwrap().collected, 3);
    s.set_transform(leaf, Affine::default()).unwrap();
    s.set_box_shadows(
        leaf,
        &[Shadow {
            x: 3.,
            color: Ink::Rgb(0x00ff00),
            ..Default::default()
        }],
    )
    .unwrap();
    s.set_outer_outline(leaf, Some((1., Ink::Rgb(0)))).unwrap();
    s.render().unwrap();
    s.resize(120, 63, 1.).unwrap();
    assert_eq!(s.render().unwrap().culled_roots, 0);
    position.inset.left = length(1.);
    s.apply(vec![Change::Layout(leaf, Box::new(position))])
        .unwrap();
    step(&mut s, 0.);
    assert_eq!(s.pixels()[14 * 120 + 4], 0xff0000);
    let old = s.pixels().to_vec();
    s.apply(vec![
        Change::Visual(s.root(), red()),
        Change::Visual(s.root(), Visual::Empty),
    ])
    .unwrap();
    s.render().unwrap();
    assert!(old == s.pixels());
    let mut hidden = at(0., 40.);
    hidden.display = Display::None;
    s.apply(vec![Change::Layout(parent, Box::new(hidden))])
        .unwrap();
    s.render().unwrap();
    assert!(s.bounds(leaf).unwrap().is_none());
    step(&mut s, 0.);
    assert!(old == s.pixels());
}

#[test]
fn clipped_nested_scroll_keeps_its_own_geometry_and_offset() {
    let mut s = Scene::new(180, 80, 1.).unwrap();
    s.set_render_timing(true);
    let root = s.root();
    s.scroll_area(root, 300.).unwrap();
    let mut style = at(0., 100.);
    style.inset.top = length(90.);
    style.size.height = length(60.);
    let row = s.append(root, style, Visual::Empty).unwrap();
    let inner = s.append(row, at(0., 90.), Visual::Empty).unwrap();
    let label = s.append(inner, at(0., 90.), red()).unwrap();
    s.render().unwrap();
    s.scroll_to(root, 1.).unwrap();
    assert_eq!(s.render().unwrap().culled_roots, 1);
    s.scroll_area(inner, 100.).unwrap();
    s.scroll_axes(inner, false, true).unwrap();
    s.render().unwrap();
    let bar = s.scrollbars(inner)[1].unwrap();
    s.scroll_to(root, 2.).unwrap();
    s.scroll_to(inner, 40.).unwrap();
    assert_eq!(s.render().unwrap().collected, 4);
    assert_ne!(s.scrollbars(inner)[1], Some(bar));
    s.scroll_to(inner, 10.).unwrap();
    s.scroll_to(root, 90.).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_range(inner), Some((10., 80.)));
    assert_eq!(s.layout_bounds(label).unwrap().unwrap()[1], 10.);
    assert_eq!(s.pixels()[15 * 180 + 15], 0xff0000);
}

#[test]
fn clipped_structure_and_editor_registration_reopen_the_path() {
    let mut s = Scene::new(100, 50, 1.).unwrap();
    s.set_render_timing(true);
    let parent = s.append(s.root(), at(120., 40.), Visual::Empty).unwrap();
    let row = s.append(parent, at(0., 30.), Visual::Empty).unwrap();
    let child = s.append(row, at(0., 16.), red()).unwrap();
    s.render().unwrap();
    s.resize(101, 50, 1.).unwrap();
    assert_eq!(s.render().unwrap().collected, 2);
    let extra = s.append(row, at(12., 10.), red()).unwrap();
    assert_eq!(s.render().unwrap().collected, 5);
    s.reorder_children(row, &[extra, child]).unwrap();
    assert_eq!(s.render().unwrap().collected, 5);
    s.remove(extra).unwrap();
    assert_eq!(s.render().unwrap().collected, 4);
    s.text_field(child, "Entry", "sample").unwrap();
    for w in [102, 103] {
        s.resize(w, 50, 1.).unwrap();
        assert_eq!(s.render().unwrap().collected, 4);
    }
}

#[test]
fn clip_bounds_tracks_collected_physical_clip_without_layout() {
    for scale in [1, 2] {
        let mut s = Scene::new(100 * scale, 50 * scale, scale as f32).unwrap();
        let h = s.append(s.root(), at(90., 30.), red()).unwrap();
        assert_eq!(s.clip_bounds(h).unwrap(), None);
        s.render().unwrap();
        let clip = s.clip_bounds(h).unwrap().unwrap();
        assert_eq!(clip.edges(), [90, 10, 100, 30].map(|v| v * scale as i32));
        assert_ne!(Some(clip), s.bounds(h).unwrap());
        assert_eq!(
            clip,
            s.display_list().iter().find(|d| d.node == h).unwrap().clip
        );
        s.apply(vec![Change::Layout(h, Box::new(at(110., 30.)))])
            .unwrap();
        assert_eq!(s.clip_bounds(h).unwrap(), Some(clip));
        s.render().unwrap();
        assert_eq!(s.clip_bounds(h).unwrap(), None);
        s.remove(h).unwrap();
        assert!(s.clip_bounds(h).is_err());
    }
}

#[test]
fn transformed_empty_overflow_keeps_outer_clips() {
    use ruvis::ui::{Affine, Role};
    for scale in [1., 1.25, 2.] {
        let render = |width: f32, visible: bool| {
            let mut s = Scene::new((160. * scale) as u32, (100. * scale) as u32, scale).unwrap();
            let outer = s.append(s.root(), at(16., 64.), Visual::Empty).unwrap();
            s.set_transform(
                outer,
                Affine {
                    translate: [8., 0.],
                    ..Default::default()
                },
            )
            .unwrap();
            let mut anchor = at(0., width);
            anchor.inset.top = length(0.);
            let parent = s.append(outer, anchor, Visual::Empty).unwrap();
            s.set_overflow_visible(parent, visible, visible).unwrap();
            let mut pos = at(0., 100.);
            pos.inset.top = length(0.);
            let child = s.append(parent, pos, red()).unwrap();
            s.control(child, "Item", Role::Button).unwrap();
            s.render().unwrap();
            let y = (16. * scale) as i32;
            let x = (40. * scale) as i32;
            assert_eq!(s.hit_test(x, y), visible.then_some(child));
            assert_eq!(s.hit_test((96. * scale) as i32, y), None);
            assert_eq!(
                s.pixels()[y as usize * (160. * scale) as usize + x as usize],
                if visible { 0xff0000 } else { 0xffffff }
            );
            s.pixels().to_vec()
        };
        assert_eq!(render(0., true), render(12., true));
        render(0., false);
    }
}

#[test]
fn collapsed_parent_still_transforms_overflowing_descendants() {
    use ruvis::ui::{Affine, Role};
    for (width, height) in [(0., 40.), (40., 0.), (0., 0.)] {
        let mut s = Scene::new(160, 100, 1.).unwrap();
        let mut style = at(20., width);
        style.size.height = length(height);
        let parent = s.append(s.root(), style, Visual::Empty).unwrap();
        s.set_overflow_visible(parent, true, true).unwrap();
        let h = s.append(parent, at(0., 40.), red()).unwrap();
        s.control(h, "Reset", Role::Button).unwrap();
        for scale in [0.5, 0., 1., 0.5] {
            s.set_transform(
                parent,
                Affine {
                    scale: [scale; 2],
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            if scale == 0. {
                assert_eq!(s.bounds(h).unwrap(), None);
                assert!(s.pixels().iter().all(|p| *p == 0xffffff));
            } else {
                let x = 20. + width * 0.5 * (1. - scale);
                let y = 10. + height * 0.5 * (1. - scale) + 10. * scale;
                let edges = [x, y, x + 40. * scale, y + 20. * scale].map(|v| v as i32);
                assert_eq!(s.bounds(h).unwrap().unwrap().edges(), edges);
                assert_eq!(s.hit_test(edges[0] + 2, edges[1] + 2), Some(h));
                assert_eq!(
                    s.pixels()[(edges[1] as usize + 2) * 160 + edges[0] as usize + 2],
                    0xff0000
                );
            }
        }
    }
}

#[test]
fn reparent_preserves_editor_and_allows_host_blur() {
    use ruvis::ui::Input;
    let mut s = Scene::new(300, 120, 1.).unwrap();
    let root = s.root();
    let a = s.append(root, at(0., 120.), red()).unwrap();
    let b = s.append(root, at(150., 120.), red()).unwrap();
    let before = s.append(b, at(0., 5.), red()).unwrap();
    let mut moved = at(8., 100.);
    moved.inset.top = length(0.);
    let branch = s.append(a, moved, red()).unwrap();
    let field = s.append(branch, at(0., 90.), red()).unwrap();
    s.text_field(field, "Editor", "sample").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(field));
    assert_eq!(s.focused(), Some(field));
    assert_eq!(s.layout_bounds(field).unwrap().unwrap()[0], 8.);
    s.set_editor_selection(field, 1, 4).unwrap();
    let counts = s.lifecycle_counts();
    let foreign = Scene::new(50, 50, 1.).unwrap().root();
    for (x, y) in [
        (root, b),
        (branch, branch),
        (branch, field),
        (branch, foreign),
    ] {
        assert!(s.reparent(x, y).is_err());
        assert_eq!(s.node_parent(branch), Some(a));
    }
    s.reparent(branch, b).unwrap();
    s.render().unwrap();
    assert_eq!(
        s.child_order(b).unwrap().collect::<Vec<_>>(),
        [before, branch]
    );
    assert_eq!(s.child_order(a).unwrap().count(), 0);
    assert_eq!(s.node_parent(field), Some(branch));
    assert_eq!(s.layout_bounds(field).unwrap().unwrap()[0], 158.);
    assert_eq!(s.focused(), Some(field));
    assert_eq!(s.editor(field).unwrap().selected(), "amp");
    assert!(s.blur_if_focused(field).unwrap());
    s.reparent(branch, a).unwrap();
    s.render().unwrap();
    assert_eq!(s.focused(), None);
    assert_eq!(s.editor(field).unwrap().text(), "sample");
    assert_eq!(s.editor(field).unwrap().selection_offsets(), [1, 4]);
    assert_eq!(s.lifecycle_counts(), counts);
    s.remove(branch).unwrap();
    assert!(s.reparent(branch, b).is_err());
}

#[test]
fn repeat_move_order_and_hit() {
    use ruvis::ui::{Input, Role};
    let mut s = Scene::new(400, 120, 1.).unwrap();
    let root = s.root();
    let a = s.append(root, at(0., 120.), red()).unwrap();
    let middle = s.append(root, at(120., 40.), red()).unwrap();
    let b = s.append(root, at(180., 150.), red()).unwrap();
    let existing = s.append(b, at(0., 20.), red()).unwrap();
    let field = s.append(a, at(30., 80.), red()).unwrap();
    s.control(middle, "Middle", Role::Button).unwrap();
    s.control(existing, "Existing", Role::Button).unwrap();
    s.text_field(field, "Draft", "hello").unwrap();
    s.render().unwrap();
    s.set_editor_selection(field, 1, 4).unwrap();
    let counts = s.lifecycle_counts();
    for i in 0..20 {
        let (parent, x, old) = if i % 2 == 0 {
            (b, 215, 35)
        } else {
            (a, 35, 215)
        };
        s.reparent(field, parent).unwrap();
        s.reparent(field, parent).unwrap();
        s.render().unwrap();
        assert_eq!(s.hit_test(x, 24), Some(field));
        assert_ne!(s.hit_test(old, 24), Some(field));
        assert_eq!(s.editor(field).unwrap().selected(), "ell");
        s.dispatch(Input::Focus(middle));
        s.dispatch(Input::Tab(parent == a));
        if parent == b {
            assert_eq!(s.focused(), Some(existing));
            s.dispatch(Input::Tab(false));
        }
        assert_eq!(s.focused(), Some(field));
        s.blur_if_focused(field).unwrap();
        s.set_editor_selection(field, 1, 4).unwrap();
    }
    assert_eq!(counts, s.lifecycle_counts());
    s.reparent(field, b).unwrap();
    s.remove(a).unwrap();
    s.render().unwrap();
    assert_eq!(s.editor(field).unwrap().text(), "hello");
    s.remove(b).unwrap();
    assert!(s.editor(field).is_none());
}

#[test]
fn page_face_changes_preserve_fractional_edges_without_collection() {
    for scale in [1., 1.25, 1.5, 2.] {
        let clear = || Visual::Panel(Ink::Rgba(0), 0.);
        let make = |visual| {
            let mut s = Scene::with_page_grid(180, 100, scale).unwrap();
            s.set_render_timing(true);
            let h = s.append(s.root(), at(3., 27.), visual).unwrap();
            s.append(
                s.root(),
                at(25., 20.),
                Visual::Panel(Ink::Rgba(0x00880088), 0.),
            )
            .unwrap();
            s.render().unwrap();
            (s, h)
        };
        let (mut s, h) = make(clear());
        for paint in [true, false, true] {
            let visual = || if paint { red() } else { clear() };
            s.apply(vec![Change::Visual(h, visual())]).unwrap();
            let stats = s.render().unwrap();
            assert_eq!(stats.layout_passes, 0);
            assert_eq!(stats.collected, 0);
            assert_eq!(s.pixels(), make(visual()).0.pixels());
        }
    }
}

#[test]
fn text_fill_matches_fresh_page_without_recollection() {
    for scale in [1., 1.25, 1.5, 2.] {
        let make = |ink| {
            let mut s = Scene::with_page_grid(180, 100, scale).unwrap();
            s.set_render_timing(true);
            let h = s
                .append(
                    s.root(),
                    at(3., 27.),
                    Visual::Text("A".into(), 12., 400, Ink::Accent),
                )
                .unwrap();
            s.set_text_background(h, ink).unwrap();
            s.render().unwrap();
            (s, h)
        };
        let (mut s, h) = make(None);
        for ink in [Some(Ink::Rgb(0xff0000)), Some(Ink::Rgb(0x00ff00)), None] {
            s.set_text_background(h, ink).unwrap();
            let stats = s.render().unwrap();
            assert_eq!(stats.layout_passes, 0);
            assert_eq!(stats.collected, 0);
            assert_eq!(s.pixels(), make(ink).0.pixels());
        }
    }
}

#[test]
fn stretch_proof_stops_at_horizontal_layout_and_expires_on_resize() {
    use ruvis::ui::TextStyle;
    let label = |v: &str| Visual::Text(v.into(), 14., 400, Ink::Rgb(0));
    for direction in [FlexDirection::Column, FlexDirection::Row] {
        let make = |width, text: &str| {
            let mut s = Scene::with_page_grid(width, 140, 1.25).unwrap();
            s.set_render_timing(true);
            let root = s.root();
            let style = Style {
                display: Display::Flex,
                flex_direction: direction,
                size: Size {
                    width: percent(1.),
                    height: percent(1.),
                },
                ..Default::default()
            };
            s.apply(vec![Change::Layout(root, Box::new(style))])
                .unwrap();
            let block = Style {
                display: Display::Block,
                ..Default::default()
            };
            let wrapper = s.append(root, block.clone(), Visual::Empty).unwrap();
            let h = s.append(wrapper, block, label(text)).unwrap();
            s.set_text_style(
                h,
                TextStyle {
                    wrap: true,
                    ..Default::default()
                },
            )
            .unwrap();
            let tail = s
                .append(
                    root,
                    Style {
                        size: Size {
                            width: length(20.),
                            height: length(6.),
                        },
                        ..Default::default()
                    },
                    red(),
                )
                .unwrap();
            s.render().unwrap();
            (s, h, tail)
        };
        let (mut s, h, tail) = make(300, "A");
        for text in ["short text", "other short text"] {
            s.apply(vec![Change::Visual(h, label(text))]).unwrap();
            let stats = s.render().unwrap();
            assert_eq!(stats.collected == 0, direction == FlexDirection::Column);
            assert_eq!(stats.layout_passes == 0, direction == FlexDirection::Column);
            let (reference, rh, last) = make(300, text);
            assert_eq!(
                s.layout_bounds(h).unwrap(),
                reference.layout_bounds(rh).unwrap()
            );
            assert!(s.pixels() == reference.pixels());
            assert_eq!(
                s.layout_bounds(tail).unwrap(),
                reference.layout_bounds(last).unwrap()
            );
        }
        s.resize(66, 140, 1.25).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == make(66, "other short text").0.pixels());
        s.apply(vec![Change::Visual(
            h,
            label("wrap these words onto many lines"),
        )])
        .unwrap();
        assert!(s.render().unwrap().collected > 0);
        assert_eq!(
            s.pixels(),
            make(66, "wrap these words onto many lines").0.pixels()
        );
    }
}

#[test]
fn auto_labels_respect_floats_and_their_own_scrollbar() {
    use ruvis::ui::TextStyle;
    use ruvis::ui::taffy::{Float, Overflow};
    for float in [Float::None, Float::Left] {
        let label = |v: &str| Visual::Text(v.into(), 14., 400, Ink::Rgb(0));
        let make = |v: &str| {
            let mut s = Scene::with_page_grid(120, 140, 1.).unwrap();
            s.set_render_timing(true);
            let block = Style {
                display: Display::Block,
                ..Default::default()
            };
            s.apply(vec![Change::Layout(
                s.root(),
                Box::new(Style {
                    size: Size {
                        width: length(120.),
                        height: length(140.),
                    },
                    ..block.clone()
                }),
            )])
            .unwrap();
            let mut style = Style {
                float,
                ..block.clone()
            };
            if float == Float::None {
                style.overflow.y = Overflow::Scroll;
                style.scrollbar_width = 40.;
            }
            let h = s.append(s.root(), style, label(v)).unwrap();
            s.set_text_style(
                h,
                TextStyle {
                    wrap: true,
                    ..Default::default()
                },
            )
            .unwrap();
            s.append(
                s.root(),
                Style {
                    size: Size {
                        width: length(30.),
                        height: length(8.),
                    },
                    ..block
                },
                red(),
            )
            .unwrap();
            s.render().unwrap();
            (s, h)
        };
        let (mut s, h) = make("A");
        for v in ["medium words", "short"] {
            s.apply(vec![Change::Visual(h, label(v))]).unwrap();
            assert!(s.render().unwrap().layout_passes > 0);
            let (reference, rh) = make(v);
            assert_eq!(
                s.layout_bounds(h).unwrap(),
                reference.layout_bounds(rh).unwrap()
            );
            assert!(s.pixels() == reference.pixels());
        }
    }
}
