#![cfg(feature = "ui")]
use ruvis::ui::{
    canvas::{Brush, CanvasSubmission},
    taffy::prelude::*,
    *,
};

fn place(left: f32, top: f32, w: f32, h: f32) -> Style {
    Style {
        position: Position::Absolute,
        inset: Rect {
            left: length(left),
            top: length(top),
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

fn compare_full(scene: &mut Scene) {
    let partial = scene.pixels().to_vec();
    scene.trim_window_caches();
    assert_eq!(scene.render_cache_bytes(), 0);
    scene.render().unwrap();
    let changed = scene
        .pixels()
        .iter()
        .zip(&partial)
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(changed, 0);
}

#[test]
fn rounded_edge_replays_identically_when_an_unrelated_layer_is_isolated() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(240, 140, scale).unwrap();
        let mut style = place(4., 5., 60., 32.);
        style.border = Rect::length(1.);
        let panel = s
            .append(s.root(), style, Visual::Panel(Ink::Rgba(0x89442280), 12.))
            .unwrap();
        s.set_decoration(
            panel,
            Decoration {
                border: Some(Ink::Rgba(0x23145780)),
                ..Default::default()
            },
        )
        .unwrap();
        let group = s
            .append(
                s.root(),
                place(80., 4., 10., 10.),
                Visual::Panel(Ink::Rgb(0), 0.),
            )
            .unwrap();
        s.render().unwrap();
        let expected = s.pixels().to_vec();
        s.set_opacity(group, 0.5).unwrap();
        s.trim_window_caches();
        s.render().unwrap();
        let changed = expected
            .iter()
            .zip(s.pixels())
            .enumerate()
            .filter(|(i, (a, b))| i % 240 < (72. * scale) as usize && a != b)
            .count();
        assert_eq!(changed, 0, "panel at scale {scale}");
    }
}

#[test]
fn restored_rounded_border_matches_full_replay_at_multiple_densities() {
    for scale in [1., 1.25, 2.] {
        let mut scene = Scene::new(320, 240, scale).unwrap();
        let h = scene
            .append(
                scene.root(),
                Style {
                    border: Rect::length(2.),
                    ..place(12., 16., 112., 36.)
                },
                Visual::Text(String::new(), 16., 400, Ink::Rgb(0)),
            )
            .unwrap();
        scene
            .set_decoration(
                h,
                Decoration {
                    border: Some(Ink::Rgb(0x008000)),
                    radii: [5.; 4],
                    ..Default::default()
                },
            )
            .unwrap();
        scene.render().unwrap();
        let original = scene.pixels().to_vec();
        for translate in [[4.25, 1.25], [-0.25, 2.5], [0., 0.]] {
            scene
                .set_transform(
                    h,
                    Affine {
                        translate,
                        ..Default::default()
                    },
                )
                .unwrap();
            scene.render().unwrap();
            compare_full(&mut scene);
        }
        assert!(scene.pixels() == original);
    }
}

#[test]
fn retained_gradient_replays_with_current_theme_and_releases_under_pressure() {
    for scale in [1., 1.25, 2.] {
        let mut scene = Scene::new(192, 128, scale).unwrap();
        let h = scene
            .append(
                scene.root(),
                place(4., 5., 70., 40.),
                Visual::Panel(Ink::Rgb(0), 6.),
            )
            .unwrap();
        scene
            .set_gradient(
                h,
                Some(LinearGradient {
                    start: [0., 0.],
                    end: [1., 1.],
                    from: Ink::Accent,
                    to: Ink::Rgb(0x224466),
                }),
            )
            .unwrap();
        scene.set_render_cache_budget(256 * 1024);
        let draw = |scene: &mut Scene, accent: u32| {
            scene.apply(vec![Change::Accent(accent)]).unwrap();
            let stats = scene.render().unwrap();
            assert!(scene.render_cache_bytes() <= 256 * 1024);
            (stats.gradient_hits, stats.gradient_builds)
        };
        assert_eq!(draw(&mut scene, 0x000088), (0, 1));
        let original = scene.pixels().to_vec();
        assert_eq!(draw(&mut scene, 0x880000), (0, 1));
        assert_ne!(original[32 * 192 + 32], scene.pixels()[32 * 192 + 32]);
        assert_eq!(draw(&mut scene, 0x000088), (1, 0));
        assert!(original == scene.pixels());
        compare_full(&mut scene);
        scene.set_render_cache_budget(0);
        assert_eq!(scene.render_cache_bytes(), 0);
        assert_eq!(draw(&mut scene, 0x880000), (0, 1));
        assert_eq!(scene.render_cache_bytes(), 0);
    }
}

#[test]
fn recorded_destination_out_cannot_erase_the_parent() {
    for scale in [1., 1.25, 2.] {
        let mut scene = Scene::new(96, 64, scale).unwrap();
        scene
            .apply(vec![Change::Visual(
                scene.root(),
                Visual::Panel(Ink::Rgb(0x112233), 0.),
            )])
            .unwrap();
        let h = scene
            .append(scene.root(), place(8., 8., 48., 32.), Visual::Empty)
            .unwrap();
        // Canvas2D uses backing pixels. Match the device extent of the leaf.
        let mut canvas = Canvas2D::accelerated((48. * scale) as u32, (32. * scale) as u32).unwrap();
        canvas.state.fill = Brush::Solid([40, 120, 200, 255]);
        canvas.fill_rect([0., 0., 48. * scale, 32. * scale]);
        canvas.clear_rect([4. * scale, 4. * scale, 8. * scale, 8. * scale]);
        assert!(matches!(
            canvas.sync(&mut scene, h).unwrap(),
            CanvasSubmission::Paths(_)
        ));
        scene.render().unwrap();
        let rgb = |x: usize, y: usize| {
            let at = |n: usize| (n as f32 * scale).floor() as usize;
            scene.pixels()[at(y) * 96 + at(x)] & 0xffffff
        };
        assert_eq!(rgb(2, 2), 0x112233);
        assert_eq!(rgb(13, 13), 0x112233);
        assert_eq!(rgb(10, 10), 0x2878c8);
        compare_full(&mut scene);
    }
}

#[test]
fn export_matte_never_changes_canvas_or_later_lossless_export() {
    use ruvis::ui::canvas::Encoding;
    let mut c = Canvas2D::new(16, 16).unwrap();
    c.state.fill = Brush::Solid([255, 0, 0, 128]);
    c.fill_rect([0., 0., 16., 16.]);
    let before = c.get_image_data([0, 0], c.size()).unwrap();
    for quality in [0, 101] {
        assert!(
            c.encode(Encoding::Jpeg {
                quality,
                matte: [0; 3]
            })
            .is_err()
        );
    }
    let mut dst = Canvas2D::new(16, 16).unwrap();
    for matte in [[0, 255, 0], [0, 0, 255]] {
        let bytes = c
            .encode(Encoding::Jpeg {
                quality: 100,
                matte,
            })
            .unwrap();
        dst.reset();
        dst.draw_image_at(&Image::decode(&bytes).unwrap(), [0., 0.])
            .unwrap();
        let rgba = dst.get_image_data([1, 1], [1, 1]).unwrap();
        assert_eq!(rgba[3], 255);
        assert!(rgba[0].abs_diff(128) <= 2);
        for i in 1..=2 {
            assert!(rgba[i].abs_diff(matte[i] / 2) <= 2);
        }
    }
    for encoding in [Encoding::Png, Encoding::WebP] {
        if matches!(encoding, Encoding::WebP) && !cfg!(feature = "webp") {
            assert!(matches!(c.encode(encoding), Err(Error::Image)));
            continue;
        }
        let bytes = c.encode(encoding).unwrap();
        dst.reset();
        dst.draw_image_at(&Image::decode(&bytes).unwrap(), [0., 0.])
            .unwrap();
        assert_eq!(dst.get_image_data([0, 0], dst.size()).unwrap(), before);
    }
    assert_eq!(c.get_image_data([0, 0], c.size()).unwrap(), before);
}

#[test]
fn stroke_caps_and_dashes_use_the_painted_geometry_for_hit_tests() {
    use ruvis::ui::canvas::LineCap;
    for (cap, covers_begin) in [
        (LineCap::Butt, false),
        (LineCap::Round, true),
        (LineCap::Square, true),
    ] {
        let mut canvas = Canvas2D::new(96, 48).unwrap();
        canvas.state.line.width = 8.;
        canvas.state.line.line_cap = cap;
        canvas.set_line_dash(&[16., 16.], 0.).unwrap();
        canvas.move_to(12., 20.);
        canvas.line_to(80., 20.);
        canvas.stroke();
        for (x, y, covered) in [
            (10, 20, covers_begin),
            (15, 20, true),
            (36, 20, false),
            (52, 18, true),
            (52, 26, false),
        ] {
            assert_eq!(
                canvas.is_point_in_stroke([x as f32 + 0.5, y as f32 + 0.5]),
                covered
            );
            assert_eq!(
                canvas.premultiplied_pixels()[(y * 96 + x) * 4 + 3] == 255,
                covered
            );
        }
    }
}

#[test]
fn sibling_text_shadows_do_not_cast_an_extra_shadow() {
    for scale in [1., 1.25, 2.] {
        let mut scene = Scene::new(480, 100, scale).unwrap();
        let node = scene
            .append(
                scene.root(),
                place(0., 0., 230., 48.),
                Visual::Text("A".into(), 18., 400, Ink::Rgb(0)),
            )
            .unwrap();
        let shadow = Shadow {
            x: 60.,
            color: Ink::Rgb(0x1268a4),
            ..Default::default()
        };
        scene
            .set_text_shadows(node, &[shadow, Shadow { x: 100., ..shadow }])
            .unwrap();
        scene.render().unwrap();
        let has_ink = |x: f32| {
            let start = (x * scale) as usize;
            let end = ((x + 30.) * scale) as usize;
            scene
                .pixels()
                .chunks_exact(480)
                .any(|row| row[start..end].iter().any(|&v| v != 0xffffff))
        };
        assert!(has_ink(60.) && has_ink(100.));
        assert!(!has_ink(160.));
        compare_full(&mut scene);
    }
}

#[test]
fn overlapping_group_is_faded_once_over_opaque_content() {
    for scale in [1., 1.25, 2.] {
        let mut scene = Scene::new(192, 112, scale).unwrap();
        let parent = scene
            .append(scene.root(), place(4., 4., 76., 42.), Visual::Empty)
            .unwrap();
        scene
            .append(
                parent,
                place(0., 0., 44., 40.),
                Visual::Panel(Ink::Rgb(0xff0000), 0.),
            )
            .unwrap();
        scene
            .append(
                parent,
                place(20., 0., 44., 40.),
                Visual::Panel(Ink::Rgb(0x0000ff), 0.),
            )
            .unwrap();
        for (opacity, left, overlap) in [
            (0.5, 0xff7f7f, 0x7f7fff),
            (1., 0xff0000, 0x0000ff),
            (0., 0xffffff, 0xffffff),
        ] {
            scene.set_opacity(parent, opacity).unwrap();
            scene.render().unwrap();
            let at = |x: f32| scene.pixels()[192 * (16. * scale) as usize + (x * scale) as usize];
            assert_eq!(at(8.), left);
            assert_eq!(at(32.), overlap);
            assert_eq!(at(52.), overlap);
            compare_full(&mut scene);
        }
    }
}

#[test]
fn dash_phase_and_saved_state_follow_skia_at_multiple_densities() {
    use ruvis::ui::canvas::StrokeDash;
    use skia_safe as sk;
    for (intervals, offset) in [
        (vec![], 0.),
        (vec![1.], 0.),
        (vec![0., 0.], 0.),
        (vec![1., -1.], 0.),
        (vec![f32::MAX; 2], 0.),
        (vec![2., 1.], f32::NAN),
    ] {
        assert!(StrokeDash::new(intervals, offset).is_none());
    }
    for scale in [1, 2] {
        for phase in [-7., 0., 4., 37.] {
            let width = 96 * scale;
            let height = 32 * scale;
            let mut c = Canvas2D::new(width, height).unwrap();
            let k = scale as f32;
            c.scale(k, k);
            c.state.line.width = 4.;
            c.set_line_dash(&[6., 4., 2.], phase).unwrap();
            c.save();
            c.set_line_dash(&[], 0.).unwrap();
            c.restore();
            c.move_to(4., 16.);
            c.line_to(92., 16.);
            c.stroke();

            let mut reference =
                sk::surfaces::raster_n32_premul((width as i32, height as i32)).unwrap();
            let target = reference.canvas();
            target.clear(sk::Color::TRANSPARENT);
            target.scale((k, k));
            let mut ink = sk::Paint::default();
            ink.set_style(sk::PaintStyle::Stroke)
                .set_stroke_width(4.)
                .set_anti_alias(true)
                .set_path_effect(sk::PathEffect::dash(&[6., 4., 2., 6., 4., 2.], phase).unwrap());
            target.draw_line((4., 16.), (92., 16.), &ink);
            let mut pixels = vec![0; (width * height * 4) as usize];
            let info = sk::ImageInfo::new(
                (width as i32, height as i32),
                sk::ColorType::RGBA8888,
                sk::AlphaType::Premul,
                None,
            );
            assert!(reference.read_pixels(&info, &mut pixels, info.min_row_bytes(), (0, 0)));
            let different = pixels
                .iter()
                .zip(c.premultiplied_pixels())
                .filter(|(a, b)| a != b)
                .count();
            assert_eq!(different, 0, "phase={phase}, density={scale}");
        }
    }
}

#[test]
fn local_recording_patch_keeps_clips_and_rejects_mixed_invalidations() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(560, 160, scale).unwrap();
        let parent = s
            .append(
                s.root(),
                place(4., 3., 244., 64.),
                Visual::Panel(Ink::Rgb(0x121314), 8.),
            )
            .unwrap();
        s.set_clip_children(parent, true).unwrap();
        s.set_overflow_visible(parent, false, false).unwrap();
        let mut panels = Vec::new();
        for i in 0..40 {
            let x = (i % 10) as f32 * 24.;
            let y = (i / 10) as f32 * 16.;
            panels.push(
                s.append(
                    parent,
                    place(x, y, 24., 16.),
                    Visual::Panel(Ink::Rgb(0x325a8f), 3.),
                )
                .unwrap(),
            );
        }
        let text = |v: &str| Visual::Text(v.into(), 11., 400, Ink::Rgb(0xffffff));
        let h = s
            .append(parent, place(2., 0., 23., 16.), text("A"))
            .unwrap();
        s.render().unwrap();
        let before = s.pixels().to_vec();
        s.apply(vec![
            Change::Visual(h, text("B")),
            Change::Visual(panels[0], Visual::Panel(Ink::Rgb(0xff00), 3.)),
        ])
        .unwrap();
        let st = s.render().unwrap();
        assert!(st.retained_keys >= 39, "{}", st.retained_keys);
        assert_ne!(s.pixels(), before);
        compare_full(&mut s);

        // A subsequent geometry change invalidates the old recording slots.
        s.apply(vec![
            Change::Visual(h, text("C")),
            Change::Layout(panels[1], Box::new(place(1., 1., 30., 20.))),
        ])
        .unwrap();
        assert_eq!(s.render().unwrap().retained_keys, 0);
        compare_full(&mut s);
        s.apply(vec![Change::Visual(
            panels[1],
            Visual::Panel(Ink::Rgb(0), 3.),
        )])
        .unwrap();
        s.set_opacity(parent, 0.45).unwrap();
        assert_eq!(s.render().unwrap().retained_keys, 0);
        compare_full(&mut s);
        s.set_opacity(parent, 1.).unwrap();
        s.render().unwrap();
        s.set_render_cache_budget(0);
        s.apply(vec![Change::Visual(h, text("D"))]).unwrap();
        assert_eq!(s.render().unwrap().retained_keys, 0);
        compare_full(&mut s);
    }
}

#[test]
fn batched_labels_and_panels_keep_verified_geometry_and_draw_order() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(840, 520, scale).unwrap();
        let mut changes = Vec::new();
        let text = |v: &str| Visual::Text(v.into(), 11., 400, Ink::Rgb(0x332211));
        for i in 0..120 {
            let x = (i % 10) as f32 * 40.;
            let y = (i / 10) as f32 * 20.;
            let p = s
                .append(
                    s.root(),
                    place(x, y, 40., 20.),
                    Visual::Panel(Ink::Rgb(0xaabbcc), 4.),
                )
                .unwrap();
            let h = s.append(p, place(0., 0., 18., 16.), text("A")).unwrap();
            s.append(
                p,
                place(22., 2., 12., 12.),
                Visual::Panel(Ink::Rgb(0x231441), 1.),
            )
            .unwrap();
            changes.push(Change::Visual(p, Visual::Panel(Ink::Rgb(0xfdfdfd), 4.)));
            changes.push(Change::Visual(h, text("B")));
            if i % 3 == 0 {
                changes.push(Change::Visual(h, text("C")));
            }
        }
        s.render().unwrap();
        let before = s.pixels().to_vec();
        s.apply(changes).unwrap();
        let st = s.render().unwrap();
        assert_ne!(s.pixels(), before);
        assert_eq!(st.layout_passes, 0);
        assert!(st.retained_keys >= 120, "{} keys reused", st.retained_keys);
        compare_full(&mut s);
    }
}

#[test]
fn non_native_pointer_feedback_preserves_unrelated_recordings() {
    let mut s = Scene::new(480, 180, 1.).unwrap();
    let fill = |c| Visual::Panel(Ink::Rgb(c), 4.);
    let h = s
        .append(s.root(), place(1., 1., 64., 24.), fill(0xaabbcc))
        .unwrap();
    s.control(h, "Action", Role::Button).unwrap();
    s.set_native_appearance(h, false).unwrap();
    for i in 0..32 {
        s.append(
            s.root(),
            place((i % 8) as f32 * 40., 32. + (i / 8) as f32 * 24., 36., 22.),
            fill(0xfedcba),
        )
        .unwrap();
    }
    s.render().unwrap();
    let initial = s.pixels().to_vec();
    for (event, color) in [
        (Input::Down(12, 12), 0xdcbaba),
        (Input::Up(12, 12), 0xaabbcc),
    ] {
        s.dispatch(event);
        s.apply(vec![Change::Visual(h, fill(color))]).unwrap();
        let st = s.render().unwrap();
        assert_eq!(st.retained_keys, 32);
        compare_full(&mut s);
    }
    assert_eq!(initial, s.pixels());
    s.set_focus_ring(h, true).unwrap();
    s.dispatch(Input::Focus(h));
    assert_eq!(s.render().unwrap().retained_keys, 0);
    compare_full(&mut s);
}

#[test]
fn css_radii_share_solid_storage_and_ink_updates_reuse_other_commands() {
    let mut s = Scene::new(360, 280, 1.25).unwrap();
    let mut updates = Vec::new();
    let mut labels = Vec::new();
    for i in 0..64 {
        let x = (i % 8) as f32 * 34.;
        let y = (i / 8) as f32 * 22.;
        let h = s
            .append(
                s.root(),
                place(x, y, 32., 20.),
                Visual::Panel(Ink::Rgb(0x283342), 0.),
            )
            .unwrap();
        let title = s
            .append(
                h,
                place(3., 3., 20., 14.),
                Visual::Text("I".into(), 11., 400, Ink::Rgb(0xffffff)),
            )
            .unwrap();
        s.set_typography(
            title,
            Typography {
                letter_spacing: 1.,
                ..Default::default()
            },
        )
        .unwrap();
        updates.push(h);
        labels.push(Change::Visual(
            title,
            Visual::Text("I".into(), 11., 400, Ink::Rgb(0x33ccff)),
        ));
    }
    s.render().unwrap();
    let storage = s.render_cache_bytes();
    for h in updates {
        s.set_decoration(
            h,
            Decoration {
                radii: [1., 2., 3., 4.],
                ..Default::default()
            },
        )
        .unwrap();
    }
    s.render().unwrap();
    let old = s.pixels().to_vec();
    assert_eq!(storage, s.render_cache_bytes());
    s.apply(labels).unwrap();
    let st = s.render().unwrap();
    assert_eq!(st.retained_keys, 64);
    assert_ne!(s.pixels(), old);
    compare_full(&mut s);
}

#[test]
fn variable_canvas_text_submits_real_runs_or_explicit_images() {
    use drawing::{Paint, PaintSource};
    for masks in [false, true] {
        let mut scene = Scene::new(192, 96, 1.).unwrap();
        let host = scene
            .append(scene.root(), place(0., 0., 192., 96.), Visual::Empty)
            .unwrap();
        let mut drawing = Drawing::new();
        drawing
            .register_font(
                "Inter Variable",
                &ruvis::ui::Typeface::from_bytes(
                    include_bytes!("../../../tools/settings/InterVariable.ttf").to_vec(),
                )
                .unwrap(),
            )
            .unwrap();
        for (id, stroke) in [(1, false), (2, true)] {
            let mut item = Paint::new(PaintSource::Text(
                "Vector 42".into(),
                [12.25, id as f32 * 36.],
                stroke,
            ));
            item.state.font.families = vec!["Inter Variable".into()];
            item.state.font.size = 18.;
            item.state.font.weight = 550;
            item.state.text_masks = masks;
            drawing.set_paint(id, item).unwrap();
        }
        let frame = drawing
            .sync_paths(&mut scene, host, [192, 96], Camera::default())
            .unwrap();
        assert_eq!(frame.bitmap_tiles, 0);
        assert_eq!(
            [frame.glyph_runs, frame.image_ops],
            if masks { [0, 2] } else { [2, 0] }
        );
        scene.render().unwrap();
        let clear = scene.pixels()[0];
        for half in scene.pixels().chunks_exact(192 * 48) {
            assert!(half.iter().filter(|&&v| v != clear).count() > 80);
        }
        compare_full(&mut scene);
    }
}

#[test]
fn blurred_inset_preserves_the_interior_at_each_scale() {
    for (scale, radius) in [
        (1., 0.),
        (1., 8.),
        (1.25, 0.),
        (1.25, 8.),
        (2., 0.),
        (2., 8.),
    ] {
        let mut scene = Scene::new(320, 200, scale).unwrap();
        let panel = scene
            .append(
                scene.root(),
                place(8., 8., 120., 64.),
                Visual::Panel(Ink::Rgb(0x4080cc), radius),
            )
            .unwrap();
        scene
            .set_inset_shadow_layers(
                panel,
                &[Shadow {
                    x: 2.,
                    y: -1.,
                    spread: 2.,
                    blur: 4.,
                    color: Ink::Rgb(0),
                }],
            )
            .unwrap();
        scene.render().unwrap();
        let center = (40. * scale) as usize * 320 + (68. * scale) as usize;
        let edge = (40. * scale) as usize * 320 + (9. * scale) as usize;
        assert_eq!(scene.pixels()[center] & 0xffffff, 0x4080cc);
        assert!(scene.pixels()[edge] & 0xff < 0xcc);
        compare_full(&mut scene);
        scene.set_inset_shadow_layers(panel, &[]).unwrap();
        scene.render().unwrap();
        assert_eq!(scene.pixels()[edge] & 0xffffff, 0x4080cc);
        compare_full(&mut scene);
    }
}

#[test]
fn dense_replay_keeps_fractional_curves_and_text_on_the_same_pixels() {
    for scale in [1., 1.25, 2.] {
        let mut scene = Scene::new((512. * scale) as u32, (576. * scale) as u32, scale).unwrap();
        let mut edits = Vec::new();
        for row in 0..36 {
            for col in 0..32 {
                let x = (col * 16) as f32;
                let y = (row * 16) as f32;
                for (dy, radius) in [(0., 1.5), (9., 2.75)] {
                    let block = scene
                        .append(
                            scene.root(),
                            place(x + 0.25, y + dy, 15., 6.),
                            Visual::Panel(Ink::Rgba(0x723470a1), radius),
                        )
                        .unwrap();
                    edits.push(Change::Visual(
                        block,
                        Visual::Panel(Ink::Rgba(0x45834a8e), radius),
                    ));
                }
                let label = scene
                    .append(
                        scene.root(),
                        place(x, y, 15., 16.),
                        Visual::Text("é".into(), 11., 400, Ink::Rgb(0)),
                    )
                    .unwrap();
                edits.push(Change::Visual(
                    label,
                    Visual::Text("A".into(), 11., 400, Ink::Rgb(0x19253a)),
                ));
            }
        }
        scene.render().unwrap();
        scene.apply(edits).unwrap();
        let stats = scene.render().unwrap();
        assert_eq!(stats.layout_passes, 0);
        assert_eq!(stats.skia_draws, [2304, 1152]);
        compare_full(&mut scene);
    }
}
