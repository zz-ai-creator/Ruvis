use super::*;
use std::time::{Duration, Instant};
use taffy::prelude::{Position, auto, length};

fn at(x: f32, y: f32, w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: taffy::Rect {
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

fn track(property: MotionProperty, from: MotionValue, to: MotionValue) -> MotionTrack {
    MotionTrack {
        property,
        frames: std::vec![
            MotionKey {
                offset: 0.,
                value: from,
                easing: Easing::Linear
            },
            MotionKey {
                offset: 1.,
                value: to,
                easing: Easing::Linear
            },
        ],
    }
}

fn opacity() -> MotionTrack {
    track(
        MotionProperty::Opacity,
        MotionValue::Scalar(0.),
        MotionValue::Scalar(1.),
    )
}

#[test]
fn complementary_linear_fades_reach_the_same_alpha_boundary() {
    let mut scene = Scene::new(80, 40, 1.).unwrap();
    let start = Instant::now();
    scene.set_clock_time(Some(start));
    for (a, b, ms) in [(0., 1., 100), (1., 0., 150)] {
        let h = scene
            .append(scene.root(), at(0., 0., 50., 30.), Visual::Empty)
            .unwrap();
        let fade = track(
            MotionProperty::Opacity,
            MotionValue::Scalar(a),
            MotionValue::Scalar(b),
        );
        let id = scene
            .play_motion(
                h,
                &[fade],
                MotionTiming {
                    duration: Duration::from_millis(250),
                    ..Default::default()
                },
            )
            .unwrap();
        scene.tick(start + Duration::from_millis(ms));
        let value = scene.sample_motion(id).unwrap().tracks[0].value.clone();
        let MotionValue::Scalar(alpha) = value else {
            std::panic!()
        };
        assert_eq!((alpha * 255.).floor(), 102.);
        scene.set_clock_time(Some(start));
    }
}

fn text() -> Visual {
    Visual::Text("Alignment test".into(), 14., 400, Ink::Rgb(0x242424))
}

#[cfg(feature = "text-input")]
#[test]
fn negative_independent_layer_splits_overlapping_anchored_surface() {
    for scale in [1, 2] {
        let mut s = Scene::new(300 * scale, 240 * scale, scale as f32).unwrap();
        let bg = || Visual::Panel(Ink::Rgb(0xffffff), 0.);
        let page = s.append(s.root(), at(0., 0., 300., 140.), bg()).unwrap();
        let anchor = s.append(page, at(20., 40., 100., 28.), bg()).unwrap();
        let behind = s
            .append(s.root(), at(3., 3., 4., 4.), Visual::Empty)
            .unwrap();
        s.set_positioned_z_index(behind, Some(-1)).unwrap();
        let popup = s
            .anchored_overlay_with(
                anchor,
                Visual::Empty,
                OverlayOptions {
                    width: Some(180.),
                    height: Some(80.),
                    ..Default::default()
                },
            )
            .unwrap();
        let box_node = s.append(popup, at(0., 0., 180., 80.), bg()).unwrap();
        let label = s.append(box_node, at(8., 8., 140., 20.), text()).unwrap();
        let shadow = [Shadow {
            spread: 3.,
            color: Ink::Rgb(0),
            ..Default::default()
        }];
        s.set_box_shadows(box_node, &shadow).unwrap();
        for (z, y, independent, shadowed, expected) in [
            (-1, 3., false, true, false),
            (-1, 3., true, true, true),
            (0, 3., true, true, false),
            (-1, 140., true, true, false),
            (-1, 139., true, false, false),
            (-1, 139., true, true, true),
            (-1, 139., false, true, false),
        ] {
            s.set_positioned_z_index(behind, Some(z)).unwrap();
            s.set_compositing_hint(behind, independent).unwrap();
            s.set_box_shadows(box_node, if shadowed { &shadow } else { &[] })
                .unwrap();
            s.apply(vec![Change::Layout(behind, Box::new(at(3., y, 4., 4.)))])
                .unwrap();
            s.render().unwrap();
            assert_eq!(
                s.nodes[&label.1].gray_foreground, expected,
                "{scale} {z} {y} {independent} {shadowed}"
            );
        }
    }
}

#[test]
fn document_order_survives_projection_and_preserves_paint() {
    let mut s = Scene::new(200, 120, 1.).unwrap();
    let root = s.root();
    let group = s
        .append(root, at(10., 10., 150., 100.), Visual::Empty)
        .unwrap();
    let item = s.append(group, at(20., 15., 90., 40.), text()).unwrap();
    let pinned = s
        .append(
            root,
            at(0., 0., 40., 40.),
            Visual::Panel(Ink::Rgb(0xff0000), 0.),
        )
        .unwrap();
    s.render().unwrap();
    let paint = |s: &Scene| s.list.iter().map(|d| d.node).collect::<Vec<_>>();
    let initial = paint(&s);
    let order = s.navigation.clone();
    s.set_navigation_order(&[root, group, pinned, item])
        .unwrap();
    assert!(matches!(
        s.set_navigation_order(&[item, item]),
        Err(Error::Invalid)
    ));
    s.render().unwrap();
    assert!(s.navigation.ends_with(&[pinned, item]));
    assert_eq!(initial, paint(&s));
    s.set_navigation_order(&[]).unwrap();
    s.render().unwrap();
    assert_eq!(order, s.navigation);
}

#[test]
fn translated_surface_keeps_subpixel_fill_and_padding_clip() {
    // A shadow expands the surface independently of the child's local bounds.
    // The first three placements cover a clipped sliver, a clip whose inverse
    // grows by one ulp, and an exactly contained clip.
    for z in [1, 2] {
        let mut s = Scene::new(320 * z, 80 * z, z as f32).unwrap();
        let start = Instant::now();
        s.set_clock_time(Some(start));
        let white = Ink::Rgb(0xffffff);
        let panel = s
            .append(s.root(), at(0., 0., 320., 80.), Visual::Panel(white, 0.))
            .unwrap();
        let mut style = at(24., 24., 96., 32.);
        style.border = taffy::Rect::length(1.);
        let solid = s
            .append(panel, style.clone(), Visual::Panel(Ink::Rgb(0), 4.))
            .unwrap();
        s.set_decoration(
            solid,
            Decoration {
                border: Some(Ink::Rgba(0)),
                ..Default::default()
            },
        )
        .unwrap();
        style.inset.left = length(207.);
        let edge = s.append(panel, style, Visual::Panel(white, 4.)).unwrap();
        s.set_decoration(
            edge,
            Decoration {
                border: Some(Ink::Rgb(0)),
                ..Default::default()
            },
        )
        .unwrap();
        s.set_inset_shadow(edge, Some((1., Ink::Rgb(0)))).unwrap();
        s.append(panel, at(140., 10., 48., 24.), text()).unwrap();
        let pos = |x| {
            MotionValue::Transform(std::vec![MotionTransform::Translate3d([
                MotionLength::px(x),
                MotionLength::default()
            ])])
        };
        let mut motion = track(MotionProperty::Transform, pos(-320.), pos(0.));
        motion.frames[0].easing = Easing::CubicBezier(0., 0., 0., 1.);
        s.play_motion(
            panel,
            &[motion],
            MotionTiming {
                duration: Duration::from_millis(250),
                ..Default::default()
            },
        )
        .unwrap();
        for (ms, expanded) in [(50, true), (125, true), (200, false)] {
            let t = ms as f64 / 250.;
            let amount = 3. * t.powf(2. / 3.) - 2. * t;
            let dx = ((-320. + 320. * amount) as f32) * z as f32;
            s.set_box_shadows(
                panel,
                &[Shadow {
                    blur: 64. * amount as f32,
                    color: Ink::Rgba(0x00000012),
                    ..Default::default()
                }],
            )
            .unwrap();
            s.tick(start + Duration::from_millis(ms));
            s.render().unwrap();
            let get = |x: u32| (s.pixels()[(40 * z * 320 * z + x) as usize] & 255) as f32;
            if ms == 50 {
                let cov = 120. * z as f32 + dx;
                assert!((get(0) - 255. * (1. - cov)).abs() <= 2., "{z} {}", get(0));
            }
            let inside = 208. * z as f32 + dx;
            let phase = inside.fract();
            let uncovered = if expanded {
                1. - (1. - phase).powi(2)
            } else {
                phase
            };
            let expected = 255. * (1. - phase) * uncovered;
            assert!(
                (get(inside as u32) - expected).abs() <= 3.,
                "{z} {ms} {} {expected}",
                get(inside as u32)
            );
        }
    }
}

#[test]
fn horizontal_depth_backing_includes_clipped_siblings() {
    for z in [1, 2] {
        for (gap, last, gray) in [
            (12., 172., true),
            (12., 212., true),
            (12., 232., false),
            (0., 172., false),
        ] {
            let mut s = Scene::new(360 * z, 96 * z, z as f32).unwrap();
            let track = s
                .append(s.root(), at(0., 0., 360., 96.), Visual::Empty)
                .unwrap();
            s.set_overflow_visible(track, true, true).unwrap();
            let mut x = 0.;
            let mut labels = Vec::new();
            for w in [148., 184., 212., last] {
                let cell = s.append(track, at(x, 0., w, 96.), Visual::Empty).unwrap();
                let fill = s
                    .append(
                        cell,
                        at(0., 0., w, 96.),
                        Visual::Panel(Ink::Rgb(0xffffff), 0.),
                    )
                    .unwrap();
                labels.push(
                    s.append(fill, at((w - 118.) * 0.5 + 0.75, 38., 118., 20.), text())
                        .unwrap(),
                );
                x += w + gap;
            }
            let mut origin = Vec::new();
            for (depth, offset) in [
                (false, 0.),
                (true, 0.),
                (true, -72.),
                (false, -72.),
                (true, 0.),
            ] {
                let p = [MotionLength::px(offset), MotionLength::default()];
                let op = if depth {
                    MotionTransform::Translate3d(p)
                } else {
                    MotionTransform::Translate(p)
                };
                s.set_motion_base(
                    track,
                    MotionProperty::Transform,
                    MotionValue::Transform(std::vec![op]),
                )
                .unwrap();
                s.render().unwrap();
                assert!(s.bounds(labels[3]).unwrap().is_none());
                for h in &labels[..2] {
                    assert_eq!(
                        s.nodes[&h.1].gray_foreground,
                        depth && gray,
                        "scale={z} gap={gap} last={last} depth={depth} offset={offset}"
                    );
                }
                let pixels = s.pixels().to_vec();
                if depth && offset == 0. {
                    origin = pixels.clone();
                } else if depth {
                    let width = (360 * z) as usize;
                    let dx = (72 * z) as usize;
                    for (row, original) in
                        pixels.chunks_exact(width).zip(origin.chunks_exact(width))
                    {
                        assert!(
                            row[..width - dx] == original[dx..],
                            "translation changed glyphs at {z}x"
                        );
                    }
                }
                assert!(pixels.iter().any(|p| p & 255 < 160));
                assert_eq!(
                    pixels.iter().any(|p| p & 255 != (p >> 16) & 255),
                    !(depth && gray)
                );
                s.damage
                    .invalidate(Rect::new(0, 0, (360 * z) as i32, (96 * z) as i32).unwrap());
                s.render().unwrap();
                assert!(pixels == s.pixels());
            }
            // An offscreen resize can change LCD support for a visible sibling.
            let fill = s.layout.parent(labels[3].1).unwrap();
            for width in [232., 172.] {
                s.apply(std::vec![Change::Layout(
                    Handle(s.id, fill),
                    Box::new(at(0., 0., width, 96.))
                )])
                .unwrap();
                s.render().unwrap();
                assert_eq!(
                    s.nodes[&labels[0].1].gray_foreground,
                    gap > 0. && width < 212.
                );
                let partial = s.pixels().to_vec();
                s.damage
                    .invalidate(Rect::new(0, 0, (360 * z) as i32, (96 * z) as i32).unwrap());
                s.render().unwrap();
                assert!(partial == s.pixels());
            }
            // The owner's border box has left the viewport, but the
            // overflowing descendants are still on screen.
            let shift = [MotionLength::px(-380.), MotionLength::default()];
            s.set_motion_base(
                track,
                MotionProperty::Transform,
                MotionValue::Transform(std::vec![MotionTransform::Translate3d(shift)]),
            )
            .unwrap();
            s.render().unwrap();
            assert!(s.bounds(track).unwrap().is_none());
            assert!(s.bounds(labels[2]).unwrap().is_some());
            assert_eq!(
                s.nodes[&labels[2].1].gray_foreground,
                gap > 0.,
                "culled parent"
            );
        }
    }
}

#[test]
fn opacity_timeline_keeps_the_static_depth_backing_decision() {
    for z in [1, 2] {
        let mut scene = Scene::new(180 * z, 120 * z, z as f32).unwrap();
        let start = Instant::now();
        scene.set_clock_time(Some(start));
        let mut style = at(0., 0., 180., 60.);
        style.overflow.x = taffy::Overflow::Hidden;
        style.overflow.y = taffy::Overflow::Hidden;
        let group = scene.append(scene.root(), style, Visual::Empty).unwrap();
        scene.set_overflow_visible(group, false, false).unwrap();
        let op = MotionTransform::Translate3d([MotionLength::default(); 2]);
        scene
            .set_motion_base(
                group,
                MotionProperty::Transform,
                MotionValue::Transform(std::vec![op]),
            )
            .unwrap();
        for y in [0., 30., 60.] {
            let row = scene
                .append(
                    group,
                    at(0., y, 180., 30.),
                    Visual::Panel(Ink::Rgb(0xffffff), 4.),
                )
                .unwrap();
            scene.set_positioned_paint(row, true).unwrap();
            scene.append(row, at(12., 5., 130., 20.), text()).unwrap();
        }
        let read = |s: &mut Scene| {
            s.render().unwrap();
            [0, 1].map(|i| {
                s.pixels()
                    .chunks_exact(180 * z as usize)
                    .skip((i * 30 + 5) * z as usize)
                    .take(20 * z as usize)
                    .flatten()
                    .any(|p| p & 255 != (p >> 16) & 255)
            })
        };
        assert_eq!(read(&mut scene), [true, true]);
        let id = scene
            .play_motion(
                group,
                &[opacity()],
                MotionTiming {
                    duration: Duration::from_millis(200),
                    ..Default::default()
                },
            )
            .unwrap();
        for ms in [100, 200] {
            scene.tick(start + Duration::from_millis(ms));
            assert_eq!(read(&mut scene), [true, true], "z={z} ms={ms} {id:?}");
        }
    }
}

#[test]
fn held_motion_uses_the_opaque_extent_after_a_viewport() {
    for scale in [1, 2] {
        for (radius, gap, vector, expected) in [
            (4., 1., true, true),
            (4., 2., true, false),
            (0., 1., true, false),
            (4., 1., false, false),
        ] {
            let mut s = Scene::new(260 * scale, 100 * scale, scale as f32).unwrap();
            let start = Instant::now();
            s.set_clock_time(Some(start));
            let h = s
                .append(
                    s.root(),
                    at(10., 50., 240., 36.),
                    Visual::Panel(Ink::Rgb(0xf5f5f5), radius),
                )
                .unwrap();
            let prefix = if vector {
                Visual::Vector(Vector::line([1., 1.], [16., 16.], 1., Ink::Rgb(0)).unwrap())
            } else {
                Visual::Panel(Ink::Rgb(0), 0.)
            };
            s.append(h, at(12., 8., 20., 20.), prefix).unwrap();
            let block = s
                .append(h, at(40., 8., 200. - gap, 20.), Visual::Empty)
                .unwrap();
            let label = s.append(block, at(0., 0., 160., 20.), text()).unwrap();
            s.render().unwrap();
            let initial = s.pixels().to_vec();
            assert!(!s.nodes[&label.1].gray_foreground);
            let time = MotionTiming {
                duration: Duration::from_millis(250),
                ..Default::default()
            };
            let shift = |y| MotionValue::Position([MotionLength::default(), MotionLength::px(y)]);
            let id = s
                .play_motion(
                    h,
                    &[
                        opacity(),
                        track(MotionProperty::Translate, shift(-36.), shift(0.)),
                    ],
                    time,
                )
                .unwrap();
            for ms in [100, 250, 400] {
                s.tick(start + Duration::from_millis(ms));
                s.render().unwrap();
                assert_eq!(
                    s.nodes[&label.1].gray_foreground, expected,
                    "{scale} {radius} {gap} {vector} {ms}"
                );
            }
            assert!(s.cancel_motion(id, MotionCancel::Restore));
            s.render().unwrap();
            assert!(!s.nodes[&label.1].gray_foreground);
            assert!(initial == s.pixels());
        }
    }
}

#[test]
fn opacity_chunk_uses_only_proven_solid_backings() {
    for scale in [1., 1.25, 1.5, 2.] {
        for backing in [0, 1, 2, 3] {
            let mut s = Scene::new(560, 180, scale).unwrap();
            let layer = s
                .append(s.root(), at(0., 0., 240., 66.), Visual::Empty)
                .unwrap();
            let mut labels = Vec::new();
            let mut overlays = Vec::new();
            for i in 0..2 {
                let row = s
                    .append(layer, at(0., i as f32 * 34., 240., 32.), Visual::Empty)
                    .unwrap();
                let visual = if backing & (1 << i) != 0 {
                    Visual::Panel(Ink::Rgb(0xf5f5f5), 4.)
                } else {
                    Visual::Empty
                };
                let base = s.append(row, at(0., 0., 240., 32.), visual).unwrap();
                let tint = s
                    .append(
                        base,
                        at(0., 0., 32., 32.),
                        Visual::Panel(Ink::Rgb(0xff0000), 0.),
                    )
                    .unwrap();
                let label = s.append(base, at(40., 6., 170., 20.), text()).unwrap();
                for h in [layer, row, base, tint, label] {
                    s.set_positioned_z_index(h, None).unwrap();
                    s.set_overflow_visible(h, true, true).unwrap();
                }
                s.set_positioned_paint(row, true).unwrap();
                s.set_positioned_paint(tint, true).unwrap();
                labels.push(label);
                overlays.push(tint);
            }
            s.play_motion(
                layer,
                &[opacity()],
                MotionTiming {
                    duration: Duration::ZERO,
                    fill: MotionFill::Both,
                    ..Default::default()
                },
            )
            .unwrap();
            for opacity in [1., 0., 0.5, 1.] {
                s.set_opacity(overlays[1], opacity).unwrap();
                s.render().unwrap();
                for (i, label) in labels.iter().enumerate() {
                    let lcd =
                        opacity < 1. && backing & (1 << i) != 0 && (scale < 1.5 || backing == 3);
                    assert_eq!(
                        !s.nodes[&label.1].gray_foreground, lcd,
                        "{scale}x backing {backing} alpha {opacity} row {i}"
                    );
                }
            }
        }
    }
}

#[test]
fn opacity_chunk_respects_clipped_native_focus_overflow() {
    for scale in [1., 2.] {
        let mut s = Scene::new(480, 180, scale).unwrap();
        let layer = s
            .append(s.root(), at(0., 0., 200., 32.), Visual::Empty)
            .unwrap();
        s.set_overflow_visible(layer, true, true).unwrap();
        let control = s
            .append(layer, at(0., 0., 32., 32.), Visual::Empty)
            .unwrap();
        s.control(control, "Visible bounds", Role::Radio(false))
            .unwrap();
        s.set_native_appearance(control, true).unwrap();
        s.set_opacity(control, 0.).unwrap();
        let row = s
            .append(s.root(), at(0., 34., 200., 32.), Visual::Empty)
            .unwrap();
        let label = s.append(row, at(32., 6., 160., 20.), text()).unwrap();
        s.set_positioned_paint(row, true).unwrap();
        s.play_motion(
            layer,
            &[opacity()],
            MotionTiming {
                duration: Duration::ZERO,
                fill: MotionFill::Both,
                ..Default::default()
            },
        )
        .unwrap();
        let check = |s: &mut Scene, gray| {
            s.render().unwrap();
            assert_eq!(s.nodes[&label.1].gray_foreground, gray);
        };
        check(&mut s, false);
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(control));
        check(&mut s, true);
        s.set_clip_children(layer, true).unwrap();
        check(&mut s, false);
        s.set_clip_children(layer, false).unwrap();
        check(&mut s, true);
        s.set_positioned_paint(row, false).unwrap();
        check(&mut s, false);
    }
}

#[test]
fn filled_opacity_contains_positioned_text_until_the_track_is_removed() {
    for scale in [1, 2] {
        let mut s = Scene::new(300 * scale, 100 * scale, scale as f32).unwrap();
        let start = Instant::now();
        s.set_clock_time(Some(start));
        let root = s.root();
        let earlier = s
            .append(
                root,
                at(0., 0., 30., 32.),
                Visual::Panel(Ink::Rgb(0xff0000), 0.),
            )
            .unwrap();
        let layer = s
            .append(root, at(0., 0., 240., 32.), Visual::Empty)
            .unwrap();
        let label = s.append(layer, at(32., 0., 190., 24.), text()).unwrap();
        let base = s
            .append(
                layer,
                at(0., 0., 30., 32.),
                Visual::Panel(Ink::Rgb(0x0000ff), 0.),
            )
            .unwrap();
        for h in [earlier, layer, label, base] {
            s.set_positioned_z_index(h, None).unwrap();
            s.set_overflow_visible(h, true, true).unwrap();
        }
        for h in [earlier, base] {
            s.control(h, "Swatch", Role::Button).unwrap();
        }
        s.set_positioned_paint(earlier, true).unwrap();
        s.set_positioned_paint(label, true).unwrap();
        let check = |s: &mut Scene, isolated: bool| {
            s.render().unwrap();
            let end = s.nodes[&layer.1].end;
            let index = s.list.iter().position(|d| d.node == label).unwrap();
            assert_eq!(index < end, isolated);
            assert_eq!(s.nodes[&label.1].gray_foreground, isolated);
            assert_eq!(
                s.hit_test(8, 8),
                Some(if isolated { base } else { earlier })
            );
            assert_eq!(
                s.pixels()[8 * 300 * scale as usize + 8],
                if isolated { 0x0000ff } else { 0xff0000 }
            );
        };
        check(&mut s, false);
        let initial = s.pixels().to_vec();
        let id = s
            .play_motion(
                layer,
                &[opacity()],
                MotionTiming {
                    duration: Duration::from_millis(100),
                    fill: MotionFill::Both,
                    ..Default::default()
                },
            )
            .unwrap();
        s.tick(start + Duration::from_millis(100));
        check(&mut s, true);
        assert!(s.cancel_motion(id, MotionCancel::Restore));
        check(&mut s, false);
        assert!(initial == s.pixels());
        for (fill, isolated) in [(MotionFill::Both, true), (MotionFill::None, false)] {
            let id = s
                .play_motion(
                    layer,
                    &[opacity()],
                    MotionTiming {
                        duration: Duration::ZERO,
                        fill,
                        ..Default::default()
                    },
                )
                .unwrap();
            check(&mut s, isolated);
            assert!(s.cancel_motion(id, MotionCancel::Restore));
            check(&mut s, false);
            assert!(initial == s.pixels());
        }
    }
}

#[test]
fn opacity_fill_respects_child_coverage_and_shadow_extent() {
    for (radius, spread, gray) in [(0., 0., false), (4., 0., true), (0., 4., true)] {
        let mut s = Scene::new(260, 100, 1.).unwrap();
        let start = Instant::now();
        s.set_clock_time(Some(start));
        let layer = s
            .append(s.root(), at(10., 10., 240., 44.), Visual::Empty)
            .unwrap();
        let child = s
            .append(
                layer,
                at(0., 0., 240., 44.),
                Visual::Panel(Ink::Rgb(0xffffff), radius),
            )
            .unwrap();
        if spread > 0. {
            s.set_box_shadows(
                child,
                &[Shadow {
                    spread,
                    color: Ink::Rgb(0),
                    ..Default::default()
                }],
            )
            .unwrap();
        }
        let label = s.append(child, at(12., 12., 200., 20.), text()).unwrap();
        let timing = MotionTiming {
            duration: Duration::from_millis(1),
            delay_ns: 200_000_000,
            fill: MotionFill::Both,
            ..Default::default()
        };
        let id = s.play_motion(layer, &[opacity()], timing).unwrap();
        s.tick(start + Duration::from_millis(201));
        s.render().unwrap();
        assert_eq!(s.nodes[&label.1].gray_foreground, gray);
        assert!(s.cancel_motion(id, MotionCancel::Restore));
        s.play_motion(
            layer,
            &[opacity()],
            MotionTiming {
                fill: MotionFill::None,
                ..timing
            },
        )
        .unwrap();
        s.tick(start + Duration::from_millis(500));
        s.render().unwrap();
        assert!(!s.nodes[&label.1].gray_foreground);
    }
}

#[test]
fn translated_text_rim_uses_the_motion_layer_without_a_static_hint() {
    for z in [1, 2] {
        let stripe = |hint, label: &str| {
            let mut s = Scene::new(260 * z, 100 * z, z as f32).unwrap();
            let start = Instant::now();
            s.set_clock_time(Some(start));
            let mut style = at(10., 50., 240., 36.);
            style.border = taffy::geometry::Rect::length(1.);
            let h = s
                .append(s.root(), style, Visual::Panel(Ink::Rgb(0xf5f5f5), 4.))
                .unwrap();
            s.set_decoration(
                h,
                Decoration {
                    border: Some(Ink::Rgb(0x666666)),
                    ..Default::default()
                },
            )
            .unwrap();
            s.set_compositing_hint(h, hint).unwrap();
            if !label.is_empty() {
                s.append(
                    h,
                    at(12., 8., 120., 20.),
                    Visual::Text(label.into(), 14., 400, Ink::Rgb(0)),
                )
                .unwrap();
            }
            let pos = |y| MotionValue::Position([MotionLength::default(), MotionLength::px(y)]);
            s.play_motion(
                h,
                &[
                    opacity(),
                    track(MotionProperty::Translate, pos(-36.), pos(0.)),
                ],
                MotionTiming {
                    duration: Duration::from_millis(250),
                    ..Default::default()
                },
            )
            .unwrap();
            let mut samples = Vec::new();
            for ms in [50, 100, 150, 200] {
                s.tick(start + Duration::from_millis(ms));
                s.render().unwrap();
                // Sample both straight edges outside of the text and corners.
                samples.extend(
                    s.pixels()
                        .chunks_exact(260 * z as usize)
                        .map(|row| row[220 * z as usize]),
                );
            }
            samples
        };
        let animated = stripe(false, "Text");
        assert!(
            animated == stripe(true, "Text"),
            "independent layer at scale {z}"
        );
        let plain = stripe(false, "");
        assert_eq!(plain, stripe(false, " "));
        assert_ne!(animated, plain);
    }
}

#[test]
fn moving_shadow_text_uses_the_destination_glyph_phase() {
    for z in [1, 2] {
        let draw = |offset: f32, depth: bool, shadow: bool, hint: bool, text: &str| {
            let mut s = Scene::new(192 * z, 80 * z, z as f32).unwrap();
            let start = Instant::now();
            s.set_clock_time(Some(start));
            let layer = s
                .append(
                    s.root(),
                    at(12., 8., 168., 64.),
                    Visual::Panel(Ink::Rgb(0xffffff), 0.),
                )
                .unwrap();
            if shadow {
                s.set_box_shadows(
                    layer,
                    &[Shadow {
                        x: 0.,
                        y: 2.,
                        blur: 8.,
                        spread: 0.,
                        color: Ink::Rgba(0x00000044),
                    }],
                )
                .unwrap();
            }
            s.set_compositing_hint(layer, hint).unwrap();
            s.append(
                layer,
                at(8., 40., 142., 8.),
                Visual::Panel(Ink::Rgb(0x333333), 0.),
            )
            .unwrap();
            if !text.is_empty() {
                s.append(
                    layer,
                    at(77.90625 + offset, 12., 72., 20.),
                    Visual::Text(text.into(), 14., 600, Ink::Rgb(0x242424)),
                )
                .unwrap();
            }
            let op = |x| {
                let lengths = [MotionLength::px(x), MotionLength::default()];
                MotionValue::Transform(std::vec![if depth {
                    MotionTransform::Translate3d(lengths)
                } else {
                    MotionTransform::Translate(lengths)
                }])
            };
            let transform = track(MotionProperty::Transform, op(-9.375 - offset), op(-offset));
            s.play_motion(
                layer,
                &[opacity(), transform],
                MotionTiming {
                    duration: Duration::from_millis(250),
                    ..Default::default()
                },
            )
            .unwrap();
            s.tick(start + Duration::from_millis(125));
            s.render().unwrap();
            let crop = |x, y, w, h| {
                s.pixels()
                    .chunks_exact((192 * z) as usize)
                    .skip((y * z) as usize)
                    .take((h * z) as usize)
                    .flat_map(|row| {
                        row[(x * z) as usize..((x + w) * z) as usize]
                            .iter()
                            .copied()
                    })
                    .collect::<Vec<_>>()
            };
            (crop(72, 16, 88, 32), crop(10, 52, 11, 3))
        };
        for depth in [true, false] {
            let a = draw(0., depth, true, false, "Time");
            let b = draw(0.25, depth, true, false, "Time");
            let no_text = draw(0., depth, true, false, "");
            let space = draw(0., depth, true, false, " ");
            let hint = draw(0., depth, true, true, "Time");
            let flat = draw(0., depth, false, false, "Time");
            // The label moves a quarter logical pixel within the group;
            // the group's translation moves by the opposite amount.
            assert!(a.0 == b.0, "scale {z}, depth {depth}");
            assert!(a.0 != no_text.0);
            assert!(space == no_text);
            assert_eq!(hint.1, no_text.1);
            assert!(hint.0 == flat.0);
            assert!(flat.0 != a.0);
        }
    }
}

#[test]
fn translating_fade_blends_coverage_and_opacity_before_rounding() {
    // Reference is a moving opaque fill and stroke on two fixed backdrops.
    // Assert the leading device sample and a fully covered interior sample.
    for (backdrop, fill, edge, expected) in [
        (
            0xfff9f5,
            0xfdf3f4,
            0xeeacb2,
            [[0xfdf0ecu32, 0xfff8f5], [0xfce9e8, 0xfff8f5]],
        ),
        (
            0x4a1e04,
            0x3b0509,
            0xc50f1f,
            [[0x5a1c07, 0x471905], [0x621b09, 0x471905]],
        ),
    ] {
        for z in [1, 2] {
            for horizontal in [false, true] {
                let mut scene = Scene::new(128 * z, 128 * z, z as f32).unwrap();
                let start = Instant::now();
                scene.set_clock_time(Some(start));
                scene
                    .append(
                        scene.root(),
                        at(0., 0., 128., 128.),
                        Visual::Panel(Ink::Rgb(backdrop), 0.),
                    )
                    .unwrap();
                let mut style = at(64., 64., 36., 36.);
                style.border = taffy::geometry::Rect::length(1.);
                let h = scene
                    .append(scene.root(), style, Visual::Panel(Ink::Rgb(fill), 4.))
                    .unwrap();
                scene
                    .set_decoration(
                        h,
                        Decoration {
                            border: Some(Ink::Rgb(edge)),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                scene
                    .append(
                        h,
                        at(12., 12., 16., 16.),
                        Visual::Text("A".into(), 14., 400, Ink::Rgb(0)),
                    )
                    .unwrap();
                let mut from = [MotionLength::default(); 2];
                let axis = usize::from(!horizontal);
                from[axis] = MotionLength::px(-36.);
                let motion = track(
                    MotionProperty::Translate,
                    MotionValue::Position(from),
                    MotionValue::Position([MotionLength::default(); 2]),
                );
                scene
                    .play_motion(
                        h,
                        &[opacity(), motion],
                        MotionTiming {
                            duration: Duration::from_millis(250),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                scene.tick(start + Duration::from_millis(50));
                scene.render().unwrap();
                for (inset, rgb) in [0.5, 5.].into_iter().zip(expected[z as usize - 1]) {
                    let mut point = [70 * z; 2];
                    point[axis] = ((35.2 + inset) * z as f32).floor() as u32;
                    let sample = scene.pixels()[(point[1] * 128 * z + point[0]) as usize];
                    for shift in [0, 8, 16] {
                        assert!(
                            ((sample >> shift) & 255u32).abs_diff((rgb >> shift) & 255u32) <= 1,
                            "{z} {horizontal} {inset} {sample:x} {rgb:x}"
                        );
                    }
                }
            }
        }
    }
}
