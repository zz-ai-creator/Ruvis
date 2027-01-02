#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
use std::time::{Duration, Instant};
fn at(x: f32, y: f32, w: f32, h: f32) -> Style {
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
            height: length(h),
        },
        ..Default::default()
    }
}
fn panel(color: u32) -> Visual {
    Visual::Panel(Ink::Rgb(color), 0.)
}

#[test]
fn mixed_radius_border_keeps_hairline_joins_on_partial_repaint() {
    // Solid black on white, as in the isolated CSS border reference.
    for (z, radii, expected) in [
        (1, [0., 4., 4., 0.], [192, 91, 192, 202, 255]),
        (1, [0., 6., 6., 0.], [192, 0, 65, 158, 255]),
        (1, [0., 8., 8., 0.], [192, 0, 0, 0, 217]),
        (1, [4.; 4], [0, 51, 246, 246, 255]),
        (1, [0.; 4], [255, 255, 0, 255, 255]),
        (2, [0., 4., 4., 0.], [255, 0, 0, 0, 186]),
    ] {
        let draw = |partial| {
            let mut scene = Scene::new(128 * z, 96 * z, z as f32).unwrap();
            let root = scene.root();
            scene
                .append(root, at(0., 0., 128., 96.), panel(0xffffff))
                .unwrap();
            let mut style = at(16., 12., 32., 32.);
            style.border = Rect::length(1.);
            let edge = scene
                .append(root, style, Visual::Panel(Ink::Rgba(0), 0.))
                .unwrap();
            if partial {
                scene.render().unwrap();
            }
            scene
                .set_decoration(
                    edge,
                    Decoration {
                        radii,
                        border: Some(Ink::Rgb(0)),
                        ..Default::default()
                    },
                )
                .unwrap();
            let stats = scene.render().unwrap();
            assert!(!stats.skia_fallback);
            if partial {
                assert!(!stats.regions.is_empty());
                assert!(stats.regions.iter().all(|r| r.edges()[2] < 128 * z as i32));
            }
            scene.pixels().to_vec()
        };
        let pixels = draw(false);
        assert!(pixels == draw(true));
        let right = 32 * z - 1;
        for ((x, y), value) in [
            (0, 0),
            (right, 1),
            (right - 1, 1),
            (right - 3, 0),
            (right - 6, 0),
        ]
        .into_iter()
        .zip(expected)
        {
            let index = (12 * z + y) * (128 * z) + 16 * z + x;
            let actual = 255 - (pixels[index as usize] & 255) as i32;
            assert!(
                (actual - value).abs() <= 3,
                "{z}x {radii:?} at ({x}, {y}): {actual} vs {value}"
            );
        }
    }
}

#[test]
fn conic_hairline_ends_at_its_outer_tangent() {
    let mut scene = Scene::new(128, 72, 1.).unwrap();
    scene
        .append(scene.root(), at(0., 0., 128., 72.), panel(0xffffff))
        .unwrap();
    let mut style = at(6., 5., 115., 61.);
    style.border = Rect::length(1.);
    let edge = scene
        .append(scene.root(), style, Visual::Panel(Ink::Rgba(0), 0.))
        .unwrap();
    scene
        .set_decoration(
            edge,
            Decoration {
                radii: [0., 9.75, 0., 0.],
                border: Some(Ink::Rgb(0)),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(!scene.render().unwrap().skia_fallback);
    // The outer sample is beyond the join. Its inner neighbor is on the arc.
    assert_eq!(scene.pixels()[7 * 128 + 118] & 0xffffff, 0xffffff);
    assert!(((scene.pixels()[8 * 128 + 117] & 255) as i32 - 107).abs() <= 2);
}

#[test]
fn gradient_dither_changes_the_recording_and_can_be_disabled() {
    let mut s = Scene::new(96, 32, 1.).unwrap();
    let bar = s.append(s.root(), at(0., 0., 96., 32.), panel(0)).unwrap();
    s.set_background_gradient(
        bar,
        Some(BackgroundGradient {
            start: [0., 0.],
            end: [1., 0.],
            stops: [
                (0., Ink::Rgb(0xff0000)),
                (0.5, Ink::Rgb(0x00ff00)),
                (1., Ink::Rgb(0x0000ff)),
            ],
        }),
    )
    .unwrap();
    s.render().unwrap();
    let plain = s.pixels().to_vec();
    s.set_gradient_dither(bar, true).unwrap();
    s.render().unwrap();
    assert!(plain.iter().zip(s.pixels()).any(|(a, b)| a != b));
    let noise = s.pixels().to_vec();
    s.set_gradient_dither(bar, false).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels(), plain);
    s.set_gradient_dither(bar, true).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels(), noise);
}

#[test]
fn rounded_gradient_and_panel_share_one_coverage_mask() {
    for scale in [1, 2] {
        let mut s = Scene::new(88 * scale, 16 * scale, scale as f32).unwrap();
        let root = s
            .append(s.root(), at(0., 0., 88., 16.), panel(0xffffff))
            .unwrap();
        let bar = s
            .append(root, at(4., 6., 80., 4.), panel(0x0f6cbd))
            .unwrap();
        s.set_decoration(
            bar,
            Decoration {
                radii: [4.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let base = s.pixels().to_vec();
        for color in [Ink::Rgba(0), Ink::Rgb(0x0f6cbd)] {
            s.set_background_gradient(
                bar,
                Some(BackgroundGradient {
                    start: [0., 0.],
                    end: [1., 0.],
                    stops: [(0., color), (0.5, color), (1., color)],
                }),
            )
            .unwrap();
            s.render().unwrap();
            let changed = base.iter().zip(s.pixels()).filter(|(a, b)| a != b).count();
            assert_eq!(changed, 0, "{color:?} at {scale}x");
        }
    }
}

#[test]
fn opacity_flattens_overlapping_children_once() {
    let mut s = Scene::new(100, 80, 1.).unwrap();
    let group = s
        .append(s.root(), at(10., 10., 60., 40.), Visual::Empty)
        .unwrap();
    s.append(group, at(0., 0., 40., 40.), panel(0xff0000))
        .unwrap();
    let b = s
        .append(group, at(20., 0., 40., 40.), panel(0x0000ff))
        .unwrap();
    s.set_opacity(group, 0.5).unwrap();
    let stats = s.render().unwrap();
    // Skia isolates the logical box. It has no Ruvis row snapshots.
    assert_eq!(stats.composition_bytes, 60 * 40 * 4);
    assert_eq!(s.pixels()[2015], 0xff7f7f);
    assert_eq!(s.pixels()[2035], 0x7f7fff);
    assert_eq!(s.pixels()[2035], s.pixels()[2055]);
    assert_eq!(s.render().unwrap().composition_bytes, 0);
    s.set_opacity(b, 0.5).unwrap();
    // Both scopes are live while painting the translucent child.
    assert_eq!(
        s.render().unwrap().composition_bytes,
        (60 * 40 + 40 * 40) * 4
    );
    assert_eq!(s.pixels()[2035], 0xbf7fbf);
    s.set_opacity(group, 0.).unwrap();
    s.render().unwrap();
    assert!(s.pixels().iter().all(|c| *c == 0xffffff));
    assert_eq!(s.set_opacity(group, f32::NAN), Err(Error::Invalid));
}
#[test]
fn opacity_keeps_distinct_rows_after_a_partial_fill() {
    let mut scene = Scene::new(40, 40, 1.).unwrap();
    scene
        .append(scene.root(), at(0., 20., 40., 20.), panel(0xff0000))
        .unwrap();
    let group = scene
        .append(scene.root(), at(0., 0., 40., 40.), Visual::Empty)
        .unwrap();
    scene
        .append(group, at(0., 0., 40., 40.), panel(0x0000ff))
        .unwrap();
    scene.set_opacity(group, 0.5).unwrap();
    let stats = scene.render().unwrap();
    assert_eq!(stats.composition_bytes, 40 * 40 * 4);
    assert_eq!(scene.pixels()[10 * 40 + 10], 0x7f7fff);
    assert_eq!(scene.pixels()[30 * 40 + 10], 0x7f0080);
}
#[test]
fn repeated_multicolor_rows_preserve_both_columns() {
    let mut scene = Scene::new(40, 40, 1.).unwrap();
    scene
        .append(scene.root(), at(20., 0., 20., 40.), panel(0xff0000))
        .unwrap();
    let group = scene
        .append(scene.root(), at(0., 0., 40., 40.), Visual::Empty)
        .unwrap();
    scene
        .append(group, at(0., 0., 40., 40.), panel(0x0000ff))
        .unwrap();
    scene.set_opacity(group, 0.5).unwrap();
    let stats = scene.render().unwrap();
    // A previous panel changed half the width. Do not infer equal rows from the pixels.
    assert_eq!(stats.composition_bytes, 40 * 40 * 4);
    for row in scene.pixels().chunks_exact(40) {
        assert_eq!(row[10], 0x7f7fff);
        assert_eq!(row[30], 0x7f0080);
    }
}
#[test]
fn gradient_tracks_accent_and_transparency() {
    let mut s = Scene::new(101, 20, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 101., 20.), panel(0)).unwrap();
    let mut g = LinearGradient {
        start: [0., 0.],
        end: [1., 0.],
        from: Ink::Rgba(0xff000000),
        to: Ink::Accent,
    };
    s.apply(vec![Change::Accent(0x0000ff)]).unwrap();
    s.set_gradient(h, Some(g)).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[50], 0x7f7fff);
    s.apply(vec![Change::Accent(0xff0000)]).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[50], 0xff7f7f);
    g.end = g.start;
    assert_eq!(s.set_gradient(h, Some(g)), Err(Error::Invalid));
    s.set_gradient(h, None).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[50], 0);
}
#[test]
fn nested_rotation_clips_and_hit_tests_agree() {
    for k in [1, 2] {
        let mut s = Scene::new(120 * k, 100 * k, k as f32).unwrap();
        let p = s
            .append(s.root(), at(20., 20., 40., 40.), Visual::Empty)
            .unwrap();
        let h = s.append(p, at(-10., 0., 60., 40.), panel(0)).unwrap();
        s.control(h, "Target", Role::Button).unwrap();
        s.set_transform(
            p,
            Affine {
                degrees: 45.,
                translate: [20., 0.],
                ..Default::default()
            },
        )
        .unwrap();
        s.set_transform(
            h,
            Affine {
                scale: [1.5, 1.],
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        for y in 0..100 * k {
            for x in 0..120 * k {
                let hit = s.hit_test(x as i32, y as i32) == Some(h);
                s.pointer_move(x as i32, y as i32);
                assert_eq!(s.hovered_node() == Some(h), hit);
                assert_eq!(
                    hit,
                    s.pixels()[(y * 120 * k + x) as usize] != 0xffffff,
                    "{x} {y}"
                );
            }
        }
        let pos = s.local_point(h, 60 * k as i32, 40 * k as i32).unwrap();
        assert!((pos[0] - 30. * k as f32).abs() < 1.);
        assert_eq!(s.hit_test(36 * k as i32, 16 * k as i32), None);
        s.dispatch(Input::Down(60 * k as i32, 40 * k as i32));
        s.set_transform(
            p,
            Affine {
                scale: [0., 1.],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(s.render().unwrap().damage.is_some());
        assert_eq!(s.captured(), None);
        assert_eq!(s.focused(), None);
        assert_eq!(s.bounds(h).unwrap(), None);
        assert!(s.pixels().iter().all(|c| *c == 0xffffff));
    }
}
#[test]
fn translation_reveals_offscreen_text_and_erases_old_pixels() {
    let mut s = Scene::new(200, 80, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            at(-100., 5., 90., 40.),
            Visual::Text("Hello".into(), 18., 400, Ink::Rgb(0)),
        )
        .unwrap();
    s.render().unwrap();
    assert!(s.bounds(h).unwrap().is_none());
    for offset in [110., 200.] {
        s.set_transform(
            h,
            Affine {
                translate: [offset, 0.],
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        assert!(s.pixels().iter().any(|c| *c != 0xffffff));
    }
    assert!(
        s.pixels()
            .chunks_exact(200)
            .all(|row| row[..100].iter().all(|c| *c == 0xffffff))
    );
}
#[test]
fn transitions_interpolate_stop_and_retire() {
    let mut s = Scene::new(100, 80, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 20., 20.), panel(0)).unwrap();
    let duration = Duration::from_secs(10);
    let start = Instant::now();
    for target in [
        Transition::Opacity(0.5),
        Transition::Color(Ink::Rgb(0xff0000)),
        Transition::Transform(Affine {
            translate: [60., 0.],
            ..Default::default()
        }),
    ] {
        s.transition(h, target, duration).unwrap();
    }
    assert_eq!(s.tick(start + duration / 2), 3);
    s.render().unwrap();
    assert!((29..=30).contains(&s.bounds(h).unwrap().unwrap().edges()[0]));
    let c = s.pixels()[1035];
    assert!((62..=65).contains(&(c & 255)));
    assert!((156..=163).contains(&(c >> 16)));
    assert_eq!(s.tick(start + duration * 2), 3);
    s.render().unwrap();
    assert_eq!(s.pixels()[1065], 0xff7f7f);
    assert_eq!(s.deadline(), None);
    assert!(s.render().unwrap().damage.is_none());
    let id = s.transition(h, Transition::Opacity(1.), duration).unwrap();
    assert!(s.stop(id));
    s.transition(h, Transition::Opacity(0.), duration).unwrap();
    s.remove(h).unwrap();
    assert_eq!(s.deadline(), None);
}

#[test]
#[ignore = "Release timing probe"]
fn frame_cost() {
    for mode in ["solid", "opacity", "gradient", "rotation", "combined"] {
        let mut scene = Scene::new(640, 360, 1.).unwrap();
        let group = scene
            .append(scene.root(), at(160., 90., 320., 180.), panel(0))
            .unwrap();
        scene
            .append(group, at(60., 40., 120., 70.), panel(0x0088ff))
            .unwrap();
        if matches!(mode, "opacity" | "combined") {
            scene.set_opacity(group, 0.6).unwrap();
        }
        if matches!(mode, "gradient" | "combined") {
            scene
                .set_gradient(
                    group,
                    Some(LinearGradient {
                        start: [0., 0.],
                        end: [1., 1.],
                        from: Ink::Accent,
                        to: Ink::Rgb(0),
                    }),
                )
                .unwrap();
        }
        if matches!(mode, "rotation" | "combined") {
            scene
                .set_transform(
                    group,
                    Affine {
                        degrees: 15.,
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        let mut times = Vec::new();
        let mut peak = 0;
        for i in 0..110 {
            let start = Instant::now();
            scene
                .apply(vec![Change::Accent(i), Change::Visual(group, panel(i))])
                .unwrap();
            let stats = scene.render().unwrap();
            if i >= 10 {
                times.push(start.elapsed());
                peak = peak.max(stats.composition_bytes);
            }
        }
        times.sort();
        println!("{mode} p50={:?} p95={:?} peak={peak}", times[49], times[94]);
    }
}

#[test]
fn viewport_breakpoints_use_logical_width_and_reflections_reverse_hits() {
    assert!(CAPABILITIES.contains(&("composition", 1)));
    let mut s = Scene::new(640, 240, 1.).unwrap();
    let parent = s
        .append(s.root(), at(0., 0., 100., 50.), Visual::Empty)
        .unwrap();
    let h = s.append(parent, at(0., 0., 20., 50.), panel(0)).unwrap();
    s.control(h, "Row", Role::Button).unwrap();
    s.set_transform(
        parent,
        Affine {
            scale: [-1., 1.],
            ..Default::default()
        },
    )
    .unwrap();
    for width in [640, 840] {
        for scale in [1, 2] {
            s.resize(width * scale, 240 * scale, scale as f32).unwrap();
            let [logical, _] = s.logical_size();
            assert_eq!(logical, width as f32);
            let offset = if logical >= 800. { 40. } else { 0. };
            s.set_transform(
                h,
                Affine {
                    translate: [offset, 0.],
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            let x = (90 - offset as i32) * scale as i32;
            assert_eq!(s.hit_test(x, 5), Some(h));
            assert_eq!(s.pixels()[5 * (width * scale) as usize + x as usize], 0);
            assert_eq!(s.hit_test(5, 5), None);
        }
    }
    assert_eq!(
        s.set_transform(
            h,
            Affine {
                degrees: f32::INFINITY,
                ..Default::default()
            }
        ),
        Err(Error::Invalid)
    );
}

#[test]
fn cached_gradients_match_reference_across_damage_dpi_and_nested_groups() {
    fn exercise(budget: usize, nested: bool) -> Vec<Vec<u32>> {
        let mut scene = Scene::new(87, 58, 1.).unwrap();
        scene.set_render_cache_budget(budget);
        let layer = scene
            .append(scene.root(), at(-3., 4., 70., 35.), panel(0))
            .unwrap();
        let mut gradient = LinearGradient {
            start: [0.1, 0.2],
            end: [0.8, 1.],
            from: Ink::Accent,
            to: Ink::Rgb(0x1872cd),
        };
        scene.set_gradient(layer, Some(gradient)).unwrap();
        if nested {
            scene
                .append(layer, at(8., 8., 20., 12.), panel(0x257541))
                .unwrap();
        }
        let mut frames = Vec::new();
        for step in 0..8 {
            match step {
                0 => scene.set_opacity(layer, 0.35).unwrap(),
                1 => scene.set_opacity(layer, 0.71).unwrap(),
                2 => scene.apply(vec![Change::Accent(0xff1188)]).unwrap(),
                3 => scene.resize(74, 51, 2.).unwrap(),
                4 => scene.resize(42, 37, 1.).unwrap(),
                5 => {
                    gradient.end = [1., 0.];
                    scene.set_gradient(layer, Some(gradient)).unwrap();
                }
                6 => scene
                    .apply(vec![Change::Layout(layer, Box::new(at(4., -2., 70., 35.)))])
                    .unwrap(),
                _ => scene.set_render_cache_budget(0),
            }
            let stats = scene.render().unwrap();
            assert!(scene.render_cache_bytes() <= budget);
            if budget >= 1_000_000 && step == 1 {
                assert_eq!(stats.gradient_hits, 1);
                // Only the gradient picture is cached. The group is
                // composited against the current destination on every draw.
                assert_eq!(stats.gradient_builds, 0);
                assert_eq!(stats.backdrop_hits, 0);
                assert_eq!(stats.composition_bytes, 70 * 35 * 4);
            }
            if step == 7 {
                assert_eq!(scene.render_cache_bytes(), 0);
            }
            frames.push(scene.pixels().to_vec());
        }
        frames
    }
    for nested in [false, true] {
        let reference = exercise(0, nested);
        for budget in [100, 1_000_000] {
            for (i, (old, new)) in reference.iter().zip(exercise(budget, nested)).enumerate() {
                assert!(*old == new, "frame {i}, budget {budget}, nested {nested}");
            }
        }
    }
}

#[test]
fn gradient_lru_evicts_to_the_pixel_budget() {
    let mut scene = Scene::new(50, 50, 1.).unwrap();
    let panel = scene
        .append(scene.root(), at(0., 0., 50., 50.), panel(0))
        .unwrap();
    scene.set_render_cache_budget(2 * 50 * 50 * 4);
    for (color, hit) in [(1, 0), (2, 0), (1, 1), (3, 0), (2, 0)] {
        scene
            .set_gradient(
                panel,
                Some(LinearGradient {
                    from: Ink::Rgb(color),
                    to: Ink::Accent,
                    start: [0., 0.],
                    end: [1., 1.],
                }),
            )
            .unwrap();
        let stats = scene.render().unwrap();
        assert_eq!(stats.gradient_hits, hit);
        assert_eq!(stats.gradient_builds, 1 - hit);
        assert!(scene.render_cache_bytes() <= 20_000);
    }
}

#[test]
fn disabled_group_composites_once_over_light_and_dark_surfaces() {
    for k in [1, 2] {
        for (bg, stroke, expected) in [
            (0xffffff, 0xe0e0e0, 0xe9e9e9),
            (0x292929, 0x424242, 0x3a3a3a),
            (0, 0x3ff23f, 0x2caa2c),
        ] {
            let mut s = Scene::new(160 * k, 80 * k, k as f32).unwrap();
            s.apply(vec![Change::Visual(s.root(), panel(bg))]).unwrap();
            let field = s
                .append(
                    s.root(),
                    Style {
                        border: Rect::length(1.),
                        ..at(0., 0., 140., 32.)
                    },
                    Visual::Panel(Ink::Rgba(0), 0.),
                )
                .unwrap();
            s.control(field, "Choice", Role::Select(false)).unwrap();
            s.set_decoration(
                field,
                Decoration {
                    border: Some(Ink::Rgb(stroke)),
                    ..Default::default()
                },
            )
            .unwrap();
            s.append(field, at(0., 0., 24., 10.), panel(stroke))
                .unwrap();
            s.render().unwrap();
            s.set_disabled(field, true).unwrap();
            s.set_opacity(field, 0.7).unwrap();
            s.render().unwrap();
            let pixel = |x: usize, y: usize| s.pixels()[(y * 160 * k as usize + x) * k as usize];
            for (x, y) in [(10, 0), (2, 2), (40, 31)] {
                assert_eq!(pixel(x, y), expected);
            }
            assert_eq!(pixel(80, 10), bg);
            assert_eq!(s.hit_test(20, 20), None);
            s.set_opacity(field, 1.).unwrap();
            s.render().unwrap();
            assert_eq!(s.pixels()[10], stroke);
        }
    }
}

#[test]
fn single_paint_quantizes_after_applying_opacity() {
    for k in [1, 2] {
        for (bg, fg, one, group) in [
            (0, 0x3ff23f, 0x2ca92c, 0x2caa2c),
            (0xffffff, 0xe0e0e0, 0xe9e9e9, 0xe9e9e9),
            (0x292929, 0x424242, 0x3a3a3a, 0x3a3a3a),
        ] {
            for (fill, border) in [(true, false), (false, true), (true, true)] {
                let mut s = Scene::new(120 * k, 24 * k, k as f32).unwrap();
                s.apply(vec![Change::Visual(s.root(), panel(bg))]).unwrap();
                let h = s
                    .append(
                        s.root(),
                        Style {
                            border: Rect::length(if border { 1. } else { 0. }),
                            ..at(0., 0., 120., 24.)
                        },
                        Visual::Panel(if fill { Ink::Rgb(fg) } else { Ink::Rgba(0) }, 0.),
                    )
                    .unwrap();
                if border {
                    s.set_decoration(
                        h,
                        Decoration {
                            border: Some(Ink::Rgb(fg)),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                }
                s.set_opacity(h, 0.7).unwrap();
                s.render().unwrap();
                let expected = if fill && border { group } else { one };
                assert_eq!(s.pixels()[40], expected);
                assert_eq!(
                    s.pixels()[120 * k as usize * 8 + 40],
                    if fill { expected } else { bg }
                );
            }
        }
    }
}

#[test]
fn inset_outline_follows_corners_and_does_not_reflow_children() {
    for k in [1, 2] {
        let mut s = Scene::new(120 * k, 80 * k, k as f32).unwrap();
        let h = s
            .append(
                s.root(),
                at(10., 10., 90., 40.),
                Visual::Panel(Ink::Rgb(0), 8.),
            )
            .unwrap();
        let child = s.append(h, at(10., 0., 70., 30.), panel(0x333333)).unwrap();
        s.render().unwrap();
        let before = (s.bounds(h), s.bounds(child));
        assert_eq!(
            s.set_inset_outline(h, Some((-1., Ink::Accent))),
            Err(Error::Invalid)
        );
        s.set_inset_outline(h, Some((2., Ink::Accent))).unwrap();
        s.apply(vec![Change::Accent(0xabcdef)]).unwrap();
        assert_eq!(s.render().unwrap().measurements, 0);
        assert_eq!(before, (s.bounds(h), s.bounds(child)));
        let k = k as usize;
        let idx = |x, y| y * 120 * k + x;
        assert_eq!(s.pixels()[idx(10 * k, 10 * k)], 0xffffff);
        for d in 0..2 * k {
            for (x, y) in [
                (50 * k, 10 * k + d),
                (10 * k + d, 30 * k),
                (100 * k - 1 - d, 30 * k),
                (50 * k, 50 * k - 1 - d),
            ] {
                assert_eq!(s.pixels()[idx(x, y)], 0xabcdef);
            }
        }
        assert_eq!(s.pixels()[idx(50 * k, 12 * k)], 0x333333);
        s.set_inset_outline(h, None).unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels()[idx(50 * k, 10 * k)], 0x333333);
    }
}

#[test]
fn independent_overflow_axes_share_hit_and_group_clips() {
    let mut s = Scene::new(100, 100, 1.).unwrap();
    let root = s.root();
    s.apply(vec![Change::Visual(root, panel(0))]).unwrap();
    let outer = s.append(root, at(0., 0., 70., 70.), Visual::Empty).unwrap();
    let parent = s
        .append(outer, at(10., 10., 30., 30.), Visual::Empty)
        .unwrap();
    let child = s
        .append(parent, at(10., 10., 70., 70.), panel(0xffffff))
        .unwrap();
    s.control(child, "Target", Role::Button).unwrap();
    s.set_opacity(parent, 0.5).unwrap();
    for (x, y) in [(true, false), (false, true), (true, true), (false, false)] {
        s.set_overflow_visible(parent, x, y).unwrap();
        s.render().unwrap();
        for (px, py, shown) in [
            (30, 30, true),
            (50, 30, x),
            (30, 50, y),
            (50, 50, x && y),
            (75, 30, false),
        ] {
            assert_eq!(s.hit_test(px, py), shown.then_some(child));
            let c = s.pixels()[(py * 100 + px) as usize] & 255;
            assert!(
                if shown {
                    (127..=128).contains(&c)
                } else {
                    c == 0
                },
                "{x}/{y} at {px}/{py}: {c}"
            );
        }
    }
}

#[test]
fn independent_panel_colors_reset_to_shared_ink() {
    let mut s = Scene::new(100, 100, 1.).unwrap();
    let mut style = at(0., 0., 80., 80.);
    style.border = Rect::length(4.);
    let h = s.append(s.root(), style, panel(0)).unwrap();
    s.set_decoration(
        h,
        Decoration {
            border: Some(Ink::Rgb(0x112233)),
            ..Default::default()
        },
    )
    .unwrap();
    let colors = [0xff0000, 0x00ff00, 0x0000ff, 0xffffff];
    for enabled in [true, false] {
        s.set_border_colors(h, enabled.then_some(colors.map(Ink::Rgb)))
            .unwrap();
        s.render().unwrap();
        for (i, (x, y)) in [(40, 1), (78, 40), (40, 78), (1, 40)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                s.pixels()[y * 100 + x],
                if enabled { colors[i] } else { 0x112233 }
            );
        }
        assert_eq!(s.pixels()[4040], 0);
    }
}

#[test]
fn flex_baselines_follow_shaped_text_instead_of_box_bottoms() {
    for scale in [1, 2] {
        let mut s = Scene::new(300 * scale, 100 * scale, scale as f32).unwrap();
        let mut row = at(0., 0., 300., 100.);
        row.align_items = AlignItems::BASELINE;
        let parent = s.append(s.root(), row, Visual::Empty).unwrap();
        let mut add = |size, height| {
            s.append(
                parent,
                Style {
                    size: Size {
                        width: length(100.),
                        height: length(height),
                    },
                    ..Default::default()
                },
                Visual::Text("Hg".into(), size, 400, Ink::Rgb(0)),
            )
            .unwrap()
        };
        let a = add(14., 35.);
        let b = add(32., 60.);
        s.render().unwrap();
        let mut baseline = |h| {
            s.bounds(h).unwrap().unwrap().edges()[1] as f32
                + scale as f32 * s.text_metrics(h, None).unwrap().baseline
        };
        assert_eq!(baseline(a), baseline(b));
    }
}

#[test]
fn clipped_axis_stops_at_padding_edge_and_diagonals_mix_both_sides() {
    for k in [1, 2] {
        let mut s = Scene::new(240 * k, 120 * k, k as f32).unwrap();
        let mut style = at(16., 16., 64., 64.);
        style.border = Rect::length(4.);
        let h = s.append(s.root(), style, panel(0xffffff)).unwrap();
        s.set_overflow_visible(h, true, false).unwrap();
        s.set_border_colors(
            h,
            Some([0xff0000, 0x008000, 0x0000ff, 0xff00ff].map(Ink::Rgb)),
        )
        .unwrap();
        let child = s
            .append(h, at(44., 44., 36., 36.), panel(0x123456))
            .unwrap();
        s.control(child, "Child", Role::Button).unwrap();
        s.render().unwrap();
        let pixel = |x: u32, y: u32| s.pixels()[(y * 240 * k + x) as usize];
        assert_eq!(pixel(80 * k - 1, 16 * k), 0x7f4000);
        assert_eq!(pixel(16 * k, 16 * k), 0xff0080);
        assert_eq!(pixel(84 * k, 76 * k - 1), 0x123456);
        assert_eq!(pixel(70 * k, 76 * k), 0x0000ff);
        assert_eq!(s.hit_test(84 * k as i32, 76 * k as i32), None);
    }
}

#[test]
fn border_fan_diagonal_coverage() {
    // Independent Chrome captures. Each bit selects the upper or lower
    // adjacent blue code at half coverage, from the outer corner inward.
    for (scale, width, patterns) in [
        (1, 3, ["001", "001", "001", "001"]),
        (1, 4, ["0000", "0010", "0011", "0011"]),
        (1, 5, ["01000"; 4]),
        (2, 3, ["111101", "110111", "110111", "110111"]),
        (2, 4, ["00001000"; 4]),
        (2, 5, ["0100100000"; 4]),
    ] {
        let mut scene = Scene::new(448 * scale, 120 * scale, scale as f32).unwrap();
        let positions = [16, 128, 240, 352];
        for x in positions {
            let mut style = at(x as f32, 16., 64., 64.);
            style.border = Rect::length(width as f32);
            let h = scene.append(scene.root(), style, panel(0xffffff)).unwrap();
            scene
                .set_border_colors(
                    h,
                    Some([0xff0000, 0x008000, 0x0000ff, 0xff00ff].map(Ink::Rgb)),
                )
                .unwrap();
        }
        scene.render().unwrap();
        for (x, pattern) in positions.into_iter().zip(patterns) {
            for (i, c) in pattern.bytes().enumerate() {
                let i = i as u32 + 1;
                let pixel = |x, y| scene.pixels()[(y * 448 * scale + x) as usize];
                let r = (x + 64) * scale - i;
                assert_eq!(
                    pixel(r, 80 * scale - i),
                    0x00407f + u32::from(c - b'0'),
                    "x={x} scale={scale} width={width} i={i}"
                );
                assert_eq!(pixel(r, 16 * scale + i - 1), 0x7f4000);
            }
        }
    }
}
#[test]
fn opaque_border_joins_quantize_before_compositing() {
    let mut s = Scene::new(100, 100, 1.).unwrap();
    let mut style = at(16., 16., 64., 64.);
    style.border = Rect::length(4.);
    let h = s.append(s.root(), style, panel(0xffffff)).unwrap();
    s.set_border_colors(
        h,
        Some([0x3170ab, 0x512193, 0xab5826, 0x332244].map(Ink::Rgb)),
    )
    .unwrap();
    s.render().unwrap();
    for (x, y, color) in [
        (16, 16, 0x314977),
        (79, 16, 0x40489e),
        (16, 79, 0x6e3d35),
        (79, 79, 0x7d3c5c),
    ] {
        assert_eq!(s.pixels()[y * 100 + x], color);
    }
    s.set_border_colors(h, Some([Ink::Rgb(0x3170ab); 4]))
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[79 * 100 + 79], 0x3170ab);
}

fn radial_subtree(mut draw: impl FnMut(&mut Scene)) {
    for d in [1, 2] {
        let mut s = Scene::new(48 * d, 48 * d, d as f32).unwrap();
        let root = s.root();
        s.apply(vec![Change::Visual(root, panel(0x003366))])
            .unwrap();
        let h = s
            .append(root, at(4., 4., 32., 32.), panel(0xff0000))
            .unwrap();
        s.control(h, "Tile", Role::Button).unwrap();
        let png = Image::from_rgba8(1, 1, &[255; 4])
            .unwrap()
            .encode_bitmap(canvas::Encoding::Png)
            .unwrap();
        let child = s
            .append(
                h,
                at(0., 0., 32., 32.),
                Visual::Picture(Image::decode(&png).unwrap()),
            )
            .unwrap();
        s.set_image_fit(child, ImageFit::Stretch).unwrap();
        s.set_clip_radius(h, 4.).unwrap();
        let pixel = |s: &Scene, x: u32, y: u32| s.pixels()[(y * d * 48 * d + x * d) as usize];
        for (anchor, dx, x, other) in [(1., -6., 30, 10), (0., 6., 10, 30)] {
            let mask = RadialMask {
                center: [anchor, 1.],
                offset: [dx, -6.],
                radii: [6.75, 7.25],
                alpha: [0., 1.],
            };
            s.set_radial_mask(h, Some(mask)).unwrap();
            draw(&mut s);
            assert_eq!(pixel(&s, x, 30), 0x003366);
            assert_eq!(pixel(&s, other, 30), 0xffffff);
            assert_eq!(pixel(&s, 4, 4), 0x003366);
            assert_eq!(s.hit_test((x * d) as i32, (30 * d) as i32), Some(h));
            assert!(
                s.set_radial_mask(
                    h,
                    Some(RadialMask {
                        radii: [2., 1.],
                        ..mask
                    })
                )
                .is_err()
            );
        }
        // A pixel center one third of the way through the ramp blends the
        // flattened white image with the parent, never the red tile below it.
        s.set_radial_mask(
            h,
            Some(RadialMask {
                center: [0.5, 0.5],
                offset: [0.5 / d as f32; 2],
                radii: [3., 6.],
                alpha: [0., 1.],
            }),
        )
        .unwrap();
        draw(&mut s);
        assert_eq!(pixel(&s, 24, 20), 0x557799);
        s.set_opacity(h, 1. / 3.).unwrap();
        draw(&mut s);
        assert_eq!(pixel(&s, 30, 20), 0x557799);
        assert_eq!(pixel(&s, 20, 20), 0x003366);
        s.set_opacity(h, 1.).unwrap();
        s.set_radial_mask(h, None).unwrap();
        draw(&mut s);
        assert_eq!(pixel(&s, 10, 30), 0xffffff);
        assert_eq!(pixel(&s, 30, 30), 0xffffff);
    }
}

#[test]
fn radial_mask_subtree() {
    radial_subtree(|s| {
        s.render().unwrap();
    });
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn radial_mask_skia_gpu() {
    radial_subtree(|s| {
        let stats = s.render_skia_gpu().unwrap();
        assert!(stats.gpu_fallback.is_none());
        println!("{}", stats.gpu_renderer.unwrap());
    });
}

fn check_child_clip(mut draw: impl FnMut(&mut Scene)) {
    let mut s = Scene::new(64, 48, 1.).unwrap();
    let root = s.root();
    s.apply(vec![Change::Visual(root, panel(0))]).unwrap();
    let h = s.append(root, at(4., 4., 40., 20.), Visual::Empty).unwrap();
    s.set_decoration(
        h,
        Decoration {
            radii: [9., 0., 0., 9.],
            ..Default::default()
        },
    )
    .unwrap();
    let a = s.append(h, at(0., 0., 40., 20.), panel(0xff0000)).unwrap();
    let b = s.append(h, at(0., 20., 40., 20.), panel(0x00ff00)).unwrap();
    s.control(a, "First", Role::Button).unwrap();
    s.control(b, "Next", Role::Button).unwrap();
    s.scroll_area(h, 40.).unwrap();
    s.set_clip_children(h, true).unwrap();
    draw(&mut s);
    assert_eq!(s.pixels()[4 * 64 + 4], 0);
    assert_eq!(s.pixels()[4 * 64 + 43], 0xff0000);
    assert_eq!(s.hit_test(4, 4), None);
    assert_eq!(s.hit_test(20, 10), Some(a));
    s.set_render_timing(true);
    s.scroll_to(h, 20.).unwrap();
    draw(&mut s);
    assert_eq!(s.pixels()[4 * 64 + 4], 0);
    assert_eq!(s.pixels()[4 * 64 + 43], 0x00ff00);
    assert_eq!(s.hit_test(4, 4), None);
    assert_eq!(s.hit_test(20, 10), Some(b));
    s.set_clip_children(h, false).unwrap();
    draw(&mut s);
    assert_eq!(s.pixels()[4 * 64 + 4], 0x00ff00);
    assert_eq!(s.hit_test(4, 4), Some(b));

    let mut s = Scene::new(64, 48, 1.).unwrap();
    let root = s.root();
    let parent = s
        .append(
            root,
            at(2., 2., 40., 4.),
            Visual::Panel(Ink::Rgb(0x808080), 2.),
        )
        .unwrap();
    s.set_clip_children(parent, true).unwrap();
    draw(&mut s);
    let original = s.pixels().to_vec();
    let fill = s
        .append(parent, at(0., 0., 20., 4.), Visual::Panel(Ink::Rgb(0), 2.))
        .unwrap();
    draw(&mut s);
    let edge = 2 * 64 + 2;
    assert_eq!(s.pixels()[edge + 39], original[edge + 39]);
    assert_eq!(s.pixels()[edge + 10], 0);
    let coverage = 2.5_f32 - 1.5_f32.hypot(1.5);
    let alpha = (255. * coverage * coverage).round() as u32;
    let expected = ((original[edge] & 255) * (255 - alpha) + 127) / 255;
    assert_eq!(s.pixels()[edge], expected * 0x010101);
    s.remove(fill).unwrap();
    draw(&mut s);
    assert_eq!(s.pixels(), original);

    // Multiple overlapping descendants share one clip at the padding edge.
    let mut box_style = at(2., 12., 36., 28.);
    box_style.border = Rect::length(3.);
    let frame = s.append(root, box_style, panel(0x123456)).unwrap();
    s.set_decoration(
        frame,
        Decoration {
            radii: [12.; 4],
            ..Default::default()
        },
    )
    .unwrap();
    s.set_clip_children(frame, true).unwrap();
    draw(&mut s);
    let base = s.pixels().to_vec();
    s.append(frame, at(-3., -3., 36., 28.), panel(0xff0000))
        .unwrap();
    let top = s
        .append(frame, at(-3., -3., 36., 28.), panel(0x00ff00))
        .unwrap();
    s.control(top, "Content", Role::Button).unwrap();
    draw(&mut s);
    for (x, y) in [(3, 24), (5, 15)] {
        assert_eq!(s.pixels()[y * 64 + x], base[y * 64 + x]);
        assert_eq!(s.hit_test(x as i32, y as i32), None);
    }
    assert_eq!(s.pixels()[24 * 64 + 15], 0x00ff00);
    assert_eq!(s.hit_test(15, 24), Some(top));
}

#[test]
fn child_clip_software() {
    let mut i = 0;
    check_child_clip(|s| {
        let stats = s.render().unwrap();
        if i == 1 {
            assert_eq!(stats.layout_passes, 0);
        }
        i += 1;
    });
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn child_clip_skia_gpu() {
    check_child_clip(|s| {
        let stats = s.render_skia_gpu().unwrap();
        assert!(stats.gpu_fallback.is_none());
        println!("{}", stats.gpu_renderer.unwrap());
    });
}

fn check_motion_gradient(mut draw: impl FnMut(&mut Scene)) {
    let mut s = Scene::new(32, 12, 1.).unwrap();
    let h = s
        .append(s.root(), at(0., 0., 9., 4.), panel(0x0000ff))
        .unwrap();
    let g = BackgroundGradient {
        start: [0., 0.5],
        end: [1., 0.5],
        stops: [
            (0., Ink::Rgb(0xff0000)),
            (0.5, Ink::Rgba(0x00ff0000)),
            (1., Ink::Rgb(0xffffff)),
        ],
    };
    s.set_background_gradient(h, Some(g)).unwrap();
    draw(&mut s);
    assert_eq!(s.pixels()[4], 0x0000ff);
    assert_eq!(s.pixels()[1], 0xaa0055);
    assert_eq!(s.pixels()[7], 0xaaaaff);
    s.apply(vec![Change::Visual(h, panel(0x224466))]).unwrap();
    draw(&mut s);
    assert_eq!(s.pixels()[4], 0x224466);
    let mut invalid = g;
    invalid.stops[1].0 = 0.;
    assert!(s.set_background_gradient(h, Some(invalid)).is_err());
    s.set_background_gradient(h, None).unwrap();
    draw(&mut s);
    assert_eq!(&s.pixels()[..9], &[0x224466; 9]);
}

#[test]
fn motion_gradient_over_panel() {
    check_motion_gradient(|s| {
        s.render().unwrap();
    });
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn motion_gradient_skia_gpu() {
    check_motion_gradient(|s| {
        let stats = s.render_skia_gpu().unwrap();
        assert!(stats.gpu_fallback.is_none());
        println!("{}", stats.gpu_renderer.unwrap());
    });
}

#[test]
fn motion_cycles_use_absolute_time_and_live_width() {
    use std::time::{Duration, Instant};
    let mut s = Scene::new(240, 32, 1.).unwrap();
    let h = s.append(s.root(), at(40., 0., 20., 8.), panel(0)).unwrap();
    s.control(h, "Moving", Role::Button).unwrap();
    let start = Instant::now();
    s.set_clock_time(Some(start));
    let ms = Duration::from_millis;
    let slide = s
        .loop_translate_x(h, -1., 3., ms(100), Easing::Linear)
        .unwrap();
    let pulse = s
        .loop_opacity(h, [0.2, 1., 0.2], ms(100), Easing::Linear)
        .unwrap();
    for (elapsed, left, pixel) in [
        (0, 20, 0xcccccc),
        (25, 40, 0x666666),
        (50, 60, 0),
        (75, 80, 0x666666),
        (100, 20, 0xcccccc),
        (1050, 60, 0),
        (1055, 64, 0x141414),
    ] {
        assert_eq!(s.tick(start + ms(elapsed)), 2);
        assert_eq!(s.tick(start + ms(elapsed)), 0);
        s.render().unwrap();
        assert_eq!(s.bounds(h).unwrap().unwrap().edges()[0], left);
        assert_eq!(s.layout_bounds(h).unwrap().unwrap()[0], 40.);
        assert_eq!(s.hit_test(left + 1, 2), Some(h));
        assert_eq!(s.pixels()[left as usize], pixel);
    }
    s.apply(vec![Change::Layout(h, Box::new(at(40., 0., 40., 8.)))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.bounds(h).unwrap().unwrap().edges()[0], 88);
    assert!(s.stop(slide) && s.stop(pulse));
    s.set_translate_x_fraction(h, 0.).unwrap();
    s.set_opacity(h, 1.).unwrap();
    s.tick(start + ms(1100));
    s.render().unwrap();
    assert_eq!(s.pixels()[40], 0);
    assert_eq!(s.deadline(), None);
    assert!(
        s.loop_translate_x(h, 0., 1., Duration::ZERO, Easing::Linear)
            .is_err()
    );
    assert!(
        s.loop_opacity(h, [0., 1.1, 0.], ms(1), Easing::Linear)
            .is_err()
    );
    let _ = prefers_reduced_motion();
}

fn check_fraction_shift(mut draw: impl FnMut(&mut Scene)) {
    for z in [1, 2] {
        let mut s = Scene::new(240 * z, 32 * z, z as f32).unwrap();
        let h = s.append(s.root(), at(0., 0., 79.2, 16.), panel(0)).unwrap();
        let child = s.append(h, at(0., 0., 79.2, 8.), panel(0)).unwrap();
        s.control(child, "Slide", Role::Button).unwrap();
        s.set_background_gradient(
            child,
            Some(BackgroundGradient {
                start: [0., 0.],
                end: [1., 0.],
                stops: [
                    (0., Ink::Rgb(0)),
                    (0.5, Ink::Rgb(0xffffff)),
                    (1., Ink::Rgb(0)),
                ],
            }),
        )
        .unwrap();
        for factor in [0., 1., 2., 0.] {
            s.set_translate_x_fraction(h, factor).unwrap();
            draw(&mut s);
            let [l, _, r, _] = s.bounds(child).unwrap().unwrap().edges();
            let dx = factor * 79.2 * z as f32;
            assert_eq!(r - l, 79 * z as i32);
            assert_eq!(s.layout_bounds(child).unwrap().unwrap(), [0., 0., 79.2, 8.]);
            assert_eq!(s.hit_test(l, 1), Some(child));
            assert_eq!(s.hit_test(r, 1), None);
            let x = s.local_point(child, l + 8, 1).unwrap()[0];
            assert!((x - (l as f32 + 8.5 - dx)).abs() < 0.0001);
            let v = (255. * 2. * x / (r - l) as f32).round() as u32;
            assert_eq!(s.pixels()[(l + 8) as usize], v * 0x010101);
        }
    }
}
#[test]
fn fraction_shift_software() {
    check_fraction_shift(|s| {
        s.render().unwrap();
    });
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn fraction_shift_skia_gpu() {
    check_fraction_shift(skia_gpu_frames());
}

fn check_inset_shadow(mut draw: impl FnMut(&mut Scene)) {
    for z in [1, 2] {
        let mut s = Scene::new(80 * z, 48 * z, z as f32).unwrap();
        let mut style = at(0., 0., 64., 32.);
        style.border = Rect {
            left: length(3.),
            right: length(2.),
            top: length(1.),
            bottom: length(4.),
        };
        style.padding = Rect::length(5.);
        let h = s.append(s.root(), style, panel(0xffffff)).unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgb(0x008800)),
                radii: [6.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        s.control(h, "Target", Role::Button).unwrap();
        draw(&mut s);
        let original = s.pixels().to_vec();
        let bounds = s.layout_bounds(h).unwrap();
        let pixel = |s: &Scene, x: u32, y: u32| s.pixels()[((y * 80 * z + x) * z) as usize];
        let layers = [(1., Ink::Rgb(0)), (2., Ink::Rgb(0x336699))];
        s.set_inset_shadows(h, &layers).unwrap();
        assert!(
            s.set_inset_shadows(h, &[layers[1], (f32::NAN, Ink::Accent)])
                .is_err()
        );
        draw(&mut s);
        assert_eq!(pixel(&s, 32, 0), 0x008800);
        assert_eq!(pixel(&s, 32, 1), 0);
        assert_eq!(pixel(&s, 32, 2), 0x336699);
        assert_eq!(pixel(&s, 32, 3), 0xffffff);
        s.set_inset_shadows(h, &layers[..1]).unwrap();
        draw(&mut s);
        assert_eq!(pixel(&s, 32, 1), 0);
        assert_eq!(pixel(&s, 32, 2), 0xffffff);
        s.set_inset_shadows(h, &[]).unwrap();
        draw(&mut s);
        assert_eq!(s.pixels(), original);
        assert!(s.set_inset_shadow(h, Some((-1., Ink::Accent))).is_err());
        assert!(
            s.set_inset_shadow(h, Some((f32::NAN, Ink::Accent)))
                .is_err()
        );
        s.set_inset_shadow(h, Some((2., Ink::Rgb(0x0000ff))))
            .unwrap();
        draw(&mut s);
        assert_eq!(s.layout_bounds(h).unwrap(), bounds);
        for (x, y) in [(2, 16), (62, 16), (32, 0), (32, 28)] {
            assert_eq!(pixel(&s, x, y), 0x008800);
        }
        for (x, y) in [
            (3, 16),
            (4, 16),
            (60, 16),
            (61, 16),
            (32, 1),
            (32, 2),
            (32, 26),
            (32, 27),
        ] {
            assert_eq!(pixel(&s, x, y), 0x0000ff);
        }
        assert_eq!(pixel(&s, 5, 16), 0xffffff);
        assert_eq!(pixel(&s, 0, 0), 0xffffff);
        s.set_inset_outline(h, Some((1., Ink::Rgb(0xff0000))))
            .unwrap();
        draw(&mut s);
        assert_eq!(pixel(&s, 32, 0), 0xff0000);
        assert_eq!(pixel(&s, 32, 1), 0x0000ff);
        s.set_inset_outline(h, None).unwrap();
        let child = s.append(h, at(16., 0., 8., 6.), panel(0x112233)).unwrap();
        draw(&mut s);
        assert_eq!(pixel(&s, 20, 1), 0x112233);
        s.remove(child).unwrap();
        s.set_inset_shadow(h, None).unwrap();
        draw(&mut s);
        assert_eq!(s.pixels(), original);
        s.set_inset_shadow(h, Some((64., Ink::Rgb(0x334455))))
            .unwrap();
        draw(&mut s);
        assert_eq!(pixel(&s, 32, 16), 0x334455);
        s.set_inset_shadow(h, Some((0., Ink::Accent))).unwrap();
        draw(&mut s);
        assert_eq!(s.pixels(), original);
    }
}

#[test]
fn inset_shadow_software() {
    check_inset_shadow(|s| {
        s.render().unwrap();
    });
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn inset_shadow_skia_gpu() {
    check_inset_shadow(|s| {
        let stats = s.render_skia_gpu().unwrap();
        assert!(stats.gpu_fallback.is_none());
        println!("{}", stats.gpu_renderer.unwrap());
    });
}

fn check_oversized_corners(mut draw: impl FnMut(&mut Scene)) {
    for z in [1, 2] {
        let mut s = Scene::new(32 * z, 40 * z, z as f32).unwrap();
        let mut style = at(0., 0., 24., 32.);
        style.border = Rect::length(1.);
        style.border.left = length(0.);
        let h = s.append(s.root(), style, panel(0x111111)).unwrap();
        s.control(h, "Panel", Role::Button).unwrap();
        let decorate = |s: &mut Scene, r| {
            s.set_decoration(
                h,
                Decoration {
                    border: Some(Ink::Rgb(0x009900)),
                    radii: [0., r, r, 0.],
                    ..Default::default()
                },
            )
            .unwrap()
        };
        decorate(&mut s, 10000.);
        draw(&mut s);
        let snapshot = s.pixels().to_vec();
        assert_eq!(snapshot[4 * z as usize], 0x009900);
        assert_eq!(snapshot[16 * z as usize], 0xffffff);
        if z == 2 {
            assert_eq!(snapshot[24], 0xffffff);
        }
        let scale = z as i32;
        assert_eq!(s.hit_test(16 * scale, 0), None);
        assert_eq!(s.hit_test(8 * scale, 0), Some(h));
        decorate(&mut s, 16.);
        draw(&mut s);
        assert_eq!(s.pixels(), snapshot);
        s.set_clip_children(h, true).unwrap();
        let child = s.append(h, at(0., 0., 24., 32.), panel(0xff0000)).unwrap();
        s.control(child, "Child", Role::Button).unwrap();
        decorate(&mut s, 10000.);
        draw(&mut s);
        assert_eq!(s.hit_test(17 * scale, scale), None);
        assert_eq!(s.hit_test(8 * scale, 2 * scale), Some(child));
        assert_eq!(s.pixels()[(32 * z * z * 2 + 8 * z) as usize], 0xff0000);
        let clipped = s.pixels().to_vec();
        decorate(&mut s, 16.);
        draw(&mut s);
        assert_eq!(s.pixels(), clipped);
    }
}
#[test]
fn oversized_corners_software() {
    check_oversized_corners(|s| {
        s.render().unwrap();
    });
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn oversized_corners_skia_gpu() {
    check_oversized_corners(|s| {
        assert!(s.render_skia_gpu().unwrap().gpu_fallback.is_none());
    });
}

#[cfg(windows)]
#[test]
fn transparent_multiline_lcd_uses_live_backdrop() {
    for z in [1, 2] {
        let make = |opaque: bool| {
            let mut s = Scene::new(200 * z, 80 * z, z as f32).unwrap();
            let root = s.root();
            let base = s
                .append(root, at(10., 8., 140., 54.), panel(0xffffff))
                .unwrap();
            let patch = s
                .append(base, at(8., 8., 20., 30.), panel(0xffffff))
                .unwrap();
            let mut style = at(0., 0., 140., 54.);
            style.padding = Rect::length(6.);
            let h = s
                .append(
                    base,
                    style,
                    if opaque {
                        panel(0xffffff)
                    } else {
                        Visual::Panel(Ink::Rgba(0), 0.)
                    },
                )
                .unwrap();
            s.text_area(h, "Notes", "Alpha\nBeta\nGamma\nDelta")
                .unwrap();
            s.set_editor_color(h, Ink::Rgb(0x242424)).unwrap();
            s.set_editor_layout_padding(h, true).unwrap();
            s.set_editor_subpixel(h, true).unwrap();
            s.set_text_style(
                h,
                TextStyle {
                    families: vec!["Segoe UI".into()],
                    line_height: Some(20.),
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            (s, base, patch, h)
        };
        let (mut s, base, patch, h) = make(false);
        let (mut reference, _, _, field) = make(true);
        let colored = |s: &Scene| s.pixels().iter().any(|p| p & 255 != (p >> 8) & 255);
        assert!(colored(&s));
        assert!(s.pixels() == reference.pixels());
        let before = s.pixels().to_vec();
        s.apply(vec![Change::Visual(patch, panel(0x777777))])
            .unwrap();
        let damage = s.render().unwrap().damage.unwrap().edges();
        assert!(damage[2] - damage[0] < 140 * z as i32);
        let partial = s.pixels().to_vec();
        assert!(partial != before);
        s.set_editor_subpixel(h, false).unwrap();
        s.render().unwrap();
        assert!(!colored(&s));
        s.set_editor_subpixel(h, true).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == partial);
        s.apply(vec![Change::Visual(patch, panel(0xffffff))])
            .unwrap();
        s.render().unwrap();
        assert!(s.pixels() == before);
        s.set_opacity(base, 0.5).unwrap();
        s.render().unwrap();
        assert!(!colored(&s));
        s.set_opacity(base, 1.).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == before);
        s.dispatch(Input::Focus(h));
        reference.dispatch(Input::Focus(field));
        for edit in [
            || Edit::All,
            || Edit::Left(false),
            || Edit::Down(false),
            || Edit::Down(false),
            || Edit::Down(false),
            || Edit::Home(true),
        ] {
            s.edit(edit());
            reference.edit(edit());
            s.render().unwrap();
            reference.render().unwrap();
            assert!(s.pixels() == reference.pixels());
        }
    }
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn transparent_editor_lcd_is_software_only() {
    let mut s = Scene::new(160, 60, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            at(0., 0., 140., 50.),
            Visual::Panel(Ink::Rgba(0xffffff00), 0.),
        )
        .unwrap();
    s.text_area(h, "Notes", "Alpha\nBeta").unwrap();
    s.set_editor_layout_padding(h, true).unwrap();
    s.set_editor_color(h, Ink::Rgb(0x242424)).unwrap();
    s.set_editor_subpixel(h, true).unwrap();
    s.render().unwrap();
    let before = s.pixels().to_vec();
    assert!(before.iter().any(|p| p & 255 != (p >> 8) & 255));
    assert!(s.render_skia_gpu().unwrap().gpu_fallback.is_none());
    assert!(s.pixels().iter().all(|p| p & 255 == (p >> 8) & 255));
    assert!(s.pixels().contains(&0x242424));
    s.apply(vec![Change::Visual(s.root(), panel(0xffffff))])
        .unwrap();
    s.render().unwrap();
    assert!(s.pixels() == before);
}

fn check_outer_outline(mut draw: impl FnMut(&mut Scene)) {
    for z in [1, 2] {
        let mut s = Scene::new(80 * z, 60 * z, z as f32).unwrap();
        let patch = s
            .append(s.root(), at(42., 24., 1., 2.), panel(0xffffff))
            .unwrap();
        let parent = s
            .append(s.root(), at(8., 8., 56., 40.), Visual::Empty)
            .unwrap();
        let h = s
            .append(parent, at(1., 8., 32., 20.), panel(0x112233))
            .unwrap();
        s.control(h, "Target", Role::Button).unwrap();
        let px = |s: &Scene, x: u32, y: u32| s.pixels()[((y * 80 * z + x) * z) as usize];
        draw(&mut s);
        let original = s.pixels().to_vec();
        let bounds = s.layout_bounds(h).unwrap();
        for w in [-1., f32::NAN, f32::INFINITY] {
            assert!(s.set_outer_outline(h, Some((w, Ink::Accent))).is_err());
        }
        s.set_outer_outline(h, Some((3., Ink::Rgb(0xff0000))))
            .unwrap();
        draw(&mut s);
        assert_eq!(s.layout_bounds(h).unwrap(), bounds);
        assert_eq!(s.hit_test(42 * z as i32, 25 * z as i32), None);
        assert_eq!(s.hit_test(39 * z as i32, 25 * z as i32), Some(h));
        for (x, y) in [(8, 22), (43, 13), (42, 25), (20, 38)] {
            assert_eq!(px(&s, x, y), 0xff0000);
        }
        // Damage only the exterior ring, without intersecting the border box.
        s.apply(vec![Change::Visual(patch, panel(0x123456))])
            .unwrap();
        draw(&mut s);
        assert_eq!(px(&s, 42, 25), 0xff0000);
        s.apply(vec![Change::Visual(patch, panel(0xffffff))])
            .unwrap();
        draw(&mut s);
        assert_eq!(px(&s, 7, 22), 0xffffff);
        assert_eq!(px(&s, 20, 16), 0x112233);
        s.set_outer_outline(h, Some((1., Ink::Rgb(0x00ff00))))
            .unwrap();
        draw(&mut s);
        assert_eq!(px(&s, 42, 25), 0xffffff);
        assert_eq!(px(&s, 41, 25), 0x00ff00);
        assert!(s.set_outline_offset(h, f32::NAN).is_err());
        s.set_outline_offset(h, 2.).unwrap();
        draw(&mut s);
        assert_eq!(px(&s, 41, 25), 0xffffff);
        assert_eq!(px(&s, 42, 25), 0xffffff);
        assert_eq!(px(&s, 43, 25), 0x00ff00);
        assert_eq!(px(&s, 6, 25), 0xffffff);
        assert_eq!(s.layout_bounds(h).unwrap(), bounds);
        assert_eq!(s.hit_test(43 * z as i32, 25 * z as i32), None);
        s.set_outline_offset(h, -3.).unwrap();
        draw(&mut s);
        assert_eq!(px(&s, 43, 25), 0xffffff);
        assert_eq!(px(&s, 38, 25), 0x00ff00);
        assert_eq!(px(&s, 39, 25), 0x112233);
        s.set_outline_offset(h, 0.).unwrap();
        s.set_outer_outline(h, None).unwrap();
        draw(&mut s);
        assert!(s.pixels() == original);
        s.set_decoration(
            h,
            Decoration {
                radii: [0., 8., 8., 0.],
                ..Default::default()
            },
        )
        .unwrap();
        s.set_outer_outline(h, Some((3., Ink::Rgb(0xff0000))))
            .unwrap();
        draw(&mut s);
        assert_eq!(px(&s, 43, 13), 0xffffff);
        assert_eq!(px(&s, 8, 13), 0xff0000);
        assert_eq!(px(&s, 40, 17), 0xff0000);
        s.apply(vec![Change::Layout(h, Box::new(at(14., 8., 32., 20.)))])
            .unwrap();
        draw(&mut s);
        assert_eq!(px(&s, 8, 13), 0xffffff);
        assert_eq!(px(&s, 55, 25), 0xff0000);
        s.set_outer_outline(h, Some((0., Ink::Accent))).unwrap();
        draw(&mut s);
        assert_eq!(px(&s, 55, 25), 0xffffff);
    }
}
#[test]
fn outer_outline_software() {
    check_outer_outline(|s| {
        s.render().unwrap();
    });
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn outer_outline_skia_gpu() {
    check_outer_outline(skia_gpu_frames());
}

#[test]
fn host_boundary_and_modal_scope() {
    let mut s = Scene::new(140, 80, 1.).unwrap();
    let h = s
        .append(s.root(), at(10., 10., 40., 24.), panel(0))
        .unwrap();
    s.control(h, "First", Role::Button).unwrap();
    s.render().unwrap();
    let tab = |s: &mut Scene, rev| {
        s.dispatch(Input::Tab(rev));
        s.focused()
    };
    assert_eq!(tab(&mut s, false), Some(h));
    assert_eq!(tab(&mut s, false), Some(h));
    s.set_tab_boundary(TabBoundary::Exit);
    assert_eq!(tab(&mut s, false), None);
    assert_eq!(s.take_tab_exit(), Some(false));
    assert_eq!(s.take_tab_exit(), None);
    let k = s
        .append(s.root(), at(60., 10., 40., 24.), panel(0))
        .unwrap();
    s.control(k, "Second", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(tab(&mut s, true), Some(k));
    assert_eq!(tab(&mut s, true), Some(h));
    s.set_tab_boundary(TabBoundary::Stop);
    assert_eq!(tab(&mut s, true), Some(h));
    assert_eq!(s.take_tab_exit(), None);
    s.set_tab_boundary(TabBoundary::Exit);
    assert_eq!(tab(&mut s, true), None);
    assert_eq!(s.take_tab_exit(), Some(true));
    assert_eq!(tab(&mut s, false), Some(h));
    let root = s.modal_layer(h, Visual::Empty).unwrap();
    let child = s.append(root, at(10., 10., 40., 24.), panel(0)).unwrap();
    s.control(child, "Close", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(tab(&mut s, false), Some(child));
    assert_eq!(tab(&mut s, true), Some(child));
    assert_eq!(s.take_tab_exit(), None);
}

#[test]
fn typography_remeasures_repaints_and_resets() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(400, 150, scale).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    position: Position::Absolute,
                    ..Default::default()
                },
                Visual::Text("HHHH".into(), 16., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.render().unwrap();
        let initial = s.pixels().to_vec();
        let width = s.layout_bounds(h).unwrap().unwrap()[2];
        let advance = s.text_metrics(h, None).unwrap().width;
        for spacing in [2., -1., 0.] {
            s.set_typography(
                h,
                Typography {
                    letter_spacing: spacing,
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            assert_eq!(
                s.text_metrics(h, None).unwrap().width,
                advance + 4. * spacing
            );
            assert_eq!(
                s.layout_bounds(h).unwrap().unwrap()[2],
                width + 4. * spacing
            );
            assert_eq!(s.pixels() == initial, spacing == 0.);
        }
        for t in [
            Typography {
                letter_spacing: f32::INFINITY,
                ..Default::default()
            },
            Typography {
                features: vec![([0; 4], 1)],
                ..Default::default()
            },
            Typography {
                variations: vec![(*b"wght", f32::NAN)],
                ..Default::default()
            },
        ] {
            assert!(s.set_typography(h, t).is_err());
        }
    }
}

fn check_label_box(mut draw: impl FnMut(&mut Scene)) {
    for z in [1, 2] {
        let mut s = Scene::new(160 * z, 80 * z, z as f32).unwrap();
        let mut layout = at(12., 16., 112., 36.);
        layout.border = Rect::length(2.);
        let h = s
            .append(
                s.root(),
                layout,
                Visual::Text("Text".into(), 16., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.control(h, "Text", Role::Button).unwrap();
        let px =
            |s: &Scene, x: u32, y: u32| s.pixels()[((y * 160 * z + x) * z) as usize] & 0xffffff;
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgb(0x008000)),
                radii: [5.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        draw(&mut s);
        let initial = s.pixels().to_vec();
        assert_eq!(px(&s, 55, 16), 0x008000);
        assert_eq!(px(&s, 12, 16), 0xffffff);
        assert_eq!(px(&s, 55, 25), 0xffffff);
        assert!((19..44).any(|y| (15..49).any(|x| px(&s, x, y) == 0)));
        s.set_border_colors(h, Some([0xff0000, 0x00ff00, 0x0000ff, 0].map(Ink::Rgb)))
            .unwrap();
        draw(&mut s);
        assert_eq!(px(&s, 55, 16), 0xff0000);
        assert_eq!(px(&s, 123, 30), 0x00ff00);
        assert_eq!(px(&s, 55, 51), 0x0000ff);
        assert_eq!(px(&s, 12, 30), 0);
        s.set_border_colors(h, None).unwrap();
        s.set_transform(
            h,
            Affine {
                translate: [4.25, 1.25],
                ..Default::default()
            },
        )
        .unwrap();
        draw(&mut s);
        let x = 19 * z as i32;
        let y = 32 * z as i32;
        assert_eq!(s.hit_test(x, y), Some(h));
        assert_eq!(s.hit_test(13 * z as i32, y), None);
        let pt = s.local_point(h, x, y).unwrap();
        assert_eq!(pt[0], x as f32 + 0.5 - 16.25 * z as f32);
        assert_eq!(px(&s, 12, 30), 0xffffff);
        assert_eq!(px(&s, 55, 18), 0x008000);
        assert!((21..44).any(|y| (22..54).any(|x| px(&s, x, y) < 0x808080)));
        s.set_transform(h, Affine::default()).unwrap();
        draw(&mut s);
        assert!(s.pixels() == initial);
        s.set_decoration(h, Decoration::default()).unwrap();
        draw(&mut s);
        assert_eq!(px(&s, 55, 16), 0xffffff);
    }
}
#[test]
fn label_box_software() {
    check_label_box(|s| {
        s.render().unwrap();
    });
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn label_box_skia_gpu() {
    check_label_box(skia_gpu_frames());
}

#[cfg(all(windows, feature = "skia-gpu"))]
fn skia_gpu_frames() -> impl FnMut(&mut Scene) {
    let adapter = std::env::var("RUVIS_TEST_LUID")
        .ok()
        .map(|v| v.parse().unwrap());
    let mut renderer = SkiaGpuRenderer::new(adapter).unwrap();
    move |scene| {
        let stats = renderer.render(scene, true).unwrap();
        assert!(stats.gpu_fallback.is_none());
        println!("{}", stats.gpu_renderer.unwrap());
    }
}
#[test]
fn rounded_inset_clip_has_a_half_open_fringe() {
    for z in [1, 2] {
        for (w, h) in [(32, 12), (12, 32), (12, 12), (24, 24)] {
            for (x, y) in [(4, 4), (5, 4), (4, 5), (5, 5)] {
                let mut s = Scene::new(40 * z, 40 * z, z as f32).unwrap();
                let root = s.append(s.root(), at(0., 0., 40., 40.), panel(0)).unwrap();
                let mut style = at(x as f32, y as f32, w as f32, h as f32);
                style.border = Rect::length(1.);
                let node = s.append(root, style, panel(0)).unwrap();
                s.set_decoration(
                    node,
                    Decoration {
                        border: Some(Ink::Rgba(0)),
                        radii: [w.min(h) as f32 * 0.5; 4],
                        ..Default::default()
                    },
                )
                .unwrap();
                s.set_inset_shadow(node, Some((1., Ink::Rgb(0xffffff))))
                    .unwrap();
                s.render().unwrap();
                let pixel = |i, j| s.pixels()[(((y * z + j) * 40 * z) + x * z + i) as usize];
                let (width, height) = (w * z, h * z);
                // The padding mask admits the minimum fringe but excludes its far edge.
                assert_eq!(pixel(width - z, height / 2), 0);
                assert_eq!(pixel(width / 2, height - z), 0);
                assert!(pixel(width - z - 1, height / 2) > 0);
                assert!(pixel(width / 2, height - z - 1) > 0);
                // With an even origin the curved minimum edges have nonzero coverage.
                if x % 2 == 0 && y % 2 == 0 {
                    if h <= w {
                        assert!(pixel(z - 1, height / 2) > 0);
                    }
                    if w <= h {
                        assert!(pixel(width / 2, z - 1) > 0);
                    }
                }
            }
        }
    }
}
#[test]
fn rounded_border_covers_inset_rings_without_background_bleed() {
    let mut s = Scene::new(64, 24, 1.).unwrap();
    let root = s
        .append(s.root(), at(0., 0., 64., 24.), panel(0xffffff))
        .unwrap();
    let mut style = at(0., 0., 64., 24.);
    style.border = Rect::length(1.);
    let h = s.append(root, style, panel(0x0f6cbd)).unwrap();
    let black = Ink::Rgb(0);
    s.set_decoration(
        h,
        Decoration {
            border: Some(black),
            radii: [100.; 4],
            ..Default::default()
        },
    )
    .unwrap();
    s.set_inset_shadows(h, &[(1., black), (2., Ink::Rgb(0xffffff))])
        .unwrap();
    s.render().unwrap();
    // Chrome reference red channel across the silhouette and padding clip.
    for (x, y, red) in [
        (7, 0, 217),
        (8, 0, 133),
        (9, 1, 42),
        (11, 1, 15),
        (7, 2, 27),
    ] {
        let actual = ((s.pixels()[64 * y + x] >> 16) & 255) as u8;
        assert!(actual.abs_diff(red) <= 2, "{x},{y}: {actual}");
    }
}

// Some Windows document fonts (including Calibri) have a 1-bit strike at
// 16 ppem. Exercise LCD compositing with a file-backed outline face instead.
#[cfg(windows)]
fn lcd_style() -> TextStyle {
    TextStyle {
        families: vec!["Segoe UI".into()],
        ..Default::default()
    }
}

#[cfg(windows)]
fn lcd_label(scene: &mut Scene, parent: Handle, style: Style, text: Visual) {
    let label = scene.append(parent, style, text).unwrap();
    scene.set_text_style(label, lcd_style()).unwrap();
}

#[cfg(not(windows))]
#[test]
fn compositing_hint_validates_handles_without_changing_paint() {
    let mut scene = Scene::new(64, 32, 1.).unwrap();
    let h = scene
        .append(scene.root(), at(2., 2., 48., 24.), panel(0x2468ac))
        .unwrap();
    scene.render().unwrap();
    let before = scene.pixels().to_vec();
    scene.set_compositing_hint(h, true).unwrap();
    assert!(scene.render().unwrap().damage.is_none());
    assert_eq!(scene.pixels(), before);
    scene.remove(h).unwrap();
    assert_eq!(scene.set_compositing_hint(h, false), Err(Error::Stale));
}

#[cfg(windows)]
#[test]
fn transparent_editor_recovers_lcd_after_caret_overlay() {
    let mut s = Scene::new(320, 40, 1.).unwrap();
    let root = s
        .append(s.root(), at(0., 0., 320., 40.), panel(0xffffff))
        .unwrap();
    let mut fields = Vec::new();
    for x in [0., 160.] {
        let owner = s.append(root, at(x, 0., 150., 36.), Visual::Empty).unwrap();
        let h = s
            .append(
                owner,
                at(4., 4., 140., 28.),
                Visual::Panel(Ink::Rgba(0), 0.),
            )
            .unwrap();
        s.text_field(h, "Field", "Read only").unwrap();
        s.set_text_style(h, lcd_style()).unwrap();
        s.set_editor_color(h, Ink::Rgb(0x242424)).unwrap();
        s.set_editor_layout_padding(h, true).unwrap();
        s.set_editor_subpixel(h, true).unwrap();
        s.set_focus_ring(h, false).unwrap();
        fields.push((owner, h));
    }
    let right = |s: &Scene| {
        s.pixels()
            .chunks_exact(320)
            .flat_map(|r| r[164..304].iter().copied())
            .collect::<Vec<_>>()
    };
    let lcd = |p: &[u32]| p.iter().any(|c| c & 255 != (c >> 8) & 255);
    s.render().unwrap();
    let before = right(&s);
    assert!(lcd(&before));
    let (owner, h) = fields[0];
    s.focus_preserving_modality(h).unwrap();
    s.render().unwrap();
    assert_eq!(right(&s), before);
    s.set_outer_outline(owner, Some((2., Ink::Rgba(0))))
        .unwrap();
    s.render().unwrap();
    let gray = right(&s);
    assert!(!lcd(&gray));
    assert!(gray.iter().any(|c| c & 255 < 128));
    s.apply(vec![Change::Visual(fields[1].0, panel(0xffffff))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(right(&s), before);
    s.apply(vec![Change::Visual(fields[1].0, Visual::Empty)])
        .unwrap();
    s.render().unwrap();
    assert_eq!(right(&s), gray);
    s.set_editor_read_only(h, true).unwrap();
    s.render().unwrap();
    assert_eq!(right(&s), gray);
    s.set_editor_selection(h, 0, 9).unwrap();
    s.render().unwrap();
    assert_eq!(right(&s), before);
    s.set_editor_selection(h, 0, 0).unwrap();
    s.set_editor_read_only(h, false).unwrap();
    s.render().unwrap();
    assert_eq!(right(&s), gray);
    let backing = fields[1].0;
    let mut frame = at(160., 0., 150., 36.);
    frame.border = Rect {
        left: length(1.),
        right: length(1.),
        top: length(1.),
        bottom: length(1.),
    };
    s.apply(vec![
        Change::Layout(backing, Box::new(frame)),
        Change::Visual(backing, Visual::Panel(Ink::Rgb(0xffffff), 4.)),
    ])
    .unwrap();
    for (border, expected) in [
        (Ink::Rgba(0), false),
        (Ink::Rgb(0xffffff), true),
        (Ink::Rgba(0xfffffffe), false),
    ] {
        s.set_decoration(
            backing,
            Decoration {
                border: Some(border),
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        assert_eq!(lcd(&right(&s)), expected);
    }
    s.apply(vec![Change::Visual(backing, panel(0xffffff))])
        .unwrap();
    s.render().unwrap();
    assert!(lcd(&right(&s)));
    s.apply(vec![
        Change::Layout(backing, Box::new(at(160., 0., 150., 36.))),
        Change::Visual(backing, Visual::Empty),
    ])
    .unwrap();
    s.set_decoration(backing, Decoration::default()).unwrap();
    s.blur_if_focused(h).unwrap();
    s.render().unwrap();
    assert_eq!(right(&s), before);
}

#[cfg(windows)]
#[test]
fn caret_foreground_compares_clipped_label_backings_in_paint_order() {
    // Chrome 159, a focused field, a positioned opaque panel and a clipped run.
    // Equal inscribed areas keep the earlier backing. A larger one replaces it.
    for scale in [1, 2] {
        for (width, radius, gap, lcd) in [
            (320., 4., 20., false),
            (321., 4., 20., false),
            (319., 4., 20., true),
            (320., 12., 20., true),
            (320., 0., 20., false),
            (320., 4., 65., scale == 1),
        ] {
            let mut s = Scene::new(368 * scale, 280 * scale, scale as f32).unwrap();
            let field = s
                .append(s.root(), at(24., 24., 320., 32.), panel(0xffffff))
                .unwrap();
            let edit = s
                .append(field, at(12., 1., 290., 30.), Visual::Empty)
                .unwrap();
            s.text_field(edit, "Field", "abc").unwrap();
            s.set_outer_outline(field, Some((2., Ink::Rgba(0))))
                .unwrap();
            let previous = s
                .append(
                    s.root(),
                    at(24., 56. + gap, width, 32.),
                    Visual::Panel(Ink::Rgb(0xffffff), radius),
                )
                .unwrap();
            let y = 88. + gap * 2.;
            let current = s
                .append(
                    s.root(),
                    at(24., y, 320., 32.),
                    Visual::Panel(Ink::Rgb(0xffffff), 4.),
                )
                .unwrap();
            for h in [previous, current] {
                s.set_positioned_paint(h, true).unwrap();
            }
            s.set_clip_children(current, true).unwrap();
            lcd_label(
                &mut s,
                current,
                at(13., 6., 96., 20.),
                Visual::Text("Alpha".into(), 14., 400, Ink::Rgb(0x242424)),
            );
            let colored = |s: &mut Scene| {
                s.render().unwrap();
                let k = scale as usize;
                let px = s
                    .pixels()
                    .chunks_exact(368 * k)
                    .skip((y as usize + 4) * k)
                    .take(24 * k)
                    .flat_map(|r| &r[32 * k..110 * k]);
                assert!(px.clone().any(|p| p & 255 < 128));
                px.into_iter().any(|p| p & 255 != (p >> 8) & 255)
            };
            assert!(colored(&mut s));
            s.focus_preserving_modality(edit).unwrap();
            s.set_editor_selection(edit, 3, 3).unwrap();
            assert_eq!(colored(&mut s), lcd, "{scale}x {width} {radius} {gap}");
            s.set_editor_selection(edit, 0, 2).unwrap();
            assert!(colored(&mut s));
            s.set_editor_selection(edit, 3, 3).unwrap();
            assert_eq!(colored(&mut s), lcd);
            s.set_clip_children(current, false).unwrap();
            assert!(colored(&mut s));
            s.set_clip_children(current, true).unwrap();
            s.set_positioned_paint(previous, false).unwrap();
            assert!(colored(&mut s));
            s.set_positioned_paint(previous, true).unwrap();
            assert_eq!(colored(&mut s), lcd);
            s.set_outer_outline(field, None).unwrap();
            assert!(colored(&mut s));
        }
    }
}

#[cfg(windows)]
#[test]
fn clipped_caret_runs_share_the_pending_layer_only_when_compositing_wins() {
    for z in [1, 2] {
        for (height, ink) in [(32., true), (40., true), (32., false)] {
            let mut s = Scene::new(364 * z, 200 * z, z as f32).unwrap();
            let field = s
                .append(s.root(), at(24., 24., 320., 32.), panel(0xffffff))
                .unwrap();
            let editor = s
                .append(field, at(12., 1., 290., 30.), Visual::Empty)
                .unwrap();
            s.text_field(editor, "Field", "").unwrap();
            s.set_outer_outline(field, Some((2., Ink::Rgba(0))))
                .unwrap();
            s.focus_preserving_modality(editor).unwrap();
            for (i, h) in [32., height].into_iter().enumerate() {
                let row = s
                    .append(
                        s.root(),
                        at(24., 76. + 52. * i as f32, 320., h),
                        Visual::Panel(Ink::Rgb(0xffffff), 4.),
                    )
                    .unwrap();
                s.set_positioned_paint(row, true).unwrap();
                s.set_clip_children(row, true).unwrap();
                if i == 0 || ink {
                    let wrapper = s.append(row, at(13., 6., 90., 20.), Visual::Empty).unwrap();
                    lcd_label(
                        &mut s,
                        wrapper,
                        at(0., 0., 90., 20.),
                        Visual::Text("Alpha".into(), 14., 400, Ink::Rgb(0x242424)),
                    );
                }
            }
            s.render().unwrap();
            let colored = |top: usize| {
                let k = z as usize;
                let px = s
                    .pixels()
                    .chunks_exact(364 * k)
                    .skip(top * k)
                    .take(24 * k)
                    .flat_map(|r| &r[32 * k..110 * k]);
                assert!(px.clone().any(|p| p & 255 < 128));
                px.into_iter().any(|p| p & 255 != (p >> 8) & 255)
            };
            assert_eq!(colored(80), z == 1 || height > 32. || !ink);
            if ink {
                assert_eq!(colored(132), height > 32.);
            }
        }
    }
}

#[cfg(windows)]
#[test]
fn caret_groups_preserve_first_opaque_backing_at_low_density() {
    // Chrome, four equal white panels and transparent single-line fields.
    for (z, expected) in [
        (1, [true, true, false, false]),
        (2, [true, false, false, false]),
    ] {
        let mut s = Scene::new(720 * z, 48 * z, z as f32).unwrap();
        let root = s
            .append(s.root(), at(0., 0., 720., 48.), panel(0xffffff))
            .unwrap();
        let mut fields = vec![];
        for i in 0..4 {
            let panel = s
                .append(
                    root,
                    at(4. + 168. * i as f32, 4., 160., 32.),
                    panel(0xffffff),
                )
                .unwrap();
            let h = s
                .append(
                    panel,
                    at(0., 0., 160., 32.),
                    Visual::Panel(Ink::Rgba(0), 0.),
                )
                .unwrap();
            s.text_field(h, "Field", "Read only").unwrap();
            s.set_text_style(h, lcd_style()).unwrap();
            s.set_editor_color(h, Ink::Rgb(0x242424)).unwrap();
            s.set_editor_layout_padding(h, true).unwrap();
            s.set_editor_subpixel(h, true).unwrap();
            s.set_focus_ring(h, false).unwrap();
            fields.push((panel, h));
        }
        s.render().unwrap();
        s.focus_preserving_modality(fields[0].1).unwrap();
        s.set_outer_outline(fields[0].0, Some((2., Ink::Rgba(0))))
            .unwrap();
        s.render().unwrap();
        let z = z as usize;
        for (i, lcd) in expected.into_iter().enumerate() {
            let x = (4 + 168 * i) * z;
            let pixels = s
                .pixels()
                .chunks_exact(720 * z)
                .flat_map(|row| &row[x..x + 160 * z]);
            assert!(pixels.clone().any(|p| p & 255 < 128));
            assert_eq!(
                pixels.into_iter().any(|p| p & 255 != (p >> 8) & 255),
                lcd,
                "{i} at {z}x"
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn caret_editor_coverage_follows_paint_order_and_recovers_after_damage() {
    for scale in [1, 2] {
        let mut s = Scene::new(760 * scale, 48 * scale, scale as f32).unwrap();
        let root = s
            .append(s.root(), at(0., 0., 760., 48.), panel(0xffffff))
            .unwrap();
        let mut fields = Vec::new();
        for (x, width) in [(4., 120.), (144., 140.), (304., 170.), (494., 210.)] {
            let owner = s
                .append(root, at(x, 4., width, 32.), panel(0xffffff))
                .unwrap();
            let field = s
                .append(
                    owner,
                    at(0., 0., width, 32.),
                    Visual::Panel(Ink::Rgba(0), 0.),
                )
                .unwrap();
            s.text_field(field, "Label", "Colors").unwrap();
            s.set_text_style(field, lcd_style()).unwrap();
            s.set_editor_color(field, Ink::Rgb(0x242424)).unwrap();
            s.set_editor_layout_padding(field, true).unwrap();
            s.set_editor_subpixel(field, true).unwrap();
            s.set_focus_ring(field, false).unwrap();
            fields.push((owner, field));
        }
        s.render().unwrap();
        s.focus_preserving_modality(fields[0].1).unwrap();
        s.set_outer_outline(fields[0].0, Some((2., Ink::Rgba(0))))
            .unwrap();
        let check = |s: &Scene, expected: [bool; 3]| {
            let z = scale as usize;
            for (x, lcd) in [144, 304, 494].into_iter().zip(expected) {
                let pixels = s
                    .pixels()
                    .chunks_exact(760 * z)
                    .flat_map(|row| &row[x * z..(x + 120) * z]);
                assert!(pixels.clone().any(|p| p & 255 < 128));
                assert_eq!(
                    pixels.into_iter().any(|p| p & 255 != (p >> 8) & 255),
                    lcd,
                    "{x} at {z}x"
                );
            }
        };
        s.render().unwrap();
        check(&s, [true; 3]);
        s.apply(vec![Change::Visual(fields[2].0, Visual::Empty)])
            .unwrap();
        s.render().unwrap();
        check(&s, [scale == 1, false, false]);
        s.apply(vec![Change::Visual(fields[2].0, panel(0xffffff))])
            .unwrap();
        s.render().unwrap();
        check(&s, [true; 3]);
        s.apply(vec![
            Change::Layout(fields[3].0, Box::new(at(494., 4., 130., 32.))),
            Change::Layout(fields[3].1, Box::new(at(0., 0., 130., 32.))),
        ])
        .unwrap();
        s.render().unwrap();
        check(&s, [scale == 1, scale == 1, false]);
        s.set_outer_outline(fields[0].0, None).unwrap();
        s.render().unwrap();
        check(&s, [true; 3]);
    }
}

#[cfg(windows)]
#[test]
fn readonly_multiline_caret_and_rounded_scrollport() {
    let mut s = Scene::new(340, 72, 1.).unwrap();
    let root = s
        .append(s.root(), at(0., 0., 340., 72.), panel(0xffffff))
        .unwrap();
    let mut fields = vec![];
    for x in [4., 174.] {
        let owner = s
            .append(root, at(x, 4., 160., 56.), panel(0xffffff))
            .unwrap();
        let h = s
            .append(
                owner,
                at(1., 1., 158., 52.),
                Visual::Panel(Ink::Rgba(0), 0.),
            )
            .unwrap();
        s.text_area(h, "Field", "Read only").unwrap();
        s.set_text_style(h, lcd_style()).unwrap();
        s.set_editor_color(h, Ink::Rgb(0x242424)).unwrap();
        s.set_editor_layout_padding(h, true).unwrap();
        s.set_editor_subpixel(h, true).unwrap();
        s.set_focus_ring(h, false).unwrap();
        fields.push((owner, h));
    }
    let (owner, h) = fields[0];
    s.set_editor_read_only(h, true).unwrap();
    s.set_outer_outline(owner, Some((2., Ink::Rgba(0))))
        .unwrap();
    let lcd = |s: &Scene| {
        s.pixels()
            .chunks_exact(340)
            .any(|row| row[175..333].iter().any(|p| p & 255 != (p >> 8) & 255))
    };
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(h));
    assert!(s.editor(h).unwrap().selected().is_empty());
    s.render().unwrap();
    assert!(lcd(&s));
    s.set_decoration(
        fields[1].0,
        Decoration {
            radii: [4.; 4],
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert!(!lcd(&s));
    assert!(
        s.pixels()
            .chunks_exact(340)
            .any(|row| row[175..333].iter().any(|p| p & 255 < 128))
    );
    s.set_editor_selection(h, 0, 9).unwrap();
    s.render().unwrap();
    assert!(lcd(&s));
}

#[cfg(windows)]
#[test]
fn unpadded_field_checks_ink_before_rejecting_lcd() {
    for scale in [1, 2] {
        let render = |radius| {
            let mut s = Scene::new(180 * scale, 48 * scale, scale as f32).unwrap();
            let h = s
                .append(
                    s.root(),
                    at(8., 8., 150., 32.),
                    Visual::Panel(Ink::Rgba(0), radius),
                )
                .unwrap();
            s.text_field(h, "Field", "Example").unwrap();
            s.set_text_style(h, lcd_style()).unwrap();
            s.set_editor_color(h, Ink::Rgb(0x242424)).unwrap();
            s.set_editor_layout_padding(h, true).unwrap();
            s.set_editor_subpixel(h, true).unwrap();
            s.render().unwrap();
            s.pixels().to_vec()
        };
        let square = render(0.);
        assert!(square.iter().any(|p| p & 255 != (p >> 16) & 255));
        assert_eq!(square, render(1.));
        assert!(render(16.).iter().all(|p| p & 255 == (p >> 16) & 255));
    }
}

#[test]
fn inset_border_uses_outer_radius_independently_of_button_role() {
    let mut s = Scene::new(48, 24, 1.).unwrap();
    let black = Ink::Rgb(0);
    for x in [0., 24.] {
        let mut style = at(x, 0., 24., 24.);
        style.border = Rect::length(1.);
        let h = s.append(s.root(), style, panel(0xffffff)).unwrap();
        if x == 0. {
            s.control(h, "Action", Role::Button).unwrap();
        }
        s.set_decoration(
            h,
            Decoration {
                border: Some(black),
                radii: [2.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        s.set_inset_shadow(h, Some((1., black))).unwrap();
    }
    s.render().unwrap();
    for row in s.pixels().chunks_exact(48) {
        assert_eq!(&row[..24], &row[24..]);
    }
}

#[test]
fn semicircle_join_and_partial_border_are_independent_of_background() {
    let mut s = Scene::new(120, 32, 1.).unwrap();
    let root = s
        .append(s.root(), at(0., 0., 120., 32.), panel(0xffffff))
        .unwrap();
    for (x, w, color, radii, border) in [
        (0., 96., 0xffffff, [16., 0., 0., 16.], 0xd1d1d1),
        (96., 24., 0xf5f5f5, [0., 16., 16., 0.], 0xc7c7c7),
    ] {
        let mut style = at(x, 0., w, 32.);
        style.border = Rect::length(1.);
        if x > 0. {
            style.border.left = length(0.);
        }
        let h = s.append(root, style, panel(color)).unwrap();
        s.set_decoration(
            h,
            Decoration {
                radii,
                border: Some(Ink::Rgb(border)),
                ..Default::default()
            },
        )
        .unwrap();
    }
    s.render().unwrap();
    for (x, y, expected) in [(0, 16, 209), (108, 0, 235)] {
        let channel = (s.pixels()[y * 120 + x] & 255) as u8;
        assert!(channel.abs_diff(expected) <= 1, "{x} {y}: {channel}");
    }
}

#[test]
fn wide_semicircle_tracks_chord_at_both_sides_of_tangent() {
    let mut s = Scene::new(192, 64, 2.).unwrap();
    let root = s
        .append(s.root(), at(0., 0., 96., 32.), panel(0x292929))
        .unwrap();
    let mut style = at(0., 0., 96., 32.);
    style.border = Rect::length(1.);
    let h = s.append(root, style, panel(0x292929)).unwrap();
    s.set_decoration(
        h,
        Decoration {
            radii: [16., 0., 0., 16.],
            border: Some(Ink::Rgb(0x666666)),
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    for (i, expected) in [99, 93, 87, 81, 76, 70].into_iter().enumerate() {
        for y in [31 - i, 32 + i] {
            let actual = (s.pixels()[y * 192] & 255) as u8;
            assert!(actual.abs_diff(expected) <= 1, "{i}: {actual}");
        }
    }
}

#[cfg(windows)]
#[test]
fn compositing_hint_is_scoped_nested_and_reversible() {
    let mut s = Scene::new(240, 40, 1.).unwrap();
    let mut pairs = Vec::new();
    for x in [0., 120.] {
        let h = s
            .append(s.root(), at(x, 0., 120., 40.), panel(0xffffff))
            .unwrap();
        let text = s
            .append(
                h,
                at(0., 0., 100., 32.),
                Visual::Text("Coverage".into(), 16., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.set_text_style(text, lcd_style()).unwrap();
        pairs.push((h, text));
    }
    let (h, t) = pairs[0];
    let stripes = |s: &Scene, start: usize| {
        s.pixels()
            .chunks_exact(240)
            .flat_map(|row| &row[start..start + 120])
            .filter(|&&px| px & 255 != (px >> 16) & 255)
            .count()
    };
    s.render().unwrap();
    let old = s.pixels().to_vec();
    let count = stripes(&s, 120);
    assert!(count > 0);
    let bounds = s.bounds(t);
    s.set_compositing_hint(h, true).unwrap();
    s.render().unwrap();
    assert_eq!(s.bounds(t), bounds);
    assert_eq!(stripes(&s, 0), 0);
    assert_eq!(stripes(&s, 120), count);
    s.set_compositing_hint(h, true).unwrap();
    assert!(s.render().unwrap().damage.is_none());
    s.set_compositing_hint(t, true).unwrap();
    s.set_compositing_hint(h, false).unwrap();
    s.render().unwrap();
    assert_eq!(stripes(&s, 0), 0);
    s.set_compositing_hint(t, false).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels(), old);
    s.set_compositing_hint(h, true).unwrap();
    s.remove(h).unwrap();
    s.render().unwrap();
    assert_eq!(s.set_compositing_hint(h, false), Err(Error::Stale));
    assert_eq!(stripes(&s, 120), count);
}

#[cfg(all(windows, feature = "svg"))]
#[test]
fn hinted_vector_splits_only_opaque_positioned_foreground() {
    let mut s = Scene::new(240, 80, 1.).unwrap();
    let root = s.root();
    s.set_compositing_hint(root, true).unwrap();
    let mut rows = Vec::new();
    for y in [0., 40.] {
        let row = s
            .append(root, at(0., y, 240., 40.), panel(0xffffff))
            .unwrap();
        s.set_positioned_paint(row, true).unwrap();
        lcd_label(
            &mut s,
            row,
            at(0., 0., 120., 32.),
            Visual::Text("Coverage".into(), 16., 400, Ink::Rgb(0)),
        );

        rows.push(row);
    }
    let image=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="20" height="20"/></svg>"#).unwrap();
    let icon = s
        .append(
            rows[0],
            at(160., 0., 20., 20.),
            Visual::Picture(image.clone()),
        )
        .unwrap();
    let lcd = |s: &Scene, i: usize| {
        s.pixels()
            .chunks_exact(240)
            .skip(40 * i)
            .take(40)
            .flat_map(|row| &row[..120])
            .any(|&px| px & 255 != (px >> 16) & 255)
    };
    s.render().unwrap();
    assert!(!lcd(&s, 0) && lcd(&s, 1));
    let second = s
        .append(rows[1], at(160., 0., 20., 20.), Visual::Picture(image))
        .unwrap();
    s.render().unwrap();
    assert!(lcd(&s, 0) && lcd(&s, 1));
    s.remove(second).unwrap();
    s.render().unwrap();
    assert!(!lcd(&s, 0) && lcd(&s, 1));
    let overlay = s
        .append(rows[0], at(155., 0., 30., 30.), panel(0xffffff))
        .unwrap();
    s.set_positioned_paint(overlay, true).unwrap();
    s.render().unwrap();
    assert!(!lcd(&s, 0));
    // A translucent foreground shares the row's backing instead.
    s.apply(vec![Change::Visual(
        overlay,
        Visual::Panel(Ink::Rgba(0x80808080), 0.),
    )])
    .unwrap();
    s.render().unwrap();
    assert!(lcd(&s, 0));
    s.remove(icon).unwrap();
    s.render().unwrap();
    assert!(!lcd(&s, 0) && !lcd(&s, 1));
}

#[cfg(all(windows, feature = "svg"))]
#[test]
fn leading_vector_separates_labels_from_opaque_backings() {
    let mut s = Scene::new(360, 40, 1.).unwrap();
    let root = s.root();
    s.set_compositing_hint(root, true).unwrap();
    let mut panels = Vec::new();
    for i in 0..3 {
        let row = s
            .append(root, at(i as f32 * 120., 0., 120., 40.), panel(0xffffff))
            .unwrap();
        s.set_positioned_paint(row, true).unwrap();
        panels.push(row);
    }
    let image=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>"#).unwrap();
    let icon = s
        .append(panels[1], at(0., 0., 10., 10.), Visual::Picture(image))
        .unwrap();
    for &row in &panels {
        lcd_label(
            &mut s,
            row,
            at(15., 0., 100., 32.),
            Visual::Text("Label".into(), 16., 400, Ink::Rgb(0)),
        );
    }
    let lcd = |s: &Scene| {
        [0, 1, 2].map(|i: usize| {
            s.pixels()
                .chunks_exact(360)
                .flat_map(|row| &row[120 * i + 15..120 * i + 115])
                .any(|&px| px & 255 != (px >> 16) & 255)
        })
    };
    s.render().unwrap();
    assert_eq!(lcd(&s), [true, false, false]);
    let overlay = s
        .append(
            panels[1],
            at(0., 0., 12., 12.),
            Visual::Panel(Ink::Rgba(0x80808080), 0.),
        )
        .unwrap();
    s.set_positioned_paint(overlay, true).unwrap();
    s.render().unwrap();
    assert_eq!(lcd(&s), [true, false, true]);
    s.remove(icon).unwrap();
    s.render().unwrap();
    assert_eq!(lcd(&s), [false; 3]);
}

#[cfg(all(windows, feature = "svg"))]
#[test]
fn split_foreground_prefers_larger_opaque_backing() {
    for height in [32., 40., 56.] {
        let mut s = Scene::new(360, 60, 1.).unwrap();
        let root = s.root();
        s.set_compositing_hint(root, true).unwrap();
        let mut panels = Vec::new();
        for i in 0..3 {
            let row = s
                .append(
                    root,
                    at(i as f32 * 120., 0., 120., if i == 2 { height } else { 40. }),
                    panel(0xffffff),
                )
                .unwrap();
            s.set_positioned_paint(row, true).unwrap();
            panels.push(row);
        }
        let image=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>"#).unwrap();
        for index in [0, 2] {
            s.append(
                panels[index],
                at(0., 0., 10., 10.),
                Visual::Picture(image.clone()),
            )
            .unwrap();
        }
        for &row in &panels {
            lcd_label(
                &mut s,
                row,
                at(15., 0., 100., 32.),
                Visual::Text("Label".into(), 16., 400, Ink::Rgb(0)),
            );
        }
        let lcd = |s: &Scene| {
            [0, 1, 2].map(|i: usize| {
                s.pixels()
                    .chunks_exact(360)
                    .flat_map(|row| &row[120 * i + 15..120 * i + 115])
                    .any(|&px| px & 255 != (px >> 16) & 255)
            })
        };
        let overlay = s
            .append(
                panels[1],
                at(0., 0., 120., 40.),
                Visual::Panel(Ink::Rgba(0), 0.),
            )
            .unwrap();
        s.set_positioned_paint(overlay, true).unwrap();
        s.render().unwrap();
        assert_eq!(lcd(&s), [false, true, height > 40.]);
    }
}
#[cfg(all(windows, feature = "svg"))]
#[test]
fn disjoint_viewports_restart_opaque_backing_selection() {
    let image=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10"/></svg>"#).unwrap();
    for height in [32., 40., 56.] {
        let mut s = Scene::new(120, 180, 1.).unwrap();
        let root = s.root();
        s.set_compositing_hint(root, true).unwrap();
        for i in 0..4 {
            let row = s
                .append(
                    root,
                    at(0., 40. * i as f32, 120., if i == 3 { height } else { 40. }),
                    panel(0xffffff),
                )
                .unwrap();
            s.set_positioned_paint(row, true).unwrap();
            let icon = |s: &mut Scene| {
                s.append(row, at(100., 0., 10., 10.), Visual::Picture(image.clone()))
                    .unwrap()
            };
            if i == 3 {
                icon(&mut s);
            }
            lcd_label(
                &mut s,
                row,
                at(0., 0., 90., 32.),
                Visual::Text("Label".into(), 16., 400, Ink::Rgb(0)),
            );

            if i < 2 {
                icon(&mut s);
            }
        }
        s.render().unwrap();
        let colored = s.pixels()[120 * 120..]
            .iter()
            .any(|&px| px & 255 != (px >> 16) & 255);
        assert_eq!(colored, height > 40.);
    }
}
#[test]
fn hard_conic_stops_keep_their_side_at_diagonal_sample_centres() {
    for scale in [1, 2] {
        let mut s = Scene::new(80 * scale, 40 * scale, scale as f32).unwrap();
        let layer = s
            .append(s.root(), at(12., 8., 24., 24.), Visual::Empty)
            .unwrap();
        for (turns, left) in [(0.125, false), (0.375, true), (0.875, true)] {
            s.set_precise_layers(
                layer,
                Some(PreciseLayers {
                    backgrounds: vec![PreciseFill {
                        field: Field::Conic {
                            center: [0.5; 2],
                            turns: -0.25,
                        },
                        stops: vec![(turns, [1., 0., 0., 1.]), (turns, [0., 0., 1., 1.])],
                        repeat: false,
                    }],
                    mask: None,
                }),
            )
            .unwrap();
            s.render().unwrap();
            let cx = 24 * scale;
            let cy = 20 * scale;
            for i in 0..10 * scale {
                let x = if turns > 0.5 { cx - 1 - i } else { cx + i };
                let y = if turns == 0.375 { cy + i } else { cy - 1 - i };
                assert_eq!(
                    s.pixels()[(y * 80 * scale + x) as usize],
                    if left { 0xff0000 } else { 0x0000ff }
                );
            }
        }
    }
}

#[test]
fn mask_ramp_uses_premultiplied_source_over_at_rest_and_in_motion() {
    for bg in [0x292929, 0x0f6cbd, 0xffffff, 0x000000] {
        let mut s = Scene::new(260, 260, 1.).unwrap();
        let root = s
            .append(s.root(), at(0., 0., 260., 260.), panel(bg))
            .unwrap();
        let h = s
            .append(root, at(2., 2., 256., 256.), panel(0xffffff))
            .unwrap();
        s.set_precise_layers(
            h,
            Some(PreciseLayers {
                backgrounds: vec![],
                mask: Some(PreciseFill {
                    field: Field::Linear {
                        start: [0., 0.],
                        end: [1., 0.],
                    },
                    stops: vec![(0., [0.; 4]), (1., [1.; 4])],
                    repeat: false,
                }),
            }),
        )
        .unwrap();
        let now = Instant::now();
        s.set_clock_time(Some(now));
        s.play_motion(
            h,
            &[MotionTrack {
                property: MotionProperty::Rotate,
                frames: [0., std::f32::consts::PI]
                    .into_iter()
                    .enumerate()
                    .map(|(i, r)| MotionKey {
                        offset: i as f64,
                        value: MotionValue::Scalar(r),
                        easing: Easing::Linear,
                    })
                    .collect(),
            }],
            MotionTiming {
                duration: Duration::from_millis(200),
                ..Default::default()
            },
        )
        .unwrap();
        for ms in [0, 100] {
            let frame = now + Duration::from_millis(ms);
            s.set_clock_time(Some(frame));
            s.tick(frame);
            s.render().unwrap();
            // At pixel centres the 256-wide ramp rounds to every N32 alpha exactly once.
            let pixels = s.pixels();
            for i in 0..256u32 {
                let (x, y) = if ms == 0 { (i + 2, 130) } else { (130, i + 2) };
                let rgb = pixels[(y * 260 + x) as usize];
                for shift in [0, 8, 16] {
                    let expected = i + (((bg >> shift) & 255) * (255 - i) + 127) / 255;
                    let actual = (rgb >> shift) & 255;
                    assert_eq!(
                        actual, expected,
                        "bg={bg:06x} ms={ms} alpha={i} shift={shift}"
                    );
                }
            }
        }
    }
}

#[test]
fn animated_rotation_samples_the_mask_for_both_transform_syntaxes() {
    use MotionProperty as P;
    use MotionValue as V;

    fn render(scale: u32, property: P) -> Vec<u32> {
        let mut s = Scene::new(48 * scale, 48 * scale, scale as f32).unwrap();
        let h = s
            .append(s.root(), at(12., 12., 24., 24.), panel(0x0f6cbd))
            .unwrap();
        s.set_precise_layers(
            h,
            Some(PreciseLayers {
                backgrounds: vec![],
                mask: Some(PreciseFill {
                    field: Field::Radial {
                        center: [0.5; 2],
                        radii: [0.5; 2],
                    },
                    stops: vec![(0.5, [1.; 4]), (1., [0.; 4])],
                    repeat: false,
                }),
            }),
        )
        .unwrap();
        let now = Instant::now();
        s.set_clock_time(Some(now));
        s.play_motion(
            h,
            &[MotionTrack {
                property,
                frames: [0., std::f32::consts::FRAC_PI_2]
                    .into_iter()
                    .enumerate()
                    .map(|(i, r)| MotionKey {
                        offset: i as f64,
                        value: if property == P::Rotate {
                            V::Scalar(r)
                        } else {
                            V::Transform(vec![MotionTransform::Rotate(r)])
                        },
                        easing: Easing::Linear,
                    })
                    .collect(),
            }],
            MotionTiming {
                duration: Duration::from_millis(200),
                ..Default::default()
            },
        )
        .unwrap();
        let half = now + Duration::from_millis(100);
        s.set_clock_time(Some(half));
        s.tick(half);
        s.render().unwrap();
        s.pixels().to_vec()
    }
    for scale in [1, 2] {
        let a = render(scale, P::Rotate);
        let b = render(scale, P::Transform);
        assert_eq!(a.iter().zip(b).filter(|(x, y)| **x != *y).count(), 0);
    }
}

#[test]
fn rotating_panel_hits_and_paints_the_same_snapped_edges() {
    for scale in [1, 2] {
        let mut s = Scene::new(48 * scale, 48 * scale, scale as f32).unwrap();
        let h = s
            .append(s.root(), at(12.75, 12.25, 24., 24.), panel(0xff0000))
            .unwrap();
        s.control(h, "Target", Role::Button).unwrap();
        for angle in [0_f32, 90., 180., 270.] {
            s.set_motion_base(
                h,
                MotionProperty::Transform,
                MotionValue::Transform(vec![MotionTransform::Rotate(angle.to_radians())]),
            )
            .unwrap();
            s.render().unwrap();
            for (i, &pixel) in s.pixels().iter().enumerate() {
                let x = i % (48 * scale as usize);
                let y = i / (48 * scale as usize);
                let inside = (13..37).contains(&(x / scale as usize))
                    && (12..36).contains(&(y / scale as usize));
                assert_eq!(pixel == 0xff0000, inside, "{angle} at {x},{y}");
                assert_eq!(
                    s.hit_test(x as i32, y as i32) == Some(h),
                    inside,
                    "hit {angle} at {x},{y}"
                );
            }
        }
    }
}

#[test]
fn masked_motion_keeps_its_pivot_on_the_painted_viewport() {
    use MotionProperty as P;
    use MotionValue as V;
    for scale in [1, 2] {
        let render = |x: f32, angle: f32, off_center: bool| {
            let mut s = Scene::new(64 * scale, 64 * scale, scale as f32).unwrap();
            let h = s
                .append(s.root(), at(x, 20., 24., 24.), panel(0xff0000))
                .unwrap();
            s.set_precise_layers(
                h,
                Some(PreciseLayers {
                    backgrounds: vec![],
                    mask: Some(PreciseFill {
                        field: Field::Radial {
                            center: [0.5; 2],
                            radii: [0.5; 2],
                        },
                        stops: vec![(0.8, [1.; 4]), (1., [0.; 4])],
                        repeat: false,
                    }),
                }),
            )
            .unwrap();
            if off_center {
                s.set_motion_base(
                    h,
                    P::Origin,
                    V::Position([0.25, 0.625].map(MotionLength::fraction)),
                )
                .unwrap();
                s.set_motion_base(h, P::Scale, V::Pair([0.75; 2])).unwrap();
            }
            s.set_motion_base(
                h,
                P::Transform,
                V::Transform(vec![MotionTransform::Rotate(angle.to_radians())]),
            )
            .unwrap();
            s.render().unwrap();
            assert_eq!(s.layout_bounds(h).unwrap().unwrap()[0], x);
            let bounds = s
                .intersection_geometry(h, None, [0.; 4])
                .unwrap()
                .unwrap()
                .target_rect;
            assert!(s.pixels().contains(&0xff0000));
            (bounds, s.pixels().to_vec())
        };
        for angle in [0., 45., 90., 180., 270.] {
            for off_center in [false, true] {
                let (a, full) = render(20., angle, off_center);
                let (b, shifted) = render(20.25, angle, off_center);
                assert!((b[0] - a[0] - 0.25).abs() < 0.0001);
                let changed = full.iter().zip(shifted).filter(|(p, q)| **p != *q).count();
                assert_eq!(
                    changed, 0,
                    "scale {scale}, angle {angle}, offset {off_center}"
                );
            }
        }
    }
}

#[test]
fn nested_conic_masks_rotate_in_local_space() {
    for scale in [1usize, 2] {
        let w = 48 * scale;
        let mut s = Scene::new(w as _, w as _, scale as f32).unwrap();
        s.apply(vec![Change::Visual(s.root(), panel(0xffffff))])
            .unwrap();
        let outer = s
            .append(s.root(), at(7.75, 8.25, 32., 32.), Visual::Empty)
            .unwrap();
        // Use a field so that panel-edge antialiasing is independent of mask sampling.
        s.set_layer_style(
            outer,
            Some(LayerStyle {
                backgrounds: vec![LayerFill {
                    field: Field::Solid(Ink::Rgb(0xff0000)),
                    stops: vec![],
                }],
                ..Default::default()
            }),
        )
        .unwrap();
        let inner = s
            .append(outer, at(0., 0., 32., 32.), Visual::Empty)
            .unwrap();
        let off = [0.; 4];
        let on = [1.; 4];
        let blue = [0., 0., 1., 1.];
        let conic = Field::Conic {
            center: [0.5; 2],
            turns: -0.25,
        };
        let mask = |field, stops| {
            Some(PreciseLayers {
                backgrounds: vec![],
                mask: Some(PreciseFill {
                    field,
                    stops,
                    repeat: false,
                }),
            })
        };
        s.set_precise_layers(
            outer,
            mask(
                Field::Radial {
                    center: [0.5; 2],
                    radii: [0.5; 2],
                },
                vec![(0.75, off), (0.8125, on), (0.9375, on), (1., off)],
            ),
        )
        .unwrap();
        let cut = 105. / 360.;
        s.set_precise_layers(inner, mask(conic.clone(), vec![(cut, off), (cut, on)]))
            .unwrap();
        let [a, b] = [0, 1].map(|_| {
            let h = s
                .append(inner, at(0., 0., 32., 32.), Visual::Empty)
                .unwrap();
            s.set_precise_layers(
                h,
                Some(PreciseLayers {
                    mask: None,
                    backgrounds: vec![PreciseFill {
                        field: conic.clone(),
                        stops: vec![(0.375, blue), (0.375, off)],
                        repeat: false,
                    }],
                }),
            )
            .unwrap();
            h
        });
        for angles in [
            [0., -135., 0., 0.],
            [180., 0., 105., 225.],
            [63., -71., 22., 47.],
            [0., -135., 0., 0.],
        ] {
            for (h, degrees) in [outer, inner, a, b].into_iter().zip(angles) {
                s.set_transform(
                    h,
                    Affine {
                        degrees,
                        ..Default::default()
                    },
                )
                .unwrap();
            }
            s.render().unwrap();
            for (i, &pixel) in s.pixels().iter().enumerate() {
                let xy = |v: usize| (v as f32 + 0.5) / scale as f32 - 24.;
                let (x, y) = (xy(i % w), xy(i / w));
                let radius = x.hypot(y);
                // Both source colors have zero green, so the green channel
                // directly measures transmission through the two radial ramps.
                let alpha = (radius - 12.).min(16. - radius).clamp(0., 1.);
                let green = 255 - (255. * alpha).round() as u32;
                assert_eq!(
                    (pixel >> 8) & 255,
                    green,
                    "{angles:?} {scale} {x} {y} {radius} {pixel:x}"
                );
                if alpha == 0. {
                    assert_eq!(pixel, 0xffffff);
                    continue;
                }
                let angle = (x.atan2(-y).to_degrees() - angles[0] - angles[1]).rem_euclid(360.);
                let filled = angle >= 105.
                    && angles[2..]
                        .iter()
                        .any(|start| (angle - start).rem_euclid(360.) < 135.);
                assert_eq!(
                    pixel,
                    if filled {
                        (green << 16) | (green << 8) | 255
                    } else {
                        0xff0000 | (green << 8) | green
                    },
                    "{angles:?} {x},{y} {angle}"
                );
            }
        }
    }
}

#[test]
fn translucent_rounded_face_cuts_a_smooth_hole_in_outer_shadows() {
    for scale in [1usize, 2] {
        let w = 64 * scale;
        let mut scene = Scene::new(w as u32, w as u32, scale as f32).unwrap();
        scene
            .apply(vec![Change::Visual(scene.root(), panel(0xffffff))])
            .unwrap();
        let h = scene
            .append(
                scene.root(),
                at(8., 8., 48., 48.),
                Visual::Panel(Ink::Rgba(0), 0.),
            )
            .unwrap();
        scene
            .set_decoration(
                h,
                Decoration {
                    radii: [4.; 4],
                    ..Default::default()
                },
            )
            .unwrap();
        scene
            .set_box_shadows(
                h,
                &[Shadow {
                    spread: 2.,
                    color: Ink::Rgb(0),
                    ..Default::default()
                }],
            )
            .unwrap();
        scene.render().unwrap();
        let top = 8 * scale;
        let px = |x: usize| scene.pixels()[top * w + x] & 255;
        assert_eq!(px(top + 4 * scale), 255);
        let row = (top..top + 4 * scale).map(px).collect::<Vec<_>>();
        assert!(row.windows(2).all(|w| w[0] <= w[1]));
        assert!(row.iter().filter(|&&c| c > 0 && c < 255).count() >= 2);
        for x in top..top + 4 * scale {
            assert_eq!(px(x), px(w - 1 - x));
        }
        scene.set_box_shadows(h, &[]).unwrap();
        scene.render().unwrap();
        assert!(scene.pixels().iter().all(|&p| p == 0xffffff));
    }
}

#[test]
fn opaque_round_fill_overlaps_shadow_under_transparent_border() {
    let mut scene = Scene::new(80, 64, 1.).unwrap();
    scene
        .apply(vec![Change::Visual(scene.root(), panel(0xffffff))])
        .unwrap();
    let mut style = at(8., 8., 64., 32.);
    style.border = Rect::length(1.);
    let h = scene.append(scene.root(), style, panel(0)).unwrap();
    scene
        .set_decoration(
            h,
            Decoration {
                radii: [16.; 4],
                border: Some(Ink::Rgba(0)),
                ..Default::default()
            },
        )
        .unwrap();
    scene
        .set_box_shadows(
            h,
            &[Shadow {
                spread: 3.,
                color: Ink::Rgb(0),
                ..Default::default()
            }],
        )
        .unwrap();
    scene.render().unwrap();
    // The backing must never show through two contiguous black surfaces.
    for x in 18..30 {
        assert_eq!(scene.pixels()[8 * 80 + x] & 0xffffff, 0);
    }
    scene
        .set_inset_shadow(h, Some((1., Ink::Rgb(0xffffff))))
        .unwrap();
    scene.render().unwrap();
    let channel = |x: usize| scene.pixels()[9 * 80 + x] & 255;
    assert!(channel(18) > 0 && channel(18) < channel(19));
    assert_eq!(channel(24), 255);
}

#[cfg(windows)]
#[test]
fn label_device_phase_survives_a_one_pixel_move_across_logical_grid_lines() {
    for scale in [1.25, 1.5, 1.75, 2.] {
        let mut s = Scene::new(320, 96, scale).unwrap();
        let root = s.root();
        s.apply(vec![Change::Visual(root, panel(0xffffff))])
            .unwrap();
        let position = |step: f32| at(21. + step / scale, 12., 110., 30.);
        let label = s
            .append(
                root,
                position(0.),
                Visual::Text("Metric".into(), 14., 400, Ink::Rgb(0x242424)),
            )
            .unwrap();
        s.render().unwrap();
        let first = s.pixels().to_vec();
        assert!(first.iter().any(|&px| px != first[0]));
        s.apply(vec![Change::Layout(label, Box::new(position(1.)))])
            .unwrap();
        s.render().unwrap();
        let moved = s.pixels().to_vec();
        for (before, after) in first.chunks_exact(320).zip(moved.chunks_exact(320)) {
            assert_eq!(&before[..319], &after[1..], "scale={scale}");
        }
        s.apply(vec![Change::Layout(label, Box::new(position(0.)))])
            .unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels(), first);
    }
}

#[cfg(windows)]
#[test]
fn lcd_layer_partition_matches_scoped_replay_at_fractional_origins() {
    for x in [41., 42., 43., 44.] {
        let render = |scoped: bool| {
            let mut s = Scene::new(280, 72, 1.25).unwrap();
            let root = s.root();
            s.apply(vec![Change::Visual(root, panel(0x176da5))])
                .unwrap();
            let label = s
                .append(
                    root,
                    at(x, 12., 160., 28.),
                    Visual::Text("Create Rotate".into(), 14., 600, Ink::Rgb(0xffffff)),
                )
                .unwrap();
            s.set_text_style(label, lcd_style()).unwrap();
            if scoped {
                // A separate outline requires scoped paint without changing
                // the background, font or position of the label.
                let sibling = s.append(root, at(2., 2., 8., 8.), Visual::Empty).unwrap();
                s.set_outer_outline(sibling, Some((1., Ink::Rgba(0))))
                    .unwrap();
            }
            s.render().unwrap();
            s.pixels().to_vec()
        };
        let a = render(false);
        let b = render(true);
        assert!(a.iter().any(|px| *px != a[0]));
        let changed = a.iter().zip(&b).filter(|(l, r)| l != r).count();
        assert_eq!(changed, 0, "logical x={x}");
    }
}

#[cfg(windows)]
#[test]
fn overlay_line_tops_follow_the_snapped_origin_on_resize_and_reposition() {
    let mut s = Scene::new(420, 310, 1.25).unwrap();
    let root = s.root();
    s.apply(vec![Change::Visual(root, panel(0xffffff))])
        .unwrap();
    let owner = s.append(root, at(5., 5., 20., 20.), Visual::Empty).unwrap();
    s.render().unwrap();
    let overlay = s
        .anchored_overlay_with(
            owner,
            panel(0xffffff),
            OverlayOptions {
                width: Some(160.),
                height: Some(80.),
                placement: OverlayPlacement::BottomLeft,
                gap: 0.,
                ..Default::default()
            },
        )
        .unwrap();
    s.set_overlay_pixel_snap(overlay, true).unwrap();
    for y in [10., 44.] {
        s.append(
            overlay,
            at(8., y, 120., 20.),
            Visual::Text("Metrics".into(), 14., 400, Ink::Rgb(0x242424)),
        )
        .unwrap();
    }
    for scale in [1.25, 1.5, 1.75] {
        s.resize(420, 310, scale).unwrap();
        let mut reference = None;
        for row in [101, 102, 103, 104, 101] {
            s.set_overlay_point(overlay, Some([20., row as f32 / scale]))
                .unwrap();
            s.render().unwrap();
            let start = row * 420;
            let pixels = &s.pixels()[start..start + 420 * (80. * scale) as usize];
            assert!(pixels.iter().any(|&px| px != 0xffffff));
            assert!(
                reference.get_or_insert_with(|| pixels.to_vec()).as_slice() == pixels,
                "scale={scale} y={row}"
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn filtered_text_keeps_fractional_glyph_phase_on_both_mattes() {
    for scale in [1, 2] {
        let mut s = Scene::new(144 * scale, 64 * scale, scale as f32).unwrap();
        let root = s.root();
        s.apply(vec![Change::Visual(root, panel(0xffffff))])
            .unwrap();
        let group = s
            .append(root, at(8., 8., 120., 44.), Visual::Empty)
            .unwrap();
        s.append(
            group,
            at(5.375, 4., 100., 32.),
            Visual::Text("Coverage".into(), 16., 400, Ink::Rgb(0)),
        )
        .unwrap();
        s.set_compositing_hint(group, true).unwrap();
        s.render().unwrap();
        let before = s.pixels().to_vec();
        assert!(before.iter().any(|p| p & 255 < 128));
        s.set_layer_style(
            group,
            Some(LayerStyle {
                filters: vec![Effect::GaussianBlur(0.)],
                ..Default::default()
            }),
        )
        .unwrap();
        s.render().unwrap();
        assert!(before == s.pixels());
    }
}

#[test]
fn polygon_clips_subtree_and_hits_without_replacing_focus() {
    let mut s = Scene::new(80, 80, 1.).unwrap();
    let h = s
        .append(s.root(), at(10., 10., 40., 40.), Visual::Empty)
        .unwrap();
    let child = s.append(h, at(0., 0., 40., 40.), panel(0)).unwrap();
    s.control(child, "child", Role::Button).unwrap();
    s.set_clip_polygon(h, Some(vec![[0., 1.], [1., 1.], [0., 0.]]))
        .unwrap();
    assert!(
        s.set_clip_polygon(h, Some(vec![[0., 0.], [1., 1.], [1., 0.], [0., 1.]]))
            .is_err()
    );
    s.render().unwrap();
    assert_eq!(s.hit_test(15, 40), Some(child));
    assert_ne!(s.hit_test(40, 15), Some(child));
    assert_eq!(s.pixels()[15 * 80 + 40], 0xffffff);
    assert_eq!(s.pixels()[40 * 80 + 15], 0);
    assert!((127..=128).contains(&(s.pixels()[20 * 80 + 20] & 255)));
    s.set_transform(
        h,
        Affine {
            degrees: 180.,
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(40, 15), Some(child));
    assert_eq!(s.pixels()[15 * 80 + 40], 0);
    s.dispatch(Input::Focus(child));
    s.set_clip_polygon(h, None).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(15, 40), Some(child));
    assert_eq!(s.focused(), Some(child));
}

#[cfg(windows)]
#[test]
fn hinted_scroll_text_needs_real_overflow_and_an_opaque_backing() {
    for opaque in [false, true] {
        let mut s = Scene::new(120, 40, 1.).unwrap();
        let visual = if opaque {
            panel(0xffffff)
        } else {
            Visual::Panel(Ink::Rgba(0), 0.)
        };
        let h = s.append(s.root(), at(0., 0., 120., 40.), visual).unwrap();
        lcd_label(
            &mut s,
            h,
            at(0., 0., 100., 32.),
            Visual::Text("Coverage".into(), 16., 400, Ink::Rgb(0)),
        );

        s.set_compositing_hint(h, true).unwrap();
        for extent in [40., 100., 40.] {
            s.scroll_area(h, extent).unwrap();
            s.render().unwrap();
            let lcd = s.pixels().iter().any(|&px| px & 255 != (px >> 16) & 255);
            assert_eq!(lcd, opaque && extent > 40.);
        }
    }
}

#[cfg(windows)]
#[test]
fn radial_mask_flattens_text_coverage_only_inside_its_subtree() {
    let mut s = Scene::new(240, 40, 1.).unwrap();
    let owner = s
        .append(s.root(), at(0., 0., 120., 40.), panel(0xffffff))
        .unwrap();
    for (parent, x) in [(owner, 0.), (s.root(), 120.)] {
        lcd_label(
            &mut s,
            parent,
            at(x, 0., 100., 32.),
            Visual::Text("Coverage".into(), 16., 400, Ink::Rgb(0)),
        );
    }
    let colored = |s: &Scene, x: usize| {
        s.pixels()
            .chunks_exact(240)
            .flat_map(|row| &row[x..x + 120])
            .filter(|&&p| p & 255 != (p >> 16) & 255)
            .count()
    };
    s.render().unwrap();
    let original = s.pixels().to_vec();
    let count = colored(&s, 120);
    assert!(count > 0);
    assert_eq!(colored(&s, 0), count);
    s.set_radial_mask(
        owner,
        Some(RadialMask {
            center: [1., 1.],
            offset: [0.; 2],
            radii: [2., 4.],
            alpha: [0., 1.],
        }),
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(colored(&s, 0), 0);
    assert_eq!(colored(&s, 120), count);
    s.set_radial_mask(owner, None).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels(), original);
}

#[test]
fn rotated_panels_snap_local_dimensions_before_mapping() {
    for scale in [1., 2.] {
        let draw = |edge, translate| {
            let mut s = Scene::new(100, 100, scale).unwrap();
            let p = s
                .append(s.root(), at(16., 16.34375, edge, edge), panel(0))
                .unwrap();
            s.set_transform(
                p,
                Affine {
                    degrees: -45.,
                    translate,
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            s.pixels().to_vec()
        };
        // Moving the pivot by d on both axes adds (I - R) * [d,d].
        let d = 0.15625;
        let actual = draw(11.3125, [0.; 2]);
        let expected = draw(11., [d * (1. - std::f32::consts::SQRT_2), d]);
        assert!(actual != draw(11., [0.; 2]));
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(a, b)| (a & 255).abs_diff(b & 255) <= 1)
        );
    }
}

#[test]
fn oversized_transparent_border_radius_preserves_edge_coverage() {
    // Chromium reference, first scanline of a solid disk on white.
    for (size, scale, x, expected) in [
        (24, 1, 7, 231u32),
        (24, 2, 17, 236),
        (28, 1, 9, 228),
        (28, 2, 21, 231),
    ] {
        let side = size * scale;
        let mut scene = Scene::new(side, side, scale as f32).unwrap();
        let mut style = at(0., 0., size as f32, size as f32);
        style.border = Rect {
            top: length(1.),
            bottom: length(1.),
            left: length(1.),
            right: length(1.),
        };
        let h = scene
            .append(
                scene.root(),
                style,
                Visual::Panel(Ink::Rgb(0xbdd99b), 10000.),
            )
            .unwrap();
        scene
            .set_decoration(
                h,
                Decoration {
                    border: Some(Ink::Rgba(0)),
                    ..Default::default()
                },
            )
            .unwrap();
        scene.render().unwrap();
        let actual = scene.pixels()[x] & 255;
        assert!(
            actual.abs_diff(expected) <= 3,
            "{size} at {scale}x: {actual}"
        );
    }
}

#[test]
fn borderless_disk_clips_inset_to_the_circle() {
    let mut s = Scene::new(24, 24, 1.).unwrap();
    let bg = s
        .append(s.root(), at(0., 0., 24., 24.), panel(0xffffff))
        .unwrap();
    let h = s.append(bg, at(0., 0., 24., 24.), panel(0xffffff)).unwrap();
    s.set_decoration(
        h,
        Decoration {
            radii: [12.; 4],
            ..Default::default()
        },
    )
    .unwrap();
    s.set_inset_shadows(h, &[(2., Ink::Rgb(0)), (3., Ink::Rgb(0xffffff))])
        .unwrap();
    s.render().unwrap();
    // At (7.5, 0.5) the implicit circle covers 15/64 of the pixel.
    for x in [7, 16] {
        let pixel = s.pixels()[x];
        assert!((194..=196).contains(&(pixel & 255)), "{pixel:06x}");
    }
    assert_eq!(s.pixels()[24 + 12], 0);
    assert_eq!(s.pixels()[12 * 24 + 12], 0xffffff);
}

#[test]
fn straight_border_sides_share_the_square_inner_clip_under_a_rounded_outer_edge() {
    // A half-pixel inner edge is clipped by both the hole and the side.
    // Adjacent equal colors overlap, unlike a split between two colors.
    for (z, corner, inside, line) in [(1., 202, 240, 240), (1.25, 228, 196, 222)] {
        let mut s = Scene::with_page_grid(48, 48, z).unwrap();
        let root = s
            .append(s.root(), at(0., 0., 32., 32.), panel(0xffffff))
            .unwrap();
        let h = s
            .append(
                root,
                Style {
                    border: Rect::length(2.),
                    ..at(4., 4., 20., 24.)
                },
                panel(0xf0f0f0),
            )
            .unwrap();
        s.set_decoration(
            h,
            Decoration {
                radii: [2.; 4],
                border: Some(Ink::Rgb(0xa8a8a8)),
                ..Default::default()
            },
        )
        .unwrap();
        let colors = [0xa8a8a8, 0x545454, 0x545454, 0xa8a8a8].map(Ink::Rgb);
        s.set_border_colors(h, Some(colors)).unwrap();
        s.render().unwrap();
        let start = (4. * z) as usize;
        for (x, y, want) in [(0, 0, corner), (2, 2, inside), (6, 2, line), (2, 6, line)] {
            let p = s.pixels()[(start + y) * 48 + start + x] & 255;
            assert!(p.abs_diff(want) <= 1, "scale {z}, ({x},{y}): {p} vs {want}");
        }
    }
}

#[test]
fn fractional_strip_end_uses_the_nearest_edge_once() {
    let mut s = Scene::with_page_grid(72, 60, 1.5).unwrap();
    let bg = s
        .append(s.root(), at(0., 0., 48., 40.), panel(0xfcf7ea))
        .unwrap();
    let item = s
        .append(
            bg,
            Style {
                border: Rect::length(1.),
                ..at(4., 4., 33., 25.)
            },
            panel(0xfcf7ea),
        )
        .unwrap();
    s.set_decoration(
        item,
        Decoration {
            border: Some(Ink::Rgb(0x102050)),
            radii: [1.; 4],
            ..Default::default()
        },
    )
    .unwrap();
    s.set_border_colors(
        item,
        Some([0x102050, 0x102050, 0x102050, 0xc01020].map(Ink::Rgb)),
    )
    .unwrap();
    s.render().unwrap();
    // Right edge at x=55.5, inner top at y=7.5. Each side covers a
    // quarter after clipping, for a total alpha of 7/16.
    let red = (s.pixels()[7 * 72 + 55] >> 16) & 255;
    assert!(red.abs_diff(149) <= 1, "{red}");
}

#[test]
fn inset_clip_resolves_small_arcs_and_tangents_on_device_quads() {
    let mut s = Scene::with_page_grid(48, 40, 1.).unwrap();
    let bg = s
        .append(s.root(), at(0., 0., 48., 40.), panel(0xffffff))
        .unwrap();
    for (x, y, corner, top, right) in [
        (4, 4, 93, 48, 48),
        (4, 5, 89, 0, 48),
        (5, 4, 89, 48, 0),
        (5, 5, 76, 0, 0),
    ] {
        let style = Style {
            border: Rect::length(1.),
            ..at(x as f32, y as f32, 32., 24.)
        };
        let h = s.append(bg, style, panel(0xffffff)).unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgb(0)),
                radii: [2.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        s.set_inset_shadows(h, &[(1., Ink::Rgb(0))]).unwrap();
        s.render().unwrap();
        // One physical pixel of padding radius, measured on a white surface.
        for (i, j, expected) in [
            (1, 1, corner),
            (30, 22, corner),
            (2, 1, 0),
            (1, 21, 0),
            (29, 1, top),
            (29, 22, top),
            (30, 21, right),
            (2, 2, 255),
        ] {
            let c = s.pixels()[(y + j) * 48 + x + i] & 255;
            assert!(c.abs_diff(expected) <= 1, "{x} {y} {i} {j}: {c}");
        }
        s.remove(h).unwrap();
    }
}

#[test]
fn rounded_inset_keeps_square_hole_beyond_corner_radius() {
    let mut s = Scene::new(28, 28, 1.).unwrap();
    let bg = s
        .append(s.root(), at(0., 0., 28., 28.), panel(0xffffff))
        .unwrap();
    let h = s.append(bg, at(0., 0., 28., 28.), panel(0xffffff)).unwrap();
    s.set_decoration(
        h,
        Decoration {
            radii: [4.; 4],
            ..Default::default()
        },
    )
    .unwrap();
    s.set_inset_shadows(h, &[(5., Ink::Rgb(0))]).unwrap();
    s.render().unwrap();
    // The outer conic covers 7/24 at (1.5, 0.5).
    assert!((179..=182).contains(&(s.pixels()[1] & 255)));
    assert_eq!(s.pixels()[4 * 28 + 5], 0);
    assert_eq!(s.pixels()[5 * 28 + 5], 0xffffff);
}

#[test]
fn panel_media_positions_in_padding_but_paints_through_transparent_borders() {
    for z in [1, 2] {
        for vertical in [false, true] {
            let (w, h) = if vertical { (2, 4) } else { (4, 2) };
            let bitmap = Image::from_rgba8(w, h, &[255, 0, 0, 255].repeat(8)).unwrap();
            #[cfg(feature = "svg")]
            let images = [
                bitmap,
                Image::svg(format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}"><rect width="{w}" height="{h}" fill="red"/></svg>"#).as_bytes()).unwrap(),
            ];
            #[cfg(not(feature = "svg"))]
            let images = [bitmap];
            for img in images {
                let mut s = Scene::new(40 * z, 40 * z, z as f32).unwrap();
                let mut style = at(6., 6., 28., 28.);
                style.border = Rect::length(2.);
                let target = s.append(s.root(), style, panel(0xf0f0f0)).unwrap();
                let sample = |s: &Scene, x: u32, y: u32| {
                    let (x, y) = if vertical { (y, x) } else { (x, y) };
                    s.pixels()[((y * 40 * z + x) * z) as usize]
                };
                for pos in [0., 0.5, 1.] {
                    s.set_background_image(target, Some(img.clone()), ImageFit::Cover, [pos; 2])
                        .unwrap();
                    s.render().unwrap();
                    assert_eq!(
                        sample(&s, 6, 20),
                        if pos == 0. { 0xf0f0f0 } else { 0xff0000 }
                    );
                    assert_eq!(
                        sample(&s, 33, 20),
                        if pos == 1. { 0xf0f0f0 } else { 0xff0000 }
                    );
                    assert_eq!(sample(&s, 20, 6), 0xf0f0f0);
                    assert_eq!(sample(&s, 20, 33), 0xf0f0f0);
                    assert_eq!(sample(&s, 34, 20), 0xffffff);
                }
                s.set_decoration(
                    target,
                    Decoration {
                        border: Some(Ink::Rgba(0x0000ff80)),
                        radii: [10.; 4],
                        ..Default::default()
                    },
                )
                .unwrap();
                s.render().unwrap();
                assert_eq!(sample(&s, 6, 20), 0x7f0080);
                assert_eq!(sample(&s, 7, 7), 0xffffff);
                s.set_background_image(target, Some(img.clone()), ImageFit::Contain, [0.; 2])
                    .unwrap();
                s.render().unwrap();
                assert_eq!(sample(&s, 6, 20), 0x7878f8);
                s.set_decoration(
                    target,
                    Decoration {
                        border: Some(Ink::Rgb(0x0000ff)),
                        ..Default::default()
                    },
                )
                .unwrap();
                s.set_background_image(target, Some(img), ImageFit::Cover, [0.5; 2])
                    .unwrap();
                s.render().unwrap();
                assert_eq!(sample(&s, 6, 20), 0x0000ff);
                assert_eq!(sample(&s, 20, 20), 0xff0000);
            }
        }
    }
}

#[test]
fn rounded_dashed_border_follows_the_outer_curve_and_fits_the_closed_path() {
    for z in [1, 2] {
        let mut s = Scene::new(28 * z, 28 * z, z as f32).unwrap();
        let bg = s
            .append(s.root(), at(0., 0., 28., 28.), panel(0xffffff))
            .unwrap();
        let mut style = at(0., 0., 28., 28.);
        style.border = Rect::length(1.);
        let h = s
            .append(bg, style, Visual::Panel(Ink::Rgba(0), 0.))
            .unwrap();
        s.set_decoration(
            h,
            Decoration {
                radii: [6.; 4],
                border: Some(Ink::Rgb(0x707070)),
                ..Default::default()
            },
        )
        .unwrap();
        s.set_border_pattern(h, OutlinePattern::Dashed).unwrap();
        s.render().unwrap();
        let px = |x: u32, y: u32| s.pixels()[(y * 28 * z + x) as usize] & 255;
        // The first dash starts at the top tangent. The angular part of
        // the preceding dash must survive outside the straight side strips.
        for x in 6 * z..22 * z {
            assert_eq!(px(x, 0), if (x / z - 6) % 5 < 3 { 112 } else { 255 });
        }
        assert!(px(3 * z - 1, z) < 180);
        assert_eq!(px(0, 0), 255);
        assert_eq!(px(14 * z, 14 * z), 255);
    }
}

#[cfg(feature = "svg")]
#[test]
fn rounded_background_image_with_backing_color_shares_coverage_with_insets() {
    for (z, x, y, backed, clear) in [
        (1, 1, 1, 0xeedfe6u32, 0x868dbau32),
        (2, 3, 3, 0xa594c0, 0x43439f),
    ] {
        for (base, expected) in [(Ink::Rgb(0xffffff), backed), (Ink::Rgba(0), clear)] {
            let mut s = Scene::new(28 * z, 28 * z, z as f32).unwrap();
            let bg = s
                .append(s.root(), at(0., 0., 28., 28.), panel(0xffffff))
                .unwrap();
            let h = s
                .append(bg, at(0., 0., 28., 28.), Visual::Panel(base, 0.))
                .unwrap();
            s.set_decoration(
                h,
                Decoration {
                    radii: [6.; 4],
                    ..Default::default()
                },
            )
            .unwrap();
            let img=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="2"><rect width="4" height="2" fill="red"/></svg>"#).unwrap();
            s.set_background_image(h, Some(img), ImageFit::Cover, [0.; 2])
                .unwrap();
            s.set_inset_shadows(h, &[(4., Ink::Rgb(0x0000ff)), (6., Ink::Rgb(0x008000))])
                .unwrap();
            s.render().unwrap();
            let pixel = s.pixels()[(y * 28 * z + x) as usize];
            for bit in [0, 8, 16] {
                let ch = |v: u32| (v >> bit) & 255u32;
                assert!(
                    ch(pixel).abs_diff(ch(expected)) <= 2,
                    "{z}x: {pixel:06x} vs {expected:06x}"
                );
            }
            assert_eq!(s.pixels()[0], 0xffffff);
            assert_eq!(s.pixels()[(14 * z * 28 * z + 14 * z) as usize], 0xff0000);
        }
    }
}

#[cfg(feature = "svg")]
#[test]
fn panel_media_preserves_padding_origin_and_independent_border() {
    for z in [1, 2] {
        let mut s = Scene::new(28 * z, 28 * z, z as f32).unwrap();
        let mut style = at(0., 0., 28., 28.);
        style.border = Rect::length(1.);
        let h = s.append(s.root(), style, panel(0xf0f0f0)).unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgb(0x707070)),
                ..Default::default()
            },
        )
        .unwrap();
        s.set_border_pattern(h, OutlinePattern::Dashed).unwrap();
        let img=Image::svg(br##"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="24"><path fill="#0078d4" d="M0 0h16v24H0z"/><path fill="#107c10" d="M16 0h16v24H16z"/></svg>"##).unwrap();
        s.set_background_image(h, Some(img), ImageFit::Cover, [0., 0.])
            .unwrap();
        s.render().unwrap();
        let pixel = |s: &Scene, x: u32, y: u32| s.pixels()[((y * 28 * z + x) * z) as usize];
        // At the fractional boundary of two adjacent SVG rectangles the
        // two coverages composite in source order on top of the panel fill.
        let reference: u32 = if z == 1 { 0x409658 } else { 0x3b9598 };
        for shift in [0, 8, 16] {
            let channel = |v: u32| (v >> shift) & 255u32;
            assert!(channel(pixel(&s, 18, 8)).abs_diff(channel(reference)) <= 2);
        }
        assert_eq!(pixel(&s, 0, 0), 0x707070);
        assert_eq!(pixel(&s, 3, 0), 0xf0f0f0);
        assert_eq!(pixel(&s, 5, 0), 0x707070);
        assert_eq!(pixel(&s, 1, 8), 0x0078d4);
        assert_eq!(pixel(&s, 20, 8), 0x107c10);
        s.set_background_image(h, None, ImageFit::Cover, [0., 0.])
            .unwrap();
        s.set_border_pattern(h, OutlinePattern::Solid).unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 3, 0), 0x707070);
        assert_eq!(pixel(&s, 20, 8), 0xf0f0f0);
    }
}

#[test]
fn patterned_panel_keeps_outline_and_transparent_gaps() {
    let mut s = Scene::new(36, 36, 1.).unwrap();
    let bg = s
        .append(s.root(), at(0., 0., 36., 36.), panel(0xffffff))
        .unwrap();
    let mut style = at(4., 4., 28., 28.);
    style.border = Rect::length(1.);
    let h = s
        .append(bg, style, Visual::Panel(Ink::Rgba(0), 0.))
        .unwrap();
    s.set_decoration(
        h,
        Decoration {
            border: Some(Ink::Rgb(0x707070)),
            ..Default::default()
        },
    )
    .unwrap();
    s.set_outer_outline(h, Some((2., Ink::Rgb(0x123456))))
        .unwrap();
    s.set_border_pattern(h, OutlinePattern::Dashed).unwrap();
    s.render().unwrap();
    for i in 0..28 {
        let expected = if i % 5 < 3 { 0x707070 } else { 0xffffff };
        for (x, y) in [(4 + i, 4), (4, 4 + i), (4 + i, 31), (31, 4 + i)] {
            assert_eq!(s.pixels()[y * 36 + x], expected, "at {x},{y}");
        }
        assert_eq!(s.pixels()[3 * 36 + 4 + i], 0x123456);
    }
}

#[cfg(all(windows, feature = "text-input"))]
#[test]
fn caret_foreground_overlaps_anchored_shadow_only_while_collapsed() {
    let mut s = Scene::new(320, 240, 1.).unwrap();
    let owner = s
        .append(s.root(), at(20., 20., 250., 32.), panel(0xffffff))
        .unwrap();
    let h = s
        .append(
            owner,
            at(8., 2., 200., 28.),
            Visual::Panel(Ink::Rgba(0), 0.),
        )
        .unwrap();
    s.text_field(h, "Field", "Blue").unwrap();
    s.set_outer_outline(owner, Some((2., Ink::Rgba(0))))
        .unwrap();
    s.focus_preserving_modality(h).unwrap();
    s.render().unwrap();
    let popup = s
        .anchored_overlay_with(
            owner,
            Visual::Empty,
            OverlayOptions {
                width: Some(250.),
                height: Some(100.),
                gap: 2.,
                ..Default::default()
            },
        )
        .unwrap();
    let box_node = s
        .append(popup, at(0., 0., 250., 100.), panel(0xffffff))
        .unwrap();
    s.append(
        box_node,
        at(12., 10., 180., 24.),
        Visual::Text("Amber".into(), 14., 400, Ink::Rgb(0)),
    )
    .unwrap();
    let lcd = |s: &mut Scene| {
        s.render().unwrap();
        let mut pixels = s
            .pixels()
            .chunks_exact(320)
            .skip(64)
            .take(24)
            .flat_map(|r| r[32..200].iter().copied());
        assert!(pixels.clone().any(|p| p & 255 < 128));
        pixels.any(|p| p & 255 != (p >> 8) & 255)
    };
    s.set_editor_selection(h, 4, 4).unwrap();
    assert!(lcd(&mut s));
    s.set_box_shadows(
        box_node,
        &[Shadow {
            blur: 16.,
            color: Ink::Rgba(0x24),
            ..Default::default()
        }],
    )
    .unwrap();
    // The popup initially clips its child's shadow at the panel edge.
    assert!(lcd(&mut s));
    s.set_overflow_visible(popup, true, true).unwrap();
    assert!(!lcd(&mut s));
    s.set_editor_selection(h, 0, 4).unwrap();
    assert!(lcd(&mut s));
    s.set_editor_selection(h, 4, 4).unwrap();
    assert!(!lcd(&mut s));
    s.set_box_shadows(box_node, &[]).unwrap();
    assert!(lcd(&mut s));
}

#[cfg(windows)]
#[test]
fn clipped_hint_needs_one_opaque_backing_covering_the_layer() {
    for scale in [1., 2.] {
        let mut s = Scene::new(240, 160, scale).unwrap();
        let layer = s
            .append(s.root(), at(0., 0., 120., 40.), Visual::Empty)
            .unwrap();
        s.set_compositing_hint(layer, true).unwrap();
        s.set_clip_children(layer, true).unwrap();
        let child = s
            .append(layer, at(0., 0., 120., 40.), panel(0xffffff))
            .unwrap();
        lcd_label(
            &mut s,
            child,
            at(0., 0., 100., 32.),
            Visual::Text("Coverage".into(), 16., 400, Ink::Rgb(0)),
        );

        let lcd = |s: &mut Scene| {
            s.render().unwrap();
            s.pixels().iter().any(|&p| p & 255 != (p >> 16) & 255)
        };
        assert!(lcd(&mut s));
        s.set_opacity(child, 0.5).unwrap();
        assert!(!lcd(&mut s));
        s.set_opacity(child, 1.).unwrap();
        assert!(lcd(&mut s));
        s.set_transform(
            layer,
            Affine {
                degrees: 5.,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!lcd(&mut s));
        s.set_transform(layer, Affine::default()).unwrap();
        s.apply(vec![Change::Layout(layer, Box::new(at(0., 0., 120., 80.)))])
            .unwrap();
        assert!(!lcd(&mut s));
    }
}

#[cfg(windows)]
#[test]
fn clipped_hint_excludes_text_in_transparent_corners() {
    for scale in [1., 2.] {
        for (radius, x, expected) in [
            (0., 0., true),
            (4., 0., false),
            (4., 2., false),
            (4., 3., true),
            (20., 0., false),
            (20., 10., true),
        ] {
            let mut s = Scene::new(240, 80, scale).unwrap();
            let layer = s
                .append(s.root(), at(0., 0., 120., 40.), Visual::Empty)
                .unwrap();
            s.set_compositing_hint(layer, true).unwrap();
            s.set_clip_children(layer, true).unwrap();
            let child = s
                .append(
                    layer,
                    at(0., 0., 120., 40.),
                    Visual::Panel(Ink::Rgb(0xffffff), radius),
                )
                .unwrap();
            s.append(
                child,
                at(x, 10., 90., 20.),
                Visual::Text("Coverage".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
            s.render().unwrap();
            assert_eq!(
                s.pixels().iter().any(|&p| p & 255 != (p >> 16) & 255),
                expected,
                "{scale} {radius} {x}"
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn retained_rotation_separates_positioned_paint_from_the_root_backing() {
    use std::f32::consts::PI;
    for scale in [1., 1.25, 1.5, 2.] {
        let stride = (360. * scale) as usize;
        let mut scene = Scene::new(stride as u32, (300. * scale) as u32, scale).unwrap();
        let t = Instant::now();
        scene.set_clock_time(Some(t));
        let parent = scene
            .append(scene.root(), at(20., 20., 300., 40.), Visual::Empty)
            .unwrap();
        scene.set_overflow_visible(parent, true, true).unwrap();
        let icon = scene
            .append(parent, at(12., 10., 20., 20.), panel(0x333333))
            .unwrap();
        let mut rows = Vec::new();
        for i in 0..4 {
            let row = scene
                .append(
                    scene.root(),
                    at(20., 60. + i as f32 * 40., 300., 40.),
                    Visual::Panel(Ink::Rgb(0xeeeeee), 4.),
                )
                .unwrap();
            scene.set_positioned_paint(row, true).unwrap();
            scene
                .append(
                    row,
                    at(12., 10., 100., 20.),
                    Visual::Text("Sample".into(), 14., 400, Ink::Rgb(0x222222)),
                )
                .unwrap();
            rows.push(row);
        }
        let lcd = |s: &mut Scene| {
            s.render().unwrap();
            std::array::from_fn::<_, 4, _>(|i| {
                let top = ((60 + 40 * i) as f32 * scale) as usize;
                s.pixels()[top * stride..(top + (40. * scale) as usize) * stride]
                    .iter()
                    .any(|&p| p & 255 != (p >> 16) & 255)
            })
        };
        assert_eq!(lcd(&mut scene), [true; 4]);
        let clock = scene
            .play_motion(
                icon,
                &[MotionTrack {
                    property: MotionProperty::Rotate,
                    frames: [0., PI]
                        .into_iter()
                        .enumerate()
                        .map(|(i, r)| MotionKey {
                            offset: i as f64,
                            value: MotionValue::Scalar(r),
                            easing: Easing::Linear,
                        })
                        .collect(),
                }],
                MotionTiming {
                    duration: Duration::from_millis(150),
                    fill: MotionFill::Forwards,
                    ..Default::default()
                },
            )
            .unwrap();
        scene.tick(t + Duration::from_millis(175));
        let split = [scale < 1.5, false, false, false];
        assert_eq!(lcd(&mut scene), split);
        for radius in [0., 4.] {
            scene
                .apply(
                    rows.iter()
                        .map(|&r| Change::Visual(r, Visual::Panel(Ink::Rgb(0xeeeeee), radius)))
                        .collect(),
                )
                .unwrap();
            assert_eq!(
                lcd(&mut scene),
                if radius == 0. { [true; 4] } else { split }
            );
        }
        for heights in [[40., 40., 44., 48.], [40., 40., 40., 40.]] {
            let mut top = 60.;
            let mut changes = Vec::new();
            for (&row, height) in rows.iter().zip(heights) {
                changes.push(Change::Layout(row, Box::new(at(20., top, 300., height))));
                top += height;
            }
            scene.apply(changes).unwrap();
            assert_eq!(
                lcd(&mut scene),
                if heights[2] > 40. { [true; 4] } else { split }
            );
        }
        scene.set_overflow_visible(parent, false, false).unwrap();
        assert_eq!(lcd(&mut scene), [true; 4]);
        scene.set_overflow_visible(parent, true, true).unwrap();
        for &row in &rows {
            scene.set_positioned_paint(row, false).unwrap();
        }
        assert_eq!(lcd(&mut scene), [true; 4]);
        for &row in &rows {
            scene.set_positioned_paint(row, true).unwrap();
        }
        assert_eq!(lcd(&mut scene), split);
        assert!(scene.cancel_motion(clock, MotionCancel::Freeze));
        assert_eq!(lcd(&mut scene), [true; 4]);
    }
}

#[cfg(windows)]
#[test]
fn retained_rotation_respects_clipped_content_between_backing_and_text() {
    for scale in [1, 2] {
        let stride = 320 * scale;
        let mut s = Scene::new(stride, 300 * scale, scale as f32).unwrap();
        let pivot = s
            .append(s.root(), at(12., 10., 20., 20.), panel(0x333333))
            .unwrap();
        let mut clips = vec![];
        let mut panels = vec![];
        for i in 0..6 {
            let row = s
                .append(
                    s.root(),
                    at(10., 40. + i as f32 * 40., 300., 40.),
                    Visual::Panel(Ink::Rgb(0xeeeeee), 4.),
                )
                .unwrap();
            s.set_positioned_paint(row, true).unwrap();
            s.set_overflow_visible(row, true, true).unwrap();
            panels.push(row);
            if matches!(i, 0 | 2 | 4) {
                let clip = s
                    .append(row, at(10., 10., 20., 20.), Visual::Empty)
                    .unwrap();
                s.append(clip, at(0., 0., 14., 14.), panel(0x555555))
                    .unwrap();
                clips.push(clip);
            }
            s.append(
                row,
                at(40., 10., 90., 20.),
                Visual::Text("Sample".into(), 14., 400, Ink::Rgb(0x222222)),
            )
            .unwrap();
        }
        let animation = s
            .play_motion(
                pivot,
                &[MotionTrack {
                    property: MotionProperty::Transform,
                    frames: [0., std::f32::consts::PI]
                        .into_iter()
                        .enumerate()
                        .map(|(i, a)| MotionKey {
                            offset: i as f64,
                            value: MotionValue::Transform(vec![MotionTransform::Rotate(a)]),
                            easing: Easing::Linear,
                        })
                        .collect(),
                }],
                MotionTiming {
                    duration: Duration::from_millis(150),
                    ..Default::default()
                },
            )
            .unwrap();
        s.finish_motion(animation).unwrap();
        let lcd = |s: &mut Scene| {
            s.render().unwrap();
            s.pixels()
                .chunks_exact((stride * 40 * scale) as usize)
                .skip(1)
                .map(|r| r.iter().any(|p| p & 255 != (p >> 16) & 255))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            lcd(&mut s),
            [scale == 1, scale == 1, false, false, false, false]
        );
        s.apply(
            panels
                .iter()
                .map(|&row| Change::Visual(row, panel(0xeeeeee)))
                .collect(),
        )
        .unwrap();
        assert_eq!(lcd(&mut s), [true; 6]);
        s.apply(
            panels
                .iter()
                .map(|&row| Change::Visual(row, Visual::Panel(Ink::Rgb(0xeeeeee), 4.)))
                .collect(),
        )
        .unwrap();
        for clip in clips {
            s.set_overflow_visible(clip, true, true).unwrap();
        }
        assert_eq!(lcd(&mut s), [scale == 1, false, false, false, false, false]);
        s.cancel_motion(animation, MotionCancel::Restore);
        assert_eq!(lcd(&mut s), [true; 6]);
    }
}

#[cfg(windows)]
#[test]
fn positioned_chunk_needs_opaque_coverage_of_text_for_local_lcd() {
    for scale in [1., 2.] {
        let mut s = Scene::new(320, 200, scale).unwrap();
        let layer = s
            .append(s.root(), at(0., 0., 150., 90.), Visual::Empty)
            .unwrap();
        s.set_compositing_hint(layer, true).unwrap();
        let row = s
            .append(layer, at(0., 0., 120., 36.), Visual::Empty)
            .unwrap();
        let fill = s
            .append(row, at(0., 0., 120., 36.), panel(0xffffff))
            .unwrap();
        s.append(
            fill,
            at(6., 6., 100., 22.),
            Visual::Text("Coverage".into(), 14., 400, Ink::Rgb(0)),
        )
        .unwrap();
        let lcd = |s: &mut Scene| {
            s.render().unwrap();
            s.pixels().iter().any(|&p| p & 255 != (p >> 16) & 255)
        };
        assert!(!lcd(&mut s));
        s.set_positioned_paint(row, true).unwrap();
        assert_eq!(lcd(&mut s), scale == 1.);
        s.set_box_shadows(
            layer,
            &[Shadow {
                x: 0.,
                y: 0.,
                blur: 8.,
                spread: 0.,
                color: Ink::Rgb(0),
            }],
        )
        .unwrap();
        assert!(!lcd(&mut s));
        // Clipping the shadow to the viewport does not make the layer opaque.
        s.apply(vec![Change::Layout(
            layer,
            Box::new(at(0., 0., 320. / scale, 200. / scale)),
        )])
        .unwrap();
        assert!(!lcd(&mut s));
        s.set_box_shadows(layer, &[]).unwrap();
        assert_eq!(lcd(&mut s), scale == 1.);
        s.set_opacity(fill, 0.9).unwrap();
        assert!(!lcd(&mut s));
        s.set_opacity(fill, 1.).unwrap();
        s.set_transform(
            row,
            Affine {
                degrees: 5.,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!lcd(&mut s));
        s.set_transform(row, Affine::default()).unwrap();
        s.apply(vec![Change::Layout(fill, Box::new(at(0., 0., 50., 36.)))])
            .unwrap();
        assert!(!lcd(&mut s));
    }
}

#[cfg(windows)]
#[test]
fn transparent_focus_ink_only_promotes_overlapping_positioned_content() {
    for scale in [1., 2.] {
        let mut s = Scene::new(320, 200, scale).unwrap();
        let layer = s
            .append(s.root(), at(0., 0., 140., 32.), Visual::Empty)
            .unwrap();
        s.set_compositing_hint(layer, true).unwrap();
        s.set_overflow_visible(layer, true, true).unwrap();
        let check = s
            .append(layer, at(0., 0., 32., 32.), Visual::Empty)
            .unwrap();
        s.control(check, "Choice", Role::Radio(false)).unwrap();
        s.set_native_appearance(check, true).unwrap();
        s.set_opacity(check, 0.).unwrap();
        let row = s
            .append(s.root(), at(0., 34., 140., 32.), Visual::Empty)
            .unwrap();
        s.set_positioned_paint(row, true).unwrap();
        s.append(
            row,
            at(40., 4., 90., 20.),
            Visual::Text("Visible".into(), 14., 400, Ink::Rgb(0)),
        )
        .unwrap();
        let lcd = |s: &mut Scene| {
            s.render().unwrap();
            s.pixels().iter().any(|&p| p & 255 != (p >> 16) & 255)
        };
        assert!(lcd(&mut s));
        let bounds = s.bounds(check).unwrap();
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(check));
        assert!(!lcd(&mut s));
        assert_eq!(s.bounds(check).unwrap(), bounds);
        s.set_focus_ring(check, false).unwrap();
        assert!(lcd(&mut s));
        s.set_focus_ring(check, true).unwrap();
        s.set_clip_children(layer, true).unwrap();
        assert!(lcd(&mut s));
    }
}

#[test]
fn translated_round_boxes_snap_local_edges_before_shifting() {
    for scale in [1, 2] {
        let mut s = Scene::new(120 * scale, 64 * scale, scale as f32).unwrap();
        let panel = Visual::Panel(Ink::Rgb(0x2266cc), 12.);
        let outer = s
            .append(s.root(), at(45.8125, 10., 24., 24.), panel.clone())
            .unwrap();
        let inner = s.append(outer, at(2., 2., 20., 20.), panel).unwrap();
        s.set_transform(
            outer,
            Affine {
                translate: [-12., 0.],
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        for (node, edges) in [(outer, [34, 10, 58, 34]), (inner, [36, 12, 56, 32])] {
            assert_eq!(
                s.bounds(node).unwrap().unwrap().edges(),
                edges.map(|n| n * scale as i32)
            );
        }
        assert_eq!(s.layout_bounds(outer).unwrap().unwrap()[0], 45.8125);
    }
}

#[test]
fn translated_text_border_preserves_fractional_edges_like_a_panel() {
    for dpr in [1, 2] {
        let draw = |text: bool, translate, clipped: bool| {
            let mut scene = Scene::new(56 * dpr, 48 * dpr, dpr as f32).unwrap();
            let back = scene
                .append(scene.root(), at(0., 0., 56., 48.), panel(0xffffff))
                .unwrap();
            let group = scene
                .append(back, at(10., 10., 32., 24.), Visual::Empty)
                .unwrap();
            scene
                .set_overflow_visible(group, !clipped, !clipped)
                .unwrap();
            scene
                .set_transform(
                    group,
                    Affine {
                        translate,
                        ..Default::default()
                    },
                )
                .unwrap();
            let visual = if text {
                Visual::Text(String::new(), 14., 400, Ink::Rgb(0))
            } else {
                Visual::Panel(Ink::Rgba(0), 0.)
            };
            let child = scene
                .append(
                    group,
                    Style {
                        border: Rect::length(2.),
                        ..at(-1., -1., 34., 26.)
                    },
                    visual,
                )
                .unwrap();
            scene
                .set_decoration(
                    child,
                    Decoration {
                        border: Some(Ink::Rgb(0)),
                        radii: [4.; 4],
                        ..Default::default()
                    },
                )
                .unwrap();
            scene.render().unwrap();
            scene.pixels().to_vec()
        };
        for shift in [[0., 0.], [0., 0.75], [-0.875, 0.], [0.375, -0.125]] {
            for clipped in [false, true] {
                let panel = draw(false, shift, clipped);
                let text = draw(true, shift, clipped);
                let differing = panel.iter().zip(&text).filter(|(a, b)| a != b).count();
                assert_eq!(differing, 0, "{dpr} {shift:?} clipped={clipped}");
            }
        }
    }
}

#[test]
fn translated_opaque_ring_matches_unshifted_ring() {
    for scale in [1, 2] {
        let draw = |offset: f32| {
            let mut s = Scene::new(64 * scale, 48 * scale, scale as f32).unwrap();
            let h = s
                .append(
                    s.root(),
                    Style {
                        border: Rect::length(1.),
                        ..at(8. + offset, 8., 22., 22.)
                    },
                    Visual::Panel(Ink::Rgb(0x127abb), 11.),
                )
                .unwrap();
            s.set_decoration(
                h,
                Decoration {
                    border: Some(Ink::Rgb(0x707070)),
                    ..Default::default()
                },
            )
            .unwrap();
            s.set_transform(
                h,
                Affine {
                    translate: [-offset, 0.],
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            s.pixels().to_vec()
        };
        let a = draw(0.);
        let b = draw(11.);
        assert_eq!(a.iter().zip(b).filter(|(a, b)| **a != *b).count(), 0);
    }
}

#[test]
fn circular_shadows_sample_across_the_radial_edge() {
    // Chromium 159, black blur on white, first pixel outside the right edge.
    for (scale, samples) in [
        (1, [221, 215, 184, 176, 169]),
        (2, [184, 176, 160, 152, 158]),
    ] {
        for ((radius, blur), expected) in [(6., 2.), (11., 2.), (11., 4.), (28., 4.), (11., 8.)]
            .into_iter()
            .zip(samples)
        {
            let mut s = Scene::new(100 * scale, 100 * scale, scale as f32).unwrap();
            s.append(s.root(), at(0., 0., 100., 100.), panel(0xffffff))
                .unwrap();
            let h = s
                .append(
                    s.root(),
                    at(50. - radius, 50. - radius, radius * 2., radius * 2.),
                    Visual::Panel(Ink::Rgb(0xff0000), radius),
                )
                .unwrap();
            s.set_decoration(
                h,
                Decoration {
                    radii: [radius; 4],
                    ..Default::default()
                },
            )
            .unwrap();
            s.set_box_shadows(
                h,
                &[Shadow {
                    blur,
                    color: Ink::Rgb(0),
                    ..Default::default()
                }],
            )
            .unwrap();
            s.render().unwrap();
            let i = (50 * scale * 100 * scale + (50 + radius as u32) * scale) as usize;
            let channel = s.pixels()[i] & 255;
            assert!(
                channel.abs_diff(expected) <= 4,
                "{scale} {radius} {blur} {channel}"
            );
        }
    }
}

#[cfg(all(windows, feature = "text-input"))]
#[test]
fn positioned_text_in_caret_foreground_needs_an_overlapping_outline() {
    let mut s = Scene::new(320, 120, 1.).unwrap();
    let field = s
        .append(s.root(), at(10., 10., 290., 48.), panel(0xffffff))
        .unwrap();
    let group = s
        .append(field, at(0., 0., 120., 40.), Visual::Empty)
        .unwrap();
    let badge = s
        .append(
            group,
            at(0., 0., 110., 30.),
            Visual::Panel(Ink::Rgb(0xf5f5f5), 4.),
        )
        .unwrap();
    s.append(
        badge,
        at(4., 2., 100., 24.),
        Visual::Text("Label".into(), 14., 400, Ink::Rgb(0)),
    )
    .unwrap();
    let editor = s
        .append(field, at(140., 0., 110., 32.), Visual::Empty)
        .unwrap();
    s.text_field(editor, "Input", "abc").unwrap();
    s.focus_preserving_modality(editor).unwrap();
    s.set_editor_selection(editor, 3, 3).unwrap();
    let lcd = |s: &mut Scene| {
        s.render().unwrap();
        let mut pixels = s
            .pixels()
            .chunks_exact(320)
            .skip(10)
            .take(30)
            .flat_map(|r| r[12..115].iter().copied());
        assert!(pixels.clone().any(|p| p & 255 < 128));
        pixels.any(|p| p & 255 != (p >> 8) & 255)
    };
    s.set_positioned_paint(badge, true).unwrap();
    assert!(lcd(&mut s));
    s.set_outer_outline(field, Some((2., Ink::Rgba(0))))
        .unwrap();
    assert!(!lcd(&mut s));
    s.set_positioned_paint(badge, false).unwrap();
    assert!(lcd(&mut s));
    s.set_positioned_paint(badge, true).unwrap();
    s.set_editor_selection(editor, 0, 3).unwrap();
    assert!(lcd(&mut s));
}
#[test]
fn inline_prefix_wraps_and_clears_without_new_boxes() {
    for scale in [1., 2.] {
        let mut s = Scene::new(200, 160, scale).unwrap();
        let h = s
            .append(
                s.root(),
                at(0., 0., 60., 60.),
                Visual::Text("Hello".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.set_text_style(
            h,
            TextStyle {
                wrap: true,
                line_height: Some(20.),
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let count = s.snapshot().unwrap().views.len();
        let orig = s.text_metrics(h, None).unwrap();
        let image = Image::from_rgba8(1, 1, &[255, 0, 0, 255]).unwrap();
        s.set_inline_prefix(h, Some(image.clone()), [16., 16.])
            .unwrap();
        let m = s.text_metrics(h, None).unwrap();
        assert!((m.width - orig.width - 16.).abs() < 0.01);
        assert_eq!(m.baseline, orig.baseline);
        assert!(s.text_metrics(h, Some(orig.width + 2.)).unwrap().height == 36.);
        s.render().unwrap();
        assert_eq!(s.snapshot().unwrap().views.len(), count);
        assert_eq!(
            s.pixels().iter().filter(|&&p| p == 0xff0000).count(),
            (16. * scale) as usize * (16. * scale) as usize
        );
        s.set_inline_prefix(h, Some(image), [90., 16.]).unwrap();
        s.render().unwrap();
        assert_eq!(
            s.pixels().iter().filter(|&&p| p == 0xff0000).count(),
            (60. * scale) as usize * (16. * scale) as usize
        );
        s.set_inline_prefix(h, None, [0.; 2]).unwrap();
        s.render().unwrap();
        assert!(!s.pixels().contains(&0xff0000));
        assert_eq!(s.text_metrics(h, None).unwrap().width, orig.width);
    }
}
#[test]
fn inline_prefix_density_resamples_after_resize_and_keeps_legacy_pixels() {
    let mut s = Scene::new(96, 96, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            at(0., 0., 40., 36.),
            Visual::Text("a".into(), 14., 400, Ink::Rgb(0)),
        )
        .unwrap();
    let a = Image::from_rgba8(2, 1, &[0, 0, 0, 255, 255, 0, 0, 255]).unwrap();
    let b = Image::from_rgba8(
        4,
        1,
        &[0, 0, 0, 255, 0, 0, 0, 255, 0, 255, 0, 255, 0, 255, 0, 255],
    )
    .unwrap();
    let pair = [a.clone(), b];
    s.set_inline_prefix(h, Some(a.clone()), [4., 4.]).unwrap();
    s.render().unwrap();
    let original = s.pixels().to_vec();
    assert_eq!(&original[..4], &[0, 0, 0xff0000, 0xff0000]);
    s.set_inline_prefix_sources(h, Some(pair.clone()), [4., 4.])
        .unwrap();
    for scale in [1., 1.5, 2., 1.] {
        s.resize(96, 96, scale).unwrap();
        s.render().unwrap();
        let mid = (2. * scale) as usize;
        let row = &s.pixels()[..2 * mid];
        let color = if scale > 1. { 0x00ff00 } else { 0xff0000 };
        assert_eq!(row[0], 0);
        assert_eq!(row[2 * mid - 1], color);
        assert!(
            row[mid - 1] > 0 && row[mid - 1] < row[mid] && row[mid] < color,
            "{row:x?}"
        );
        if scale != 1.5 {
            let shift = if scale > 1. { 8 } else { 16 };
            assert!((row[mid - 1] >> shift).abs_diff(64) <= 1);
            assert!((row[mid] >> shift).abs_diff(191) <= 1);
        }
    }
    s.set_inline_prefix(h, Some(a), [4., 4.]).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels(), original);
    s.set_inline_prefix_sources(h, Some(pair), [64., 8.])
        .unwrap();
    s.render().unwrap();
    assert_ne!(s.pixels()[39], 0xffffff);
    assert_eq!(s.pixels()[40], 0xffffff);
    s.set_inline_prefix_sources(h, None, [0.; 2]).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[39], 0xffffff);
}

#[test]
fn inline_prefix_normal_keeps_long_first_word_whole() {
    let mut s = Scene::new(120, 120, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            at(0., 0., 48., 80.),
            Visual::Text("Preview".into(), 16., 400, Ink::Rgb(0)),
        )
        .unwrap();
    s.set_text_style(
        h,
        TextStyle {
            wrap: true,
            line_height: Some(20.),
            ..Default::default()
        },
    )
    .unwrap();
    let width = s.text_metrics(h, None).unwrap().width;
    assert!(width > 48.);
    let image = Image::from_rgba8(1, 1, &[255, 0, 0, 255]).unwrap();
    s.set_inline_prefix(h, Some(image), [16., 16.]).unwrap();
    let m = s.text_metrics(h, Some(48.)).unwrap();
    assert_eq!(m.width, width);
    assert_eq!(m.height, 36.);
    assert_eq!(m.baseline, s.text_metrics(h, None).unwrap().baseline + 16.);
    s.render().unwrap();
    assert!(
        s.pixels()[..120 * 18]
            .iter()
            .all(|&p| p == 0xffffff || p == 0xff0000)
    );
    assert!(
        s.pixels()[120 * 20..120 * 42]
            .iter()
            .any(|&p| p != 0xffffff)
    );
    assert!(
        s.pixels()
            .chunks_exact(120)
            .all(|row| row[48..].iter().all(|&p| p == 0xffffff))
    );
}

#[cfg(windows)]
#[test]
fn inline_prefix_preserves_lcd_and_glyph_positions() {
    for factor in [1usize, 2] {
        let mut s = Scene::new(256, 192, factor as f32).unwrap();
        for (y, w, prefix) in [(0., 48., true), (48., 96., false)] {
            let h = s
                .append(
                    s.root(),
                    at(0., y, w, 40.),
                    Visual::Text("Preview".into(), 16., 400, Ink::Rgb(0x242424)),
                )
                .unwrap();
            s.set_text_style(
                h,
                TextStyle {
                    wrap: true,
                    line_height: Some(20.),
                    ..lcd_style()
                },
            )
            .unwrap();
            if prefix {
                let img = Image::from_rgba8(1, 1, &[230, 225, 221, 255]).unwrap();
                s.set_inline_prefix(h, Some(img), [16., 16.]).unwrap();
            }
        }
        s.render().unwrap();
        let mut lcd = 0;
        for row in 0..20 * factor {
            let start = (row + 16 * factor) * 256;
            let other = (row + 48 * factor) * 256;
            let run = &s.pixels()[start..start + 48 * factor];
            assert_eq!(run, &s.pixels()[other..other + 48 * factor]);
            lcd += run
                .iter()
                .filter(|&&c| (c & 255) != ((c >> 8) & 255))
                .count();
        }
        assert!(lcd > 0);
    }
}
#[test]
fn inline_prefix_empty_text_and_recovery_do_not_reuse_old_pixels() {
    for scale in [1., 2.] {
        let mut s = Scene::new(256, 160, scale).unwrap();
        let label = |text: &str| Visual::Text(text.into(), 14., 400, Ink::Rgb(0x202020));
        let h = s
            .append(s.root(), at(4., 4., 48., 42.), label("Preview"))
            .unwrap();
        s.set_text_style(
            h,
            TextStyle {
                wrap: true,
                line_height: Some(20.),
                ..Default::default()
            },
        )
        .unwrap();
        let image = Image::from_rgba8(1, 1, &[255, 0, 0, 255]).unwrap();
        s.set_inline_prefix(h, Some(image.clone()), [16., 16.])
            .unwrap();
        s.render().unwrap();
        let failed = s.pixels().to_vec();
        assert!(failed.contains(&0xff0000));
        s.apply(vec![Change::Visual(h, label(""))]).unwrap();
        s.set_inline_prefix(h, None, [0.; 2]).unwrap();
        s.render().unwrap();
        assert!(s.pixels().iter().all(|&p| p == 0xffffff));
        s.apply(vec![Change::Visual(h, label("Preview"))]).unwrap();
        s.set_inline_prefix(h, Some(image.clone()), [16., 16.])
            .unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels(), failed);
        s.apply(vec![
            Change::Visual(h, Visual::Picture(image)),
            Change::Visual(h, label("")),
        ])
        .unwrap();
        s.render().unwrap();
        assert!(s.pixels().iter().all(|&p| p == 0xffffff));
    }
}
#[cfg(windows)]
#[test]
fn viewport_size_alone_does_not_establish_a_clipped_backing() {
    for scale in [1., 2.] {
        let mut s = Scene::new(240, 80, scale).unwrap();
        let root = s.root();
        let row = s
            .append(root, at(0., 0., 240. / scale, 80. / scale), panel(0xffffff))
            .unwrap();
        s.append(
            row,
            at(0., 0., 100., 30.),
            Visual::Text("Viewport".into(), 14., 400, Ink::Rgb(0)),
        )
        .unwrap();
        let lcd = |s: &mut Scene| {
            s.render().unwrap();
            s.pixels().iter().any(|p| p & 255 != (p >> 16) & 255)
        };
        assert!(lcd(&mut s));
        s.set_compositing_hint(root, true).unwrap();
        assert!(!lcd(&mut s));
        s.set_clip_children(root, true).unwrap();
        assert!(lcd(&mut s));
        s.set_clip_children(root, false).unwrap();
        assert!(!lcd(&mut s));
        s.set_compositing_hint(root, false).unwrap();
        assert!(lcd(&mut s));
    }
}

#[cfg(windows)]
#[test]
fn promoted_siblings_respect_sparse_layer_boundaries() {
    for (scale, gap) in [(1., 19.), (1.5, 71.), (1.75, 105.), (2., 143.)] {
        let mut s = Scene::new(640, 640, scale).unwrap();
        let branch = s
            .append(s.root(), at(0., 0., 280., 90.), Visual::Empty)
            .unwrap();
        let host = s
            .append(branch, at(0., 0., 240., 20.), Visual::Empty)
            .unwrap();
        s.set_positioned_paint(host, true).unwrap();
        let icon = s.append(host, at(2., 2., 16., 16.), panel(0)).unwrap();
        let lower = s
            .append(branch, at(20., 30., 240., 28.), panel(0xffffff))
            .unwrap();
        s.set_positioned_paint(lower, true).unwrap();
        for h in [branch, host, icon, lower] {
            s.set_overflow_visible(h, true, true).unwrap();
        }
        let style = |g: f32| at(20., 60. + g, 96., 32.);
        let upper = s.append(s.root(), style(gap), panel(0xffffff)).unwrap();
        s.set_z_index(upper, 1).unwrap();
        s.set_outer_outline(upper, Some((2., Ink::Rgba(0))))
            .unwrap();
        for h in [lower, upper] {
            s.append(
                h,
                at(4., 2., 80., 24.),
                Visual::Text("Sample".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        }
        let read = |s: &mut Scene| {
            s.render().unwrap();
            let split = s.physical_size()[0] as usize * (60. * scale) as usize;
            let (a, b) = s.pixels().split_at(split);
            [a, b].map(|row| row.iter().any(|p| p & 255 != (p >> 16) & 255))
        };
        assert_eq!(read(&mut s), [true, true]);
        s.set_compositing_hint(icon, true).unwrap();
        for delta in [0., 1., 0.] {
            s.apply(vec![Change::Layout(upper, Box::new(style(gap + delta)))])
                .unwrap();
            assert_eq!(
                read(&mut s),
                [delta > 0. || scale < 1.5, delta > 0.],
                "scale {scale} delta {delta}"
            );
        }
        s.set_z_index(upper, 0).unwrap();
        assert_eq!(read(&mut s), [true, true]);
        s.set_z_index(upper, 1).unwrap();
        s.set_overflow_visible(branch, false, false).unwrap();
        assert_eq!(read(&mut s), [true, true]);
        s.set_overflow_visible(branch, true, true).unwrap();
        s.set_transform(
            branch,
            Affine {
                translate: [1., 0.],
                ..Default::default()
            },
        )
        .unwrap();
        let transformed = read(&mut s);
        assert!(transformed[1]);
        s.set_compositing_hint(icon, false).unwrap();
        assert_eq!(read(&mut s), transformed);
        s.set_compositing_hint(icon, true).unwrap();
        s.set_transform(branch, Affine::default()).unwrap();
        assert_eq!(read(&mut s), [scale < 1.5, false]);
        s.set_compositing_hint(icon, false).unwrap();
        assert_eq!(read(&mut s), [true, true]);
        let separate = s
            .append(s.root(), at(0., 0., 280., 90.), Visual::Empty)
            .unwrap();
        s.set_overflow_visible(separate, true, true).unwrap();
        s.reparent(lower, separate).unwrap();
        s.set_compositing_hint(icon, true).unwrap();
        assert_eq!(read(&mut s), [true, true]);
    }
}

#[test]
fn rotated_border_triangle_pixels() {
    // Chrome 159, isolated transparent border and triangular percentage clip.
    // Each sample is a signed device-pixel offset from the centre and coverage.
    for (d, w, deg, samples) in [
        (
            1,
            11.296875,
            -45.,
            &[
                (-8, 1, 138),
                (6, 1, 143),
                (-3, 6, 138),
                (1, 6, 143),
                (-1, 8, 23),
            ][..],
        ),
        (
            1,
            8.46875,
            135.,
            &[(-5, -2, 135), (5, -2, 132), (0, -7, 23)][..],
        ),
        (
            2,
            11.296875,
            -45.,
            &[
                (-17, 2, 9),
                (-16, 2, 248),
                (13, 2, 201),
                (14, 2, 5),
                (-6, 12, 243),
                (3, 12, 193),
                (-2, 16, 30),
                (-1, 16, 12),
            ][..],
        ),
        (
            2,
            8.46875,
            135.,
            &[
                (-11, -3, 5),
                (-10, -3, 198),
                (11, -3, 248),
                (12, -3, 9),
                (0, -13, 32),
                (1, -13, 50),
            ][..],
        ),
    ] {
        let mut s = Scene::new(40 * d, 40 * d, d as f32).unwrap();
        let p = s
            .append(
                s.root(),
                at(20. - w / 2., 20. - w / 2., w, w),
                Visual::Panel(Ink::Rgba(0), 0.),
            )
            .unwrap();
        s.set_overflow_visible(p, true, true).unwrap();
        s.set_transform(
            p,
            Affine {
                degrees: deg,
                ..Default::default()
            },
        )
        .unwrap();
        let mut style = at(-1., -1., w + 2., w + 2.);
        style.border = Rect {
            left: length(1.),
            right: length(1.),
            top: length(1.),
            bottom: length(1.),
        };
        let h = s.append(p, style, panel(0)).unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgba(0)),
                radii: [0., 0., 0., 2.],
                ..Default::default()
            },
        )
        .unwrap();
        s.set_clip_polygon(h, Some(vec![[0., 0.], [1., 1.], [0., 1.]]))
            .unwrap();
        s.render().unwrap();
        let mid = 20 * d as i32;
        for &(dx, dy, expected) in samples {
            let index = ((mid + dy) * mid * 2 + mid + dx) as usize;
            let value = 255 - (s.pixels()[index] & 255);
            assert!(
                value.abs_diff(expected) <= 8,
                "scale {d} width {w} offset {dx},{dy}: {value} vs {expected}"
            );
        }
    }
}

#[test]
fn circle_child_exterior_is_ink_only_and_retires_after_changes() {
    let mut s = Scene::new(72, 48, 1.).unwrap();
    s.append(s.root(), at(0., 0., 72., 48.), panel(0)).unwrap();
    let frame = s
        .append(
            s.root(),
            at(8., 8., 24., 24.),
            Visual::Panel(Ink::Rgba(0), 10000.),
        )
        .unwrap();
    s.set_clip_children(frame, true).unwrap();
    let child = s
        .append(frame, at(0., 0., 24., 24.), panel(0xffffff))
        .unwrap();
    s.control(child, "Disc", Role::Button).unwrap();
    let check = |s: &mut Scene, expected: u32| {
        s.render().unwrap();
        assert!((s.pixels()[19 * 72 + 7] & 255).abs_diff(expected) <= 1);
        assert_eq!(s.pixels()[19 * 72 + 32], 0);
        assert_eq!(s.pixels()[32 * 72 + 19], 0);
        assert_eq!(s.hit_test(7, 19), None);
    };
    check(&mut s, 14);
    s.set_opacity(frame, 0.5).unwrap();
    check(&mut s, 0);
    s.set_opacity(frame, 1.).unwrap();
    check(&mut s, 14);
    s.apply(vec![Change::Visual(frame, Visual::Panel(Ink::Rgba(0), 0.))])
        .unwrap();
    check(&mut s, 0);
    s.apply(vec![Change::Visual(
        frame,
        Visual::Panel(Ink::Rgba(0), 10000.),
    )])
    .unwrap();
    check(&mut s, 14);
    s.set_opacity(child, 0.7).unwrap();
    check(&mut s, 0);
    s.set_opacity(child, 1.).unwrap();
    check(&mut s, 14);
    s.apply(vec![Change::Layout(child, Box::new(at(0., 0., 12., 24.)))])
        .unwrap();
    check(&mut s, 0);
    s.apply(vec![Change::Layout(
        child,
        Box::new(at(-3., -3., 30., 30.)),
    )])
    .unwrap();
    check(&mut s, 14);
    s.remove(child).unwrap();
    check(&mut s, 0);
}

#[cfg(all(windows, feature = "text-input"))]
#[test]
fn trailing_label_caret_group_tracks_distance_selection_and_outline() {
    for y in [80., 260.] {
        let mut s = Scene::new(640, 620, 2.).unwrap();
        let field = s
            .append(s.root(), at(10., 10., 260., 32.), panel(0xffffff))
            .unwrap();
        let editor = s
            .append(field, at(4., 2., 200., 28.), Visual::Empty)
            .unwrap();
        s.text_field(editor, "Field", "abc").unwrap();
        let mut style = at(10., y, 0., 0.);
        style.size = Size::auto();
        let label = s
            .append(
                s.root(),
                style,
                Visual::Text("Output".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.set_positioned_paint(label, true).unwrap();
        s.focus_preserving_modality(editor).unwrap();
        s.set_editor_selection(editor, 3, 3).unwrap();
        let lcd = |s: &mut Scene| {
            s.render().unwrap();
            let mut pixels = s
                .pixels()
                .chunks_exact(640)
                .skip(2 * y as usize)
                .take(44)
                .flatten();
            assert!(pixels.clone().any(|p| p & 255 < 128));
            pixels.any(|p| p & 255 != (p >> 8) & 255)
        };
        assert!(lcd(&mut s));
        s.set_outer_outline(field, Some((2., Ink::Rgba(0))))
            .unwrap();
        assert_eq!(lcd(&mut s), y == 260.);
        s.set_editor_selection(editor, 0, 3).unwrap();
        assert!(lcd(&mut s));
        s.set_editor_selection(editor, 3, 3).unwrap();
        assert_eq!(lcd(&mut s), y == 260.);
        s.set_outer_outline(field, None).unwrap();
        assert!(lcd(&mut s));
    }
}

#[cfg(all(windows, feature = "text-input"))]
#[test]
fn caret_labels_expand_only_in_paint_order() {
    for reverse in [false, true] {
        let mut s = Scene::new(640, 620, 2.).unwrap();
        let field = s
            .append(s.root(), at(10., 10., 260., 32.), panel(0xffffff))
            .unwrap();
        let editor = s
            .append(field, at(4., 2., 200., 28.), Visual::Empty)
            .unwrap();
        s.text_field(editor, "Field", "abc").unwrap();
        s.set_outer_outline(field, Some((2., Ink::Rgba(0))))
            .unwrap();
        let mut labels = [(10., 130.), (140., 240.)];
        if reverse {
            labels.reverse();
        }
        for (x, y) in labels {
            let mut style = at(x, y, 0., 0.);
            style.size = Size::auto();
            let h = s
                .append(
                    s.root(),
                    style,
                    Visual::Text("Output".into(), 14., 400, Ink::Rgb(0)),
                )
                .unwrap();
            s.set_positioned_paint(h, true).unwrap();
        }
        s.focus_preserving_modality(editor).unwrap();
        s.set_editor_selection(editor, 3, 3).unwrap();
        s.render().unwrap();
        let lcd = |row| {
            let mut pixels = s.pixels().chunks_exact(640).skip(row).take(44).flatten();
            assert!(pixels.clone().any(|p| p & 255 < 128));
            pixels.any(|p| p & 255 != (p >> 8) & 255)
        };
        assert!(!lcd(260));
        assert_eq!(lcd(480), reverse);
    }
}

#[test]
fn rounded_border_miters_composite_each_side_over_the_backing() {
    // Chrome 159, 160 x 24, radius 4, one CSS pixel per side. Each sample
    // gives RGB on the bottom diagonal at depth 1 (1x) or 2 and 3 (2x).
    // Independent red/green channels distinguish side coverage from the
    // blue showing through the fill or the backdrop.
    let red = 0xff0000;
    let green = 0x00ff00;
    let blue = 0x0000ff;
    let cases = [
        (0, 0, red, green, [[140, 55, 0], [118, 49, 0], [141, 49, 0]]),
        (0, 0, green, red, [[55, 140, 0], [49, 118, 0], [49, 141, 0]]),
        (
            0,
            blue,
            red,
            green,
            [[140, 55, 28], [118, 49, 0], [141, 49, 65]],
        ),
        (
            blue,
            0,
            red,
            green,
            [[140, 55, 32], [118, 49, 88], [141, 49, 0]],
        ),
        (0, 0, red, red, [[246, 0, 0], [184, 0, 0], [220, 0, 0]]),
        (0, 0, red, 0xfe0000, [[195, 0, 0], [167, 0, 0], [190, 0, 0]]),
    ];
    for scale in [1u32, 2] {
        let stride = 180 * scale;
        let mut s = Scene::new(stride, cases.len() as u32 * 64 * scale, scale as f32).unwrap();
        for (i, &(bg, fill, side, bottom, _)) in cases.iter().enumerate() {
            let root = s
                .append(s.root(), at(0., i as f32 * 64., 180., 64.), panel(bg))
                .unwrap();
            let mut style = at(16., 16., 160., 24.);
            style.border = Rect::length(1.);
            let h = s
                .append(root, style, Visual::Panel(Ink::Rgb(fill), 4.))
                .unwrap();
            s.set_border_colors(h, Some([side, side, bottom, side].map(Ink::Rgb)))
                .unwrap();
        }
        s.render().unwrap();
        for (i, &(_, _, _, _, samples)) in cases.iter().enumerate() {
            for depth in scale..2 * scale {
                let expected: [u8; 3] = samples[(depth - 1) as usize];
                let y = (i as u32 * 64 + 40) * scale - 1 - depth;
                for x in [16 * scale + depth, 176 * scale - 1 - depth] {
                    let [_, r, g, b] = s.pixels()[(y * stride + x) as usize].to_be_bytes();
                    let actual = [r, g, b];
                    assert!(
                        actual.iter().zip(expected).all(|(a, e)| a.abs_diff(e) <= 1),
                        "row={i} scale={scale} x={x} y={y} actual={actual:?} expected={expected:?}"
                    );
                }
            }
        }
    }
}

#[cfg(all(windows, feature = "svg"))]
#[test]
fn vector_viewports_before_and_after_text_split_later_opaque_chunks() {
    let image=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16"/></svg>"#).unwrap();
    for z in [1, 2] {
        for count in [3, 4] {
            let mut s = Scene::new(240 * z, 240 * z, z as f32).unwrap();
            let anchor = s
                .append(s.root(), at(10., 10., 20., 20.), panel(0))
                .unwrap();
            let root = s
                .anchored_overlay(anchor, 200., 190., 0., Visual::Empty, false, false)
                .unwrap();
            let host = s
                .append(root, at(0., 0., 200., 190.), panel(0xffffff))
                .unwrap();
            s.set_compositing_hint(host, true).unwrap();
            s.set_box_shadows(
                host,
                &[Shadow {
                    blur: 8.,
                    color: Ink::Rgb(0),
                    ..Default::default()
                }],
            )
            .unwrap();
            let frame = s
                .append(host, at(4., 4., 192., 52.), Visual::Empty)
                .unwrap();
            s.set_positioned_paint(frame, true).unwrap();
            s.set_overflow_visible(frame, true, true).unwrap();
            let first = s
                .append(frame, at(0., 0., 192., 52.), panel(0xffffff))
                .unwrap();
            s.set_positioned_paint(first, true).unwrap();
            let icon = || Visual::Picture(image.clone());
            let hidden = s.append(first, at(4., 6., 16., 16.), icon()).unwrap();
            s.set_visibility(hidden, Some(false)).unwrap();
            s.append(first, at(24., 6., 16., 16.), icon()).unwrap();
            let mut labels = Vec::new();
            let mut label = |s: &mut Scene, parent, x, y| {
                let h = s
                    .append(
                        parent,
                        at(x, y, 108., 20.),
                        Visual::Text("Sample".into(), 14., 400, Ink::Rgb(0)),
                    )
                    .unwrap();
                s.set_text_style(h, lcd_style()).unwrap();
                labels.push(h);
            };
            label(&mut s, first, 48., 6.);
            label(&mut s, first, 48., 26.);
            let suffix = s.append(first, at(164., 6., 16., 16.), icon()).unwrap();
            for i in 1..count {
                let row = s
                    .append(
                        host,
                        at(4., 58. + (i - 1) as f32 * 34., 192., 32.),
                        panel(0xffffff),
                    )
                    .unwrap();
                s.set_positioned_paint(row, true).unwrap();
                label(&mut s, row, 8., 6.);
            }
            for visible in [true, false, true] {
                s.set_visibility(suffix, Some(visible)).unwrap();
                s.render().unwrap();
                for (i, &h) in labels.iter().enumerate() {
                    let [x, y, r, b] = s.bounds(h).unwrap().unwrap().edges().map(|p| p as usize);
                    let color = s
                        .pixels()
                        .chunks_exact(240 * z as usize)
                        .skip(y)
                        .take(b - y)
                        .flat_map(|row| &row[x..r])
                        .any(|&v| v & 255 != (v >> 16) & 255);
                    assert_eq!(
                        color,
                        visible && z == 1 && (i == 2 || (i == 3 && count == 3)),
                        "{z} {count} {i} {visible}"
                    );
                }
            }
        }
    }
}

#[cfg(all(windows, feature = "svg"))]
#[test]
fn positioned_slide_splits_text_after_a_trailing_vector() {
    check_positioned_vectors(false);
}

#[cfg(all(windows, feature = "svg"))]
#[test]
fn settled_slide_preserves_separate_vector_chunks() {
    check_positioned_vectors(true);
}

#[cfg(all(windows, feature = "svg"))]
fn check_positioned_vectors(multiple: bool) {
    use MotionProperty as P;
    use MotionValue as V;
    let image=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16"/></svg>"#).unwrap();
    for (z, positioned) in [(1, false), (1, true), (2, false), (2, true)] {
        let mut s = Scene::new(240 * z, 260 * z, z as f32).unwrap();
        let start = Instant::now();
        s.set_clock_time(Some(start));
        let anchor = s
            .append(s.root(), at(10., 10., 20., 20.), panel(0))
            .unwrap();
        let root = s
            .anchored_overlay(anchor, 160., 190., 0., Visual::Empty, false, false)
            .unwrap();
        let host = s
            .append(root, at(0., 0., 160., 190.), panel(0xffffff))
            .unwrap();
        s.set_compositor_opacity(host, true).unwrap();
        s.set_box_shadows(
            host,
            &[Shadow {
                blur: 8.,
                color: Ink::Rgb(0),
                ..Default::default()
            }],
        )
        .unwrap();
        let mut labels = vec![];
        for (i, y) in [5., 37., 69., 120., 152.].into_iter().enumerate() {
            let (parent, top) = if !multiple && i == 2 {
                let wrapper = s.append(host, at(5., y, 150., 32.), Visual::Empty).unwrap();
                s.set_positioned_paint(wrapper, positioned).unwrap();
                s.set_overflow_visible(wrapper, true, true).unwrap();
                (wrapper, 0.)
            } else {
                (host, y)
            };
            let row = s
                .append(
                    parent,
                    at(if parent == host { 5. } else { 0. }, top, 150., 32.),
                    Visual::Panel(Ink::Rgb(0xffffff), 4.),
                )
                .unwrap();
            s.set_positioned_paint(row, true).unwrap();
            if multiple && i == 3 {
                s.append(row, at(2., 8., 16., 16.), Visual::Picture(image.clone()))
                    .unwrap();
            }
            let label = s
                .append(
                    row,
                    at(if multiple { 24. } else { 8. }, 6., 96., 20.),
                    Visual::Text("Sample".into(), 14., 400, Ink::Rgb(0)),
                )
                .unwrap();
            s.set_text_style(label, lcd_style()).unwrap();
            labels.push(label);
            if (multiple && i < 3) || (!multiple && i == 2) {
                s.append(row, at(126., 8., 16., 16.), Visual::Picture(image.clone()))
                    .unwrap();
            }
        }
        let offset = |v| V::Position([MotionLength::default(), MotionLength::px(v)]);
        let linear = |property, a, b| MotionTrack {
            property,
            frames: vec![
                MotionKey {
                    offset: 0.,
                    value: a,
                    easing: Easing::Linear,
                },
                MotionKey {
                    offset: 1.,
                    value: b,
                    easing: Easing::Linear,
                },
            ],
        };
        s.play_motion(
            host,
            &[
                linear(P::Translate, offset(-9.), offset(0.)),
                linear(P::Opacity, V::Scalar(0.), V::Scalar(1.)),
            ],
            MotionTiming {
                duration: Duration::from_millis(200),
                fill: MotionFill::Forwards,
                ..Default::default()
            },
        )
        .unwrap();
        for ms in [100, 150, 200] {
            s.tick(start + Duration::from_millis(ms));
            s.render().unwrap();
            let colors = labels
                .iter()
                .map(|&h| {
                    let [x, y, r, b] = s.bounds(h).unwrap().unwrap().edges().map(|x| x as usize);
                    s.pixels()
                        .chunks_exact(240 * z as usize)
                        .skip(y)
                        .take(b - y)
                        .flat_map(|row| &row[x..r])
                        .any(|&v| v & 255 != (v >> 16) & 255)
                })
                .collect::<Vec<_>>();
            if multiple {
                if ms == 200 {
                    // Chrome on Windows: trailing SVGs end backed runs. A leading
                    // SVG separates the following glyphs from their own fill.
                    assert_eq!(colors, [z == 1, z == 1, z == 1, false, z == 1]);
                }
                continue;
            }
            assert_eq!(
                colors,
                [false, false, positioned && z == 1, z == 1, z == 1],
                "{z}x {ms}ms positioned {positioned}"
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn animated_group_alpha_preserves_proven_text_before_composition() {
    check_animated_backing(None, false);
}

#[cfg(windows)]
#[test]
fn positioned_slide_preserves_proven_text_without_a_compositing_hint() {
    for placement in [
        MotionTransform::Translate([MotionLength::default(); 2]),
        MotionTransform::Translate3d([MotionLength::default(); 2]),
    ] {
        check_animated_backing(Some(placement), false);
    }
}

#[cfg(windows)]
#[test]
fn positioned_slide_rasterizes_unproven_text_once() {
    for placement in [
        MotionTransform::Translate([MotionLength::default(); 2]),
        MotionTransform::Translate3d([MotionLength::default(); 2]),
    ] {
        check_animated_backing(Some(placement), true);
    }
}

#[cfg(windows)]
#[test]
fn positioned_slide_keeps_the_inline_device_phase() {
    use MotionProperty as P;
    use MotionValue as V;
    for scale in [1., 2.] {
        for phase in [-0.5, -0.25, 0.25, 0.5] {
            let dx = phase / scale;
            let mut s = Scene::new(480, 360, scale).unwrap();
            let start = Instant::now();
            s.set_clock_time(Some(start));
            s.render().unwrap();
            let background = s.pixels().to_vec();
            let owner = s.append(s.root(), at(8., 4., 24., 20.), panel(0)).unwrap();
            let root = s
                .anchored_overlay(owner, 192., 128., 0., Visual::Empty, false, false)
                .unwrap();
            let white = Visual::Panel(Ink::Rgb(0xffffff), 4.);
            let host = s
                .append(root, at(0., 0., 192., 128.), white.clone())
                .unwrap();
            s.set_box_shadows(
                host,
                &[Shadow {
                    blur: 8.,
                    color: Ink::Rgb(0),
                    ..Default::default()
                }],
            )
            .unwrap();
            s.set_compositor_opacity(host, true).unwrap();
            let mut labels = Vec::new();
            for (y, height) in [(4., 32.), (36., 64.)] {
                let row = s
                    .append(host, at(4., y, 184., height), white.clone())
                    .unwrap();
                s.set_positioned_paint(row, true).unwrap();
                let label = s
                    .append(
                        row,
                        at(8. + dx, 6., 96., 20.),
                        Visual::Text("Text".into(), 14., 400, Ink::Rgb(0)),
                    )
                    .unwrap();
                s.set_text_style(label, lcd_style()).unwrap();
                labels.push(label);
            }
            // Compare the same physical glyph positions reached by layout
            // and by translation, excluding the moving panel's perimeter.
            s.render().unwrap();
            let reference = s.pixels().to_vec();
            for &label in &labels {
                s.apply(vec![Change::Layout(label, Box::new(at(8., 6., 96., 20.)))])
                    .unwrap();
            }
            let linear = |property, from, to| MotionTrack {
                property,
                frames: vec![
                    MotionKey {
                        offset: 0.,
                        value: from,
                        easing: Easing::Linear,
                    },
                    MotionKey {
                        offset: 1.,
                        value: to,
                        easing: Easing::Linear,
                    },
                ],
            };
            let x = |v| V::Position([MotionLength::px(v), MotionLength::default()]);
            s.set_motion_base(
                host,
                P::Transform,
                V::Transform(vec![MotionTransform::Translate(
                    [MotionLength::default(); 2],
                )]),
            )
            .unwrap();
            s.play_motion(
                host,
                &[
                    linear(P::Opacity, V::Scalar(0.), V::Scalar(1.)),
                    linear(P::Translate, x(2. * dx), x(0.)),
                ],
                MotionTiming {
                    duration: Duration::from_millis(200),
                    ..Default::default()
                },
            )
            .unwrap();
            s.tick(start + Duration::from_millis(100));
            s.render().unwrap();
            for label in labels {
                let [x, y, w, h] = s
                    .layout_bounds(label)
                    .unwrap()
                    .unwrap()
                    .map(|v| (v * scale) as usize);
                for j in y..y + h {
                    for i in x..x + w {
                        let at = j * 480 + i;
                        for bit in [0, 8, 16] {
                            let ch = |p: u32| (p >> bit) & 255;
                            let expected = (ch(reference[at]) * 127 + 127) / 255
                                + (ch(background[at]) * 128 + 127) / 255;
                            assert_eq!(
                                expected,
                                ch(s.pixels()[at]),
                                "scale {scale}, phase {phase} at {i},{j}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
fn check_animated_backing(placement: Option<MotionTransform>, equal_rows: bool) {
    use MotionProperty as P;
    use MotionValue as V;
    for (z, second, clip) in [
        (1, 40., false),
        (2, 40., false),
        (1, 36., false),
        (2, 36., false),
        (1, 36., true),
        (2, 36., true),
    ] {
        let mut s = Scene::new(240 * z, 180 * z, z as f32).unwrap();
        let start = Instant::now();
        s.set_clock_time(Some(start));
        let owner = s.append(s.root(), at(8., 4., 24., 20.), panel(0)).unwrap();
        s.render().unwrap();
        let background = s.pixels().to_vec();
        let root = s
            .anchored_overlay(owner, 192., 128., 0., Visual::Empty, false, false)
            .unwrap();
        if clip {
            s.set_overlay_point(root, Some([8., 127.])).unwrap();
            s.set_overlay_candidates(
                root,
                &[OverlayCandidate {
                    side: OverlaySide::Top,
                    align: OverlayAlign::Min,
                }],
                OverlayShift::CrossAxis,
            )
            .unwrap();
        }
        let white = Visual::Panel(Ink::Rgb(0xffffff), 4.);
        let host = s
            .append(root, at(0., 0., 192., 128.), white.clone())
            .unwrap();
        s.set_compositing_hint(host, placement.is_none()).unwrap();
        s.set_compositor_opacity(host, true).unwrap();
        s.set_box_shadows(
            host,
            &[Shadow {
                blur: 8.,
                color: Ink::Rgb(0),
                ..Default::default()
            }],
        )
        .unwrap();
        let mut rows = Vec::new();
        let mut labels = Vec::new();
        let second_height = if equal_rows { 32. } else { 64. };
        for (y, h) in [(4., 32.), (second, second_height)] {
            let row = s.append(host, at(4., y, 184., h), white.clone()).unwrap();
            s.set_positioned_paint(row, true).unwrap();
            rows.push(row);
            let label = s
                .append(
                    row,
                    at(8., 6., 96., 20.),
                    Visual::Text("Sample".into(), 14., 400, Ink::Rgb(0)),
                )
                .unwrap();
            s.set_text_style(label, lcd_style()).unwrap();
            labels.push(label);
        }
        // Within the second row, two labels touch vertically and a
        // third shares their backing without overlapping either.
        let last_x = if placement.is_some() { 112.75 } else { 112. };
        let extra = if equal_rows {
            &[(last_x, 6., 48.)][..]
        } else {
            &[(8., 26., 96.), (last_x, 16., 48.)][..]
        };
        for &(x, y, w) in extra {
            let h = s
                .append(
                    rows[1],
                    at(x, y, w, 20.),
                    Visual::Text("Text".into(), 12., 400, Ink::Rgb(0)),
                )
                .unwrap();
            s.set_text_style(h, lcd_style()).unwrap();
            labels.push(h);
        }
        if equal_rows {
            // Equal opaque runs under a shadow give a stationary grayscale
            // reference. The measured slide has no compositing hint.
            s.set_compositing_hint(host, true).unwrap();
        }
        s.render().unwrap();
        let final_pixels = s.pixels().to_vec();
        if equal_rows {
            s.set_compositing_hint(host, false).unwrap();
        }
        let stride = 240 * z as usize;
        let boxes = labels
            .iter()
            .map(|&h| {
                s.layout_bounds(h)
                    .unwrap()
                    .unwrap()
                    .map(|v| (v * z as f32) as usize)
            })
            .collect::<Vec<_>>();
        let track = |property, a, b| MotionTrack {
            property,
            frames: vec![
                MotionKey {
                    offset: 0.,
                    value: a,
                    easing: Easing::CubicBezier(0., 0., 0., 1.),
                },
                MotionKey {
                    offset: 1.,
                    value: b,
                    easing: Easing::Linear,
                },
            ],
        };
        let offset = |y| [MotionLength::default(), MotionLength::px(y)];
        let slide = if let Some(ref op) = placement {
            s.set_motion_base(host, P::Transform, V::Transform(vec![op.clone()]))
                .unwrap();
            track(
                P::Translate,
                V::Position(offset(10.)),
                V::Position(offset(0.)),
            )
        } else {
            let shift = |y| V::Transform(vec![MotionTransform::Translate(offset(y))]);
            track(P::Transform, shift(10.), shift(0.))
        };
        s.play_motion(
            host,
            &[track(P::Opacity, V::Scalar(0.), V::Scalar(1.)), slide],
            MotionTiming {
                duration: Duration::from_millis(400),
                fill: if placement.is_some() && !equal_rows {
                    MotionFill::None
                } else {
                    MotionFill::Forwards
                },
                ..Default::default()
            },
        )
        .unwrap();
        for (ms, opacity) in [
            (0, 0_f32),
            (50, 0.5),
            (100, 0.690551),
            (200, 0.889882),
            (300, 0.976445),
            (400, 1.),
        ] {
            s.tick(start + Duration::from_millis(ms));
            s.render().unwrap();
            let alpha = (opacity * 255.).floor() as u32;
            let dy = ((1. - opacity) * 10. * z as f32).round() as usize;
            for &[x, y, w, h] in &boxes {
                let mut lcd = false;
                for j in y..y + h {
                    for i in x..x + w {
                        let index = j * stride + i;
                        let dest = index + dy * stride;
                        let fg = final_pixels[index];
                        let bg = background[dest];
                        lcd |= fg & 255 != (fg >> 16) & 255;
                        for bit in [0, 8, 16] {
                            let channel = |p: u32| (p >> bit) & 255;
                            let expected = (channel(fg) * alpha + 127) / 255
                                + (channel(bg) * (255 - alpha) + 127) / 255;
                            assert_eq!(
                                channel(s.pixels()[dest]),
                                expected,
                                "scale {z} second {second} clip {clip} time {ms} at {i} {j}"
                            );
                        }
                    }
                }
                assert_eq!(lcd, !equal_rows);
            }
            if ms == 200 && !equal_rows {
                let check_gray = |s: &mut Scene| {
                    s.render().unwrap();
                    // The equal-height counterexample clips the detail labels.
                    for &[x, y, w, h] in &boxes[..2] {
                        let mut ink = false;
                        for j in y + dy..y + dy + h {
                            for &v in &s.pixels()[j * stride + x..j * stride + x + w] {
                                ink |= v & 255 < 180;
                                assert_eq!(v & 255, (v >> 16) & 255);
                            }
                        }
                        assert!(ink);
                    }
                };
                s.apply(vec![Change::Layout(
                    labels[2],
                    Box::new(at(8., 25., 96., 20.)),
                )])
                .unwrap();
                check_gray(&mut s);
                s.apply(vec![Change::Layout(
                    labels[2],
                    Box::new(at(8., 26., 96., 20.)),
                )])
                .unwrap();
                // A real overlap, including one introduced by a local
                // transform, still disqualifies the shared text backing.
                s.apply(vec![Change::Layout(
                    rows[1],
                    Box::new(at(4., 35., 184., 64.)),
                )])
                .unwrap();
                check_gray(&mut s);
                s.apply(vec![Change::Layout(
                    rows[1],
                    Box::new(at(4., second, 184., 64.)),
                )])
                .unwrap();
                s.set_transform(
                    rows[1],
                    Affine {
                        translate: [0., 35. - second],
                        ..Default::default()
                    },
                )
                .unwrap();
                check_gray(&mut s);
                s.set_transform(rows[1], Affine::default()).unwrap();
                s.set_opacity(rows[1], 0.75).unwrap();
                check_gray(&mut s);
                s.set_opacity(rows[1], 1.).unwrap();
                s.set_z_index(rows[0], 1).unwrap();
                check_gray(&mut s);
                s.set_z_index(rows[0], 0).unwrap();
                s.set_radial_mask(
                    host,
                    Some(RadialMask {
                        center: [1., 1.],
                        offset: [0.; 2],
                        radii: [2., 4.],
                        alpha: [0., 1.],
                    }),
                )
                .unwrap();
                check_gray(&mut s);
                s.set_radial_mask(host, None).unwrap();
                s.apply(vec![Change::Layout(
                    rows[1],
                    Box::new(at(4., second, 184., 32.)),
                )])
                .unwrap();
                check_gray(&mut s);
                s.apply(vec![Change::Layout(
                    rows[1],
                    Box::new(at(4., second, 184., 64.)),
                )])
                .unwrap();
                s.set_layer_style(
                    host,
                    Some(LayerStyle {
                        filters: vec![Effect::GaussianBlur(0.)],
                        ..Default::default()
                    }),
                )
                .unwrap();
                check_gray(&mut s);
                s.set_layer_style(host, None).unwrap();
                s.set_transform(
                    root,
                    Affine {
                        degrees: 2.,
                        ..Default::default()
                    },
                )
                .unwrap();
                check_gray(&mut s);
                s.set_transform(root, Affine::default()).unwrap();
                s.render().unwrap();
            }
        }
    }
}

#[cfg(windows)]
#[test]
fn text_only_overlay_requires_growing_opaque_backings_in_paint_order() {
    for z in [1, 2] {
        let mut s = Scene::new(320 * z, 200 * z, z as f32).unwrap();
        let anchor = s.append(s.root(), at(8., 4., 24., 20.), panel(0)).unwrap();
        let base = s
            .anchored_overlay(anchor, 60., 80., 0., panel(0xffffff), false, false)
            .unwrap();
        let root = s
            .anchored_overlay(base, 192., 136., 0., Visual::Empty, false, true)
            .unwrap();
        let white = Visual::Panel(Ink::Rgb(0xffffff), 4.);
        let host = s
            .append(root, at(0., 0., 192., 136.), white.clone())
            .unwrap();
        s.set_compositing_hint(host, true).unwrap();
        s.set_box_shadows(
            host,
            &[Shadow {
                blur: 8.,
                color: Ink::Rgb(0),
                ..Default::default()
            }],
        )
        .unwrap();
        let list = s
            .append(host, at(4., 4., 184., 128.), Visual::Empty)
            .unwrap();
        let mut rows = Vec::new();
        let mut labels = Vec::new();
        for y in [0., 36.] {
            let row = s.append(list, at(0., y, 184., 32.), white.clone()).unwrap();
            rows.push(row);
            s.set_positioned_paint(row, true).unwrap();
            let h = s
                .append(
                    row,
                    at(8., 6., 94., 20.),
                    Visual::Text("Example".into(), 14., 400, Ink::Rgb(0)),
                )
                .unwrap();
            s.set_text_style(h, lcd_style()).unwrap();
            labels.push(h);
        }
        let last = rows[1];
        let detail = s
            .append(
                last,
                at(106., 6., 32., 20.),
                Visual::Text("Alt".into(), 12., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.set_text_style(detail, lcd_style()).unwrap();
        labels.push(detail);
        let check = |s: &mut Scene, expected: bool| {
            s.render().unwrap();
            for &label in &labels {
                let [x, y, w, h] = s
                    .layout_bounds(label)
                    .unwrap()
                    .unwrap()
                    .map(|v| (v * z as f32) as usize);
                let mut ink = false;
                let mut lcd = false;
                for pixel in s
                    .pixels()
                    .chunks_exact(320 * z as usize)
                    .skip(y)
                    .take(h)
                    .flat_map(|line| &line[x..x + w])
                {
                    ink |= *pixel != 0xffffff;
                    lcd |= pixel & 255 != (pixel >> 16) & 255;
                }
                assert!(ink);
                assert_eq!(lcd, expected, "z={z} label={label:?}");
            }
        };
        let resize = |s: &mut Scene, y, h| {
            s.apply(vec![Change::Layout(last, Box::new(at(0., y, 184., h)))])
                .unwrap()
        };
        check(&mut s, false);
        resize(&mut s, 36., 33.);
        check(&mut s, true);
        resize(&mut s, 36., 64.);
        check(&mut s, true);
        s.set_z_index(rows[0], 1).unwrap();
        check(&mut s, false);
        s.set_z_index(rows[0], 0).unwrap();
        check(&mut s, true);
        // A separate positive border must not raise its opaque ancestor.
        s.set_overflow_visible(rows[0], true, true).unwrap();
        s.set_positioned_z_index(rows[0], None).unwrap();
        let border = s
            .append(
                rows[0],
                Style {
                    border: Rect::length(2.),
                    ..at(-2., -2., 188., 36.)
                },
                Visual::Text(String::new(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.set_decoration(
            border,
            Decoration {
                border: Some(Ink::Rgb(0)),
                radii: [4.; 4],
                ..Default::default()
            },
        )
        .unwrap();
        s.set_positioned_paint(border, true).unwrap();
        s.set_pointer_events(border, false).unwrap();
        s.set_positioned_z_index(border, Some(1)).unwrap();
        check(&mut s, true);
        s.set_positioned_z_index(rows[0], Some(1)).unwrap();
        check(&mut s, false);
        s.set_positioned_z_index(rows[0], None).unwrap();
        check(&mut s, true);
        s.remove(border).unwrap();
        resize(&mut s, 30., 64.);
        check(&mut s, false);
        resize(&mut s, 36., 64.);
        s.set_opacity(last, 0.75).unwrap();
        check(&mut s, false);
        s.set_opacity(last, 1.).unwrap();
        check(&mut s, true);
        s.apply(vec![Change::Visual(last, Visual::Empty)]).unwrap();
        check(&mut s, false);
        s.apply(vec![Change::Visual(last, white)]).unwrap();
        let ring = s
            .append(
                last,
                at(-2., -2., 188., 68.),
                Visual::Text(String::new(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.set_positioned_paint(ring, true).unwrap();
        check(&mut s, true);
        s.remove(ring).unwrap();
        // With a four-unit radius the inscribed rectangles are inset by two.
        // 180 * 28 and 140 * 36 tie, even though the outer areas differ.
        for (width, expected) in [(144., false), (145., true)] {
            s.apply(vec![Change::Layout(
                last,
                Box::new(at(0., 36., width, 40.)),
            )])
            .unwrap();
            check(&mut s, expected);
        }
        resize(&mut s, 36., 32.);
        check(&mut s, false);
    }
}

#[cfg(all(windows, feature = "svg"))]
#[test]
fn translated_surface_requires_opaque_coverage_across_all_text_chunks() {
    let image=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><rect width="20" height="20"/></svg>"#).unwrap();
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Wrapping {
        Direct,
        Plain,
        Positioned,
        EveryRow,
    }
    use Wrapping::*;
    for z in [1, 2] {
        for (count, vector, opaque, wrapping, expected) in [
            (3, 0, true, Direct, true),
            (3, 0, true, Positioned, true),
            (3, 0, true, EveryRow, false),
            (3, 1, true, Direct, false),
            (3, 1, true, Plain, false),
            (3, 1, true, Positioned, true),
            (5, 0, true, Direct, false),
            (3, 0, false, Direct, false),
        ] {
            let mut s = Scene::new(240 * z, 240 * z, z as f32).unwrap();
            let anchor = s
                .append(s.root(), at(20., 10., 20., 20.), panel(0))
                .unwrap();
            let root = s
                .anchored_overlay(anchor, 180., 190., 0., Visual::Empty, false, false)
                .unwrap();
            let host = s
                .append(
                    root,
                    at(0., 0., 180., 190.),
                    Visual::Panel(Ink::Rgb(0xffffff), 4.),
                )
                .unwrap();
            s.set_compositing_hint(host, true).unwrap();
            s.set_box_shadows(
                host,
                &[Shadow {
                    blur: 8.,
                    color: Ink::Rgb(0),
                    ..Default::default()
                }],
            )
            .unwrap();
            let mut labels = Vec::new();
            let mut wrapper = None;
            for i in 0..count {
                let ink = if i == 1 && !opaque {
                    Ink::Rgba(0)
                } else {
                    Ink::Rgb(0xffffff)
                };
                let pos = at(4., 4. + i as f32 * 36., 172., 32.);
                let (parent, pos) = if wrapping == EveryRow || (wrapping != Direct && i == vector) {
                    let frame = s.append(host, pos, Visual::Empty).unwrap();
                    s.set_positioned_paint(frame, wrapping != Plain).unwrap();
                    s.set_overflow_visible(frame, true, true).unwrap();
                    let mut hidden = at(0., 0., 1., 1.);
                    hidden.display = Display::None;
                    let other = s.append(frame, hidden, panel(0)).unwrap();
                    wrapper = Some((frame, other));
                    (frame, at(0., 0., 172., 32.))
                } else {
                    (host, pos)
                };
                let row = s.append(parent, pos, Visual::Panel(ink, 4.)).unwrap();
                s.set_positioned_paint(row, true).unwrap();
                for (x, w, txt) in [(8., 86., "Sample"), (104., 32., "Alt")] {
                    if x > 8. && i != 1 {
                        continue;
                    }
                    let label = s
                        .append(
                            row,
                            at(x, 6., w, 20.),
                            Visual::Text(txt.into(), 14., 400, Ink::Rgb(0)),
                        )
                        .unwrap();
                    s.set_text_style(label, lcd_style()).unwrap();
                    labels.push(label);
                }
                if vector == i {
                    s.append(row, at(146., 6., 20., 20.), Visual::Picture(image.clone()))
                        .unwrap();
                }
            }
            let check = |s: &mut Scene, expected: bool| {
                s.render().unwrap();
                for &h in &labels {
                    let [x, y, w, height] = s
                        .layout_bounds(h)
                        .unwrap()
                        .unwrap()
                        .map(|p| p as usize * z as usize);
                    let color = s
                        .pixels()
                        .chunks_exact(240 * z as usize)
                        .skip(y)
                        .take(height)
                        .flat_map(|row| &row[x..x + w])
                        .any(|&v| v & 255 != (v >> 16) & 255);
                    // At low density other chunks can still qualify independently.
                    if z == 2 || expected {
                        assert_eq!(
                            color, expected,
                            "{count} {vector} {opaque} {wrapping:?} {z} {x} {y}"
                        );
                    }
                }
            };
            check(&mut s, expected);
            if let Some((frame, other)) = wrapper
                && expected
                && z == 2
            {
                s.set_overflow_visible(frame, false, false).unwrap();
                check(&mut s, false);
                s.set_overflow_visible(frame, true, true).unwrap();
                check(&mut s, true);
                s.set_z_index(frame, 1).unwrap();
                check(&mut s, false);
                s.set_z_index(frame, 0).unwrap();
                check(&mut s, true);
                s.apply(vec![Change::Layout(other, Box::new(at(0., 0., 1., 1.)))])
                    .unwrap();
                check(&mut s, false);
            }
        }
    }
}

#[cfg(all(windows, feature = "svg"))]
#[test]
fn positioned_subsequences_distinguish_hidden_viewports_from_absent_boxes() {
    let mut s = Scene::new(180, 160, 1.).unwrap();
    let host = s
        .append(s.root(), at(0., 0., 180., 160.), panel(0xffffff))
        .unwrap();
    s.set_compositing_hint(host, true).unwrap();
    s.set_box_shadows(
        host,
        &[Shadow {
            blur: 8.,
            color: Ink::Rgb(0),
            ..Default::default()
        }],
    )
    .unwrap();
    let image = Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><rect width="12" height="12"/></svg>"#).unwrap();
    let mut rows = Vec::new();
    for y in [120., 80., 40., 0.] {
        let row = s
            .append(host, at(0., y, 180., 36.), panel(0xffffff))
            .unwrap();
        s.set_positioned_paint(row, true).unwrap();
        rows.push(row);
    }
    let empty = || Visual::Text(String::new(), 16., 400, Ink::Rgb(0));
    s.append(rows[0], at(0., 0., 16., 16.), empty()).unwrap();
    s.append(rows[2], at(0., 0., 16., 16.), empty()).unwrap();
    let icon_style = at(2., 4., 12., 12.);
    let before = s
        .append(rows[0], icon_style.clone(), Visual::Picture(image.clone()))
        .unwrap();
    s.set_visibility(before, Some(false)).unwrap();
    for &row in &rows {
        lcd_label(
            &mut s,
            row,
            at(20., 2., 120., 32.),
            Visual::Text("Sample".into(), 16., 400, Ink::Rgb(0)),
        );
    }
    s.append(rows[1], at(150., 4., 12., 12.), Visual::Picture(image))
        .unwrap();
    let marker = s
        .append(rows[0], at(0., 0., 0., 0.), Visual::Empty)
        .unwrap();
    let check = |s: &mut Scene, expected: [bool; 4]| {
        s.render().unwrap();
        let actual = [120, 80, 40, 0].map(|y| {
            s.pixels()
                .chunks_exact(180)
                .skip(y)
                .take(36)
                .flat_map(|line| &line[20..140])
                .any(|&px| px & 255 != (px >> 16) & 255)
        });
        assert_eq!(actual, expected);
    };
    // Source paint order runs bottom to top. The trailing viewport isolates
    // the following row even though its own backing has no child layers.
    check(&mut s, [false, false, true, true]);
    s.set_positioned_paint(marker, true).unwrap();
    check(&mut s, [true; 4]);
    s.apply(vec![
        Change::Layout(marker, Box::new(at(-2., -2., 184., 40.))),
        Change::Visual(marker, empty()),
    ])
    .unwrap();
    check(&mut s, [true; 4]);
    s.set_visibility(before, Some(true)).unwrap();
    check(&mut s, [false, true, true, true]);
    s.set_visibility(before, Some(false)).unwrap();
    check(&mut s, [true; 4]);
    let mut hidden = icon_style.clone();
    hidden.display = Display::None;
    s.apply(vec![Change::Layout(before, Box::new(hidden))])
        .unwrap();
    check(&mut s, [false, false, true, true]);
    s.apply(vec![Change::Layout(before, Box::new(icon_style))])
        .unwrap();
    check(&mut s, [true; 4]);
    s.remove(marker).unwrap();
    check(&mut s, [false, false, true, true]);
}
#[cfg(windows)]
#[test]
fn caret_editor_coverage_density_matrix() {
    for z in [1, 2] {
        let all = [true; 3];
        let split = [true, z == 1, false];
        let equal = [250, 250, 250];
        for (tag, focus, widths, expected) in [
            ("base", None, equal, all),
            ("first", Some(0), equal, split),
            ("second", Some(1), equal, all),
            ("last", Some(2), equal, all),
            ("one", Some(0), [250, 250, 0], all),
            ("narrow", Some(0), [250, 180, 0], all),
            ("wide", Some(0), [180, 320, 0], all),
            ("grow", Some(0), [200, 180, 300], all),
            ("shrink", Some(0), [200, 300, 180], split),
            ("equal", Some(0), [200, 200, 200], split),
            ("transparent", Some(1), equal, [true, true, false]),
            ("outlineOff", Some(0), equal, all),
            // Separately promoted siblings retain the previous conservative
            // fallback. Their independent foreground needs separate accounting.
            ("separate", Some(0), equal, split),
            ("secondAgain", Some(1), equal, all),
        ] {
            let mut s = Scene::new(848 * z, 72 * z, z as f32).unwrap();
            let root = s
                .append(s.root(), at(0., 0., 848., 72.), panel(0xffffff))
                .unwrap();
            let mut x = 24;
            let mut origins = Vec::new();
            for (i, width) in widths.into_iter().enumerate() {
                if width == 0 {
                    continue;
                }
                let visual = if tag == "transparent" && i == 2 {
                    Visual::Empty
                } else {
                    panel(0xffffff)
                };
                let parent = s
                    .append(root, at(x as f32, 24., width as f32, 32.), visual)
                    .unwrap();
                let field = s
                    .append(
                        parent,
                        at(1., 1., (width - 36) as f32, 30.),
                        Visual::Panel(Ink::Rgba(0), 0.),
                    )
                    .unwrap();
                s.text_field(field, "Field", "").unwrap();
                s.set_text_style(field, lcd_style()).unwrap();
                s.set_editor_placeholder(field, Some("Colors".into()), Ink::Rgb(0x616161))
                    .unwrap();
                s.set_editor_layout_padding(field, true).unwrap();
                s.set_editor_subpixel(field, true).unwrap();
                s.set_focus_ring(field, false).unwrap();
                if tag == "separate" && i == 2 {
                    s.set_compositing_hint(parent, true).unwrap();
                }
                origins.push((x, parent, field));
                x += width + 24;
            }
            s.render().unwrap();
            if let Some(i) = focus {
                let (_, parent, field) = origins[i];
                s.focus_preserving_modality(field).unwrap();
                if tag != "outlineOff" {
                    s.set_outer_outline(parent, Some((2., Ink::Rgba(0))))
                        .unwrap();
                }
                s.render().unwrap();
            }
            let scale = z as usize;
            for ((x, _, _), lcd) in origins.into_iter().zip(expected) {
                let pixels = s
                    .pixels()
                    .chunks_exact(848 * scale)
                    .flat_map(|row| &row[x * scale..(x + 100) * scale]);
                assert!(pixels.clone().any(|p| p & 255 < 180));
                let actual = pixels.into_iter().any(|p| p & 255 != (p >> 8) & 255);
                assert_eq!(actual, lcd, "{tag} x={x} scale={scale}");
            }
        }
    }
}

#[cfg(all(windows, feature = "text-input", feature = "svg"))]
#[test]
fn promoted_leading_opaque_row_precedes_transparent_foreground() {
    for (d, popup) in [(1, false), (2, false), (1, true), (2, true)] {
        let mut s = Scene::new(300 * d, 200 * d, d as f32).unwrap();
        let field = s
            .append(
                s.root(),
                at(0., 0., 280., if popup { 36. } else { 150. }),
                panel(0xffffff),
            )
            .unwrap();
        s.set_outer_outline(field, Some((2., Ink::Rgba(0))))
            .unwrap();
        let editor = s
            .append(field, at(152., 0., 100., 32.), Visual::Empty)
            .unwrap();
        s.text_field(editor, "Input", "abc").unwrap();
        s.focus_preserving_modality(editor).unwrap();
        s.set_editor_selection(editor, 3, 3).unwrap();
        s.render().unwrap();
        let host = if popup {
            let h = s
                .anchored_overlay_with(
                    editor,
                    panel(0xffffff),
                    OverlayOptions {
                        width: Some(140.),
                        height: Some(120.),
                        gap: 4.,
                        modal: false,
                        ..Default::default()
                    },
                )
                .unwrap();
            s.set_overlay_manual(h, true).unwrap();
            s.set_box_shadows(
                h,
                &[Shadow {
                    blur: 16.,
                    color: Ink::Rgba(0x00000040),
                    ..Default::default()
                }],
            )
            .unwrap();
            h
        } else {
            s.append(field, at(0., 0., 140., 120.), panel(0xffffff))
                .unwrap()
        };
        s.set_positioned_paint(host, true).unwrap();
        let mut rows = vec![];
        for y in [42., 2., 82.] {
            let row = s.append(host, at(0., y, 140., 36.), Visual::Empty).unwrap();
            s.set_positioned_paint(row, true).unwrap();
            rows.push(row);
        }
        let image = Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12"><rect width="12" height="12"/></svg>"#).unwrap();
        let icon = s
            .append(rows[0], at(2., 4., 12., 12.), Visual::Picture(image))
            .unwrap();
        s.set_visibility(icon, Some(false)).unwrap();
        for &row in &rows {
            lcd_label(
                &mut s,
                row,
                at(20., 4., 105., 26.),
                Visual::Text("Sample".into(), 16., 400, Ink::Rgb(0)),
            );
        }
        let check = |s: &mut Scene, expected: bool| {
            s.render().unwrap();
            let k = d as usize;
            let actual = [rows[0], rows[1], rows[2]].map(|row| {
                let [x, y, _, _] = s.bounds(row).unwrap().unwrap().edges();
                let x = x as usize;
                let mut p = s
                    .pixels()
                    .chunks_exact(300 * k)
                    .skip(y as usize)
                    .take(36 * k)
                    .flat_map(|line| &line[x + 20 * k..x + 125 * k]);
                assert!(p.clone().any(|v| v & 255 < 128));
                p.any(|v| v & 255 != (v >> 16) & 255)
            });
            assert_eq!(actual, [expected, false, false], "popup={popup} d={d}");
        };
        check(&mut s, false);
        s.apply(vec![Change::Visual(rows[0], panel(0xf5f5f5))])
            .unwrap();
        check(&mut s, popup && d == 1);
        s.set_visibility(icon, Some(true)).unwrap();
        check(&mut s, false);
        s.set_visibility(icon, Some(false)).unwrap();
        check(&mut s, popup && d == 1);
        s.apply(vec![
            Change::Visual(rows[0], Visual::Empty),
            Change::Visual(rows[1], panel(0xf5f5f5)),
        ])
        .unwrap();
        check(&mut s, false);
    }
}

#[test]
fn relative_radial_clears_damage_after_resize_and_mask_toggle() {
    let mut s = Scene::new(80, 40, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: percent(1.),
                    height: percent(1.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0), 0.),
        )
        .unwrap();
    s.control(h, "Mask", Role::Button).unwrap();
    let mask = RelativeRadialMask {
        center: [[0., 0.5]; 2],
        stops: vec![([0., 0.], [0., 0., 0., 1.]), ([0., 1.], [0., 0., 0., 0.])],
    };
    let mut invalid = mask.clone();
    invalid.center[0][1] = f32::NAN;
    assert!(s.set_relative_mask(h, Some(invalid)).is_err());
    for (w, k) in [(80, 1), (120, 2), (80, 2), (80, 1)] {
        s.resize(w * k, 40 * k, k as f32).unwrap();
        s.render().unwrap();
        let original = s.pixels().to_vec();
        s.set_relative_mask(h, Some(mask.clone())).unwrap();
        s.render().unwrap();
        let shaded = s.pixels().to_vec();
        assert_ne!(original, shaded);
        assert_eq!(s.hit_test(1, 1), Some(h));
        let x = w * k / 2;
        let y = 20 * k;
        let center = (y * w * k + x) as usize;
        assert!((shaded[center] & 255) < 8);
        assert!((shaded[0] & 255) > 240);
        s.set_radial_mask(
            h,
            Some(RadialMask {
                center: [0.5, 0.5],
                offset: [0.; 2],
                radii: [2., 4.],
                alpha: [0., 1.],
            }),
        )
        .unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels()[center] & 255, 255);
        s.set_radial_mask(h, None).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == shaded);
        s.set_relative_mask(h, None).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == original);
    }
    s.remove(h).unwrap();
    assert!(s.set_relative_mask(h, Some(mask)).is_err());
}

#[test]
fn rotated_rounded_fill_preserves_fractional_edges() {
    for k in [1, 2] {
        let mut s = Scene::new(40 * k, 40 * k, k as f32).unwrap();
        let half = 32f32.sqrt();
        let h = s
            .append(
                s.root(),
                at(20. - half, 20. - half, 2. * half, 2. * half),
                Visual::Panel(Ink::Rgb(0), 1.),
            )
            .unwrap();
        s.set_panel_subpixel(h, true).unwrap();
        s.set_transform(
            h,
            Affine {
                degrees: 45.,
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let c = (20 * k) as usize;
        let row = (c + 2 * k as usize) * 2 * c;
        let dx = (6 * k - 1) as usize;
        for x in [c + dx, c - 1 - dx] {
            let v = s.pixels()[row + x] & 255;
            assert!((126..=129).contains(&v), "{k}x {x}: {v}");
        }
    }
}

#[test]
fn rounded_pivot_contract_probe() {
    for scale in [1., 2.] {
        let draw = |edge, translate| {
            let mut s = Scene::new(100, 100, scale).unwrap();
            let p = s
                .append(
                    s.root(),
                    at(16., 16.34375, edge, edge),
                    Visual::Panel(Ink::Rgb(0), 1.),
                )
                .unwrap();
            s.set_transform(
                p,
                Affine {
                    degrees: -45.,
                    translate,
                    ..Default::default()
                },
            )
            .unwrap();
            s.render().unwrap();
            s.pixels().to_vec()
        };
        // Moving the pivot by d on both axes adds (I - R) * [d,d].
        let d = 0.15625;
        let actual = draw(11.3125, [0.; 2]);
        let expected = draw(11., [d * (1. - std::f32::consts::SQRT_2), d]);
        assert!(actual != draw(11., [0.; 2]));
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(a, b)| (a & 255).abs_diff(b & 255) <= 1)
        );
    }
}

#[test]
fn subpixel_panel_tracks_contour_hit_and_damage_across_toggles() {
    for k in [1, 2] {
        let scale = k as f32;
        let mut s = Scene::new(48 * k, 48 * k, scale).unwrap();
        let (x, y, w, h) = (15.25, 17.375, 14.375, 10.75);
        let shape = s
            .append(s.root(), at(x, y, w, h), Visual::Panel(Ink::Rgb(0), 2.))
            .unwrap();
        s.control(shape, "Rotating target", Role::Button).unwrap();
        for degrees in [-32.0f32, 19., 71.] {
            let affine = Affine {
                degrees,
                ..Default::default()
            };
            s.set_transform(shape, affine).unwrap();
            s.render().unwrap();
            let snapped = s.pixels().to_vec();
            s.set_panel_subpixel(shape, true).unwrap();
            s.render().unwrap();
            let exact = s.pixels().to_vec();
            assert_ne!(snapped, exact);
            let (sin, cos) = degrees.to_radians().sin_cos();
            for j in 0..48 * k {
                for i in 0..48 * k {
                    let dx = (i as f32 + 0.5) / scale - x - w / 2.;
                    let dy = (j as f32 + 0.5) / scale - y - h / 2.;
                    let u = (dx * cos + dy * sin).abs() - w / 2. + 2.;
                    let v = (dy * cos - dx * sin).abs() - h / 2. + 2.;
                    let d = (u.max(0.).hypot(v.max(0.)) + u.max(v).min(0.) - 2.) * scale;
                    let red = (exact[(j * 48 * k + i) as usize] & 255) as f32;
                    let expected = (0.5 + d).clamp(0., 1.) * 255.;
                    assert!(
                        (expected - red).abs() <= 1.,
                        "{k}x {degrees} at {i},{j}: {red} vs {expected}"
                    );
                    if d.abs() > 0.001 {
                        assert_eq!(s.hit_test(i as i32, j as i32) == Some(shape), d < 0.);
                    }
                }
            }
            s.set_panel_subpixel(shape, false).unwrap();
            s.render().unwrap();
            assert_eq!(snapped, s.pixels());
        }
    }
}

#[cfg(windows)]
#[test]
fn animated_anisotropic_layers_keep_cross_axis_coverage() {
    for vertical in [false, true] {
        for z in [1, 2] {
            let mut s = Scene::new(320 * z, 320 * z, z as f32).unwrap();
            let start = Instant::now();
            s.set_clock_time(Some(start));
            let (width, height) = if vertical { (2., 320.) } else { (320., 2.) };
            let h = s
                .append(s.root(), at(0., 0., width, height), panel(0))
                .unwrap();
            let value = |n| {
                MotionValue::Transform(vec![MotionTransform::Scale(if vertical {
                    [1., n]
                } else {
                    [n, 1.]
                })])
            };
            s.play_motion(
                h,
                &[MotionTrack {
                    property: MotionProperty::Transform,
                    frames: vec![
                        MotionKey {
                            offset: 0.,
                            value: value(0.),
                            easing: Easing::Linear,
                        },
                        MotionKey {
                            offset: 1.,
                            value: value(1.),
                            easing: Easing::Linear,
                        },
                    ],
                }],
                MotionTiming {
                    duration: Duration::from_secs(1),
                    ..Default::default()
                },
            )
            .unwrap();
            let mut pixels = vec![0; (320 * z * 320 * z) as usize];
            // The first frame uses a full buffer. Later ticks update only
            // damage, including the previous quad's partially covered texel.
            for (time, expected) in [
                (0, 255),
                (136888, if z == 1 { 85 } else { 60 }),
                (197597, if z == 1 { 6 } else { 12 }),
                (250000, 0),
                (500000, 0),
                (1000000, 0),
            ] {
                s.tick(start + Duration::from_micros(time));
                s.render_into_xrgb(&mut pixels, time != 0).unwrap();
                let mut fresh = vec![0; pixels.len()];
                s.render_into_xrgb(&mut fresh, false).unwrap();
                assert!(pixels == fresh, "damage {vertical} {z} {time}");
                let (x, y) = if vertical {
                    (2 * z - 1, 160 * z)
                } else {
                    (160 * z, 2 * z - 1)
                };
                let sample = (pixels[(y * 320 * z + x) as usize] & 255) as u8;
                assert!(
                    sample.abs_diff(expected) <= 1,
                    "{vertical} {z} {time} {sample} vs {expected}"
                );
                if time == 136888 {
                    let end = if vertical { 1 } else { 320 * z };
                    assert_ne!(
                        s.hit_test(
                            (x + u32::from(vertical)) as i32,
                            (y + u32::from(!vertical)) as i32
                        ),
                        Some(h)
                    );
                    let beyond = pixels[(y * 320 * z + x + end) as usize] as u8;
                    assert!(
                        beyond.abs_diff(if z == 1 { 168 } else { 183 }) <= 1,
                        "{vertical} {z} fringe {beyond}"
                    );
                }
            }
        }
    }
}

#[test]
fn animated_scale_cannot_escape_an_inset_or_ancestor() {
    for from_parent in [true, false] {
        let mut s = Scene::new(320, 48, 1.).unwrap();
        let now = Instant::now();
        s.set_clock_time(Some(now));
        let mut row = at(0., 10., 320., 2.);
        row.overflow.y = taffy::Overflow::Hidden;
        let parent = if from_parent {
            s.append(s.root(), row, Visual::Empty).unwrap()
        } else {
            s.root()
        };
        let h = s
            .append(
                parent,
                at(0., if from_parent { 0. } else { 10. }, 320., 4.),
                panel(0),
            )
            .unwrap();
        if !from_parent {
            let mut cut = [MotionLength::px(0.); 4];
            cut[2] = MotionLength::px(2.);
            s.set_clip_inset(h, Some(cut)).unwrap();
        }
        s.play_motion(
            h,
            &[MotionTrack {
                property: MotionProperty::Scale,
                frames: vec![0., 1.]
                    .into_iter()
                    .map(|t| MotionKey {
                        offset: t,
                        value: MotionValue::Pair([t as f32, 1.]),
                        easing: Easing::Linear,
                    })
                    .collect(),
            }],
            MotionTiming {
                duration: Duration::from_secs(1),
                ..Default::default()
            },
        )
        .unwrap();
        s.tick(now + Duration::from_micros(136888));
        s.render().unwrap();
        assert!(s.pixels()[10 * 320 + 160] & 255 < 8);
        assert!(s.pixels()[12 * 320..].iter().all(|c| c & 255 == 255));
    }
}

#[test]
fn scaled_strip_uses_its_recorded_extent_without_moving_the_layer_origin() {
    for vertical in [false, true] {
        let clear = Ink::Rgba(0);
        for (thickness, radius, background, expected) in [
            (1., 0., clear, [255, 255, 255, 0]),
            (2., 0., clear, [255, 191, 64, 0]),
            (3., 0., clear, [85, 85, 113, 142]),
            (2., 4., clear, [191; 4]),
            (2., 0., Ink::Rgb(0xffffff), [159; 4]),
            (2., 0., Ink::Rgba(0xffffff22), [159; 4]),
        ] {
            let mut scene = Scene::new(128, 128, 1.).unwrap();
            let start = Instant::now();
            scene.set_clock_time(Some(start));
            let mut style = if vertical {
                at(20., 0., 4., 128.)
            } else {
                at(0., 20., 128., 4.)
            };
            if vertical {
                style.border.right = length(thickness);
            } else {
                style.border.bottom = length(thickness);
            }
            let h = scene
                .append(scene.root(), style, Visual::Panel(background, radius))
                .unwrap();
            scene
                .set_decoration(
                    h,
                    Decoration {
                        border: Some(Ink::Rgb(0)),
                        ..Default::default()
                    },
                )
                .unwrap();
            scene
                .play_motion(
                    h,
                    &[MotionTrack {
                        property: MotionProperty::Scale,
                        frames: [0., 1.]
                            .map(|t| MotionKey {
                                offset: t,
                                value: MotionValue::Pair(if vertical {
                                    [1., t as f32]
                                } else {
                                    [t as f32, 1.]
                                }),
                                easing: Easing::Linear,
                            })
                            .to_vec(),
                    }],
                    MotionTiming {
                        duration: Duration::from_secs(1),
                        ..Default::default()
                    },
                )
                .unwrap();
            let mut pixels = vec![0; 128 * 128];
            for ms in [0, 50, 81, 170, 400] {
                scene.tick(start + Duration::from_millis(ms));
                scene.render_into_xrgb(&mut pixels, ms != 0).unwrap();
                let mut fresh = vec![0; pixels.len()];
                scene.render_into_xrgb(&mut fresh, false).unwrap();
                assert!(pixels == fresh, "damage {vertical} {thickness} {ms}");
                if ms == 50 {
                    // Chrome 159, a four-pixel panel with one solid edge.
                    for (d, channel) in expected.into_iter().enumerate() {
                        let (x, y) = if vertical { (20 + d, 64) } else { (64, 20 + d) };
                        let sample = pixels[y * 128 + x] as u8;
                        assert!(
                            sample.abs_diff(channel) <= 1,
                            "{vertical} {thickness} {radius} {background:?} {d} {sample}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn inset_inside_scaled_border_does_not_clip_its_texels_twice() {
    let mut s = Scene::new(256, 64, 2.).unwrap();
    let now = Instant::now();
    s.set_clock_time(Some(now));
    let mut style = at(0., 20., 128., 4.);
    style.border.bottom = length(2.);
    let h = s
        .append(s.root(), style, Visual::Panel(Ink::Rgba(0), 0.))
        .unwrap();
    s.set_decoration(
        h,
        Decoration {
            border: Some(Ink::Rgb(0)),
            ..Default::default()
        },
    )
    .unwrap();
    let mut inset = [MotionLength::px(0.); 4];
    inset[0] = MotionLength::px(3.);
    s.set_clip_inset(h, Some(inset)).unwrap();
    s.play_motion(
        h,
        &[MotionTrack {
            property: MotionProperty::Scale,
            frames: [0., 1.]
                .map(|t| MotionKey {
                    offset: t,
                    value: MotionValue::Pair([t as f32, 1.]),
                    easing: Easing::Linear,
                })
                .to_vec(),
        }],
        MotionTiming {
            duration: Duration::from_secs(1),
            ..Default::default()
        },
    )
    .unwrap();
    s.tick(now + Duration::from_millis(135));
    s.render().unwrap();
    let channel = |y: usize| s.pixels()[y * 256 + 128] as u8;
    assert_eq!(channel(45), 255);
    assert_eq!(channel(46), 0);
    assert!(channel(47).abs_diff(84) <= 1);
    assert_eq!(channel(48), 255);
}

#[test]
fn scaled_face_ignores_empty_effects_and_unpainted_border_colors() {
    for z in [1, 2] {
        let mut s = Scene::new(128 * z, 48 * z, z as f32).unwrap();
        let now = Instant::now();
        s.set_clock_time(Some(now));
        let mut style = at(0., 12., 128., 4.);
        style.border.bottom = length(2.);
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
        let mut cut = [MotionLength::px(0.); 4];
        cut[0] = MotionLength::px(2.);
        s.set_clip_inset(h, Some(cut)).unwrap();
        s.play_motion(
            h,
            &[MotionTrack {
                property: MotionProperty::Scale,
                frames: [0., 1.]
                    .map(|t| MotionKey {
                        offset: t,
                        value: MotionValue::Pair([t as f32, 1.]),
                        easing: Easing::Linear,
                    })
                    .to_vec(),
            }],
            MotionTiming {
                duration: Duration::from_secs(1),
                ..Default::default()
            },
        )
        .unwrap();
        s.tick(now + Duration::from_micros(197597));
        s.render().unwrap();
        let original = s.pixels().to_vec();
        let y = 16 * z - 1;
        let edge = original[((y * 128 + 64) * z) as usize] as u8;
        assert!(edge.abs_diff(if z == 1 { 12 } else { 23 }) <= 1);
        s.set_border_colors(h, Some([0xff, 0xff00, 0, 0xff0000].map(Ink::Rgb)))
            .unwrap();
        s.render().unwrap();
        assert!(s.pixels() == original);
        s.set_layer_style(h, Some(LayerStyle::default())).unwrap();
        s.render().unwrap();
        assert!(s.pixels() == original);
    }
}

#[test]
fn clipped_depth_layer_uses_visible_text_and_scroll_clip_boundaries() {
    use MotionProperty::Transform;
    for z in [1, 2] {
        let mut s = Scene::new(180 * z, 140 * z, z as f32).unwrap();
        let mut style = at(0., 0., 180., 60.);
        style.overflow.x = taffy::Overflow::Hidden;
        style.overflow.y = taffy::Overflow::Hidden;
        let clip = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
        s.set_overflow_visible(clip, false, false).unwrap();
        let zero = [MotionLength::px(0.); 2];
        let depth = MotionValue::Transform(vec![MotionTransform::Translate3d(zero)]);
        s.set_motion_base(clip, Transform, depth.clone()).unwrap();
        let mut items = vec![];
        for i in 0..3 {
            let row = s
                .append(
                    clip,
                    at(0., i as f32 * 30., 180., 30.),
                    Visual::Panel(Ink::Rgb(0xffffff), 4.),
                )
                .unwrap();
            items.push(row);
            s.set_positioned_paint(row, true).unwrap();
            lcd_label(
                &mut s,
                row,
                at(12., 5., 130., 20.),
                Visual::Text("Plane".into(), 14., 400, Ink::Rgb(0x222222)),
            );
        }
        let read = |s: &mut Scene| {
            s.render().unwrap();
            [0, 1, 2].map(|i| {
                s.pixels()
                    .chunks_exact(180 * z as usize)
                    .skip((i * 30 + 5) * z as usize)
                    .take(20 * z as usize)
                    .flatten()
                    .any(|p| p & 255 != (p >> 16) & 255)
            })
        };
        let both = [true, true, false];
        let joined = [z == 1, false, false];
        let gray = [false; 3];
        s.set_opacity(clip, 0.5).unwrap();
        assert_eq!(read(&mut s), both);
        // CSS emitters can provide uniform radii in both representations.
        for (radii, expected) in [([4.; 4], both), ([4., 4., 0., 0.], gray), ([0.; 4], both)] {
            s.set_decoration(
                items[1],
                Decoration {
                    radii,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(read(&mut s), expected);
        }
        let resize = |s: &mut Scene, h: f32, scrolling: bool| {
            let mut changed = style.clone();
            changed.size.height = length(h);
            if scrolling {
                changed.overflow.y = taffy::Overflow::Scroll;
            }
            s.apply(vec![Change::Layout(clip, Box::new(changed))])
                .unwrap();
            s.set_scroll_axes(clip, false, scrolling, false).unwrap();
        };
        // A declared scroll clip takes effect even before a scroll range
        // is installed. The scrolling API by itself has the same effect.
        let mut css_scroll = style.clone();
        css_scroll.overflow.y = taffy::Overflow::Scroll;
        s.apply(vec![Change::Layout(clip, Box::new(css_scroll))])
            .unwrap();
        assert_eq!(read(&mut s), gray);
        resize(&mut s, 60., false);
        s.set_scroll_axes(clip, false, true, false).unwrap();
        assert_eq!(read(&mut s), gray);
        s.set_scroll_axes(clip, false, false, false).unwrap();
        assert_eq!(read(&mut s), both);
        // A translucent fill cannot prove coverage for the group.
        s.apply(vec![Change::Visual(
            items[1],
            Visual::Panel(Ink::Rgba(0xffffff80), 4.),
        )])
        .unwrap();
        assert_eq!(read(&mut s), gray);
        s.apply(vec![Change::Visual(
            items[1],
            Visual::Panel(Ink::Rgb(0xffffff), 4.),
        )])
        .unwrap();
        assert_eq!(read(&mut s), both);
        // The next text box, not the first glyph pixel, joins the trailing chunk.
        resize(&mut s, 65., false);
        assert_eq!(read(&mut s), both);
        resize(&mut s, 66., false);
        assert_eq!(read(&mut s), joined);
        resize(&mut s, 90., false);
        assert_eq!(read(&mut s), joined);
        s.set_opacity(clip, 1.).unwrap();
        assert_eq!(read(&mut s), joined);
        resize(&mut s, 90., true);
        assert_eq!(read(&mut s), gray);
        assert_eq!(s.scroll_range(clip), Some((0., 0.)));
        resize(&mut s, 90., false);
        assert_eq!(read(&mut s), joined);
        // A larger opaque area in the same chunk can cover the next run.
        s.apply(vec![Change::Layout(
            items[2],
            Box::new(at(0., 60., 180., 36.)),
        )])
        .unwrap();
        resize(&mut s, 96., false);
        assert_eq!(read(&mut s), [true; 3]);
        s.set_opacity(clip, 0.5).unwrap();
        s.set_motion_base(
            clip,
            Transform,
            MotionValue::Transform(vec![MotionTransform::Translate(zero)]),
        )
        .unwrap();
        s.set_motion_base(s.root(), Transform, depth.clone())
            .unwrap();
        assert_eq!(read(&mut s), gray);
        s.set_motion_base(s.root(), Transform, MotionValue::Transform(vec![]))
            .unwrap();
        s.set_motion_base(clip, Transform, depth).unwrap();
        assert_eq!(read(&mut s), [true; 3]);
        s.set_compositing_hint(clip, true).unwrap();
        assert_eq!(read(&mut s), gray);
        s.set_compositing_hint(clip, false).unwrap();
        s.apply(vec![Change::Layout(
            items[2],
            Box::new(at(0., 59., 180., 36.)),
        )])
        .unwrap();
        assert_eq!(read(&mut s), gray);
    }
}

#[cfg(windows)]
#[test]
fn depth_group_clips_follow_backings_and_in_flow_boxes() {
    use MotionProperty::Transform;
    let depth = MotionValue::Transform(vec![MotionTransform::Translate3d(
        [MotionLength::px(0.); 2],
    )]);
    for z in [1, 2] {
        for (ancestor, wrapped) in [(true, false), (false, true)] {
            let mut s = Scene::new(180 * z, 96 * z, z as f32).unwrap();
            let host = s
                .append(s.root(), at(0., 0., 180., 96.), panel(0xffffff))
                .unwrap();
            let mut box_style = at(0., 0., 180., 60.);
            box_style.overflow.x = taffy::Overflow::Hidden;
            box_style.overflow.y = taffy::Overflow::Hidden;
            let clip = s.append(host, box_style.clone(), Visual::Empty).unwrap();
            s.set_overflow_visible(clip, false, false).unwrap();
            s.set_compositor_opacity(clip, true).unwrap();
            s.set_motion_base(if ancestor { host } else { clip }, Transform, depth.clone())
                .unwrap();
            let wrap = |s: &mut Scene, parent, height| {
                if !wrapped {
                    return parent;
                }
                let mut style = at(0., 0., 180., height);
                style.position = Position::Relative;
                style.flex_shrink = 0.;
                style.flex_direction = FlexDirection::Column;
                s.append(parent, style, Visual::Empty).unwrap()
            };
            let group = wrap(&mut s, clip, 90.);
            for i in 0..3 {
                let owner = wrap(&mut s, group, 30.);
                let y = if wrapped { 0. } else { i as f32 * 30. };
                let row = s
                    .append(
                        owner,
                        at(0., y, 180., 30.),
                        Visual::Panel(Ink::Rgb(0xffffff), 4.),
                    )
                    .unwrap();
                s.set_positioned_paint(row, true).unwrap();
                lcd_label(
                    &mut s,
                    row,
                    at(12., 5., 130., 20.),
                    Visual::Text("Edge".into(), 14., 400, Ink::Rgb(0x222222)),
                );
            }
            let read = |s: &mut Scene| {
                s.render().unwrap();
                [0, 1, 2].map(|i| {
                    s.pixels()
                        .chunks_exact(180 * z as usize)
                        .skip((30 * i + 5) * z as usize)
                        .take(20 * z as usize)
                        .flatten()
                        .any(|p| p & 255 != (p >> 16) & 255)
                })
            };
            let mut resize = |s: &mut Scene, height, scroll| {
                box_style.size.height = length(height);
                box_style.overflow.y = if scroll {
                    taffy::Overflow::Scroll
                } else {
                    taffy::Overflow::Hidden
                };
                s.apply(vec![Change::Layout(clip, Box::new(box_style.clone()))])
                    .unwrap();
                s.set_scroll_axes(clip, false, scroll, false).unwrap();
                read(s)
            };
            s.set_opacity(clip, 0.5).unwrap();
            assert_eq!(resize(&mut s, 30., false), [true, false, false]);
            assert_eq!(resize(&mut s, 60., false), [ancestor, ancestor, false]);
            assert_eq!(
                resize(&mut s, 90., false),
                [ancestor && z == 1, false, false]
            );
            assert_eq!(resize(&mut s, 90., true), [false; 3]);
            s.set_opacity(clip, 1.).unwrap();
            assert_eq!(read(&mut s), [ancestor; 3]);
            assert_eq!(s.scroll_range(clip), Some((0., 0.)));
            if ancestor {
                s.set_opacity(clip, 0.5).unwrap();
                s.apply(vec![Change::Visual(host, Visual::Empty)]).unwrap();
                assert_eq!(resize(&mut s, 60., false), [false; 3]);
            }
        }
    }
}

#[test]
fn fractional_affine_damage_matches_fresh_frames() {
    for dpi in [1., 1.25, 1.5, 2.] {
        let build = || {
            let mut s = Scene::new(400, 300, dpi).unwrap();
            // Keep both frames on the compositing path. Switching away
            // from the plain display list intentionally invalidates the viewport.
            let bg = s
                .append(s.root(), at(0., 0., 160., 130.), panel(0xbacabf))
                .unwrap();
            s.set_transform(
                bg,
                Affine {
                    degrees: 1.,
                    ..Default::default()
                },
            )
            .unwrap();
            let h = s
                .append(s.root(), at(35., 30., 42., 23.), panel(0xc92457))
                .unwrap();
            (s, h)
        };
        let (mut local, h) = build();
        local.render().unwrap();
        for transform in [
            Affine {
                scale: [-1.25, 0.75],
                degrees: 32.,
                translate: [3.25, -1.75],
            },
            Affine {
                scale: [0.875, 1.5],
                degrees: -68.,
                translate: [20.5, 18.25],
            },
            Affine::default(),
        ] {
            local.set_transform(h, transform).unwrap();
            let damage = local.render().unwrap().damage.unwrap();
            assert_ne!(damage.edges(), [0, 0, 400, 300]);
            let (mut full, other) = build();
            full.set_transform(other, transform).unwrap();
            full.render().unwrap();
            assert!(local.pixels() == full.pixels(), "{dpi} {transform:?}");
        }
    }
}

#[cfg(windows)]
#[test]
fn scroll_text_requires_actual_overflow_and_a_shared_backing() {
    for scale in [1., 1.25, 1.5, 2.] {
        let mut scene = Scene::new((384. * scale) as u32, (160. * scale) as u32, scale).unwrap();
        let mut style = at(0., 0., 380., 144.);
        style.overflow.y = taffy::Overflow::Scroll;
        let port = scene.append(scene.root(), style, Visual::Empty).unwrap();
        scene.set_scroll_axes(port, false, true, false).unwrap();
        scene.set_overflow_visible(port, false, false).unwrap();
        let row = scene
            .append(port, at(0., 0., 380., 144.), Visual::Empty)
            .unwrap();
        for x in [16., 176.] {
            let child = scene
                .append(
                    row,
                    at(x, 52., 146., 32.),
                    Visual::Panel(Ink::Rgb(0xffffff), 4.),
                )
                .unwrap();
            scene.set_positioned_paint(child, true).unwrap();
            lcd_label(
                &mut scene,
                child,
                at(10., 6., 114., 20.),
                Visual::Text("Coverage".into(), 14., 400, Ink::Rgb(0x242424)),
            );
        }
        let lcd = |s: &mut Scene| {
            s.render().unwrap();
            s.pixels().iter().any(|p| p & 255 != (p >> 16) & 255)
        };
        assert!(lcd(&mut scene));
        assert_eq!(scene.scroll_range(port), Some((0., 0.)));
        scene
            .apply(vec![Change::Layout(row, Box::new(at(0., 0., 380., 184.)))])
            .unwrap();
        assert_eq!(lcd(&mut scene), scale < 1.5);
        assert_eq!(scene.scroll_range(port), Some((0., 40.)));
        scene.scroll_to(port, 32.).unwrap();
        assert_eq!(lcd(&mut scene), scale < 1.5);
        scene
            .apply(vec![Change::Visual(row, panel(0xffffff))])
            .unwrap();
        assert!(lcd(&mut scene));
        scene
            .apply(vec![
                Change::Visual(row, Visual::Empty),
                Change::Visual(port, panel(0xffffff)),
            ])
            .unwrap();
        assert!(lcd(&mut scene));
        scene
            .apply(vec![Change::Visual(
                port,
                Visual::Panel(Ink::Rgba(0xfffffffe), 0.),
            )])
            .unwrap();
        assert_eq!(lcd(&mut scene), scale < 1.5);
        scene
            .apply(vec![Change::Layout(row, Box::new(at(0., 0., 380., 144.)))])
            .unwrap();
        assert!(lcd(&mut scene));
    }
}
#[cfg(windows)]
#[test]
fn static_depth_keeps_fully_backed_text_but_outer_shadow_extends_the_layer() {
    for scale in [1., 1.25, 1.5, 2.] {
        let mut scene = Scene::new((384. * scale) as u32, (220. * scale) as u32, scale).unwrap();
        let anchor = scene
            .append(scene.root(), at(24., 12., 100., 30.), panel(0xffffff))
            .unwrap();
        scene.render().unwrap();
        let root = scene
            .anchored_overlay(anchor, 250., 74., 2., Visual::Empty, false, false)
            .unwrap();
        scene.set_overflow_visible(root, true, true).unwrap();
        let mut style = at(0., 0., 250., 74.);
        style.overflow.y = taffy::Overflow::Scroll;
        let layer = scene.append(root, style, panel(0xffffff)).unwrap();
        scene.set_overflow_visible(layer, false, false).unwrap();
        scene.set_scroll_axes(layer, false, true, false).unwrap();
        for y in [4., 38.] {
            let row = scene
                .append(layer, at(4., y, 242., 32.), Visual::Empty)
                .unwrap();
            scene.set_positioned_paint(row, true).unwrap();
            lcd_label(
                &mut scene,
                row,
                at(10., 6., 114., 20.),
                Visual::Text("Coverage".into(), 14., 400, Ink::Rgb(0x242424)),
            );
        }
        let zero = [MotionLength::px(0.); 2];
        let depth = MotionValue::Transform(vec![MotionTransform::Translate3d(zero)]);
        let flat = MotionValue::Transform(vec![MotionTransform::Translate(zero)]);
        let lcd = |s: &mut Scene| {
            s.render().unwrap();
            s.pixels().iter().any(|p| p & 255 != (p >> 16) & 255)
        };
        scene
            .set_motion_base(layer, MotionProperty::Transform, depth.clone())
            .unwrap();
        assert!(lcd(&mut scene));
        scene
            .set_box_shadows(
                layer,
                &[Shadow {
                    y: 8.,
                    blur: 16.,
                    color: Ink::Rgba(0x24),
                    ..Default::default()
                }],
            )
            .unwrap();
        assert!(!lcd(&mut scene));
        scene
            .set_motion_base(layer, MotionProperty::Transform, flat)
            .unwrap();
        assert!(lcd(&mut scene));
        scene
            .set_motion_base(layer, MotionProperty::Transform, depth)
            .unwrap();
        scene.set_box_shadows(layer, &[]).unwrap();
        scene
            .apply(vec![Change::Visual(
                layer,
                Visual::Panel(Ink::Rgb(0xffffff), 4.),
            )])
            .unwrap();
        assert!(!lcd(&mut scene));
        scene
            .apply(vec![Change::Visual(layer, panel(0xffffff))])
            .unwrap();
        assert!(lcd(&mut scene));
    }
}

#[cfg(windows)]
#[test]
fn caret_foreground_admits_independent_editor_fragments() {
    // Chrome 159. The field's background is beyond the sparse merge budget.
    // Its leading vector can still admit a placeholder and then the value line.
    let icon=Image::svg(br#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="20"><circle cx="8" cy="8" r="5"/></svg>"#).unwrap();
    for (z, near, mid, far) in [(1usize, 302, 358, 372), (2, 643, 699, 713)] {
        for (x, vector, placeholder_lcd, typed_lcd) in [
            (near, false, false, true),
            (mid, false, true, true),
            (mid, true, false, z == 1),
            (far, true, true, true),
        ] {
            let mut s = Scene::with_page_grid((1000 * z) as _, (160 * z) as _, z as f32).unwrap();
            let root = s
                .append(s.root(), at(0., 0., 1000., 160.), panel(0xffffff))
                .unwrap();
            let box_ = || Visual::Panel(Ink::Rgb(0xffffff), 4.);
            let first = s.append(root, at(12., 48., 264., 24.), box_()).unwrap();
            let focus = s
                .append(first, at(13., 1., 238., 22.), Visual::Empty)
                .unwrap();
            s.text_field(focus, "First", "").unwrap();
            let second = s.append(root, at(12., 84., 264., 50.), box_()).unwrap();
            let notes = s
                .append(second, at(1., 1., 262., 46.), Visual::Empty)
                .unwrap();
            s.text_area(notes, "Notes", "Notes").unwrap();
            let mut style = at(x as f32, 56., 264., 32.);
            style.border = Rect::length(1.);
            style.padding.left = length(12.);
            let third = s.append(root, style, box_()).unwrap();
            s.set_border_colors(third, Some([Ink::Rgb(0xd1d1d1); 4]))
                .unwrap();
            if vector {
                let pic = Style {
                    align_self: Some(AlignItems::CENTER),
                    size: Size {
                        width: length(20.),
                        height: length(20.),
                    },
                    ..Default::default()
                };
                s.append(third, pic, Visual::Picture(icon.clone())).unwrap();
            }
            let edit = Style {
                padding: Rect {
                    left: length(if vector { 10. } else { 30. }),
                    ..Rect::length(0.)
                },
                size: Size {
                    width: length(0.),
                    height: auto(),
                },
                flex_grow: 1.,
                align_self: Some(AlignItems::STRETCH),
                ..Default::default()
            };
            let field = s.append(third, edit, Visual::Empty).unwrap();
            s.text_field(field, "Query", "").unwrap();
            s.set_text_style(
                field,
                TextStyle {
                    line_height: Some(20.),
                    ..lcd_style()
                },
            )
            .unwrap();
            s.set_editor_font(field, 14., 400).unwrap();
            s.set_editor_color(field, Ink::Rgb(0x616161)).unwrap();
            s.set_editor_metrics(field, None, 1, false, false).unwrap();
            s.set_editor_placeholder(field, Some("Find".into()), Ink::Rgb(0x707070))
                .unwrap();
            for h in [focus, notes, field] {
                s.set_editor_layout_padding(h, true).unwrap();
                s.set_editor_subpixel(h, true).unwrap();
                s.set_focus_ring(h, false).unwrap();
            }
            s.focus_preserving_modality(focus).unwrap();
            let mut check = |value: &str, outline: bool, lcd: bool| {
                s.set_outer_outline(first, outline.then_some((2., Ink::Rgba(0))))
                    .unwrap();
                s.set_editor_value(field, value).unwrap();
                s.render().unwrap();
                let px = s.pixels();
                let mut runs = px
                    .chunks_exact(1000 * z)
                    .skip(58 * z)
                    .take(28 * z)
                    .flat_map(|row| &row[(x + 40) * z..(x + 100) * z]);
                assert!(runs.clone().any(|p| p & 255 < 140));
                assert_eq!(
                    runs.any(|p| (p & 255).abs_diff((p >> 16) & 255) > 3),
                    lcd,
                    "{z}x {x} vector={vector} {value:?}"
                );
                if !lcd && value.is_empty() {
                    // The first partially covered stem samples a neutral layer,
                    // distinct from a direct grayscale strike.
                    let (dx, dy, tone) = if z == 1 {
                        (44, 67, 156)
                    } else {
                        (101, 133, 245)
                    };
                    assert!((px[dy * 1000 * z + x * z + dx] & 255).abs_diff(tone) <= 1);
                }
                let cached = px.to_vec();
                let mut full = vec![0; cached.len()];
                s.render_into_xrgb(&mut full, false).unwrap();
                assert!(
                    cached
                        .iter()
                        .zip(full)
                        .all(|(a, b)| (a ^ b) & 0xffffff == 0)
                );
            };
            check("", false, true);
            check("", true, placeholder_lcd);
            check("Find", true, typed_lcd);
            check("", true, placeholder_lcd);
            check("", false, true);
        }
    }
}

#[cfg(windows)]
#[test]
fn opaque_scrolling_backing_separates_contents_from_surface_shadow() {
    for scale in [1., 2.] {
        let mut scene =
            Scene::with_page_grid((280. * scale) as u32, (100. * scale) as u32, scale).unwrap();
        let start = Instant::now();
        scene.tick(start);
        let mut style = at(12., 0., 256., 100.);
        style.overflow.x = taffy::Overflow::Hidden;
        style.overflow.y = taffy::Overflow::Scroll;
        let layer = scene
            .append(scene.root(), style, Visual::Panel(Ink::Rgb(0xffffff), 8.))
            .unwrap();
        scene.set_clip_children(layer, true).unwrap();
        scene.set_scroll_axes(layer, false, true, false).unwrap();
        scene
            .set_box_shadows(
                layer,
                &[Shadow {
                    blur: 8.,
                    color: Ink::Rgba(0x1f),
                    ..Default::default()
                }],
            )
            .unwrap();
        lcd_label(
            &mut scene,
            layer,
            at(24., 16., 160., 20.),
            Visual::Text("Coverage".into(), 14., 400, Ink::Rgb(0x242424)),
        );
        let key = |offset| MotionKey {
            offset,
            value: MotionValue::Scalar(1.),
            easing: Easing::Linear,
        };
        scene
            .play_motion(
                layer,
                &[MotionTrack {
                    property: MotionProperty::Opacity,
                    frames: vec![key(0.), key(1.)],
                }],
                MotionTiming {
                    duration: Duration::from_millis(1),
                    fill: MotionFill::Forwards,
                    ..Default::default()
                },
            )
            .unwrap();
        scene.tick(start + Duration::from_millis(300));
        for (height, expected) in [(100., false), (180., true), (100., false)] {
            scene.scroll_area(layer, height).unwrap();
            scene.render().unwrap();
            assert_eq!(scene.scroll_range(layer), Some((0., height - 100.)));
            let chroma = scene
                .pixels()
                .iter()
                .any(|p| (p & 255).abs_diff((p >> 16) & 255) > 3);
            assert_eq!(chroma, expected, "height {height}, scale {scale}");
        }
    }
}

#[cfg(windows)]
#[test]
fn asymmetric_shadow_masks_and_layer_rounding() {
    // Chrome reference, sample immediately outside the straight side.
    for (z, width, base, light, expected) in [
        (1, 32, 0xffffff, true, 0xeeeeeeu32),
        (1, 32, 0x292929, false, 0x242424),
        (1, 96, 0x0f6cbd, true, 0x0e63af),
        (1, 96, 0x115ea3, false, 0x0f508b),
        (2, 32, 0xffffff, true, 0xe4e4e4),
        (2, 32, 0x292929, false, 0x202020),
        (2, 96, 0x0f6cbd, true, 0x0d61ab),
        (2, 96, 0x115ea3, false, 0x0e4c83),
    ] {
        let mut s = Scene::new(160 * z, 64 * z, z as f32).unwrap();
        s.append(s.root(), at(0., 0., 160., 64.), panel(base))
            .unwrap();
        let left = width == 32;
        let node = s
            .append(
                s.root(),
                at(if left { 112. } else { 16. }, 16., width as f32, 32.),
                panel(0),
            )
            .unwrap();
        s.set_decoration(
            node,
            Decoration {
                radii: if left {
                    [0., 4., 4., 0.]
                } else {
                    [4., 0., 0., 4.]
                },
                ..Default::default()
            },
        )
        .unwrap();
        s.set_box_shadows(
            node,
            &[
                Shadow {
                    blur: 2.,
                    color: Ink::Rgba(if light { 31 } else { 61 }),
                    ..Default::default()
                },
                Shadow {
                    y: 1.,
                    blur: 2.,
                    color: Ink::Rgba(if light { 36 } else { 71 }),
                    ..Default::default()
                },
            ],
        )
        .unwrap();
        s.render().unwrap();
        let pixel = s.pixels()[(32 * z * 160 * z + 112 * z - u32::from(left)) as usize];
        for shift in [0, 8, 16] {
            assert!(
                ((pixel >> shift) & 255u32).abs_diff((expected >> shift) & 255u32) <= 1,
                "{z} {width} {pixel:x} {expected:x}"
            );
        }
    }
}

#[test]
fn transparent_disk_bounds_both_raster_paths_across_redraws() {
    for (left, size) in [(8usize, 24usize), (9, 32), (12, 39)] {
        let mut s = Scene::new(64, 64, 1.).unwrap();
        s.append(s.root(), at(0., 0., 64., 64.), panel(0)).unwrap();
        let mut style = at(left as f32, 8., size as f32, size as f32);
        style.border = Rect::length(1.);
        let disk = Visual::Panel(Ink::Rgb(0xffffff), 10000.);
        let h = s.append(s.root(), style, disk.clone()).unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgba(0)),
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let first = s.pixels().to_vec();
        let radius = size as f64 / 2.;
        let squared = |x: usize, y: usize| {
            let u = x as f64 - left as f64 + 0.5 - radius;
            let v = y as f64 - 7.5 - radius;
            u * u + v * v
        };
        for y in 8..8 + size {
            for x in left..left + size {
                let r2 = squared(x, y);
                let width = (squared(x ^ 1, y) - r2).abs() + (squared(x, y ^ 1) - r2).abs();
                // At a tangent the central strip is a straight edge.
                if 2 * (x - left) + 1 == size || 2 * (y - 8) + 1 == size {
                    assert_eq!(first[y * 64 + x] & 255, 255);
                    continue;
                }
                if width == 0. {
                    continue;
                }
                let clip = (0.5 - (r2 - radius * radius) / width).clamp(0., 1.);
                let fill = (0.5 + radius - r2.sqrt()).clamp(0., 1.);
                let actual = f64::from(first[y * 64 + x] & 255) / 255.;
                let error = (clip - actual).abs().max((fill - actual).abs());
                assert!(
                    error <= (clip - fill).abs() / 2. + 1. / 255.,
                    "{size} {x} {y}"
                );
            }
        }
        s.apply(vec![Change::Visual(h, panel(0))]).unwrap();
        s.render().unwrap();
        s.apply(vec![Change::Visual(h, disk)]).unwrap();
        s.render().unwrap();
        assert_eq!(s.pixels(), first);
    }
}

#[test]
fn transparent_border_disk_respects_clip_and_retires_fringe() {
    for (z, red) in [(1usize, 9u32), (2, 5)] {
        let mut s = Scene::new((64 * z) as _, (64 * z) as _, z as f32).unwrap();
        s.append(s.root(), at(0., 0., 64., 64.), panel(0x008866))
            .unwrap();
        let frame = s
            .append(s.root(), at(16., 16., 32., 32.), Visual::Empty)
            .unwrap();
        s.set_overflow_visible(frame, true, true).unwrap();
        let mut style = at(0., 0., 32., 32.);
        style.border = Rect::length(1.);
        let disk = || Visual::Panel(Ink::Rgb(0xd7d4d4), 10000.);
        let h = s.append(frame, style, disk()).unwrap();
        s.control(h, "Disk", Role::Button).unwrap();
        s.set_decoration(
            h,
            Decoration {
                border: Some(Ink::Rgba(0)),
                ..Default::default()
            },
        )
        .unwrap();
        let check = |s: &mut Scene, expected: u32| {
            s.render().unwrap();
            let mid = 32 * z;
            let start = 16 * z - 1;
            for (x, y) in [(mid, start), (start, mid)] {
                assert!((s.pixels()[y * 64 * z + x] >> 16 & 255).abs_diff(expected) <= 1);
                assert_eq!(s.hit_test(x as _, y as _), None);
            }
            assert_eq!(s.pixels()[48 * z * 64 * z + mid] & 0xffffff, 0x008866);
        };
        check(&mut s, red);
        s.set_clip_children(frame, true).unwrap();
        check(&mut s, 0);
        s.set_clip_children(frame, false).unwrap();
        check(&mut s, red);
        s.apply(vec![Change::Visual(h, panel(0xd7d4d4))]).unwrap();
        check(&mut s, 0);
        s.apply(vec![Change::Visual(h, disk())]).unwrap();
        check(&mut s, red);
    }
}

#[cfg(windows)]
#[test]
fn caret_foreground_splits_at_the_editable_line_not_the_value_width() {
    // Chrome 159. An opaque panel follows the focused field. The next
    // transparent field splits its text from that backing. At a 27px gap
    // the following panel no longer fits the foreground's sparse area budget.
    for (gap, value, placeholder, lcd) in [
        (12., "125", "", false),
        (12., "", "", true),
        (26., "125", "", false),
        (26., "", "Hint", true),
        (26., "", "WWWWWWWWWWWWWWWW", false),
        (27., "125", "", true),
        (26., "125125125125", "", false),
    ] {
        let mut s = Scene::with_page_grid(840, 432, 1.).unwrap();
        let root = s
            .append(s.root(), at(0., 0., 840., 432.), panel(0xffffff))
            .unwrap();
        for (i, (x, y, h, pad, text)) in [
            (12., 228., 24., 7., "125"),
            (288., 232., 32., 9., "125"),
            (564., 220., 40., 11., value),
            (564., 260. + gap, 40., 11., "125"),
        ]
        .into_iter()
        .enumerate()
        {
            let ink = if i == 2 {
                Ink::Rgba(0)
            } else {
                Ink::Rgb(0xffffff)
            };
            let parent = s
                .append(root, at(x, y, 264., h), Visual::Panel(ink, 4.))
                .unwrap();
            let mut style = at(1., 1., 262., h - 2.);
            style.padding.left = length(pad);
            style.padding.right = length(10.);
            let field = s.append(parent, style, Visual::Empty).unwrap();
            s.text_field(field, "Field", text).unwrap();
            s.set_text_style(
                field,
                TextStyle {
                    line_height: Some(22.),
                    ..lcd_style()
                },
            )
            .unwrap();
            s.set_editor_font(field, 16., 400).unwrap();
            s.set_editor_color(field, Ink::Rgb(0x242424)).unwrap();
            s.set_editor_metrics(field, None, 1, false, false).unwrap();
            s.set_editor_layout_padding(field, true).unwrap();
            s.set_editor_subpixel(field, true).unwrap();
            s.set_focus_ring(field, false).unwrap();
            if i == 0 {
                s.set_outer_outline(parent, Some((2., Ink::Rgba(0))))
                    .unwrap();
                s.focus_preserving_modality(field).unwrap();
            }
            if i == 2 {
                if !placeholder.is_empty() {
                    s.set_editor_placeholder(field, Some(placeholder.into()), Ink::Rgb(0x616161))
                        .unwrap();
                }
                s.set_disabled(field, true).unwrap();
            }
        }
        s.render().unwrap();
        let lines = s
            .pixels()
            .chunks_exact(840)
            .skip(261 + gap as usize)
            .take(38);
        let mut visible = false;
        let mut color = false;
        for p in lines.flat_map(|line| &line[565..827]) {
            let [_, r, g, b] = p.to_be_bytes();
            visible |= r < 200;
            color |= r.abs_diff(g) > 3 || g.abs_diff(b) > 3 || r.abs_diff(b) > 3;
        }
        assert!(visible);
        assert_eq!(
            color, lcd,
            "gap={gap}, value={value}, placeholder={placeholder}"
        );
    }
}

#[cfg(windows)]
#[test]
fn caret_foreground_orders_editor_siblings() {
    #[derive(Debug, Clone, Copy)]
    enum Case {
        Flow,
        Positioned,
        Clipped,
        Multiple,
        Raised,
    }
    use Case::*;
    for mode in [Flow, Positioned, Clipped, Multiple, Raised] {
        for z in [1usize, 2] {
            let mut s = Scene::with_page_grid((840 * z) as _, (432 * z) as _, z as f32).unwrap();
            let mut last = None;
            let root = s
                .append(s.root(), at(0., 0., 840., 432.), panel(0xffffff))
                .unwrap();
            for (i, (x, y, h, pad, text)) in [
                (12., 228., 24., 7., "125"),
                (288., 232., 32., 9., "125"),
                (564., 220., 40., 11., "125"),
                (564., 272., 40., 11., "125"),
            ]
            .into_iter()
            .enumerate()
            {
                let ink = if i == 2 {
                    Ink::Rgba(0)
                } else {
                    Ink::Rgb(0xffffff)
                };
                let parent = s
                    .append(root, at(x, y, 264., h), Visual::Panel(ink, 4.))
                    .unwrap();
                let mut style = if i == 2 {
                    at(53., 1., 166., h - 2.)
                } else {
                    at(1., 1., 262., h - 2.)
                };
                style.padding.left = length(pad);
                style.padding.right = length(10.);
                if i == 2 {
                    let before = s
                        .append(
                            parent,
                            at(13., 9., 31., 22.),
                            Visual::Text("USD".into(), 16., 400, Ink::Rgb(0x616161)),
                        )
                        .unwrap();
                    s.set_text_style(before, lcd_style()).unwrap();
                }
                let field = s.append(parent, style, Visual::Empty).unwrap();
                s.text_field(field, "Field", text).unwrap();
                s.set_text_style(
                    field,
                    TextStyle {
                        line_height: Some(22.),
                        ..lcd_style()
                    },
                )
                .unwrap();
                s.set_editor_font(field, 16., 400).unwrap();
                s.set_editor_color(field, Ink::Rgb(0x242424)).unwrap();
                s.set_editor_metrics(field, None, 1, false, false).unwrap();
                s.set_editor_layout_padding(field, true).unwrap();
                s.set_editor_subpixel(field, true).unwrap();
                s.set_focus_ring(field, false).unwrap();
                last = Some(field);
                if i == 0 {
                    s.set_outer_outline(parent, Some((2., Ink::Rgba(0))))
                        .unwrap();
                    s.focus_preserving_modality(field).unwrap();
                }
                if i == 2 {
                    s.set_disabled(field, true).unwrap();
                    let after = s
                        .append(
                            parent,
                            at(234., 9., 17., 22.),
                            Visual::Text("kg".into(), 16., 400, Ink::Rgb(0x616161)),
                        )
                        .unwrap();
                    s.set_text_style(after, lcd_style()).unwrap();
                    match mode {
                        Positioned => s.set_positioned_paint(after, true).unwrap(),
                        Clipped => s.set_clip_children(parent, true).unwrap(),
                        Multiple => {
                            let other = s
                                .append(parent, at(1., 1., 8., 20.), Visual::Empty)
                                .unwrap();
                            s.text_field(other, "Other", "").unwrap();
                        }
                        Raised => s.set_z_index(after, 1).unwrap(),
                        Flow => {}
                    }
                }
            }

            for restored in [false, true] {
                if restored {
                    s.focus_preserving_modality(last.unwrap()).unwrap();
                }
                s.render().unwrap();
                for (l, r, lcd) in [
                    (577, 608, z == 1 || matches!(mode, Clipped | Multiple)),
                    (798, 815, !matches!(mode, Flow)),
                ] {
                    let mut visible = false;
                    let mut colored = false;
                    for p in s
                        .pixels()
                        .chunks_exact(840 * z)
                        .take(251 * z)
                        .skip(229 * z)
                        .flat_map(|line| &line[l * z..r * z])
                    {
                        let [_, r, g, b] = p.to_be_bytes();
                        visible |= r < 200;
                        colored |= r.max(g).max(b) - r.min(g).min(b) > 3;
                    }
                    assert!(visible);
                    assert_eq!(
                        colored,
                        restored || lcd,
                        "mode={mode:?}, scale={z}, left={l}"
                    );
                }
            }
        }
    }
}

// A mixed-radius background is clipped to the border centerline. Browser
// reference: 48x32 black boxes, 1px black rim, square left corners, 16px
// right corners. Varying the opposite border must preserve the curved face.
#[test]
fn asymmetric_border_face_uses_conic_clip() {
    for split in [false, true] {
        let mut s = Scene::with_page_grid(48, 32, 1.).unwrap();
        let mut style = at(0., 0., 48., 32.);
        style.border = Rect::length(1.);
        let h = s.append(s.root(), style, panel(0)).unwrap();
        s.set_decoration(
            h,
            Decoration {
                radii: [0., 16., 16., 0.],
                border: Some(Ink::Rgb(0)),
                ..Default::default()
            },
        )
        .unwrap();
        s.set_separate_border_paint(h, true).unwrap();
        if split {
            s.set_border_colors(h, Some([0xff0000, 0, 0, 0].map(Ink::Rgb)))
                .unwrap();
        }
        s.render().unwrap();
        let sample = s.pixels()[48 + 38] & 255;
        let reference = if split { 78 } else { 77 };
        assert!(sample.abs_diff(reference) <= 8, "split={split}: {sample}");
    }
}

#[cfg(windows)]
#[test]
fn retained_rotation_merges_clipped_positive_stacking_levels_in_logical_area() {
    // Chrome: a flex child at positive z paints after the rotating sibling
    // and the positioned row. At 2x the sparse pair shares a foreground.
    for z in [1, 2] {
        let mut scene = Scene::new(500 * z, 400 * z, z as f32).unwrap();
        let t = Instant::now();
        scene.set_clock_time(Some(t));
        let root = scene.root();
        let first = scene
            .append(root, at(0., 0., 104., 32.), panel(0xffffff))
            .unwrap();
        scene.set_overflow_visible(first, false, false).unwrap();
        let icon = scene.append(root, at(0., 32., 20., 20.), panel(0)).unwrap();
        let second = scene
            .append(
                root,
                at(0., 148., 240., 40.),
                Visual::Panel(Ink::Rgb(0xeeeeee), 4.),
            )
            .unwrap();
        scene.set_positioned_paint(second, true).unwrap();
        for row in [first, second] {
            scene
                .append(
                    row,
                    at(12., 6., 72., 20.),
                    Visual::Text("Sample".into(), 14., 400, Ink::Rgb(0x333333)),
                )
                .unwrap();
        }
        scene
            .play_motion(
                icon,
                &[MotionTrack {
                    property: MotionProperty::Rotate,
                    frames: [std::f32::consts::PI, 0.]
                        .into_iter()
                        .enumerate()
                        .map(|(i, r)| MotionKey {
                            offset: i as f64,
                            value: MotionValue::Scalar(r),
                            easing: Easing::Linear,
                        })
                        .collect(),
                }],
                MotionTiming {
                    duration: Duration::from_millis(150),
                    fill: MotionFill::Forwards,
                    ..Default::default()
                },
            )
            .unwrap();
        scene.tick(t + Duration::from_millis(175));
        for level in [0, 1] {
            if level != 0 {
                scene.set_z_index(first, level).unwrap();
            }
            scene.render().unwrap();
            for top in [0, 148] {
                let lcd = scene
                    .pixels()
                    .chunks_exact((500 * z) as usize)
                    .skip((top * z) as usize)
                    .take((32 * z) as usize)
                    .flatten()
                    .any(|&p| p & 255 != (p >> 16) & 255);
                assert_eq!(lcd, level == 0 || z == 1, "{z}x z-index={level} y={top}");
            }
        }
    }
}

#[cfg(windows)]
fn overflow_ink_frames(mut render: impl FnMut(&mut Scene) -> Stats) {
    for scale in [1., 1.25, 1.5, 2.] {
        let mut scene = Scene::new(640, 360, scale).unwrap();
        scene.set_render_timing(true);
        let group = scene
            .append(scene.root(), at(43.25, 29.5, 160., 66.), panel(0xeaeaea))
            .unwrap();
        let label = |color| Visual::Text("Ågj 任务 ffi".into(), 17., 400, Ink::Rgb(color));
        let h = scene
            .append(group, at(13.25, 8.5, 116., 16.), label(0))
            .unwrap();
        scene.set_text_style(h, lcd_style()).unwrap();
        for node in [group, h] {
            scene.set_overflow_visible(node, true, true).unwrap();
        }
        scene.set_opacity(group, 0.75).unwrap();
        render(&mut scene);
        for step in 0..6 {
            let previous = scene.pixels().to_vec();
            match step {
                0 | 3 => scene
                    .apply(vec![Change::Visual(
                        h,
                        label(if step == 0 { 0xd90000 } else { 0 }),
                    )])
                    .unwrap(),
                1 | 4 => scene
                    .set_opacity(group, if step == 1 { 0.5 } else { 0.75 })
                    .unwrap(),
                _ => scene
                    .set_opacity(h, if step == 2 { 0.5 } else { 1. })
                    .unwrap(),
            }
            let local = render(&mut scene);
            let pixels = scene.pixels().to_vec();
            assert!(previous != pixels, "unchanged {scale}/{step}");
            if matches!(step, 0 | 1 | 4) {
                assert_ne!(
                    local.damage.unwrap().edges(),
                    [0, 0, 640, 360],
                    "{scale}/{step}"
                );
                if local.gpu_renderer.is_some() {
                    let [_, _, right, bottom] = local.damage.unwrap().edges();
                    let pixels: i32 = local
                        .regions
                        .iter()
                        .map(|r| {
                            let [x, y, a, b] = r.edges();
                            (a - x) * (b - y)
                        })
                        .sum();
                    assert!(
                        pixels < right * bottom,
                        "expanded to origin at {scale}/{step}"
                    );
                }
                assert_eq!(local.layout_passes, 0);
            }
            scene.set_multiscale_blur(true);
            scene.set_multiscale_blur(false);
            assert_eq!(render(&mut scene).damage.unwrap().edges(), [0, 0, 640, 360]);
            assert!(
                pixels == scene.pixels(),
                "partial redraw diverged at {scale}/{step}"
            );
        }
    }
}

#[cfg(windows)]
#[test]
fn overflow_ink_matches_full_redraw() {
    overflow_ink_frames(|s| s.render().unwrap());
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Vulkan hardware"]
fn overflow_ink_matches_full_redraw_gpu() {
    let mut gpu = SkiaGpuRenderer::new(None).unwrap();
    overflow_ink_frames(|s| {
        let stats = gpu.render(s, true).unwrap();
        assert!(!stats.skia_fallback && stats.gpu_fallback.is_none());
        stats
    });
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Vulkan hardware"]
fn overflow_damage_preserves_rounded_origin() {
    let mut gpu = SkiaGpuRenderer::new(None).unwrap();
    let mut s = Scene::new(240, 180, 1.25).unwrap();
    let corner = s
        .append(s.root(), at(0., 0., 20., 20.), panel(0x558888))
        .unwrap();
    s.set_decoration(
        corner,
        Decoration {
            radii: [2.; 4],
            ..Default::default()
        },
    )
    .unwrap();
    let h = s
        .append(s.root(), at(60., 60., 40., 20.), panel(0xff0000))
        .unwrap();
    s.set_overflow_visible(h, true, true).unwrap();
    s.set_opacity(h, 0.75).unwrap();
    gpu.render(&mut s, true).unwrap();
    s.apply(vec![Change::Visual(h, panel(0x0088ff))]).unwrap();
    let stats = gpu.render(&mut s, true).unwrap();
    assert_eq!(stats.damage.unwrap().edges(), [0, 0, 240, 180]);
    let pixels = s.pixels().to_vec();
    s.set_multiscale_blur(true);
    s.set_multiscale_blur(false);
    gpu.render(&mut s, true).unwrap();
    assert!(pixels == s.pixels());
}
