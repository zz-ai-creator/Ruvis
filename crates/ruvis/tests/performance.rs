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

#[test]
fn layout_breakdown_is_observational() {
    let run = |timing| {
        let mut s = Scene::new(300, 150, 1.).unwrap();
        s.trace(128);
        s.set_render_timing(timing);
        for _ in 0..2 {
            s.append(
                s.root(),
                Style::default(),
                Visual::Text("Repeated".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        }
        let f = s.render().unwrap();
        if timing {
            assert_eq!(f.layout_passes, 1);
            assert_eq!(f.collected, 3);
            assert!(f.metric_hits > 0);
            assert_eq!(f.metric_misses, 1);
            assert_eq!(f.shape_calls, 1);
            assert!(f.compute_time >= f.text_layout_time);
        } else {
            assert_eq!(f.layout_passes, 0);
        }
        assert_eq!(s.render().unwrap().collected, 0);
        let seq = s.records().map(|r| r.sequence).collect::<Vec<_>>();
        assert!(seq.windows(2).all(|p| p[0] + 1 == p[1]));
        (s.pixels().to_vec(), seq, s.hit_test(1, 1).is_some())
    };
    assert_eq!(run(false), run(true));
}

#[test]
fn timing_is_optional_and_nested_without_changing_pixels() {
    let mut s = Scene::new(220, 80, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style::default(),
            Visual::Text("Sample".into(), 14., 400, Ink::Rgb(0)),
        )
        .unwrap();
    let initial = s.render().unwrap();
    assert!(
        [
            initial.layout_time,
            initial.paint_time,
            initial.text_layout_time,
            initial.text_paint_time
        ]
        .into_iter()
        .all(|t| t.is_zero())
    );
    let pixels = s.pixels().to_vec();
    s.set_render_timing(true);
    for label in ["Next", "Sample"] {
        s.apply(vec![Change::Visual(
            h,
            Visual::Text(label.into(), 14., 400, Ink::Rgb(0)),
        )])
        .unwrap();
        let stats = s.render().unwrap();
        assert!(stats.text_layout_time <= stats.layout_time);
        assert!(stats.text_paint_time <= stats.paint_time);
        assert!(stats.measurements > 0 && stats.painted > 0);
    }
    assert_eq!(pixels, s.pixels());
    assert_eq!(s.render().unwrap().paint_time, std::time::Duration::ZERO);
}

#[test]
fn opaque_spans_match_scalar_edges_after_damage_and_resize() {
    use ruvis::ui::{Decoration, Input, Role};
    let mut s = Scene::new(200, 70, 1.).unwrap();
    let mut row = tile(-3.);
    row.size = Size {
        width: length(192.),
        height: length(32.),
    };
    row.border = Rect::length(1.);
    let h = s
        .append(s.root(), row, Visual::Panel(Ink::Accent, 0.))
        .unwrap();
    s.control(h, "Open", Role::Button).unwrap();
    s.append(
        s.root(),
        tile(90.),
        Visual::Panel(Ink::Rgba(0x10203080), 3.),
    )
    .unwrap();
    for scale in [1., 1.25, 2., 0.75] {
        s.resize((200. * scale) as u32, (70. * scale) as u32, scale)
            .unwrap();
        for r in [0., 0.75, 4., 18., 1000.] {
            let border = Ink::Rgb(0x345678);
            s.set_border_colors(h, None).unwrap();
            s.set_decoration(
                h,
                Decoration {
                    border: Some(border),
                    radii: [r; 4],
                    shadow: None,
                },
            )
            .unwrap();
            s.apply(vec![Change::Accent(if r < 1. {
                0x005599
            } else {
                0x992211
            })])
            .unwrap();
            if r > 4. {
                s.dispatch(Input::Focus(h));
            }
            s.render().unwrap();
            let pixels = s.pixels().to_vec();
            s.set_border_colors(h, Some([border; 4])).unwrap();
            s.apply(vec![
                Change::Visual(s.root(), panel(1)),
                Change::Visual(s.root(), Visual::Empty),
            ])
            .unwrap();
            s.render().unwrap();
            assert!(s.pixels() == pixels, "scale {scale}, radius {r}");
        }
    }
}

#[test]
fn paint_only_changes_do_not_walk_the_scene() {
    use ruvis::ui::Decoration;
    let mut s = Scene::new(192, 80, 1.).unwrap();
    s.set_render_timing(true);
    let mut style = tile(8.);
    style.border = length(1.);
    let h = s.append(s.root(), style, panel(0xeeeeee)).unwrap();
    s.render().unwrap();
    for phase in 0..4 {
        let before = s.pixels().to_vec();
        match phase {
            0 => s.set_decoration(
                h,
                Decoration {
                    border: Some(Ink::Rgb(0xff)),
                    ..Default::default()
                },
            ),
            1 => s.set_border_colors(h, Some([Ink::Rgb(0xff0000); 4])),
            2 => s.set_inset_shadow(h, Some((3., Ink::Rgb(0x007700)))),
            _ => s.set_opacity(h, 0.6),
        }
        .unwrap();
        let report = s.render().unwrap();
        assert!(s.pixels() != before);
        assert_eq!(
            (report.collected, report.layout_passes, report.measurements),
            (0, 0, 0),
            "phase {phase}"
        );
        let partial = s.pixels().to_vec();
        s.apply(vec![
            Change::Visual(s.root(), panel(1)),
            Change::Visual(s.root(), Visual::Empty),
        ])
        .unwrap();
        s.render().unwrap();
        assert!(partial == s.pixels());
    }
    s.set_paint_only_updates(false);
    s.set_opacity(h, 1.).unwrap();
    assert!(s.render().unwrap().collected > 0);
    s.set_paint_only_updates(true);
    s.set_outer_outline(h, Some((2., Ink::Rgb(0)))).unwrap();
    assert!(s.render().unwrap().collected > 0);
}

#[test]
fn repeated_panel_scroll_style_preserves_paint_only_invalidation() {
    let mut s = Scene::new(192, 80, 1.).unwrap();
    s.set_render_timing(true);
    let h = s.append(s.root(), tile(8.), panel(0xeeeeee)).unwrap();
    s.render().unwrap();
    for (x, y, bars) in [
        (false, false, false),
        (true, false, false),
        (true, false, true),
        (true, true, true),
        (false, true, true),
        (false, false, false),
    ] {
        s.set_scroll_axes(h, x, y, bars).unwrap();
        let changed = s.render().unwrap();
        if x || y {
            assert!(changed.collected > 0);
        }
        assert_eq!(s.horizontal_range(h).is_some(), x || y);
        // Panel styles are reapplied as a unit by the native host.
        s.set_opacity(h, 0.5).unwrap();
        s.set_scroll_axes(h, x, y, bars).unwrap();
        assert_eq!(s.render().unwrap().collected, 0);
        s.set_opacity(h, 1.).unwrap();
        assert_eq!(s.render().unwrap().layout_passes, 0);
    }
    s.scroll_area(h, 256.).unwrap();
    assert!(s.set_scroll_axes(h, false, true, false).is_err());
    s.remove(h).unwrap();
    assert!(s.set_scroll_axes(h, false, false, false).is_err());
}

#[test]
fn unchanged_metrics_survive_parent_reorder() {
    use ruvis::ui::TextStyle;
    let mut s = Scene::new(160, 96, 1.).unwrap();
    s.set_render_timing(true);
    let parent = s
        .append(
            s.root(),
            Style {
                flex_direction: FlexDirection::Column,
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let mut rows = Vec::new();
    for i in 0..1100 {
        let h = s
            .append(
                parent,
                Style {
                    flex_shrink: 0.,
                    ..Default::default()
                },
                Visual::Text(format!("Item {i}"), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.set_text_style(
            h,
            TextStyle {
                line_height: Some(22.),
                ..Default::default()
            },
        )
        .unwrap();
        rows.push(h);
    }
    let initial = s.render().unwrap();
    assert!(initial.metric_evictions > 0);
    for _ in 0..2 {
        rows.reverse();
        s.reorder_children(parent, &rows).unwrap();
        let stats = s.render().unwrap();
        assert_eq!((stats.shape_calls, stats.metric_misses), (0, 0));
        assert!(s.bounds(rows[0]).unwrap().is_some());
    }
}

#[test]
fn metrics_match_after_constraint_changes() {
    use ruvis::ui::{TextAlign, TextStyle};
    let mut s = Scene::new(240, 180, 1.).unwrap();
    let h = s.append(s.root(), Style::default(), Visual::Empty).unwrap();
    s.set_render_timing(true);
    for scale in [1., 1.25, 2.] {
        let w = (240. * scale) as u32;
        let height = (180. * scale) as u32;
        s.resize(w, height, scale).unwrap();
        for step in 0..12 {
            let width = if step == 0 { 175. } else { 95. };
            let mut layout = Style {
                align_self: Some(AlignSelf::START),
                ..Default::default()
            };
            layout.size.width = length(width);
            if step >= 9 {
                layout.direction = taffy::Direction::Rtl;
            }
            let text = if step == 2 {
                "A"
            } else if step >= 9 {
                "אב גד הו זח טי כל"
            } else {
                "Alpha beta gamma delta"
            };
            let v = Visual::Text(
                text.into(),
                if step >= 4 { 18. } else { 14. },
                if step >= 5 { 600 } else { 400 },
                Ink::Rgb(if step == 11 { 0x00ff00 } else { 0x101010 }),
            );
            let style = TextStyle {
                families: if step >= 6 {
                    vec!["Arial".into()]
                } else {
                    vec![]
                },
                line_height: Some(if step >= 7 { 27. } else { 20. }),
                wrap: step < 8,
                ellipsis: step >= 8,
                align: if step >= 10 {
                    TextAlign::Right
                } else {
                    TextAlign::Left
                },
            };
            let mut fresh = Scene::new(w, height, scale).unwrap();
            let f = fresh
                .append(fresh.root(), layout.clone(), v.clone())
                .unwrap();
            fresh.set_text_style(f, style.clone()).unwrap();
            fresh.render().unwrap();
            s.apply(vec![
                Change::Layout(h, Box::new(layout)),
                Change::Visual(h, v),
            ])
            .unwrap();
            s.set_text_style(h, style).unwrap();
            let stats = s.render().unwrap();
            if step == 11 {
                assert_eq!(stats.layout_passes, 0);
            }
            assert_eq!(s.layout_bounds(h).unwrap(), fresh.layout_bounds(f).unwrap());
            assert_eq!(
                s.text_metrics(h, Some(width)).unwrap(),
                fresh.text_metrics(f, Some(width)).unwrap()
            );
            assert!(s.pixels() == fresh.pixels(), "scale {scale}, step {step}");
        }
    }
}

#[test]
fn rotating_absolute_labels_match_full_layout() {
    let mut scene = Scene::new(840, 60, 1.25).unwrap();
    let label = |i| Visual::Text(format!("{i}"), 12., 400, Ink::Rgb(0x88ccdd));
    let ids: Vec<_> = (0..20)
        .map(|i| {
            scene
                .append(scene.root(), tile(32. * i as f32), label(i))
                .unwrap()
        })
        .collect();
    scene.render().unwrap();
    for shift in 1..5 {
        scene
            .apply(
                ids.iter()
                    .enumerate()
                    .map(|(i, &h)| Change::Visual(h, label((i + shift) % 20)))
                    .collect(),
            )
            .unwrap();
        let stats = scene.render().unwrap();
        assert_eq!(stats.measurements, 0);
        assert!(stats.regions.len() > 1 && stats.regions.len() <= 16);
        let mut reference = Scene::new(840, 60, 1.25).unwrap();
        for i in 0..20 {
            reference
                .append(
                    reference.root(),
                    tile(32. * i as f32),
                    label((i + shift) % 20),
                )
                .unwrap();
        }
        reference.render().unwrap();
        assert!(scene.pixels() == reference.pixels());
        if shift == 2 {
            scene.set_label_reuse_budget(0);
        }
        if shift >= 2 {
            assert_eq!(scene.recycled_label_bytes(), 0);
        }
    }
}
