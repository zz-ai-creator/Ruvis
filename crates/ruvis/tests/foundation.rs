#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};
fn size(w: f32, h: f32) -> Style {
    Style {
        size: Size {
            width: length(w),
            height: length(h),
        },
        flex_shrink: 0.,
        ..Default::default()
    }
}
fn host() -> (Scene, Handle) {
    let mut s = Scene::new(160, 100, 1.).unwrap();
    let h = s.append(s.root(), size(160., 100.), Visual::Empty).unwrap();
    (s, h)
}
#[test]
fn coast_snap_and_cancel() {
    let (mut s, h) = host();
    s.scroll_area(h, 500.).unwrap();
    s.render().unwrap();
    let now = Instant::now();
    s.set_clock_time(Some(now));
    let d = Duration::from_secs(1);
    s.fling(h, [0., 350.], [0., 40.], d).unwrap();
    s.tick(now + d / 2);
    assert_eq!(s.scroll_range(h).unwrap().0, 105.);
    s.tick(now + d);
    assert_eq!(s.scroll_range(h).unwrap().0, 120.);
    s.smooth_scroll(h, [0., 360.], [0., 0.], d).unwrap();
    assert!(s.stop_scroll(h));
    assert!(s.deadline().is_none());
}
#[test]
fn chained_wheel_only_passes_unconsumed_distance() {
    let (mut s, h) = host();
    s.scroll_area(h, 500.).unwrap();
    let inside = s.append(h, size(100., 80.), Visual::Empty).unwrap();
    s.scroll_area(inside, 100.).unwrap();
    s.set_scroll_chain(inside, ScrollChain::Remainder).unwrap();
    s.render().unwrap();
    assert!(s.wheel_xy(15, 15, 0., 35.));
    assert_eq!(s.scroll_range(inside).unwrap().0, 20.);
    assert_eq!(s.scroll_range(h).unwrap().0, 15.);
}
#[test]
fn contacts_compete() {
    let mut a = TouchArena::new(3., Duration::from_millis(500)).unwrap();
    let sample = |id, phase, position| Contact {
        id,
        phase,
        position,
        device: PointerDevice::Touch,
        pressure: None,
        tilt: None,
    };
    use PointerPhase::*;
    let z = Duration::ZERO;
    a.feed(sample(1, Start, [0., 0.]), z);
    a.feed(sample(2, Start, [1., 0.]), z);
    let Some(TouchAction::Transform {
        pan,
        scale,
        radians,
        ..
    }) = a.feed(sample(2, Move, [0., 2.]), z)
    else {
        panic!()
    };
    assert_eq!(pan, [-0.5, 1.]);
    assert_eq!(scale, 2.);
    assert_eq!(radians, std::f64::consts::FRAC_PI_2);
    assert!(a.tick(Duration::from_secs(1)).is_none());
    a.feed(sample(2, End, [0., 2.]), z);
    assert_eq!(
        a.feed(sample(1, Move, [1., 1.]), z),
        Some(TouchAction::Pan([1., 1.]))
    );
    assert_eq!(
        a.feed(sample(1, Cancel, [1., 1.]), z),
        Some(TouchAction::Cancel)
    );
    a.feed(sample(1, Start, [0., 0.]), z);
    assert_eq!(
        a.tick(Duration::from_millis(500)),
        Some(TouchAction::Hold([0., 0.]))
    );
    assert!(a.tick(Duration::from_secs(1)).is_none());
}
#[test]
fn timeline_tracks_pause_reverse() {
    let (mut s, h) = host();
    let now = Instant::now();
    let d = Duration::from_secs(1);
    let curve = Curve::Ease(Easing::Linear);
    let pos = Track::new(vec![
        (0., 0., curve),
        (
            0.5,
            12.,
            Curve::Spring {
                decay: 5.,
                frequency: 10.,
            },
        ),
        (1., 10., curve),
    ])
    .unwrap();
    assert_eq!(pos.sample(1.), 10.);
    assert!(pos.sample(0.75).is_finite());
    let seen = Rc::new(Cell::new(0.));
    let record = seen.clone();
    s.set_clock_time(Some(now));
    let id = s
        .timeline(h, d, move |s, h, t| {
            record.set(pos.sample(t));
            s.set_opacity(h, t).unwrap();
            s.set_translate_x_fraction(h, t).unwrap();
        })
        .unwrap();
    s.tick(now + d / 2);
    assert_eq!(seen.get(), 12.);
    s.pause_timeline(id, true).unwrap();
    assert_eq!(s.deadline(), None);
    s.tick(now + d);
    assert_eq!(seen.get(), 12.);
    s.set_clock_time(Some(now + d));
    s.reverse_timeline(id).unwrap();
    s.pause_timeline(id, false).unwrap();
    s.tick(now + d + d / 4);
    assert_eq!(seen.get(), 6.);
    s.tick(now + d + d / 2);
    assert_eq!(seen.get(), 0.);
    assert!(s.deadline().is_none());
}
fn solid(color: u32) -> LayerFill {
    LayerFill {
        field: Field::Solid(Ink::Rgb(color)),
        stops: vec![],
    }
}
#[test]
fn stacked_fields_and_mask() {
    let (mut s, h) = host();
    let gradient = LayerFill {
        field: Field::Radial {
            center: [0.5, 0.5],
            radii: [0.4, 0.4],
        },
        stops: vec![
            (0., Ink::Rgb(0xff0000)),
            (0.1, Ink::Rgb(0xff0000)),
            (1., Ink::Rgba(0)),
        ],
    };
    let mut style = LayerStyle {
        backgrounds: vec![solid(0x0000ff), gradient.clone()],
        ..Default::default()
    };
    s.set_layer_style(h, Some(style.clone())).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[0], 0xff);
    assert_eq!(s.pixels()[50 * 160 + 80], 0xff0000);
    style.mask = Some(gradient);
    s.set_layer_style(h, Some(style.clone())).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[0], 0xffffff);
    style.mask = None;
    style.backgrounds[1].field = Field::Conic {
        center: [0.5, 0.5],
        turns: 0.,
    };
    s.set_layer_style(h, Some(style)).unwrap();
    s.render().unwrap();
    assert_ne!(s.pixels()[50 * 160 + 120], s.pixels()[49 * 160 + 120]);
    s.set_layer_style(h, None).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[0], 0xffffff);
}
#[test]
fn compact_shadow_samples_gaussian_alpha_before_tint() {
    let (mut s, h) = host();
    let mut child = size(24., 24.);
    child.position = Position::Absolute;
    child.inset.left = length(36.);
    child.inset.top = length(36.);
    s.append(h, child, Visual::Panel(Ink::Rgb(0x204060), 0.))
        .unwrap();
    s.set_layer_style(
        h,
        Some(LayerStyle {
            filters: vec![Effect::Shadow([24., 0.], 8., Ink::Rgb(0))],
            ..Default::default()
        }),
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[48 * 160 + 48], 0x204060);
    for (i, v) in [
        7u32, 13, 21, 33, 48, 67, 90, 114, 140, 164, 187, 206, 221, 233, 241, 247, 250, 252, 253,
    ]
    .into_iter()
    .enumerate()
    {
        let p = s.pixels()[48 * 160 + 76 + i];
        assert!((p & 255).abs_diff(v) <= 4, "{i} {p:x}");
    }
}

#[test]
fn subtree_filters_follow_changes() {
    let (mut s, h) = host();
    let child = s
        .append(h, size(16., 16.), Visual::Panel(Ink::Rgb(0), 0.))
        .unwrap();
    let style = LayerStyle {
        filters: vec![
            Effect::Shadow([20., 0.], 0., Ink::Rgb(0xff0000)),
            Effect::Shadow([20., 0.], 0., Ink::Rgb(0x00ff00)),
        ],
        ..Default::default()
    };
    s.set_layer_style(h, Some(style)).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[8 * 160 + 25], 0xff0000);
    assert_eq!(s.pixels()[8 * 160 + 45], 0x00ff00);
    s.remove(child).unwrap();
    s.render().unwrap();
    assert!(s.pixels().iter().all(|p| *p == 0xffffff));
}
#[test]
fn dynamic_cells_preserve_slots_and_reveal() {
    let (mut s, h) = host();
    let n = Rc::new(Cell::new(0));
    let count = n.clone();
    s.virtual_cells(
        h,
        "Table",
        VirtualGrid::new(1000000, 10, 20., 40.).unwrap(),
        |[r, c]| format!("{r}:{c}"),
        move |s, root, _| {
            count.set(count.get() + 1);
            let item = s.append(root, size(10., 10.), Visual::Panel(Ink::Rgb(0x123456), 0.))?;
            s.control(item, "Open", Role::Button)?;
            Ok(())
        },
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(n.get(), 20);
    assert_eq!(s.pixels()[2 * 160 + 2], 0x123456);
    let first = s.grid_cell(h, [1, 1]);
    s.resize_grid_track(h, 0, 1, 24.).unwrap();
    s.render().unwrap();
    assert_eq!(first, s.grid_cell(h, [1, 1]));
    let (_, name) = s.request_accessible_cell(h, [999999, 9]).unwrap();
    assert_eq!(name, "999999:9");
    s.render().unwrap();
    assert!(s.grid_cell(h, [999999, 9]).is_some());
    assert!(n.get() < 60);
}
#[test]
fn grapheme_boxes_and_wrapping() {
    let (mut s, h) = host();
    s.text_area(
        h,
        "Text",
        "a\u{301}bc def ghi jkl mno pqr stu vwx yz abc def ghi",
    )
    .unwrap();
    s.set_editor_selection(h, 0, 0).unwrap();
    s.render().unwrap();
    let boxes = s.accessible_text_boxes(h).unwrap();
    assert!(boxes.len() > 4);
    assert_eq!(boxes[1].0, 3);
    assert!(s.move_visual_line(h, true, true).unwrap());
    assert!(!s.editor(h).unwrap().selected().is_empty());
    s.set_accessibility_hidden(h, true).unwrap();
    assert!(s.accessible_text_boxes(h).is_none());
}

#[test]
fn captured_hold_uses_scene_clock() {
    let (mut s, h) = host();
    let now = Instant::now();
    s.set_clock_time(Some(now));
    let count = Rc::new(Cell::new(0));
    let hit = count.clone();
    let delay = Duration::from_millis(500);
    s.on_touch_gesture(h, TouchArena::new(4., delay).unwrap(), move |_| {
        hit.set(hit.get() + 1)
    })
    .unwrap();
    s.render().unwrap();
    s.dispatch_contact(Contact {
        id: 1,
        device: PointerDevice::Touch,
        phase: PointerPhase::Start,
        position: [4., 4.],
        pressure: None,
        tilt: None,
    })
    .unwrap();
    assert_eq!(s.deadline(), Some(now + delay));
    s.tick(now + delay);
    assert_eq!(count.get(), 1);
    s.remove(h).unwrap();
    assert!(s.deadline().is_none());
}
#[test]
fn filtered_backdrop_and_group_alpha() {
    let (mut s, h) = host();
    s.append(h, size(80., 100.), Visual::Panel(Ink::Rgb(0), 0.))
        .unwrap();
    let mut style = size(160., 100.);
    style.position = Position::Absolute;
    let overlay = s.append(h, style, Visual::Empty).unwrap();
    s.set_layer_style(
        overlay,
        Some(LayerStyle {
            backdrop_blur: 3.,
            ..Default::default()
        }),
    )
    .unwrap();
    s.render().unwrap();
    let sample = 160 * 50 + 80;
    assert!((1..255).contains(&(s.pixels()[sample] & 255)));
    s.set_layer_style(
        overlay,
        Some(LayerStyle {
            backgrounds: vec![solid(0xff0000)],
            blend: BlendMode::Multiply,
            ..Default::default()
        }),
    )
    .unwrap();
    s.set_opacity(overlay, 0.5).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[sample - 10], 0);
    assert_eq!(s.pixels()[sample + 10], 0xff8080);
}

#[test]
fn text_geometry_excludes_protected_and_stale_content() {
    let (mut s, h) = host();
    s.text_field(h, "Field", "word").unwrap();
    s.render().unwrap();
    assert_eq!(s.accessible_text_boxes(h).unwrap().len(), 4);
    s.reconcile_editor(h, "a").unwrap();
    assert!(s.accessible_text_boxes(h).unwrap().is_empty());
    s.render().unwrap();
    assert_eq!(s.accessible_text_boxes(h).unwrap().len(), 1);
    s.set_password(h, true).unwrap();
    s.render().unwrap();
    assert!(s.accessible_text_boxes(h).is_none());
    assert!(s.move_visual_line(h, true, false).is_err());
}
#[test]
fn contained_wheel_stops_at_inner_boundary() {
    let (mut s, h) = host();
    s.scroll_area(h, 500.).unwrap();
    let child = s.append(h, size(100., 80.), Visual::Empty).unwrap();
    s.scroll_area(child, 100.).unwrap();
    s.set_scroll_chain(child, ScrollChain::Contain).unwrap();
    s.render().unwrap();
    for _ in 0..2 {
        s.wheel_xy(10, 10, 0., 35.);
    }
    assert_eq!(s.scroll_range(child).unwrap().0, 20.);
    assert_eq!(s.scroll_range(h).unwrap().0, 0.);
}
