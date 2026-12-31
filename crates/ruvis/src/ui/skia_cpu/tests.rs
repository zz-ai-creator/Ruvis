//! Exercise public and retained paths against the Skia backend.
//! No software edge evaluator or synthetic glyph cache lives in these tests.
use super::*;

#[test]
fn compact_shadows_match_rectangular_and_rounded_profiles() {
    use taffy::prelude::{Position, auto, length};
    let panel = |scale, radius| {
        let mut scene = Scene::with_page_grid(400, 320, scale).unwrap();
        let style = |x, w, h| Style {
            position: Position::Absolute,
            inset: taffy::Rect {
                left: length(x),
                top: length(x),
                right: auto(),
                bottom: auto(),
            },
            size: taffy::Size {
                width: length(w),
                height: length(h),
            },
            ..Default::default()
        };
        let white = Visual::Panel(Ink::Rgb(0xffffff), 0.);
        let root = scene
            .append(scene.root(), style(0., 400., 320.), white)
            .unwrap();
        let id = scene
            .append(
                root,
                style(32., 80., 64.),
                Visual::Panel(Ink::Rgb(0xffffff), radius),
            )
            .unwrap();
        (scene, id)
    };
    // Rectangular caster, device sigma 1.5. Sample from outside the
    // bottom left corner through the straight edge, against Chromium.
    let (mut scene, id) = panel(1., 0.);
    scene
        .set_box_shadows(
            id,
            &[Shadow {
                blur: 3.,
                color: Ink::Rgb(0),
                ..Default::default()
            }],
        )
        .unwrap();
    scene.render().unwrap();
    for (dy, row) in [
        [1, 5, 15, 35, 59, 79, 90, 94],
        [0, 2, 7, 15, 26, 34, 39, 41],
        [0, 1, 2, 5, 8, 10, 12, 12],
        [0, 0, 0, 1, 1, 2, 2, 2],
    ]
    .into_iter()
    .enumerate()
    {
        for (dx, expected) in row.into_iter().enumerate() {
            assert_eq!(
                255 - (scene.pixels()[(96 + dy) * 400 + 28 + dx] & 255),
                expected,
                "{dx},{dy}"
            );
        }
    }
    // Isolated Chromium 159 renders, black on white. Measure outward
    // from the left edge through the blur tail, away from all corners.
    for (scale, expected) in [
        (1., [76, 15, 1, 0]),
        (1.25, [87, 28, 5, 0]),
        (1.5, [94, 39, 11, 2]),
        (2., [102, 57, 26, 10]),
    ] {
        let (mut s, id) = panel(scale, 4.);
        let shadow = Shadow {
            blur: 2.,
            color: Ink::Rgb(0),
            ..Default::default()
        };
        s.set_box_shadows(id, &[shadow]).unwrap();
        s.render().unwrap();
        let x = (32. * scale) as usize;
        let y = (64. * scale) as usize;
        for (i, value) in expected.into_iter().enumerate() {
            let a = 255 - (s.pixels()[y * 400 + x - i - 1] & 255);
            assert!(
                a.abs_diff(value) <= 2,
                "scale {scale}, sample {i}: {a} vs {value}"
            );
        }
        let (mut full, other) = panel(scale, 4.);
        let layers = [
            Shadow {
                color: Ink::Rgba(0x80316090),
                ..shadow
            },
            Shadow {
                blur: 16.,
                y: 8.,
                color: Ink::Rgba(0x40906030),
                ..shadow
            },
        ];
        s.set_box_shadows(id, &layers).unwrap();
        full.set_box_shadows(other, &layers).unwrap();
        s.render().unwrap();
        full.render().unwrap();
        assert!(s.pixels() == full.pixels());
    }
}

#[test]
fn sharp_rounded_shadow_matches_its_expanded_silhouette() {
    use taffy::prelude::{Position, auto, length};
    for scale in [1., 1.25, 1.5, 2.] {
        let mut s = Scene::with_page_grid(320, 160, scale).unwrap();
        let style = |x: f32, y: f32, size: f32| Style {
            position: Position::Absolute,
            inset: taffy::Rect {
                left: length(x),
                top: length(y),
                right: auto(),
                bottom: auto(),
            },
            size: taffy::Size {
                width: length(size),
                height: length(size),
            },
            ..Default::default()
        };
        for (size, radius, spread) in [(16., 8., 2.), (32., 16., 4.), (40., 8., 4.), (56., 28., 1.)]
        {
            let panel = s
                .append(
                    s.root(),
                    style(12., 12., size),
                    Visual::Panel(Ink::Rgb(0), radius),
                )
                .unwrap();
            s.set_box_shadows(
                panel,
                &[Shadow {
                    spread,
                    color: Ink::Rgb(0),
                    ..Default::default()
                }],
            )
            .unwrap();
            let solid = s
                .append(
                    s.root(),
                    style(92. - spread, 12. - spread, size + 2. * spread),
                    Visual::Panel(Ink::Rgb(0), radius + spread),
                )
                .unwrap();
            s.render().unwrap();
            let span = (80. * scale) as usize;
            for (y, row) in s
                .pixels()
                .as_chunks::<320>()
                .0
                .iter()
                .take(span)
                .enumerate()
            {
                for x in 0..span {
                    assert_eq!(
                        row[x],
                        row[x + span],
                        "scale {scale} size {size} x {x} y {y}"
                    );
                }
            }
            s.remove(panel).unwrap();
            s.remove(solid).unwrap();
        }
    }
}

#[test]
fn single_sided_borders_preserve_subpixel_coverage_at_coincident_insets() {
    use taffy::prelude::{Position, auto, length};
    for radius in [0., 2., 4.] {
        for height in [2., 4.] {
            for colors in [false, true] {
                let mut s = Scene::with_page_grid(160, 96, 1.25).unwrap();
                let style = Style {
                    position: Position::Absolute,
                    inset: taffy::Rect {
                        left: length(4.),
                        top: length(24. - height),
                        right: auto(),
                        bottom: auto(),
                    },
                    size: taffy::Size {
                        width: length(100.),
                        height: length(height),
                    },
                    border: taffy::Rect {
                        bottom: length(2.),
                        ..taffy::Rect::length(0.)
                    },
                    ..Default::default()
                };
                let h = s
                    .append(s.root(), style, Visual::Panel(Ink::Rgba(0), 0.))
                    .unwrap();
                s.set_decoration(
                    h,
                    Decoration {
                        border: Some(Ink::Rgb(0)),
                        radii: [0., 0., radius, radius],
                        ..Default::default()
                    },
                )
                .unwrap();
                if colors {
                    s.set_border_colors(
                        h,
                        Some([
                            Ink::Rgb(0xff0000),
                            Ink::Rgb(0),
                            Ink::Rgb(0),
                            Ink::Rgb(0xffffff),
                        ]),
                    )
                    .unwrap();
                }
                for clipped in [false, true] {
                    s.set_clip_inset(
                        h,
                        clipped.then_some([
                            MotionLength {
                                fraction: 1.,
                                px: -2.,
                            },
                            MotionLength::px(0.),
                            MotionLength::px(0.),
                            MotionLength::px(0.),
                        ]),
                    )
                    .unwrap();
                    s.render().unwrap();
                    let expected = if clipped && height > 2. && radius > 0. {
                        191u8
                    } else {
                        127
                    };
                    let sample = |y: usize| (s.pixels()[y * 160 + 50] & 255) as u8;
                    if colors && height == 4. && radius == 4. {
                        // The bottom rim extends up the left arc above
                        // the straight strip until the inset clips it.
                        assert_eq!(s.pixels()[26 * 160 + 5] == 0xffffff, clipped);
                    }
                    assert!(
                        sample(27).abs_diff(expected) <= 1,
                        "radius={radius} height={height} colors={colors} clipped={clipped}: {}",
                        sample(27)
                    );
                    assert_eq!(
                        [sample(26), sample(28), sample(29), sample(30)],
                        [255, 0, 0, 255]
                    );
                    let first = s.pixels().to_vec();
                    s.invalidate_paint(h);
                    s.render().unwrap();
                    assert!(first == s.pixels());
                }
            }
        }
    }
}

#[test]
fn a_matching_inset_still_clips_children_and_partially_covered_edges() {
    use taffy::prelude::{Position, auto, length};
    let mut s = Scene::with_page_grid(160, 96, 1.25).unwrap();
    let style = |top| Style {
        position: Position::Absolute,
        inset: taffy::Rect {
            left: length(4.),
            top: length(top),
            right: auto(),
            bottom: auto(),
        },
        size: taffy::Size {
            width: length(100.),
            height: length(8.),
        },
        ..Default::default()
    };
    let h = s
        .append(s.root(), style(20.), Visual::Panel(Ink::Rgb(0), 0.))
        .unwrap();
    let mut clip = [MotionLength::px(0.); 4];
    clip[0] = MotionLength::px(2.);
    s.set_clip_inset(h, Some(clip)).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[26 * 160 + 50], 0xffffff);
    assert!(((s.pixels()[27 * 160 + 50] & 255) as u8).abs_diff(127) <= 1);
    clip[0] = MotionLength::px(0.);
    // The parent must permit overflow for the explicit inset to be
    // the only operation clipping the child.
    s.set_overflow_visible(h, true, true).unwrap();
    s.set_clip_inset(h, Some(clip)).unwrap();
    s.append(h, style(-4.), Visual::Panel(Ink::Rgb(0x008080), 0.))
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[24 * 160 + 50], 0xffffff);
    assert_eq!(s.pixels()[25 * 160 + 50], 0x008080);
    s.set_clip_inset(h, None).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[24 * 160 + 50], 0x008080);
}

#[test]
fn inset_on_device_grid_clips_before_viewport_rounding() {
    use taffy::prelude::{Position, auto, length};
    for (scale, y, edge, gray) in [(1.25, 111.8, 144, 64u8), (1.5, 111.66667, 173, 127)] {
        let mut s = Scene::with_device_grid(200, 200, scale).unwrap();
        let style = Style {
            position: Position::Absolute,
            inset: taffy::Rect {
                left: length(4.),
                top: length(y),
                right: auto(),
                bottom: auto(),
            },
            size: taffy::Size {
                width: length(100.),
                height: length(4.),
            },
            ..Default::default()
        };
        let h = s
            .append(s.root(), style, Visual::Panel(Ink::Rgb(0), 0.))
            .unwrap();
        s.set_clip_polygon(h, Some(std::vec![[0., 0.5], [1., 0.5], [1., 1.], [0., 1.]]))
            .unwrap();
        s.render().unwrap();
        let actual = (s.pixels()[edge * 200usize + 50] & 255) as u8;
        assert!(actual.abs_diff(gray) <= 1, "{scale}: {actual}");
        assert_eq!(s.pixels()[(edge + 1) * 200usize + 50] & 255, 255);
    }
}

#[test]
fn rectangular_inset_coverage_is_independent_of_the_painted_edge() {
    use taffy::prelude::{Position, auto, length};
    for reverse in [false, true] {
        let mut s = Scene::new(140, 80, 1.25).unwrap();
        let style = Style {
            position: Position::Absolute,
            inset: taffy::Rect {
                left: length(4.),
                top: length(20.),
                right: auto(),
                bottom: auto(),
            },
            size: taffy::Size {
                width: length(100.),
                height: length(4.),
            },
            border: taffy::Rect {
                bottom: length(2.),
                ..taffy::Rect::length(0.)
            },
            ..Default::default()
        };
        let h = s
            .append(s.root(), style, Visual::Panel(Ink::Rgba(0), 0.))
            .unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgb(0)),
                radii: [0., 0., 4., 4.],
                ..Default::default()
            },
        )
        .unwrap();
        let sample =
            |s: &Scene| [26, 27, 28, 29, 30].map(|y: usize| (s.pixels()[140 * y + 50] & 255) as u8);
        s.render().unwrap();
        let raw = sample(&s);
        assert!(raw[1].abs_diff(127) <= 1, "{raw:?}");
        let mut path = std::vec![[0., 0.5], [1., 0.5], [1., 1.], [0., 1.]];
        if reverse {
            path.reverse();
        }
        s.set_clip_polygon(h, Some(path)).unwrap();
        s.render().unwrap();
        let clipped = sample(&s);
        for (a, b) in clipped.into_iter().zip([255, 191, 0, 0, 255]) {
            assert!(a.abs_diff(b) <= 1, "{clipped:?}");
        }
        s.set_clip_polygon(h, None).unwrap();
        s.render().unwrap();
        assert_eq!(raw, sample(&s));
    }
}

#[test]
fn empty_text_background_uses_the_same_contour_as_a_filled_panel() {
    use taffy::prelude::*;
    let mut s = Scene::with_page_grid(160, 96, 1.25).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    top: length(9.),
                    ..taffy::Rect::auto()
                },
                size: Size {
                    width: length(80.),
                    height: length(3.),
                },
                ..Default::default()
            },
            Visual::Text(String::new(), 14., 400, Ink::Rgb(0)),
        )
        .unwrap();
    s.set_decoration(
        h,
        Decoration {
            radii: [100.; 4],
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[11 * 160 + 60], 0xffffff);
    s.set_text_background(h, Some(Ink::Rgb(0))).unwrap();
    s.render().unwrap();
    let first = (s.pixels()[11 * 160 + 60] & 255) as u8;
    assert!(first.abs_diff(64) <= 1, "{first}");
    assert_eq!(s.pixels()[12 * 160 + 60], 0);
    s.set_render_timing(true);
    s.set_text_background(h, Some(Ink::Rgb(0x404040))).unwrap();
    assert_eq!(s.render().unwrap().collected, 0);
    assert_eq!(s.pixels()[12 * 160 + 60], 0x404040);
    s.set_text_background(h, None).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[11 * 160 + 60], 0xffffff);
}

#[test]
fn fractional_web_inset_and_opaque_rim_keep_the_same_edge() {
    use taffy::prelude::*;
    for (scale, y, expected) in [(1.25, 13, [191u8, 0, 0, 191]), (1.5, 16, [128, 0, 0, 127])] {
        let mut s = Scene::with_page_grid(128, 96, scale).unwrap();
        let p = s
            .append(
                s.root(),
                Style {
                    position: Position::Absolute,
                    inset: taffy::Rect {
                        top: length(10.5),
                        ..taffy::Rect::auto()
                    },
                    size: Size {
                        width: length(72.),
                        height: length(32.),
                    },
                    border: taffy::Rect::length(1.),
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0xffffff), 6.),
            )
            .unwrap();
        s.set_border_colors(p, Some([Ink::Rgb(0); 4])).unwrap();
        s.set_inset_shadows(p, &[(1., Ink::Rgb(0))]).unwrap();
        s.render().unwrap();
        let row = [0, 1, 2, 3].map(|i| (s.pixels()[(y + i) * 128 + 46] & 255) as u8);
        for (actual, value) in row.into_iter().zip(expected) {
            assert!(actual.abs_diff(value) <= 1, "{scale}: {row:?}");
        }
        let original = s.pixels().to_vec();
        s.set_inset_shadows(p, &[]).unwrap();
        s.render().unwrap();
        assert_ne!(original, s.pixels());
        s.set_inset_shadows(p, &[(1., Ink::Rgb(0))]).unwrap();
        s.render().unwrap();
        assert!(original == s.pixels());
    }
}

#[cfg(feature = "svg")]
#[test]
fn fractional_web_rectangle_svg_keeps_equivalent_axis_coverage() {
    use taffy::prelude::*;
    let xml = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><path d="M4 4H16V16H4Z"/></svg>"#;
    for scale in [1., 2.] {
        let mut s = Scene::with_page_grid(128, 128, scale).unwrap();
        let img = Image::svg_for_web(xml).unwrap();
        let parent = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(40.),
                        height: length(40.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0xffffff), 6.),
            )
            .unwrap();
        s.set_clip_children(parent, true).unwrap();
        s.append(
            parent,
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(8.),
                    top: length(8.),
                    ..taffy::Rect::auto()
                },
                size: Size {
                    width: length(24.),
                    height: length(24.),
                },
                ..Default::default()
            },
            Visual::Picture(img),
        )
        .unwrap();
        for scoped in [false, true] {
            if scoped {
                s.set_outer_outline(parent, Some((2., Ink::Rgba(0))))
                    .unwrap();
            }
            s.render().unwrap();
            let mid = (20. * scale) as usize;
            let at = (12.8 * scale).floor() as usize;
            let sample = |x, y| (s.pixels()[y * 128 + x] & 255) as u8;
            let edges = [
                sample(mid, at),
                sample(at, mid),
                sample(2 * mid - at - 1, mid),
                sample(mid, 2 * mid - at - 1),
            ];
            let expected = if scale == 1. { 204 } else { 153 };
            assert!(
                edges.iter().all(|v| v.abs_diff(expected) <= 2),
                "{scale} {scoped}: {edges:?}"
            );
            // Chrome keeps the nearest-edge coverage at sharp SVG corners.
            let far = 2 * mid - at - 1;
            for x in [at, far] {
                for y in [at, far] {
                    let corner = sample(x, y);
                    assert!(
                        corner.abs_diff(expected) <= 2,
                        "{scale} {scoped} {x},{y}: {corner} vs {expected}"
                    );
                }
            }
        }
        // When the viewport reaches the corners the rounded mask still applies.
        s.set_outer_outline(parent, None).unwrap();
        let full = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><rect width="20" height="20"/></svg>"#;
        let cover = s
            .append(
                parent,
                Style {
                    position: Position::Absolute,
                    size: Size {
                        width: length(40.),
                        height: length(40.),
                    },
                    ..Default::default()
                },
                Visual::Picture(Image::svg_for_web(full).unwrap()),
            )
            .unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels()[0] & 255, 255);
        assert_eq!(s.pixels()[(20. * scale) as usize] & 255, 0);
        s.set_clip_children(parent, false).unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels()[0] & 255, 0);
        s.remove(cover).unwrap();
    }
}

#[test]
fn sharp_inset_retains_the_fractional_edge_of_the_rounded_fill() {
    use taffy::prelude::*;
    let mut s = Scene::with_page_grid(160, 96, 1.25).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    top: length(14.),
                    ..taffy::Rect::auto()
                },
                size: Size {
                    width: length(80.),
                    height: length(20.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0), 8.),
        )
        .unwrap();
    s.set_inset_shadows(h, &[(3.2, Ink::Rgb(0xffffff))])
        .unwrap();
    s.render().unwrap();
    let edge = (s.pixels()[21 * 160 + 60] & 255) as u8;
    assert!(edge.abs_diff(127) <= 1, "{edge}");
    assert_eq!(s.pixels()[20 * 160 + 60], 0xffffff);
    assert_eq!(s.pixels()[22 * 160 + 60], 0);
    let expected = s.pixels().to_vec();
    s.set_inset_shadow_layers(
        h,
        &[Shadow {
            spread: 3.2,
            blur: 2.,
            color: Ink::Rgb(0xffffff),
            ..Default::default()
        }],
    )
    .unwrap();
    s.render().unwrap();
    assert!(s.nodes[&h.1].side_frame.is_none());
    s.set_inset_shadows(h, &[]).unwrap();
    s.render().unwrap();
    assert!(s.nodes[&h.1].side_frame.is_some());
    assert_eq!(s.pixels()[21 * 160 + 60], 0);
    s.set_inset_shadows(h, &[(3.2, Ink::Rgb(0xffffff))])
        .unwrap();
    s.render().unwrap();
    assert!(s.pixels() == expected);
}

#[test]
fn physical_viewport_fills_the_last_row_and_column_on_a_logical_grid() {
    let mut scene = Scene::with_page_grid(88, 88, 1.25).unwrap();
    let root = scene.root();
    scene
        .apply(vec![Change::Visual(
            root,
            Visual::Panel(Ink::Rgb(0x202020), 0.),
        )])
        .unwrap();
    scene.render().unwrap();
    assert!(scene.pixels().iter().all(|&p| p == 0x202020));
}

#[test]
fn page_grid_shares_rectangular_edge_coverage_between_fills_and_isolated_sides() {
    use taffy::prelude::{Position, auto, length};
    for (scale, first, edge) in [(1.25, 18, 191u8), (1.5, 22, 127)] {
        for vertical in [false, true] {
            let axes = |a, b| if vertical { (b, a) } else { (a, b) };
            let (x, y) = axes(14., 15.);
            let (w, h) = axes(100., 1.);
            for side in [None, Some(false), Some(true)] {
                let mut s = Scene::with_page_grid(180, 180, scale).unwrap();
                let mut border = taffy::Rect::length(0.);
                if let Some(end) = side {
                    let value = match (vertical, end) {
                        (true, true) => &mut border.right,
                        (true, false) => &mut border.left,
                        (false, true) => &mut border.bottom,
                        (false, false) => &mut border.top,
                    };
                    *value = length(1.);
                }
                let style = Style {
                    position: Position::Absolute,
                    inset: taffy::Rect {
                        left: length(x),
                        top: length(y),
                        right: auto(),
                        bottom: auto(),
                    },
                    size: taffy::Size {
                        width: length(w),
                        height: length(h),
                    },
                    border,
                    ..Default::default()
                };
                let ink = if side.is_none() {
                    Ink::Rgb(0)
                } else {
                    Ink::Rgba(0)
                };
                let node = s.append(s.root(), style, Visual::Panel(ink, 0.)).unwrap();
                if side.is_some() {
                    s.set_decoration(
                        node,
                        Decoration {
                            border: Some(Ink::Rgb(0)),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                }
                s.render().unwrap();
                let sample = |i: usize| {
                    let (x, y) = if vertical { (i, 60) } else { (60, i) };
                    (s.pixels()[y * 180 + x] & 255) as u8
                };
                let values = [first - 1, first, first + 1, first + 2].map(sample);
                assert!(
                    values[1].abs_diff(edge) <= 1,
                    "{scale} {vertical} {side:?} {values:?}"
                );
                assert_eq!([values[0], values[2], values[3]], [255, 0, 255]);
                let expected = s.pixels().to_vec();
                s.invalidate_paint(node);
                s.render().unwrap();
                assert!(s.pixels() == expected);
                if side.is_none() {
                    for color in [Ink::Rgba(0), ink] {
                        s.apply(vec![Change::Visual(node, Visual::Panel(color, 0.))])
                            .unwrap();
                        s.render().unwrap();
                        if color == ink {
                            assert!(s.pixels() == expected);
                        } else {
                            assert!(s.pixels().iter().all(|&p| p == 0xffffff));
                        }
                    }
                }
                // A text leaf keeps the same CSS box even with no glyphs.
                s.apply(vec![Change::Visual(
                    node,
                    Visual::Text(String::new(), 12., 400, Ink::Rgb(0)),
                )])
                .unwrap();
                if side.is_none() {
                    s.set_text_background(node, Some(ink)).unwrap();
                }
                s.render().unwrap();
                assert!(s.pixels() == expected, "text {scale} {vertical} {side:?}");
            }
        }
    }
}

#[test]
fn rounded_fills_preserve_logical_coverage_on_both_axes() {
    use taffy::prelude::{Position, auto, length};
    for (scale, offset, thickness, first, expected) in [
        (1.25, 30., 4., 37, 127u8),
        (1.25, 67., 2., 83, 191),
        (1.5, 67., 2., 100, 127),
    ] {
        for vertical in [false, true] {
            let mut scene = Scene::with_page_grid(160, 160, scale).unwrap();
            let axes = |a, b| if vertical { (b, a) } else { (a, b) };
            let (x, y) = axes(8., offset);
            let (w, h) = axes(88., thickness);
            let style = Style {
                position: Position::Absolute,
                inset: taffy::Rect {
                    left: length(x),
                    top: length(y),
                    right: auto(),
                    bottom: auto(),
                },
                size: taffy::Size {
                    width: length(w),
                    height: length(h),
                },
                ..Default::default()
            };
            let root = scene.root();
            let (a, b) = if vertical { (first, 60) } else { (60, first) };
            let index = b * 160 + a;
            let mut previous = None;
            for _ in 0..2 {
                let panel = scene
                    .append(root, style.clone(), Visual::Panel(Ink::Rgb(0), 100.))
                    .unwrap();
                scene.render().unwrap();
                let edge = (scene.pixels()[index] & 255) as u8;
                assert!(edge.abs_diff(expected) <= 1, "{vertical} {scale}: {edge}");
                if let Some(original) = previous.as_deref() {
                    assert!(scene.pixels() == original);
                }
                previous = Some(scene.pixels().to_vec());
                scene.remove(panel).unwrap();
                scene.render().unwrap();
                assert_eq!(scene.pixels()[index], 0xffffff);
            }
        }
    }
}

#[test]
fn uniform_side_overrides_replace_the_underlying_rounded_border() {
    use taffy::prelude::length;
    for scale in [1., 2.] {
        let mut s = Scene::new(132, 72, scale).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    size: taffy::Size {
                        width: length(48.),
                        height: length(24.),
                    },
                    border: taffy::Rect::length(1.),
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgba(0x2080d0b0), 12.),
            )
            .unwrap();
        let decoration = |ink| Decoration {
            border: Some(ink),
            ..Default::default()
        };
        for alpha in [0, 64, 128, 255] {
            let frame = Ink::Rgba(0x60606000 | alpha);
            s.set_border_colors(h, None).unwrap();
            s.set_decoration(h, decoration(frame)).unwrap();
            s.render().unwrap();
            let expected = s.pixels().to_vec();
            for base in [Ink::Rgb(0), Ink::Rgba(0)] {
                s.set_decoration(h, decoration(base)).unwrap();
                s.set_border_colors(h, Some([frame; 4])).unwrap();
                s.render().unwrap();
                let diff = expected
                    .iter()
                    .zip(s.pixels())
                    .filter(|(a, b)| a != b)
                    .count();
                assert_eq!(diff, 0, "scale={scale}, alpha={alpha}, base={base:?}");
            }
        }
        let plain = decoration(Ink::Rgb(0));
        s.set_border_colors(h, None).unwrap();
        s.set_decoration(h, plain).unwrap();
        s.render().unwrap();
        let initial = s.pixels().to_vec();
        let sides = [Ink::Rgba(0), Ink::Rgb(0), Ink::Rgb(0xff0000), Ink::Rgb(0)];
        s.set_border_colors(h, Some(sides)).unwrap();
        s.render().unwrap();
        let x = (24. * scale) as usize;
        let y = (24. * scale) as usize - 1;
        assert_ne!(s.pixels()[x], initial[x]);
        assert_eq!(s.pixels()[y * 132 + x] & 0xffffff, 0xff0000);
        s.set_border_colors(h, None).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == initial);
    }
}

#[test]
fn uniform_rounded_rim_keeps_half_pixel_origin_and_damage() {
    use taffy::prelude::{Position, auto, length};
    let at = |x: f32, y: f32, w: f32, h: f32| Style {
        position: Position::Absolute,
        inset: taffy::Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: taffy::Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    };
    let mut s = Scene::new(160, 96, 1.25).unwrap();
    let root = s.root();
    let mut panel = at(22., 14., 80., 36.);
    panel.border = taffy::Rect::length(2.);
    for visual in [
        Visual::Panel(Ink::Rgba(0), 4.),
        Visual::Text(String::new(), 14., 400, Ink::Rgb(0)),
    ] {
        let h = s.append(root, panel.clone(), visual).unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgb(0)),
                radii: [4.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let initial = s.pixels().to_vec();
        let channel = |x: usize, y: usize| (initial[y * 160 + x] & 255) as u8;
        for i in 0..5 {
            let wanted = [255u8, 127, 0, 0, 255][i];
            for actual in [
                channel(26 + i, 42),
                channel(75, 16 + i),
                channel(75, 63 - i),
            ] {
                assert!(actual.abs_diff(wanted) <= 1, "sample {i}: {actual}");
            }
        }
        let over = s
            .append(root, at(19., 29., 6., 10.), Visual::Panel(Ink::Rgb(0), 0.))
            .unwrap();
        s.render().unwrap();
        assert_ne!(s.pixels(), initial);
        s.remove(over).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == initial);
        s.remove(h).unwrap();
    }
}

#[test]
fn fractional_side_colors_preserve_the_css_grid_and_repaint_fringe() {
    use taffy::prelude::{Position, auto, length};
    let at = |x: f32, y: f32, width: f32, height: f32| Style {
        position: Position::Absolute,
        inset: taffy::Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: taffy::Size {
            width: length(width),
            height: length(height),
        },
        ..Default::default()
    };
    let mut s = Scene::new(160, 96, 1.25).unwrap();
    let root = s.root();
    let mut panel = at(22., 20., 80., 32.);
    panel.border = taffy::Rect::length(1.);
    let h = s
        .append(root, panel, Visual::Panel(Ink::Rgb(0xffffff), 4.))
        .unwrap();
    s.set_border_colors(
        h,
        Some([0xd1d1d1, 0xd1d1d1, 0x616161, 0xd1d1d1].map(Ink::Rgb)),
    )
    .unwrap();
    s.render().unwrap();
    let initial = s.pixels().to_vec();
    let sample = |x: usize| (initial[45 * 160 + x] & 255) as u8;
    let row = [27, 28, 29, 125, 126, 127].map(sample);
    for (actual, expected) in row.into_iter().zip([249, 221, 255, 255, 221, 249]) {
        assert!(actual.abs_diff(expected) <= 1, "{row:?}");
    }
    let over = s
        .append(root, at(18., 32., 6., 10.), Visual::Panel(Ink::Rgb(0), 0.))
        .unwrap();
    s.render().unwrap();
    assert_ne!(initial, s.pixels());
    s.remove(over).unwrap();
    let stats = s.render().unwrap();
    assert!(!stats.regions.is_empty());
    assert_eq!(
        initial
            .iter()
            .zip(s.pixels())
            .filter(|(a, b)| a != b)
            .count(),
        0
    );
}

#[cfg(feature = "svg")]
#[test]
fn web_svg_uses_the_logical_viewport_in_flat_and_scoped_replay() {
    use taffy::prelude::{Position, auto, length};
    let at = |x: f32, y: f32, w: f32, h: f32| Style {
        position: Position::Absolute,
        inset: taffy::Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: taffy::Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    };
    let xml = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><path d="M2 5L10 11L18 5V9L10 15L2 9Z"/></svg>"#;
    let mut dom = sk::svg::Dom::from_str(xml, sk::FontMgr::new()).unwrap();
    dom.set_container_size((20., 20.));
    for scale in [1., 1.25, 1.5, 2.] {
        for (w, h) in [(20., 20.), (17., 13.), (19.25, 14.5)] {
            // 53/3 CSS px places the top at 26.5 device px at 1.5x.
            // Adding 20 before projecting rounds the far edge below 56.5.
            for (web, device, y) in [
                (false, false, 17.8),
                (true, false, 17.8),
                (true, true, 53. / 3.),
            ] {
                let image = if web {
                    Image::svg_for_web(xml.as_bytes())
                } else {
                    Image::svg(xml.as_bytes())
                }
                .unwrap();
                let mut s = if device {
                    Scene::with_device_grid(128, 96, scale)
                } else {
                    Scene::new(128, 96, scale)
                }
                .unwrap();
                let root = s.root();
                let white = Ink::Rgb(0xffffff);
                s.append(root, at(0., 0., 128., 96.), Visual::Panel(white, 0.))
                    .unwrap();
                let icon = s
                    .append(root, at(31.2, y, w, h), Visual::Picture(image))
                    .unwrap();
                // Direct Skia reference with xMidYMid meet. Native SVG uses
                // the integer viewport, web SVG preserves fractional extents.
                let [l, t, r, b] = if device {
                    let l = (31.2 * scale).round();
                    let t = (y * scale).round();
                    [l, t, l + w * scale, t + h * scale]
                } else if web {
                    [31., 18., 31. + w, 18. + h].map(|v| v * scale)
                } else {
                    // Resolve both endpoints before snapping either one.
                    [31.2, 17.8, 31.2 + w, 17.8 + h].map(|v| (v.round() * scale).round())
                };
                let side = (r - l).min(b - t);
                let mut expected = vec![0xffffffff; 128 * 96];
                let screen = Rect::new(0, 0, 128, 96).unwrap();
                assert!(draw(&mut expected, 128, screen, |c| {
                    c.translate(((l + r - side) / 2., (t + b - side) / 2.));
                    c.scale((side / 20., side / 20.));
                    dom.render(c);
                }));
                for scoped in [false, true] {
                    if scoped {
                        s.set_image_background(icon, Some(white)).unwrap();
                    }
                    s.render().unwrap();
                    let initial = s.pixels().to_vec();
                    let delta = initial
                        .iter()
                        .zip(&expected)
                        .filter(|(a, b)| **a != (**b & 0xffffff))
                        .count();
                    assert_eq!(
                        delta, 0,
                        "{scale} {w}x{h} web={web} device={device} scoped={scoped}"
                    );
                    let overlay = s
                        .append(
                            root,
                            at(34., 21., 7., 8.),
                            Visual::Panel(Ink::Rgb(0xff0033), 0.),
                        )
                        .unwrap();
                    s.render().unwrap();
                    assert_ne!(initial, s.pixels());
                    s.remove(overlay).unwrap();
                    let stats = s.render().unwrap();
                    assert!(!stats.regions.is_empty() && !stats.regions.contains(&screen));
                    let changed = initial
                        .iter()
                        .zip(s.pixels())
                        .filter(|(a, b)| a != b)
                        .count();
                    assert_eq!(
                        changed, 0,
                        "{scale} {w}x{h} web={web} device={device} scoped={scoped}"
                    );
                }
            }
        }
    }
}

#[cfg(feature = "svg")]
#[test]
fn vector_edge_replay_matches_initial_picture_under_partial_damage() {
    use taffy::prelude::{Position, auto, length};
    let at = |x: f32, y: f32, w: f32, h: f32| Style {
        position: Position::Absolute,
        inset: taffy::Rect {
            left: length(x),
            top: length(y),
            right: auto(),
            bottom: auto(),
        },
        size: taffy::Size {
            width: length(w),
            height: length(h),
        },
        ..Default::default()
    };
    let xml = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><path fill="#ffffff" d="M10 2a8 8 0 1 0 0 16 8 8 0 0 0 0-16"/></svg>"##;
    for z in [1, 2] {
        for image in [Image::svg(xml).unwrap(), Image::svg_for_web(xml).unwrap()] {
            let mut s = Scene::new(80 * z, 60 * z, z as f32).unwrap();
            let root = s.root();
            s.append(root, at(0., 0., 80., 60.), Visual::Panel(Ink::Rgb(0), 0.))
                .unwrap();
            s.append(root, at(33., 17., 18., 18.), Visual::Picture(image))
                .unwrap();
            s.render().unwrap();
            let initial = s.pixels().to_vec();
            let overlay = s
                .append(
                    root,
                    at(32., 16., 7., 6.),
                    Visual::Panel(Ink::Rgb(0xff0033), 0.),
                )
                .unwrap();
            s.render().unwrap();
            assert_ne!(initial, s.pixels());
            s.remove(overlay).unwrap();
            let stats = s.render().unwrap();
            assert!(
                stats
                    .regions
                    .iter()
                    .all(|r| r.edges()[2] - r.edges()[0] < 80 * z as i32)
            );
            assert_eq!(
                s.pixels()
                    .iter()
                    .zip(initial)
                    .filter(|(a, b)| **a != *b)
                    .count(),
                0
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn highlighted_and_translucent_runs_replay_across_dirty_edges() {
    let mut fonts = paint::Fonts::default();
    let shape = fonts.shape("Highlight", 18., 400);
    let key = shape.lines[0].glyphs[0].physical((0., 0.)).cache_key;
    let mut font = glyph_font(&fonts, key).unwrap();
    let mut pixels = vec![0xfffbfbfb; 128 * 32];
    let mark = sk::Rect::new(19., 2., 63., 30.);
    let mut backing = sk::Paint::default();
    backing.set_color(sk::Color::from(0xffbbddcc));
    for (lcd, ink) in [(true, 0xff002277), (false, 0x794411cc)] {
        font.set_subpixel(true).set_edging(edging(lcd));
        let blob = sk::TextBlob::from_str("Highlight", &font).unwrap();
        let mut tiled = pixels.clone();
        let paint = |c: &sk::Canvas| {
            c.draw_rect(mark, &backing);
            strikes::draw_run(c, &blob, (5.25, 22.), sk::Color::from(ink), lcd);
        };
        assert!(draw(
            &mut pixels,
            128,
            Rect::new(0, 0, 128, 32).unwrap(),
            paint
        ));
        for (l, r) in [(0, 21), (21, 47), (47, 128)] {
            assert!(draw(
                &mut tiled,
                128,
                Rect::new(l, 0, r, 32).unwrap(),
                paint
            ));
        }
        assert_eq!(tiled, pixels);
        assert_eq!(pixels[0], 0xfffbfbfb);
        assert!(
            pixels[10 * 128..22 * 128]
                .iter()
                .any(|&p| p & 0xffffff != 0xbbddcc && p & 0xffffff != 0xfbfbfb)
        );
        pixels.fill(0xfffbfbfb);
    }
}

#[cfg(all(windows, feature = "text-input"))]
#[test]
fn translucent_editor_strike_is_neutral_and_clipped_when_repainted() {
    let mut fonts = paint::Fonts::default();
    let shape = fonts.shape("Avery", 26., 600);
    let mut batch = FieldBatch {
        subpixel: true,
        ..Default::default()
    };
    for g in &shape.lines[0].glyphs {
        batch.push(
            Some(g.physical((1.75, 25.))),
            [7, 8, 52, 24],
            text::Color::rgba(0, 0, 0, 151),
        );
    }
    let mut pixels = vec![0xffffffff; 80 * 32];
    let mut tiled = pixels.clone();
    let paint = |c: &sk::Canvas| batch.draw(&fonts, c, true).unwrap();
    assert!(draw(
        &mut pixels,
        80,
        Rect::new(0, 0, 80, 32).unwrap(),
        paint
    ));
    for (t, b) in [(0, 14), (14, 21), (21, 32)] {
        assert!(draw(&mut tiled, 80, Rect::new(0, t, 80, b).unwrap(), paint));
    }
    assert_eq!(tiled, pixels);
    assert!(pixels.iter().any(|&p| p != 0xffffffff));
    for (i, &p) in pixels.iter().enumerate() {
        if !(7..52).contains(&(i % 80)) || !(8..24).contains(&(i / 80)) {
            assert_eq!(p, 0xffffffff);
        }
        let [_, r, g, b] = p.to_be_bytes();
        assert_eq!((r, g), (g, b));
    }
}

#[cfg(feature = "text-input")]
#[test]
fn field_batches_preserve_clip_color_phase_and_rectangle_order() {
    let mut fonts = paint::Fonts::default();
    let shape = fonts.shape("office AB", 16., 400);
    let large = fonts.shape("W", 22., 700);
    let row = &shape.lines[0];
    let mut batches = FieldBatch::default();
    let clip = [7, 0, 61, 28];
    let black = text::Color::rgb(0, 0, 0);
    let tint = text::Color::rgba(50, 10, 193, 134);
    let emit = |push: &mut paint::FieldSink| {
        push(None, [15, 4, 45, 22], tint);
        for (i, g) in row.glyphs.iter().enumerate() {
            push(
                Some(g.physical((2.25, 18.))),
                clip,
                if i < 3 { black } else { tint },
            );
        }
        push(None, [26, 4, 27, 22], black);
        push(Some(row.glyphs[0].physical((38.75, 18.))), clip, black);
        push(
            Some(row.glyphs[0].physical((48.25, 18.))),
            [52, 1, 67, 25],
            black,
        );
        push(
            Some(large.lines[0].glyphs[0].physical((44.5, 23.))),
            [52, 1, 67, 25],
            black,
        );
    };
    emit(&mut |glyph, clip, color| batches.push(glyph, clip, color));
    assert!(batches.ops.len() < row.glyphs.len() + 5);
    let round = |w| sk::RRect::new_rect_xy(sk::Rect::from_wh(w, 28.), 4., 4.);
    assert!(batches.inside(&fonts, round(80.)).unwrap());
    assert!(!batches.inside(&fonts, round(40.)).unwrap());
    for lcd in [false, true] {
        let mut reference = vec![0xffffffff; 80 * 28];
        let mut actual = reference.clone();
        let bounds = Rect::new(0, 0, 80, 28).unwrap();
        assert!(draw(&mut reference, 80, bounds, |canvas| {
            emit(&mut |glyph, [l, t, r, b], color| {
                let rect = sk::Rect::new(l as f32, t as f32, r as f32, b as f32);
                let mut p = sk::Paint::default();
                p.set_color(sk::Color::from_argb(
                    color.a(),
                    color.r(),
                    color.g(),
                    color.b(),
                ));
                if let Some(g) = glyph {
                    let key = g.cache_key;
                    let mut font = glyph_font(&fonts, key).unwrap();
                    font.set_subpixel(true)
                        .set_edging(edging(lcd && color.a() == 255));
                    let point = sk::Point::new(g.x as f32 + key.phase as f32 * 0.25, g.y as f32);
                    let mark = canvas.save();
                    canvas.clip_rect(rect, None, false);
                    canvas.draw_glyphs_at(&[key.glyph_id], &[point][..], (0., 0.), &font, &p);
                    canvas.restore_to_count(mark);
                } else {
                    canvas.draw_rect(rect, &p);
                }
            })
        }));
        assert!(draw(&mut actual, 80, bounds, |canvas| {
            batches.draw(&fonts, canvas, lcd).unwrap()
        }));
        assert_eq!(actual, reference, "lcd={lcd}");
    }
}

#[test]
fn image_and_canvas_share_straight_alpha_and_clipping() {
    let bytes = [
        255, 0, 0, 51, 255, 255, 255, 0, 0, 0, 255, 192, 255, 0, 0, 255,
    ];
    let mut ctx = Canvas2D::new(2, 2).unwrap();
    ctx.put_image_data([0, 0], [2, 2], &bytes).unwrap();
    let image = Image::from_rgba8(2, 2, &bytes).unwrap();
    let pix = image.0.bitmap().unwrap();
    assert_eq!(ctx.premultiplied_pixels(), pix.data());
    assert_eq!(&pix.data()[..8], &[51, 0, 0, 51, 0, 0, 0, 0]);
    assert_eq!(
        ctx.get_image_data([-1, -1], [2, 2]).unwrap(),
        [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 51]
    );
    for x in [i32::MIN, i32::MAX] {
        ctx.put_image_data([x, 0], [2, 2], &bytes).unwrap();
        assert_eq!(ctx.get_image_data([x, 0], [2, 2]).unwrap(), [0; 16]);
    }
    assert_eq!(ctx.premultiplied_pixels(), pix.data());
    ctx.put_image_data([-1, -1], [2, 2], &bytes).unwrap();
    assert_eq!(&ctx.premultiplied_pixels()[..4], &[255, 0, 0, 255]);
}

#[cfg(feature = "png")]
#[test]
fn framebuffer_png_is_opaque_even_with_unused_high_byte() {
    let bytes = encode_frame(&[0x00010203, 0xffc01004, 0x40ff8000], 3, 1).unwrap();
    let image = Image::png(&bytes).unwrap();
    let pix = image.0.bitmap().unwrap();
    assert_eq!(
        pix.data(),
        &[1, 2, 3, 255, 192, 16, 4, 255, 255, 128, 0, 255]
    );
}

#[cfg(windows)]
#[test]
fn large_outline_glyphs_still_produce_coverage() {
    let mut fonts = paint::Fonts::default();
    for size in [13., 68., 136., 256.] {
        let shape = fonts.styled(
            "D",
            size,
            400,
            &TextStyle {
                families: std::vec!["Segoe UI".into()],
                ..Default::default()
            },
            Some(512.),
        );
        let run = paint::aligned_runs(&shape, 1.).next().unwrap();
        let key = run.glyphs[0].physical((0.25, run.line_y)).cache_key;
        let (glyph, _) = atlas_glyph(&mut fonts, key, 0xffffffff, 512)
            .unwrap()
            .unwrap();
        assert!(glyph.pixels().iter().any(|p| p.a() > 0 && p.a() < 255));
        assert!(
            glyph
                .pixels()
                .iter()
                .all(|p| p.r() == p.a() && p.g() == p.a() && p.b() == p.a())
        );
    }
}

#[cfg(feature = "svg")]
fn svg_sample(body: &str, logical: u32, size: u32) -> Pixmap {
    let xml = std::format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {logical} {logical}">{body}</svg>"#
    );
    let scale = size as f32 / logical as f32;
    let mut direct = Pixmap::new(size, size).unwrap();
    let mut dom = sk::svg::Dom::from_str(&xml, sk::FontMgr::new()).unwrap();
    dom.set_container_size((logical as f32, logical as f32));
    assert!(on_pixmap(&mut direct, |canvas| {
        canvas.scale((scale, scale));
        dom.render(canvas);
    }));
    let mut cached = Pixmap::new(size, size).unwrap();
    let image = Image::svg(xml.as_bytes()).unwrap();
    primitives::images::draw_svg(&image, Transform::from_scale(scale, scale), &mut cached);
    assert_eq!(cached.data(), direct.data(), "SVG {body} size {size}");
    cached
}

#[cfg(feature = "svg")]
#[test]
fn winding_holes_and_group_transform_use_the_svg_dom() {
    let hole = svg_sample(
        r#"<path fill-rule="evenodd" d="M0 0H10V10H0ZM2 2H8V8H2Z"/>"#,
        10,
        6,
    );
    let filled = svg_sample(r#"<path d="M0 0H10V10H0ZM2 2H8V8H2Z"/>"#, 10, 6);
    let ring = svg_sample(
        r#"<g transform="translate(5 5)"><path fill-rule="evenodd" d="M5 0A5 5 0 1 1 -5 0a5 5 0 0 1 10 0 M3 0a3 3 0 1 1 -6 0a3 3 0 0 1 6 0"/></g>"#,
        10,
        6,
    );
    assert_eq!(hole.pixel(3, 3).unwrap().a(), 0);
    assert_eq!(filled.pixel(3, 3).unwrap().a(), 255);
    assert_eq!(ring.pixel(3, 3).unwrap().a(), 0);
    assert!(ring.pixel(3, 0).unwrap().a() > 200);
}

#[cfg(feature = "svg")]
#[test]
fn fractional_edges_and_source_order_match_skia() {
    for body in [
        r#"<path d="M1 2H9L6 5L9 8H1Z"/>"#,
        r#"<path d="M1 2V8H9L6 5L9 2Z"/>"#,
        r#"<path d="M1 2H9L6 5L9 8H1"/>"#,
        r#"<path d="M1 2H9L6 5L9 8H1Z" stroke="black"/>"#,
        r#"<path d="M1 2H9L6 8Z"/>"#,
        r#"<path d="M3 3H7V7H3Z"/>"#,
    ] {
        let p = svg_sample(body, 10, 6);
        assert!(p.pixels().iter().any(|p| p.a() == 255));
        assert!(p.pixels().iter().any(|p| p.a() > 0 && p.a() < 255));
    }
    let p = svg_sample(
        r#"<path fill="red" d="M0 0H4V10H0Z"/><path fill="blue" d="M4 0H10V10H4Z"/>"#,
        10,
        6,
    );
    let edge = p.pixel(2, 2).unwrap();
    assert!(edge.r() > 0 && edge.b() > edge.r());
    let reversed = svg_sample(
        r#"<path fill="blue" d="M4 0H10V10H4Z"/><path fill="red" d="M0 0H4V10H0Z"/>"#,
        10,
        6,
    );
    let behind = reversed.pixel(2, 2).unwrap();
    assert!(behind.r() > edge.r() && behind.b() < edge.b());
    svg_sample(r#"<path d="M6 2H14V10H6ZM2 12H18V18H2Z"/>"#, 20, 16);
}

#[cfg(feature = "svg")]
#[test]
fn arcs_and_mixed_contours_match_skia_at_multiple_densities() {
    for side in [6, 20, 50] {
        for body in [
            r#"<path d="M10 5A5 5 0 1 1 0 5a5 5 0 0 1 10 0"/>"#,
            r#"<path d="M10 5A5 5 0 1 0 0 5a5 5 0 0 0 10 0"/>"#,
            r#"<path d="M4.5 6.5A3.5 3.5 0 1 1 10.45 9Z"/>"#,
            r#"<path d="M6 5 A1 1 0 0 1 4 5 L5 3 Z"/>"#,
            r#"<path stroke="red" d="M5 0a5 5 0 1 1 -5 5Z"/>"#,
            r#"<g opacity=".5"><path d="M5 0a5 5 0 1 1 -5 5Z"/></g>"#,
            r#"<path d="M5 0a5 5 0 1 1 -5 5Z"/><rect width="2" height="2"/>"#,
        ] {
            let picture = svg_sample(body, 10, side);
            assert!(picture.pixels().iter().any(|p| p.a() > 0));
        }
    }
    svg_sample(
        r#"<path d="M2 4c0-1.1.9-2 2-2h4a2 2 0 0 1 2 2v4a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2z"/>"#,
        12,
        12,
    );
    svg_sample(r#"<path d="M10 2a8 8 0 1 0 0 16 8 8 0 0 0 0-16"/>"#, 20, 18);
}

#[test]
fn owned_and_borrowed_surface_conversion_agree_across_chunks() {
    let bytes = (0..(257 * 257))
        .flat_map(|i| [i as u8, (i >> 8) as u8, 255, (i % 257) as u8])
        .collect::<Vec<u8>>();
    let mut owned = bytes.clone();
    premultiply(&mut owned).unwrap();
    let mut pix = Pixmap::new(257, 257).unwrap();
    write_rgba(&mut pix, [0, 0], [257, 257], &bytes).unwrap();
    assert_eq!(owned, pix.data());
}

#[test]
fn bitmap_uses_original_storage_and_releases_owner() {
    let source = Image::from_rgba8(2, 1, &[1, 2, 3, 255, 44, 55, 66, 255]).unwrap();
    let weak = std::sync::Arc::downgrade(&source.0);
    let address = source.0.bitmap().unwrap().data().as_ptr();
    let image = shared_bitmap(&source).unwrap();
    drop(source);
    assert!(weak.upgrade().is_some());
    {
        let pix = image.peek_pixels().unwrap();
        let bytes = pix.bytes().unwrap();
        assert_eq!(bytes.as_ptr(), address);
        assert_eq!(bytes, &[1, 2, 3, 255, 44, 55, 66, 255]);
    }
    drop(image);
    assert!(weak.upgrade().is_none());
}

#[cfg(feature = "png")]
#[test]
fn immutable_encoding_retains_the_original_canvas_frame() {
    let mut ctx = Canvas2D::new(1, 1).unwrap();
    ctx.put_image_data([0, 0], [1, 1], &[0, 0, 255, 120])
        .unwrap();
    let first = ctx.snapshot();
    let held = shared_bitmap(&first).unwrap();
    ctx.put_image_data([0, 0], [1, 1], &[255, 0, 0, 255])
        .unwrap();
    assert_eq!(
        held.peek_pixels().unwrap().bytes().unwrap(),
        &[0, 0, 120, 120]
    );
    let png = first.encode_bitmap(canvas::Encoding::Png).unwrap();
    let image = Image::png(&png).unwrap();
    assert_eq!(image.0.bitmap().unwrap().data(), &[0, 0, 120, 120]);
    assert_eq!(
        ctx.get_image_data([0, 0], [1, 1]).unwrap(),
        [255, 0, 0, 255]
    );
}

#[test]
fn rotated_labels_reuse_shaping_and_match_a_fresh_scene() {
    use taffy::prelude::{Position, Size, Style, length};
    const COUNT: usize = 96;
    for scale in [1., 1.25, 2.] {
        let populate = |shift: usize| {
            let mut scene = Scene::new(1100, 620, scale).unwrap();
            let handles: Vec<_> = (0..COUNT)
                .map(|i| {
                    let mut style = Style {
                        position: Position::Absolute,
                        size: Size {
                            width: length(40. + (i % 3) as f32 * 8.),
                            height: length(24.),
                        },
                        ..Default::default()
                    };
                    style.inset.left = length((i % 8) as f32 * 64.);
                    style.inset.top = length((i / 8) as f32 * 24.);
                    scene.append(scene.root(), style, label(i, shift)).unwrap()
                })
                .collect();
            (scene, handles)
        };
        fn label(i: usize, shift: usize) -> Visual {
            let ink = if shift.is_multiple_of(2) {
                Ink::Rgb(0x114499)
            } else {
                Ink::Rgb(0x771188)
            };
            let text = format!("t{:03}m", (i + shift) % COUNT);
            // The same strings can also move into a different font or LCD mode.
            match (shift, i % 4) {
                (3, 0) => Visual::Text(text, 17., 400, ink),
                (3, 1) => Visual::Text(text, 14., 700, ink),
                (3, 2) => Visual::Text(text, 14., 400, Ink::Rgba(0x11449977)),
                _ => Visual::Text(text, 14., 400, ink),
            }
        }
        let (mut scene, handles) = populate(0);
        scene.render().unwrap();
        for shift in 1..=4 {
            if shift == 4 {
                scene.set_label_reuse_budget(0);
            }
            scene
                .apply(
                    handles
                        .iter()
                        .enumerate()
                        .map(|(i, &h)| Change::Visual(h, label(i, shift)))
                        .collect(),
                )
                .unwrap();
            // Exercise both ordinary list compilation and visual-only patches.
            if shift == 2 {
                scene.invalidate_paint(handles[0]);
            }
            scene
                .render_to(|s, regions, stats| {
                    s.fonts.measure_work = Some(Default::default());
                    s.submit(regions, stats)
                })
                .unwrap();
            let shaped = scene.fonts.measure_work.take().unwrap().shapes;
            let (mut reference, _) = populate(shift);
            reference.render().unwrap();
            assert!(
                scene.pixels() == reference.pixels(),
                "scale {scale}, shift {shift}"
            );
            if shift == 4 {
                assert_eq!(scene.recycled_label_bytes(), 0);
                assert!(shaped >= COUNT - 32);
            } else if shift < 3 {
                assert!(
                    shaped < COUNT / 4,
                    "{shaped} repeated layouts at scale {scale}, shift {shift}"
                );
            }
        }
    }
}

#[cfg(windows)]
#[test]
fn lcd_partitions_respect_intersections_across_baselines_and_bound_work() {
    let face = sk::FontMgr::new()
        .match_family_style("Segoe UI", sk::FontStyle::normal())
        .unwrap();
    let mut font = sk::Font::from_typeface(face, 18.);
    font.set_subpixel(true).set_edging(edging(true));
    let id = font.unichar_to_glyph('R' as i32);
    let layers = |xy: &[sk::Point]| {
        strikes::lcd_layers(&font, &std::vec![id; xy.len()], xy).map_or(1, |b| b.len())
    };
    let p = sk::Point::new(0.25, 21.);
    assert_eq!(layers(&[p, p, sk::Point::new(0., 22.)]), 3);
    assert_eq!(layers(&[p, sk::Point::new(0., 60.)]), 1);
    assert_eq!(layers(&[p; 8]), 8);
    assert_eq!(layers(&[p; 9]), 1);
    let mut long: Vec<_> = (0..257)
        .map(|x| sk::Point::new(32. * x as f32, 21.))
        .collect();
    long[1] = long[0];
    assert_eq!(layers(&long[..256]), 2);
    assert_eq!(layers(&long), 1);
}

#[cfg(windows)]
fn lcd_sample(size: f32) -> sk::TextBlob {
    let face = sk::FontMgr::new()
        .match_family_style("Segoe UI", sk::FontStyle::normal())
        .unwrap();
    let mut font = sk::Font::from_typeface(face, size);
    font.set_subpixel(true).set_edging(edging(true));
    sk::TextBlob::from_str("Coverage 09", &font).unwrap()
}

#[cfg(windows)]
#[test]
fn overlapping_lcd_strikes_preserve_their_own_backdrop() {
    let blob = lcd_sample(20.);
    let layers = [blob.clone(), blob];
    let area = Rect::new(0, 0, 176, 40).unwrap();
    let ink = sk::Color::from_rgb(10, 20, 30);
    let mut pixels = vec![0; 176 * 40];
    for bg in [ink, sk::Color::WHITE] {
        assert!(draw(&mut pixels, 176, area, |c| {
            c.clear(bg);
            strikes::draw_layers(c, &layers, (4.25, 31.), ink, false);
        }));
        assert_eq!(pixels.iter().all(|v| v & 0xffffff == 0x0a141e), bg == ink);
        if bg != ink {
            assert!(pixels.iter().any(|v| v & 0xffffff != 0xffffff));
        }
    }
}

#[cfg(windows)]
fn draw_lcd_sample(c: &sk::Canvas, blob: &sk::TextBlob) {
    c.clear(sk::Color::WHITE);
    strikes::draw_run(c, blob, (4.25, 31.), sk::Color::BLACK, false);
}

#[cfg(windows)]
fn lcd_reference(blob: &sk::TextBlob, width: usize, contrast: f32) -> Vec<u32> {
    let info = sk::ImageInfo::new(
        (width as i32, 40),
        sk::ColorType::BGRA8888,
        sk::AlphaType::Opaque,
        None,
    );
    let props = sk::SurfaceProps::new_with_text_properties(
        Default::default(),
        sk::PixelGeometry::RGBH,
        contrast,
        0.,
    );
    let mut pixels = vec![0; width * 40];
    let mut surface = sk::surfaces::wrap_pixels(
        &info,
        bytemuck::cast_slice_mut(&mut pixels),
        width * 4,
        Some(&props),
    )
    .unwrap();
    draw_lcd_sample(surface.canvas(), blob);
    drop(surface);
    pixels
}

#[cfg(windows)]
#[test]
fn label_gray_uses_neutral_stripe_samples_and_keeps_lcd_cache_separate() {
    let mut fonts = paint::Fonts::default();
    let shape = fonts.shape("Label", 18., 400);
    let key = shape.lines[0].glyphs[0].physical((0., 0.)).cache_key;
    let mut font = glyph_font(&fonts, key).unwrap();
    font.set_subpixel(true).set_edging(edging(true));
    let ids = font.str_to_glyphs_vec("Label");
    let points: Vec<_> = (0..ids.len())
        .map(|i| sk::Point::new(i as f32 * 17.25, 0.))
        .collect();
    let origin = (5.25, 22.);
    let face = &fonts.system.as_ref().unwrap().faces[key.font_id];
    let area = Rect::new(0, 0, 100, 32).unwrap();
    for (bg, ink) in [(0xffeeeeee, 0xff333333), (0xff111111, 0xffdddddd)] {
        let ink = sk::Color::from(ink);
        let mut reference = vec![bg; 100 * 32];
        assert!(draw(&mut reference, 100, area, |c| {
            let mark = c.save_layer(&sk::canvas::SaveLayerRec::default());
            c.draw_glyphs_at(
                &ids,
                &points[..],
                origin,
                &font,
                &strikes::opaque_strike(ink),
            );
            c.restore_to_count(mark);
        }));
        assert!(reference.iter().any(|&p| p != bg));
        for lcd in [false, true, false] {
            let run = fonts
                .sk_runs
                .blob(face, key.font_size_bits, lcd, ids.clone(), points.clone())
                .unwrap();
            let mut recorder = sk::PictureRecorder::new();
            let canvas = recorder.begin_recording(rect(area), true);
            run.draw(canvas, origin, ink, false);
            let picture = recorder.finish_recording_as_picture(None).unwrap();
            let mut tiled = vec![bg; 100 * 32];
            for (left, right) in [(0, 9), (9, 46), (46, 100)] {
                assert!(draw(
                    &mut tiled,
                    100,
                    Rect::new(left, 0, right, 32).unwrap(),
                    |c| {
                        c.draw_picture(&picture, None, None);
                    }
                ));
            }
            assert_eq!(tiled.iter().any(|p| p & 0xffff != (p >> 8) & 0xffff), lcd);
            if !lcd {
                assert!(tiled == reference);
            }
        }
    }
    assert_eq!(fonts.sk_runs.builds, 2);
}

#[cfg(windows)]
#[test]
fn windows_framebuffer_uses_full_contrast_srgb_text() {
    for size in [14., 28.] {
        let blob = lcd_sample(size);
        let expected = lcd_reference(&blob, 176, sk::SurfaceProps::MAX_CONTRAST_INCLUSIVE);
        // Changing only the blitter cannot repair reduced mask contrast.
        assert!(lcd_reference(&blob, 176, 0.5) != expected);
        let mut pixels = vec![0; 176 * 40];
        let area = Rect::new(0, 0, 176, 40).unwrap();
        assert!(draw(&mut pixels, 176, area, |c| draw_lcd_sample(c, &blob)));
        assert!(pixels == expected);
    }
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires Windows Skia GPU and RUVIS_TEST_LUID"]
fn windows_text_transfer_survives_target_and_context_recreation() {
    let id = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
    let blob = lcd_sample(14.);
    for _ in 0..2 {
        let mut driver = ruvis_skia::Driver::offscreen(Some(id)).unwrap();
        std::eprintln!("{}", driver.renderer);
        for width in [176, 184, 176] {
            driver.begin([width as i32, 40]).unwrap();
            driver.submit(|c| draw_lcd_sample(c, &blob)).unwrap();
            let mut pixels = vec![0; width * 40];
            driver.read_rgb(&mut pixels).unwrap();
            let expected = lcd_reference(&blob, width, sk::SurfaceProps::MAX_CONTRAST_INCLUSIVE);
            assert!(pixels.iter().zip(expected).all(|(&a, b)| a == b & 0xffffff));
        }
    }
}
