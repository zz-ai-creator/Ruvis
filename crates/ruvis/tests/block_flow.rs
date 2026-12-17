#![cfg(feature = "ui")]
use ruvis::ui::{
    taffy::{self, Clear, Float, TextAlign, prelude::*},
    *,
};

fn sized(w: f32, h: f32) -> Style {
    Style {
        size: Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    }
}

fn edges(s: &Scene, h: Handle) -> [i32; 4] {
    s.bounds(h).unwrap().unwrap().edges()
}

fn update(s: &mut Scene, h: Handle, style: Style) {
    s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
    s.render().unwrap();
}

#[test]
fn opposing_floats_clear_independently_after_relayout() {
    assert!(CAPABILITIES.contains(&("block-flow", 1)));
    for k in [1, 2] {
        let mut s = Scene::new(200 * k, 120 * k, k as f32).unwrap();
        let parent = s
            .append(
                s.root(),
                Style {
                    display: Display::Block,
                    ..sized(200., 120.)
                },
                Visual::Empty,
            )
            .unwrap();
        let mut add = |w, h, float| {
            s.append(
                parent,
                Style {
                    display: Display::Block,
                    float,
                    ..sized(w, h)
                },
                Visual::Panel(Ink::Rgb(0xaa0000), 0.),
            )
            .unwrap()
        };
        let left = add(40., 20., Float::Left);
        let right = add(60., 48., Float::Right);
        let next = add(200., 12., Float::None);
        for (clear, y) in [
            (Clear::Both, 48),
            (Clear::Left, 20),
            (Clear::Right, 48),
            (Clear::None, 0),
        ] {
            update(
                &mut s,
                next,
                Style {
                    display: Display::Block,
                    clear,
                    ..sized(200., 12.)
                },
            );
            let scaled = |r: [i32; 4]| r.map(|v| v * k as i32);
            assert_eq!(edges(&s, left), scaled([0, 0, 40, 20]));
            assert_eq!(edges(&s, right), scaled([140, 0, 200, 48]));
            assert_eq!(edges(&s, next), scaled([0, y, 200, y + 12]));
        }
    }
}

#[test]
fn legacy_alignment_is_physical_and_auto_follows_direction() {
    let mut s = Scene::new(160, 80, 1.).unwrap();
    let parent = s.append(s.root(), sized(160., 80.), Visual::Empty).unwrap();
    let child = s
        .append(
            parent,
            Style {
                display: Display::Block,
                ..sized(40., 20.)
            },
            Visual::Empty,
        )
        .unwrap();
    for (direction, start) in [(taffy::Direction::Ltr, 0), (taffy::Direction::Rtl, 120)] {
        for (text_align, x) in [
            (TextAlign::LegacyLeft, 0),
            (TextAlign::LegacyCenter, 60),
            (TextAlign::LegacyRight, 120),
            (TextAlign::Auto, start),
        ] {
            update(
                &mut s,
                parent,
                Style {
                    display: Display::Block,
                    direction,
                    text_align,
                    ..sized(160., 80.)
                },
            );
            assert_eq!(edges(&s, child), [x, 0, x + 40, 20]);
        }
    }
}

#[test]
fn balanced_lines_use_a_minimum_and_reverse_the_cross_axis() {
    assert!(CAPABILITIES.contains(&("flex-balance", 1)));
    let mut s = Scene::new(200, 80, 1.).unwrap();
    let parent = s.append(s.root(), sized(200., 80.), Visual::Empty).unwrap();
    let children: Vec<_> = (0..4)
        .map(|_| s.append(parent, sized(40., 20.), Visual::Empty).unwrap())
        .collect();
    for (flex_wrap, flex_line_count, width, ys) in [
        (FlexWrap::Balance, 2, 200., [0, 0, 40, 40]),
        // Each 40px line places its 20px item at the reversed cross start.
        (FlexWrap::BalanceReverse, 2, 200., [60, 60, 20, 20]),
        (FlexWrap::Wrap, 1, 120., [0, 0, 0, 40]),
        (FlexWrap::Balance, 1, 120., [0, 0, 40, 40]),
        (FlexWrap::Balance, 1, 200., [0, 0, 0, 0]),
        (FlexWrap::Balance, 2, 60., [0, 20, 40, 60]),
        (FlexWrap::NoWrap, 2, 200., [0, 0, 0, 0]),
    ] {
        update(
            &mut s,
            parent,
            Style {
                flex_wrap,
                flex_line_count,
                ..sized(width, 80.)
            },
        );
        assert_eq!(
            children
                .iter()
                .map(|&h| edges(&s, h)[1])
                .collect::<Vec<_>>(),
            ys
        );
    }
}

#[test]
fn invalid_line_count_rejects_the_whole_batch() {
    let mut s = Scene::new(80, 80, 1.).unwrap();
    let invalid = Style {
        flex_line_count: 0,
        ..Default::default()
    };
    assert_eq!(
        s.append(s.root(), invalid.clone(), Visual::Empty),
        Err(Error::Invalid)
    );
    let h = s.append(s.root(), sized(20., 20.), Visual::Empty).unwrap();
    assert_eq!(
        s.apply(vec![
            Change::Layout(h, Box::new(sized(30., 30.))),
            Change::Layout(h, Box::new(invalid))
        ]),
        Err(Error::Invalid)
    );
    s.render().unwrap();
    assert_eq!(edges(&s, h), [0, 0, 20, 20]);
}

/// The first two lines must avoid the float. Later lines regain the full width.
#[test]
fn wrapped_labels_reflow_beside_floats_and_after_updates() {
    let mut s = Scene::new(200, 160, 1.).unwrap();
    let parent = s
        .append(
            s.root(),
            Style {
                display: Display::Block,
                ..sized(200., 160.)
            },
            Visual::Empty,
        )
        .unwrap();
    let float = s
        .append(
            parent,
            Style {
                float: Float::Left,
                display: Display::Block,
                ..sized(80., 30.)
            },
            Visual::Empty,
        )
        .unwrap();
    let text = s
        .append(
            parent,
            Style {
                display: Display::Block,
                ..Default::default()
            },
            Visual::Text(
                "Shaped text needs a line interval beside a float and the full width below it."
                    .into(),
                16.,
                400,
                Ink::Rgb(0),
            ),
        )
        .unwrap();
    s.set_text_style(
        text,
        TextStyle {
            wrap: true,
            line_height: Some(20.),
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(edges(&s, float), [0, 0, 80, 30]);
    let [l, t, r, b] = edges(&s, text);
    let metrics = s.text_metrics(text, Some((r - l) as f32)).unwrap();
    assert!(metrics.height > 20.);
    assert_eq!(b - t, metrics.height.ceil() as i32);
    let first_ink = |s: &Scene, y: usize| {
        (0..200)
            .find(|x| (y..y + 20).any(|row| s.pixels()[row * 200 + x] != 0xffffff))
            .unwrap()
    };
    assert!(first_ink(&s, 0) >= 80 && first_ink(&s, 20) >= 80);
    assert!(first_ink(&s, 40) < 80);
    s.apply(vec![Change::Visual(
        text,
        Visual::Text("Short".into(), 16., 400, Ink::Rgb(0)),
    )])
    .unwrap();
    s.render().unwrap();
    assert_eq!(edges(&s, text), [0, 0, 200, 20]);
    update(
        &mut s,
        float,
        Style {
            float: Float::Right,
            display: Display::Block,
            ..sized(80., 30.)
        },
    );
    assert!(first_ink(&s, 0) < 80);
    update(
        &mut s,
        float,
        Style {
            float: Float::Left,
            display: Display::Block,
            ..sized(200., 40.)
        },
    );
    assert_eq!(edges(&s, text), [0, 0, 200, 60]);
    assert!(s.pixels()[..40 * 200].iter().all(|p| *p == 0xffffff));
    s.remove(float).unwrap();
    s.render().unwrap();
    assert_eq!(edges(&s, text), [0, 0, 200, 20]);
}

#[test]
fn inline_advances_accumulate_before_edge_snapping() {
    for scale in [1., 2.] {
        let mut s = Scene::new((1400. * scale) as u32, (80. * scale) as u32, scale).unwrap();
        let mut labels = Vec::new();
        for i in 0..12 {
            let h = s
                .append(
                    s.root(),
                    Style {
                        flex_shrink: 0.,
                        ..Default::default()
                    },
                    Visual::Text(format!("Item {i}"), 14., 400, Ink::Rgb(0)),
                )
                .unwrap();
            if i % 2 == 0 {
                s.set_text_style(
                    h,
                    TextStyle {
                        line_height: Some(20.),
                        ..Default::default()
                    },
                )
                .unwrap();
            }
            labels.push(h);
        }
        s.render().unwrap();
        let mut x = 0f32;
        for h in labels {
            let [l, _, r, _] = edges(&s, h);
            assert_eq!(l, (x.round() * scale) as i32);
            let [left, _, width, _] = s.layout_bounds(h).unwrap().unwrap();
            assert!((left - x).abs() < 0.001);
            let advance = s.text_metrics(h, None).unwrap().width;
            assert!(width >= advance && width - advance < 1. / 64.);
            assert_eq!((width * 64.).fract(), 0.);
            x += width;
            assert_eq!(r, (x.round() * scale) as i32);
        }
    }
}
