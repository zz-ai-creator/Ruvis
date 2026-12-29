#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
fn add(s: &mut Scene, visual: Visual, h: Handle, [x, y, w, b]: [f32; 4]) -> Handle {
    s.append(
        h,
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: length(x),
                top: length(y),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(w),
                height: length(b),
            },
            ..Default::default()
        },
        visual,
    )
    .unwrap()
}

fn panel(c: u32) -> Visual {
    Visual::Panel(Ink::Rgb(c), 0.)
}
#[test]
fn visibility_and_keyboard_order() {
    let mut s = Scene::new(100, 100, 1.).unwrap();
    let root = s.root();
    let a = add(&mut s, panel(0xff0000), root, [0., 0., 60., 60.]);
    let z = add(&mut s, Visual::Empty, a, [2., 2., 0., 0.]);
    let b = add(&mut s, panel(0x00ff00), a, [10., 10., 20., 20.]);
    s.control(z, "Zero", Role::Button).unwrap();
    s.control(b, "B", Role::Button).unwrap();
    s.render().unwrap();
    let initial = s.pixels().to_vec();
    assert_eq!(s.hit_test(2, 2), None);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(z));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(b));
    s.set_visibility(a, Some(false)).unwrap();
    s.render().unwrap();
    assert!(s.accessibility_hidden(b));
    assert!(s.focused().is_none());
    assert_eq!(s.hit_test(12, 12), None);
    assert_eq!(s.pixels()[1212], initial[9999]);
    s.set_visibility(b, Some(true)).unwrap();
    s.render().unwrap();
    assert!(!s.accessibility_hidden(b));
    assert_eq!(s.hit_test(12, 12), Some(b));
    assert_eq!(s.pixels()[1212], 0x00ff00);
    s.set_visibility(a, None).unwrap();
    s.set_visibility(b, None).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels(), initial);
    s.set_disabled(z, true).unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(b));
}
#[test]
fn boxed_text_and_overflow() {
    for k in [1., 1.25, 2.] {
        let w = (100. * k) as usize;
        let mut s = Scene::new(w as u32, w as u32, k).unwrap();
        let root = s.root();
        let h = add(
            &mut s,
            Visual::Text("".into(), 14., 400, Ink::Rgb(0)),
            root,
            [20., 20., 40., 40.],
        );
        s.set_overflow_visible(h, true, true).unwrap();
        s.render().unwrap();
        let initial = s.pixels().to_vec();
        let bounds = s.layout_bounds(h).unwrap();
        for layer in [false, true] {
            if layer {
                s.set_layer_style(
                    h,
                    Some(LayerStyle {
                        backgrounds: vec![LayerFill {
                            field: Field::Solid(Ink::Rgb(255)),
                            stops: vec![],
                        }],
                        ..Default::default()
                    }),
                )
                .unwrap();
            } else {
                s.set_text_background(h, Some(Ink::Rgb(255))).unwrap();
            }
            s.render().unwrap();
            for (i, &px) in s.pixels().iter().enumerate() {
                let range = w / 5..3 * w / 5;
                assert_eq!(
                    px,
                    if range.contains(&(i % w)) && range.contains(&(i / w)) {
                        255
                    } else {
                        initial[i]
                    },
                    "{i} {layer}"
                );
            }
            assert_eq!(s.layout_bounds(h).unwrap(), bounds);
            s.set_layer_style(h, None).unwrap();
            s.set_text_background(h, None).unwrap();
            s.render().unwrap();
            assert_eq!(s.pixels(), initial);
        }
    }
}
#[test]
fn square_spread() {
    let mut s = Scene::new(120, 80, 1.).unwrap();
    let r = s.root();
    let h = add(&mut s, panel(0xffffff), r, [12., 12., 96., 48.]);
    s.set_decoration(
        h,
        Decoration {
            shadow: Some(Shadow {
                spread: 4.,
                color: Ink::Rgb(0x195db1),
                ..Default::default()
            }),
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(
        s.pixels().iter().filter(|&&p| p == 0x195db1).count(),
        104 * 56 - 96 * 48
    );
}
#[test]
fn wheel_policy_and_boundary_feedback() {
    let mut s = Scene::new(100, 100, 1.).unwrap();
    let r = s.root();
    let a = add(&mut s, Visual::Empty, r, [0., 0., 100., 100.]);
    let b = add(&mut s, Visual::Empty, a, [0., 0., 80., 80.]);
    s.scroll_area(a, 500.).unwrap();
    s.scroll_area(b, 100.).unwrap();
    s.set_scroll_chain_axes(b, [ScrollChain::Contain, ScrollChain::Remainder])
        .unwrap();
    s.set_scroll_feedback(b, [false, true]).unwrap();
    s.render().unwrap();
    assert!(s.wheel_xy(10, 10, 5., 35.));
    assert_eq!(s.scroll_range(a).unwrap().0, 15.);
    assert_eq!(s.take_scroll_boundary(b).unwrap(), [0., 15.]);
    assert_eq!(s.take_scroll_boundary(b).unwrap(), [0.; 2]);
    s.set_scroll_chain_axes(b, [ScrollChain::Edge, ScrollChain::Contain])
        .unwrap();
    s.wheel_xy(10, 10, 5., 35.);
    assert_eq!(s.scroll_range(a).unwrap().0, 15.);
}

#[cfg(windows)]
#[test]
fn normal_line_height_and_translucent_hint() {
    let mut s = Scene::new(320, 160, 1.).unwrap();
    let r = s.root();
    let h = s
        .append(
            r,
            Style {
                size: Size {
                    width: length(260.),
                    height: length(68.),
                },
                padding: Rect::length(8.),
                ..Default::default()
            },
            panel(0xffffff),
        )
        .unwrap();
    s.text_field(h, "Field", "").unwrap();
    s.set_editor_layout_padding(h, true).unwrap();
    s.set_editor_font(h, 36., 700).unwrap();
    s.set_editor_subpixel(h, true).unwrap();
    s.set_text_style(
        h,
        TextStyle {
            families: vec!["Arial".into()],
            ..Default::default()
        },
    )
    .unwrap();
    s.set_editor_placeholder(h, Some("MMMM".into()), Ink::Rgba(0x0000ff80))
        .unwrap();
    s.render().unwrap();
    // Arial Bold, browser reference for the first diagonal and top row.
    let sample = |x: usize, y: usize| s.pixels()[y * 320 + x];
    assert_eq!(sample(20, 25), 0xfdfdff);
    assert_eq!(sample(20, 27), 0xddddff);
    let rows: Vec<_> = s
        .pixels()
        .chunks_exact(320)
        .enumerate()
        .filter_map(|(i, row)| row[20..120].iter().any(|&v| v != 0xffffff).then_some(i))
        .collect();
    assert_eq!(rows, (20..46).collect::<Vec<_>>());
}

#[test]
fn mixed_radius_stroke_rotates_with_the_corner() {
    let mut s = Scene::new(200, 180, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                position: Position::Absolute,
                inset: Rect::length(8.),
                size: Size {
                    width: length(120.),
                    height: length(48.),
                },
                border: Rect::length(4.),
                ..Default::default()
            },
            Visual::Panel(Ink::Rgba(0), 0.),
        )
        .unwrap();
    for i in 0..4 {
        let mut radii = [0.; 4];
        radii[i] = 16.;
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgb(0x195db1)),
                radii,
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        // Chromium reference for the centerline stroke, including a bevel join.
        for (x, y, expected) in [
            (11, 0, 0xb3cae6),
            (0, 11, 0xb3cae5),
            (10, 1, 0x195db1),
            (15, 0, 0x2263b4),
        ] {
            let (x, y) = match i {
                0 => (8 + x, 8 + y),
                1 => (127 - y, 8 + x),
                2 => (127 - x, 55 - y),
                _ => (8 + y, 55 - x),
            };
            assert_eq!(s.pixels()[y * 200 + x], expected);
        }
    }
}
#[test]
fn overflow_keeps_child_outside_background() {
    let mut s = Scene::new(100, 100, 1.).unwrap();
    let r = s.root();
    let h = add(&mut s, Visual::Empty, r, [10., 10., 40., 40.]);
    s.set_overflow_visible(h, true, true).unwrap();
    add(&mut s, panel(0x123456), h, [50., 0., 20., 20.]);
    s.set_layer_style(
        h,
        Some(LayerStyle {
            backgrounds: vec![LayerFill {
                field: Field::Solid(Ink::Rgb(255)),
                stops: vec![],
            }],
            ..Default::default()
        }),
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[2020], 255);
    assert_eq!(s.pixels()[2055], 0xffffff);
    assert_eq!(s.pixels()[2065], 0x123456);
}

#[cfg(all(feature = "skia-gpu", windows))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn skia_gpu_box_composition() {
    let mut s = Scene::new(200, 180, 1.).unwrap();
    let r = s.root();
    let h = s
        .append(
            r,
            Style {
                position: Position::Absolute,
                inset: Rect::length(8.),
                size: Size {
                    width: length(120.),
                    height: length(48.),
                },
                border: Rect::length(4.),
                ..Default::default()
            },
            Visual::Panel(Ink::Rgba(0), 0.),
        )
        .unwrap();
    s.set_decoration(
        h,
        Decoration {
            border: Some(Ink::Rgb(0x195db1)),
            radii: [16., 0., 16., 16.],
            ..Default::default()
        },
    )
    .unwrap();
    let label = add(
        &mut s,
        Visual::Text("".into(), 12., 400, Ink::Rgb(0)),
        r,
        [10., 80., 40., 40.],
    );
    s.set_text_background(label, Some(Ink::Rgb(0xff0000)))
        .unwrap();
    let shadow = add(&mut s, panel(0xffffff), r, [100., 80., 40., 40.]);
    s.set_decoration(
        shadow,
        Decoration {
            shadow: Some(Shadow {
                spread: 4.,
                color: Ink::Rgb(0x195db1),
                ..Default::default()
            }),
            ..Default::default()
        },
    )
    .unwrap();
    for flag in [None, Some(false), Some(true)] {
        s.set_visibility(h, flag).unwrap();
        s.render().unwrap();
        let cpu = s.pixels().to_vec();
        let stats = s.render_skia_gpu().unwrap();
        println!("{:?}", stats.gpu_renderer);
        assert!(stats.gpu_renderer.is_some());
        assert_eq!(
            s.pixels()
                .iter()
                .zip(cpu)
                .filter(|(a, b)| **a != *b)
                .count(),
            0
        );
    }
}
