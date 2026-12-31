#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
fn fixed(w: f32, h: f32) -> Style {
    Style {
        size: Size {
            width: length(w),
            height: length(h),
        },
        flex_shrink: 0.,
        ..Default::default()
    }
}
fn label(t: &str) -> Visual {
    Visual::Text(t.into(), 16., 400, Ink::Rgb(0))
}
#[test]
fn inline_text_box_keeps_leading_outside_the_padded_glyph_box() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(420, 380, scale).unwrap();
        let line = s.append(s.root(), fixed(160., 84.), Visual::Empty).unwrap();
        let mut style = Style::default();
        style.padding.left = length(4.);
        let h = s
            .append(
                line,
                style,
                Visual::Text("Text".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        let mut spec = InlineStyle {
            size: 14.,
            ..Default::default()
        };
        spec.text.families = vec!["Segoe UI".into()];
        let mut results = vec![];
        for line_height in [20., 28., 12.] {
            spec.text.line_height = Some(line_height);
            s.set_inline_context(line, Some(spec.clone())).unwrap();
            s.set_text_style(h, spec.text.clone()).unwrap();
            s.render().unwrap();
            let atomic = s.layout_bounds(h).unwrap().unwrap();
            let pixels = s.pixels().to_vec();
            assert_eq!(atomic[3], line_height);
            s.set_inline_text_box(h, true).unwrap();
            s.render().unwrap();
            let b = s.layout_bounds(h).unwrap().unwrap();
            assert_eq!(b[2], atomic[2]);
            assert_eq!(s.inline_lines(line).unwrap()[0].height, line_height);
            assert!(s.pixels() == pixels);
            results.push(b);
            s.set_inline_text_box(h, false).unwrap();
            s.render().unwrap();
            assert_eq!(s.layout_bounds(h).unwrap().unwrap(), atomic);
        }
        assert_eq!(results[1][1] - results[0][1], 4.);
        assert_eq!(results[2][1] - results[0][1], -4.);
        assert!(results.iter().all(|r| r[3] == results[0][3]));
    }
}
#[test]
fn inline_text_wraps_padded_fragments_and_leaves_atomic_controls_intact() {
    for dir in [InlineDirection::Ltr, InlineDirection::Rtl] {
        for scale in [1., 2.] {
            let mut s = Scene::new(560, 360, scale).unwrap();
            let line = s
                .append(s.root(), fixed(120., 146.), Visual::Empty)
                .unwrap();
            let mut spec = InlineStyle::default();
            spec.text.line_height = Some(32.);
            s.set_inline_context(line, Some(spec.clone())).unwrap();
            s.set_inline_direction(line, Some(dir)).unwrap();
            let mut item = Style::default();
            item.padding.left = length(4.);
            item.padding.top = length(2.);
            item.border.bottom = length(1.);
            if dir == InlineDirection::Rtl {
                item.direction = taffy::Direction::Rtl;
            }
            let h = s.append(line, item, label("Name\nName")).unwrap();
            s.set_text_style(h, spec.text.clone()).unwrap();
            s.set_inline_text_box(h, true).unwrap();
            let tail = s.append(line, fixed(8., 8.), Visual::Empty).unwrap();
            s.render().unwrap();
            let b = s.layout_bounds(h).unwrap().unwrap();
            let rows = s.inline_lines(line).unwrap();
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].height, 32.);
            assert_eq!(rows[1].height, 32.);
            // Physical left padding is on the first LTR or last RTL fragment.
            let left = usize::from(dir == InlineDirection::Rtl);
            let widths = [rows[0].width, rows[1].width - 8.];
            assert_eq!(widths[left], widths[1 - left] + 4.);
            assert_eq!(s.layout_bounds(tail).unwrap().unwrap()[2..], [8., 8.]);
            s.apply(vec![Change::Visual(h, label("Name"))]).unwrap();
            s.render().unwrap();
            let single = s.layout_bounds(h).unwrap().unwrap();
            assert_eq!(single[3] + 32., b[3]);
            let no_edges = Style {
                direction: if dir == InlineDirection::Rtl {
                    taffy::Direction::Rtl
                } else {
                    taffy::Direction::Ltr
                },
                ..Default::default()
            };
            s.apply(vec![Change::Layout(h, Box::new(no_edges))])
                .unwrap();
            s.render().unwrap();
            let unpadded = s.layout_bounds(h).unwrap().unwrap();
            assert_eq!(unpadded[1], single[1] + 2.);
            assert_eq!(unpadded[2] + 4., single[2]);
            assert_eq!(unpadded[3] + 3., single[3]);
            s.apply(vec![Change::Layout(h, Box::new(fixed(25., 21.)))])
                .unwrap();
            s.render().unwrap();
            assert_eq!(s.layout_bounds(h).unwrap().unwrap()[2..], [25., 21.]);
        }
    }
}
#[test]
fn fit_content_row_respects_available_width_and_recovers_after_resize() {
    for scale in [1., 1.25, 2.] {
        for inline in [false, true] {
            for sizing in [BoxSizing::BorderBox, BoxSizing::ContentBox] {
                let mut s = Scene::new(800, 600, scale).unwrap();
                let mut outer = fixed(300., 200.);
                if !inline {
                    outer.display = Display::Block;
                }
                let parent = s.append(s.root(), outer.clone(), Visual::Empty).unwrap();
                if inline {
                    s.set_inline_context(parent, Some(InlineStyle::default()))
                        .unwrap();
                }
                let mut row = Style {
                    box_sizing: sizing,
                    margin: Rect {
                        left: length(5.),
                        right: length(3.),
                        top: length(0.),
                        bottom: length(0.),
                    },
                    padding: Rect {
                        left: length(9.),
                        right: length(3.),
                        top: length(0.),
                        bottom: length(0.),
                    },
                    ..Default::default()
                };
                row.size.width = Dimension::fit_content();
                let item = s.append(parent, row.clone(), Visual::Empty).unwrap();
                let text = s
                    .append(item, Style::default(), label("Alpha beta gamma"))
                    .unwrap();
                s.set_text_style(
                    text,
                    TextStyle {
                        wrap: true,
                        ..Default::default()
                    },
                )
                .unwrap();
                s.render().unwrap();
                let initial = s.layout_boxes(item).unwrap().unwrap().border_size;
                assert!(initial[0] > 104. && initial[0] < 292.);
                for width in [112., 300., 28., 112.] {
                    outer.size.width = length(width);
                    s.apply(vec![Change::Layout(parent, Box::new(outer.clone()))])
                        .unwrap();
                    s.render().unwrap();
                    let actual = s.layout_boxes(item).unwrap().unwrap().border_size;
                    if width == 300. {
                        assert_eq!(actual, initial);
                    } else if width == 28. {
                        // A normal word remains wider than the 20px left by the margins.
                        assert!(
                            actual[0] > 20. && actual[0] < 104.,
                            "min {actual:?}, inline={inline}"
                        );
                    } else {
                        assert_eq!(actual[0], 104., "inline={inline}, scale={scale}");
                        assert!(actual[1] > initial[1]);
                    }
                }
                row.size.width = length(160.);
                s.apply(vec![Change::Layout(item, Box::new(row))]).unwrap();
                s.render().unwrap();
                let expected = if sizing == BoxSizing::BorderBox {
                    160.
                } else {
                    172.
                };
                assert_eq!(
                    s.layout_boxes(item).unwrap().unwrap().border_size[0],
                    expected
                );
            }
        }
    }
}

#[test]
fn atomic_baseline_counts_nested_content_origin_once() {
    for scale in [1., 1.25, 2.] {
        for nested_line in [false, true] {
            let mut s = Scene::new(480, 320, scale).unwrap();
            let line = s.append(s.root(), fixed(180., 92.), Visual::Empty).unwrap();
            s.set_inline_context(line, Some(InlineStyle::default()))
                .unwrap();
            let mut row = fixed(120., 60.);
            row.align_items = AlignItems::START;
            row.padding.top = length(7.);
            let item = s.append(line, row.clone(), Visual::Empty).unwrap();
            let mut child = fixed(90., 40.);
            child.padding.top = length(3.);
            child.border.top = length(1.);
            let inner = if nested_line {
                let h = s.append(item, child, Visual::Empty).unwrap();
                s.set_inline_context(h, Some(InlineStyle::default()))
                    .unwrap();
                s.append(h, Style::default(), label("Nested")).unwrap();
                h
            } else {
                s.append(item, child, label("Nested")).unwrap()
            };
            for padding in [7., 14., 0.] {
                row.padding.top = length(padding);
                s.apply(vec![Change::Layout(item, Box::new(row.clone()))])
                    .unwrap();
                s.render().unwrap();
                let child_baseline = if nested_line {
                    s.inline_lines(inner).unwrap()[0].baseline
                } else {
                    s.text_metrics(inner, Some(90.)).unwrap().baseline
                };
                let parent_baseline = s.inline_lines(line).unwrap()[0].baseline;
                assert_eq!(parent_baseline, padding + 4. + child_baseline);
                let inner_y = s.layout_bounds(inner).unwrap().unwrap()[1];
                let line_y = s.layout_bounds(line).unwrap().unwrap()[1];
                assert_eq!(inner_y - line_y, padding);
            }
        }
    }
}

#[test]
fn inline_flex_uses_first_in_flow_item_baseline() {
    for scale in [1., 2.] {
        let mut s = Scene::new(480, 480, scale).unwrap();
        let line = s.append(s.root(), fixed(160., 56.), Visual::Empty).unwrap();
        let spec = InlineStyle::default();
        let metrics = s.font_strut(&spec).unwrap();
        s.set_inline_context(line, Some(spec)).unwrap();
        let mut row = fixed(80., 40.);
        row.align_items = AlignItems::START;
        let h = s.append(line, row, Visual::Empty).unwrap();
        let mut absolute = fixed(20., 40.);
        absolute.position = Position::Absolute;
        s.append(h, absolute, Visual::Empty).unwrap();
        let first = s.append(h, fixed(20., 24.), Visual::Empty).unwrap();
        s.append(h, fixed(20., 40.), Visual::Empty).unwrap();
        s.render().unwrap();
        let check = |scene: &Scene, base: f32| {
            let row = &scene.inline_lines(line).unwrap()[0];
            assert_eq!(row.baseline, base.max(metrics.baseline));
            assert_eq!(
                row.height,
                row.baseline + (40. - base).max(metrics.height - metrics.baseline)
            );
        };
        check(&s, 24.);
        let mut centered = fixed(20., 8.);
        centered.align_self = Some(AlignSelf::CENTER);
        s.apply(vec![Change::Layout(first, Box::new(centered))])
            .unwrap();
        s.render().unwrap();
        check(&s, 24.);
        let mut hidden = fixed(20., 24.);
        hidden.display = Display::None;
        s.apply(vec![Change::Layout(first, Box::new(hidden))])
            .unwrap();
        s.render().unwrap();
        check(&s, 40.);
        s.set_inline_baseline(h, Some(16.)).unwrap();
        s.render().unwrap();
        check(&s, 16.);
        s.set_inline_baseline(h, None).unwrap();
        s.apply(vec![
            Change::Layout(first, Box::default()),
            Change::Visual(first, label("Text")),
        ])
        .unwrap();
        s.render().unwrap();
        let base = s.text_metrics(first, None).unwrap().baseline;
        check(&s, base);
        let mut wrapper = fixed(20., 20.);
        wrapper.align_items = AlignItems::CENTER;
        s.apply(vec![
            Change::Layout(first, Box::new(wrapper)),
            Change::Visual(first, Visual::Empty),
        ])
        .unwrap();
        s.append(first, fixed(12., 12.), Visual::Empty).unwrap();
        s.render().unwrap();
        check(&s, 16.);
    }
}

#[test]
fn strut_wrap_and_atomic_hit() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(480, 480, scale).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(96.),
                        height: auto(),
                    },
                    align_self: Some(AlignSelf::START),
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let spec = InlineStyle::default();
        let metrics = s.font_strut(&spec).unwrap();
        s.set_inline_context(h, Some(spec)).unwrap();
        let mut keys = vec![];
        for w in [48., 60., 40.] {
            let c = s.append(h, fixed(w, 32.), Visual::Empty).unwrap();
            s.control(c, "Control", Role::Button).unwrap();
            keys.push(c);
        }
        s.render().unwrap();
        let lines = s.inline_lines(h).unwrap();
        assert_eq!(lines.len(), 3);
        let step = 32. + metrics.height - metrics.baseline;
        for (i, c) in keys.iter().enumerate() {
            let y = i as f32 * step;
            assert_eq!(s.layout_bounds(*c).unwrap().unwrap()[1], y);
            assert_eq!(s.hit_test(5, ((y + 8.) * scale) as i32), Some(*c));
        }
        assert_eq!(
            s.layout_boxes(h).unwrap().unwrap().border_size,
            [96., 3. * step]
        );
        s.set_inline_baseline(keys[1], Some(12.)).unwrap();
        s.render().unwrap();
        assert_eq!(
            s.inline_lines(h).unwrap()[1].baseline,
            s.layout_bounds(keys[1]).unwrap().unwrap()[1] + 12.
        );
    }
}
#[test]
fn middle_uses_the_parent_font_and_margin_box_and_resets() {
    for scale in [1., 1.25, 2.] {
        for dir in [InlineDirection::Ltr, InlineDirection::Rtl] {
            let mut scene = Scene::new(480, 480, scale).unwrap();
            let line = scene
                .append(scene.root(), fixed(140., 80.), Visual::Empty)
                .unwrap();
            let mut spec = InlineStyle {
                size: 14.,
                ..Default::default()
            };
            spec.text.line_height = Some(20.);
            scene.set_inline_context(line, Some(spec.clone())).unwrap();
            scene.set_inline_direction(line, Some(dir)).unwrap();
            let a = scene.append(line, fixed(32., 32.), Visual::Empty).unwrap();
            let mut small = fixed(20., 12.);
            small.margin.top = length(6.);
            small.margin.bottom = length(2.);
            let b = scene.append(line, small, Visual::Empty).unwrap();
            for key in [a, b] {
                scene
                    .set_inline_alignment(key, InlineAlignment::Middle)
                    .unwrap();
            }
            scene.render().unwrap();
            let row = &scene.inline_lines(line).unwrap()[0];
            let ex = (row.baseline - 16.) * 2.;
            assert!((4.0..11.0).contains(&ex), "{row:?}");
            assert_eq!(row.height, 32.);
            assert_eq!(scene.layout_bounds(a).unwrap().unwrap()[1], 0.);
            assert_eq!(scene.layout_bounds(b).unwrap().unwrap()[1], 12.);
            spec.size = 22.;
            scene.set_inline_context(line, Some(spec)).unwrap();
            scene.render().unwrap();
            assert!(scene.inline_lines(line).unwrap()[0].baseline > 16. + ex * 0.5);
            scene.set_inline_baseline(a, None).unwrap();
            scene.render().unwrap();
            assert_eq!(scene.inline_lines(line).unwrap()[0].baseline, 32.);
            assert!(scene.inline_lines(line).unwrap()[0].height > 32.);
        }
    }
}
#[test]
fn mixed_wrap() {
    let mut s = Scene::new(300, 200, 1.).unwrap();
    let h = s
        .append(s.root(), fixed(110., 180.), Visual::Empty)
        .unwrap();
    s.set_inline_context(h, Some(InlineStyle::default()))
        .unwrap();
    let a = s.append(h, fixed(30., 24.), Visual::Empty).unwrap();
    s.control(a, "check", Role::Button).unwrap();
    let text = s
        .append(h, Style::default(), label("one two three four five six"))
        .unwrap();
    let b = s.append(h, fixed(20., 18.), Visual::Empty).unwrap();
    s.control(b, "next", Role::Button).unwrap();
    s.render().unwrap();
    assert!(s.inline_lines(h).unwrap().len() > 1);
    assert!(s.layout_bounds(text).unwrap().unwrap()[3] > 20.);
    assert_eq!(s.hit_test(4, 4), Some(a));
    s.dispatch(Input::Tab(false));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(b));
    let [x, y, ..] = s.layout_bounds(b).unwrap().unwrap();
    assert!(y > 0.);
    assert_eq!(s.hit_test(x as i32 + 5, y as i32 + 5), Some(b));
}
#[test]
fn contents_preserves_identity() {
    let mut s = Scene::new(400, 120, 1.).unwrap();
    let h = s.append(s.root(), fixed(210., 50.), Visual::Empty).unwrap();
    let inner = s.append(h, Style::default(), Visual::Empty).unwrap();
    let e = s
        .append(
            inner,
            fixed(90., 30.),
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    let other = s.append(s.root(), fixed(40., 30.), Visual::Empty).unwrap();
    s.text_field(e, "Text", "abcdef").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    s.set_editor_selection(e, 1, 4).unwrap();
    for flag in [true, false, true, false] {
        s.set_display_contents(h, flag).unwrap();
        s.set_display_contents(inner, flag).unwrap();
        s.render().unwrap();
        assert_eq!(s.node_parent(e), Some(inner));
        assert_eq!(s.focused(), Some(e));
        assert_eq!(s.editor(e).unwrap().selected(), "bcd");
        assert_eq!(s.layout_boxes(h).unwrap().is_none(), flag);
        assert_eq!(s.layout_boxes(e).unwrap().unwrap().border_size, [90., 30.]);
        assert_eq!(
            s.layout_bounds(other).unwrap().unwrap()[0],
            if flag { 90. } else { 210. }
        );
    }
}
#[test]
fn intrinsic_isolation() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                position: Position::Absolute,
                display: Display::Block,
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let c = s.append(h, fixed(180., 48.), Visual::Empty).unwrap();
    for (mode, expected) in [
        (SizeContainment::None, [180., 48.]),
        (SizeContainment::Inline, [0., 48.]),
        (SizeContainment::Both, [0., 0.]),
        (SizeContainment::None, [180., 48.]),
    ] {
        s.set_size_containment(h, mode).unwrap();
        s.render().unwrap();
        assert_eq!(s.layout_boxes(h).unwrap().unwrap().border_size, expected);
        assert_eq!(s.layout_boxes(c).unwrap().unwrap().border_size, [180., 48.]);
    }
}
#[test]
fn spacing_breaks_and_run_paint() {
    let mut s = Scene::new(480, 160, 1.).unwrap();
    let h = s.append(s.root(), fixed(300., 100.), label("A B")).unwrap();
    let before = s.text_metrics(h, None).unwrap().width;
    s.set_paragraph_style(
        h,
        ParagraphStyle {
            word_spacing: 6.,
            ..Default::default()
        },
    )
    .unwrap();
    assert!((s.text_metrics(h, None).unwrap().width - before - 6.).abs() < 0.01);
    let run = TextRun {
        text: "abcdefghijklmnop".into(),
        size: 16.,
        weight: 400,
        ink: Ink::Rgb(0),
        italic: false,
        underline: true,
    };
    s.set_text_runs(h, vec![run]).unwrap();
    s.set_text_style(
        h,
        TextStyle {
            wrap: true,
            ..Default::default()
        },
    )
    .unwrap();
    let one = s.text_metrics(h, Some(40.)).unwrap();
    s.set_paragraph_style(
        h,
        ParagraphStyle {
            overflow_wrap: OverflowWrap::BreakWord,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(s.text_metrics(h, Some(40.)).unwrap().height > one.height);
    s.set_run_styles(
        h,
        vec![RunStyle {
            families: vec!["monospace".into()],
            background: Some(Ink::Rgb(0xff0000)),
            strike: true,
            overline: true,
        }],
    )
    .unwrap();
    s.render().unwrap();
    assert!(s.pixels().contains(&0xff0000));
    s.set_run_styles(h, vec![]).unwrap();
    s.render().unwrap();
    assert!(!s.pixels().contains(&0xff0000));
}
#[test]
fn editor_spacing_preserves_selection() {
    let mut s = Scene::new(480, 160, 1.).unwrap();
    let e = s
        .append(
            s.root(),
            fixed(320., 40.),
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    s.text_field(e, "name", "a b").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    s.set_editor_selection(e, 3, 3).unwrap();
    s.render().unwrap();
    let before = s.caret_area().unwrap()[0];
    s.set_paragraph_style(
        e,
        ParagraphStyle {
            word_spacing: 12.,
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.caret_area().unwrap()[0] - before, 12);
    assert_eq!(s.editor(e).unwrap().selection_offsets(), [3, 3]);
}

#[test]
fn editor_palette_and_history() {
    let mut s = Scene::new(420, 120, 1.).unwrap();
    let e = s
        .append(
            s.root(),
            fixed(320., 72.),
            Visual::Panel(Ink::Rgb(0xffffff), 0.),
        )
        .unwrap();
    s.text_area(e, "Edit", "Label").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    s.set_editor_selection(e, 5, 5).unwrap();
    assert!(s.edit(Edit::Commit(" Test".into())));
    let colors = EditorColors {
        caret: Some(Ink::Rgb(0x123456)),
        highlight: Some(Ink::Rgb(0x123457)),
        selected: Some(Ink::Rgb(0xabcdef)),
    };
    s.set_editor_colors(e, colors).unwrap();
    s.render().unwrap();
    assert!(s.pixels().contains(&0x123456));
    s.set_editor_selection(e, 0, 5).unwrap();
    s.set_typography(
        e,
        Typography {
            letter_spacing: 2.,
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert!(s.pixels().contains(&0x123457));
    assert_eq!(s.editor(e).unwrap().selected(), "Label");
    assert!(s.edit(Edit::Undo));
    assert_eq!(s.editor(e).unwrap().text(), "Label");
    s.set_editor_colors(e, EditorColors::default()).unwrap();
    s.render().unwrap();
    assert!(!s.pixels().contains(&0x123457));
}
#[test]
fn nested_containment_and_dynamic_layout() {
    let mut s = Scene::new(480, 240, 1.25).unwrap();
    let a = s.append(s.root(), fixed(320., 80.), Visual::Empty).unwrap();
    let b = s
        .append(
            a,
            Style {
                display: Display::Block,
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let c = s.append(b, fixed(180., 48.), Visual::Empty).unwrap();
    for k in [a, b] {
        s.set_size_containment(k, SizeContainment::Inline).unwrap();
    }
    s.render().unwrap();
    assert_eq!(s.layout_boxes(a).unwrap().unwrap().border_size, [320., 80.]);
    assert_eq!(s.layout_boxes(b).unwrap().unwrap().border_size, [0., 80.]);
    assert_eq!(s.node_parent(c), Some(b));
    s.set_size_containment(b, SizeContainment::None).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_boxes(b).unwrap().unwrap().border_size, [180., 80.]);
}
#[test]
fn dynamic_line_reflow_and_clear() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let a = s.append(s.root(), fixed(96., 180.), Visual::Empty).unwrap();
    let first = s.append(a, fixed(36., 32.), Visual::Empty).unwrap();
    let other = s.append(a, fixed(60., 32.), Visual::Empty).unwrap();
    let last = s.append(a, fixed(40., 32.), Visual::Empty).unwrap();
    s.set_inline_context(a, Some(InlineStyle::default()))
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.inline_lines(a).unwrap().len(), 2);
    assert_eq!(s.layout_bounds(other).unwrap().unwrap()[0], 36.);
    s.apply(vec![Change::Layout(first, Box::new(fixed(48., 32.)))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.inline_lines(a).unwrap().len(), 3);
    assert_eq!(s.layout_bounds(other).unwrap().unwrap()[0], 0.);
    s.remove(last).unwrap();
    s.render().unwrap();
    assert_eq!(s.inline_lines(a).unwrap().len(), 2);
    s.set_inline_context(a, None).unwrap();
    s.render().unwrap();
    assert!(s.inline_lines(a).unwrap().is_empty());
    assert_eq!(
        s.layout_boxes(other).unwrap().unwrap().border_size,
        [60., 32.]
    );
}

#[test]
fn preserved_separator_between_controls() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let h = s.append(s.root(), fixed(320., 64.), Visual::Empty).unwrap();
    s.set_inline_context(h, Some(InlineStyle::default()))
        .unwrap();
    s.append(h, fixed(40., 24.), Visual::Empty).unwrap();
    let space = s.append(h, Style::default(), label(" ")).unwrap();
    let right = s.append(h, fixed(40., 24.), Visual::Empty).unwrap();
    s.render().unwrap();
    let x = s.layout_bounds(right).unwrap().unwrap()[0];
    assert!(x > 40.);
    s.set_paragraph_style(
        space,
        ParagraphStyle {
            word_spacing: 5.,
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(right).unwrap().unwrap()[0], x + 5.);
}
#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "Requires a Vulkan 1.1 hardware driver"]
fn skia_gpu_inline_runs() {
    transparent_run_atlas();
    let mut s = Scene::new(400, 240, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(96.),
                    height: length(120.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let mut spec = InlineStyle::default();
    spec.text.families.push("Times New Roman".into());
    s.set_inline_context(h, Some(spec)).unwrap();
    for (w, color) in [(48., 0xff0000), (60., 0x0000ff), (40., 0x00ff00)] {
        s.append(
            h,
            Style {
                size: Size {
                    width: length(w),
                    height: length(32.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(color), 0.),
        )
        .unwrap();
    }
    let label = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(150.),
                    height: length(90.),
                },
                ..Default::default()
            },
            Visual::Text("".into(), 16., 400, Ink::Rgb(0)),
        )
        .unwrap();
    let run = TextRun {
        text: "Marked".into(),
        size: 18.,
        weight: 400,
        ink: Ink::Rgb(0),
        italic: false,
        underline: true,
    };
    s.set_text_runs(label, vec![run]).unwrap();
    for yes in [false, true, false] {
        s.set_run_styles(
            label,
            if yes {
                vec![RunStyle {
                    families: vec!["Arial".into()],
                    background: Some(Ink::Rgb(0xfab300)),
                    strike: true,
                    overline: true,
                }]
            } else {
                vec![]
            },
        )
        .unwrap();
        s.render().unwrap();
        let cpu = s.pixels().to_vec();
        assert_eq!(
            s.inline_lines(h)
                .unwrap()
                .iter()
                .map(|v| v.top)
                .collect::<Vec<_>>(),
            vec![0., 36., 72.]
        );
        let stats = s.render_skia_gpu().unwrap();
        let count = s.pixels().iter().zip(&cpu).filter(|(a, b)| a != b).count();
        println!("{:?} diff={count}", stats.gpu_renderer);
        assert!(stats.gpu_renderer.is_some());
        assert_eq!(count, 0);
    }
}

#[test]
fn paragraph_runs_and_direction() {
    let mut s = Scene::new(420, 220, 1.).unwrap();
    let h = s
        .append(s.root(), fixed(320., 100.), Visual::Empty)
        .unwrap();
    s.set_inline_context(h, Some(InlineStyle::default()))
        .unwrap();
    let a = s.append(h, fixed(24., 24.), Visual::Empty).unwrap();
    let b = s.append(h, fixed(32., 24.), Visual::Empty).unwrap();
    s.set_inline_direction(h, Some(InlineDirection::Rtl))
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(a).unwrap().unwrap()[0], 32.);
    assert_eq!(s.layout_bounds(b).unwrap().unwrap()[0], 0.);
    assert!(
        s.set_inline_bidi(a, Some(InlineBidi::Override(InlineDirection::Auto)))
            .is_err()
    );
    s.set_inline_bidi(a, Some(InlineBidi::Isolate(InlineDirection::Auto)))
        .unwrap();
    s.render().unwrap();
    s.set_inline_bidi(a, None).unwrap();
    s.set_inline_direction(h, None).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(a).unwrap().unwrap()[0], 0.);
    let t = s.append(h, Style::default(), label("")).unwrap();
    let run = |v: &str| TextRun {
        text: v.into(),
        size: 16.,
        weight: 400,
        ink: Ink::Rgb(0),
        italic: false,
        underline: false,
    };
    s.set_text_runs(t, vec![run("A"), run(""), run("MMMM")])
        .unwrap();
    let width = |s: &mut Scene| s.text_metrics(t, None).unwrap().width;
    let before = width(&mut s);
    let mut types = vec![Typography::default(); 3];
    types[2].letter_spacing = 4.;
    types[2].features.push((*b"kern", 0));
    types[2].variations.push((*b"wght", 400.));
    s.set_run_typography(t, types.clone()).unwrap();
    assert!(width(&mut s) > before + 12.);
    types[2].letter_spacing = f32::NAN;
    assert!(s.set_run_typography(t, types).is_err());
    assert!(
        s.set_run_typography(t, vec![Typography::default()])
            .is_err()
    );
    let english = RunParagraph {
        language: Some("en".into()),
        paragraph: None,
    };
    assert!(s.set_run_paragraphs(t, vec![english.clone()]).is_err());
    s.set_run_paragraphs(t, vec![english; 3]).unwrap();
    s.render().unwrap();
    s.set_text_runs(t, vec![run("AMMMM")]).unwrap();
    assert_eq!(width(&mut s), before);
    s.set_text_language(t, Some("zh-Hans")).unwrap();
    assert!(s.set_text_language(t, Some("!")).is_err());
    s.set_text_runs(t, vec![run("中文，测试。"), run("世界！")])
        .unwrap();
    s.set_text_style(
        t,
        TextStyle {
            wrap: true,
            ..Default::default()
        },
    )
    .unwrap();
    s.set_paragraph_style(t, ParagraphStyle::default()).unwrap();
    assert!(s.text_metrics(t, Some(40.)).unwrap().height > s.text_metrics(t, None).unwrap().height);
    s.render().unwrap();
}
#[test]
fn wrapped_selection_ime_and_privacy() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(480, 320, scale).unwrap();
        let h = s
            .append(
                s.root(),
                fixed(84., 60.),
                Visual::Panel(Ink::Rgb(0xffffff), 0.),
            )
            .unwrap();
        s.text_area(h, "notes", "abc def ghi jkl mno pqr\nabc")
            .unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(false));
        s.edit(Edit::All);
        s.set_editor_selectable(h, false).unwrap();
        assert!(s.editor(h).unwrap().selected().is_empty());
        assert!(s.set_editor_selection(h, 0, 3).is_err());
        s.edit(Edit::Left(true));
        s.edit(Edit::All);
        assert!(s.editor(h).unwrap().selected().is_empty());
        s.set_editor_selectable(h, true).unwrap();
        s.edit(Edit::End(false));
        s.render().unwrap();
        let lines = s.editor_lines(h).unwrap();
        assert!(lines.len() > 2);
        assert_eq!(lines.last().unwrap().end, s.editor(h).unwrap().text().len());
        assert!(lines.windows(2).all(|pair| pair[0].end == pair[1].start));
        s.edit(Edit::Preedit("\u{4e2d}".into(), Some((3, 3))));
        s.render().unwrap();
        assert!(s.editor_lines(h).is_none());
        assert!(s.accessible_text_boxes(h).is_none());
        let [l, t, r, b] = s.ime_anchor().unwrap().edges();
        assert!(l >= 0 && t >= 0 && r <= (84. * scale) as i32 && b <= (60. * scale) as i32);
        s.edit(Edit::Cancel);
        s.render().unwrap();
        assert_eq!(s.editor_lines(h).unwrap(), lines);
    }
}

#[cfg(all(windows, feature = "skia-gpu"))]
fn transparent_run_atlas() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(420, 200, scale).unwrap();
        let h = s.append(s.root(), fixed(180., 60.), label("")).unwrap();
        let run = TextRun {
            text: "Alpha".into(),
            size: 20.,
            weight: 400,
            ink: Ink::Rgba(0xff004080),
            italic: false,
            underline: false,
        };
        s.set_text_runs(h, vec![run]).unwrap();
        s.set_run_typography(
            h,
            vec![Typography {
                letter_spacing: 1.,
                ..Default::default()
            }],
        )
        .unwrap();
        s.render().unwrap();
        let cpu = s.pixels().to_vec();
        assert!(cpu.iter().any(|p| *p != cpu[0]));
        let stats = s.render_skia_gpu().unwrap();
        assert!(stats.gpu_renderer.is_some());
        let diff = s.pixels().iter().zip(&cpu).filter(|(a, b)| a != b).count();
        println!("{:?} {scale} diff={diff}", stats.gpu_renderer);
        assert_eq!(diff, 0);
    }
}

#[test]
fn auto_direction_mixed_controls_preserve_logical_tab() {
    let mut s = Scene::new(500, 160, 1.).unwrap();
    let parent = s
        .append(s.root(), fixed(400., 100.), Visual::Empty)
        .unwrap();
    s.set_inline_context(parent, Some(InlineStyle::default()))
        .unwrap();
    s.set_inline_direction(parent, Some(InlineDirection::Auto))
        .unwrap();
    let text = s
        .append(parent, Style::default(), label("\u{05d0}\u{05d1}"))
        .unwrap();
    let first = s.append(parent, fixed(20., 24.), Visual::Empty).unwrap();
    let second = s.append(parent, fixed(35., 24.), Visual::Empty).unwrap();
    s.control(first, "first", Role::Button).unwrap();
    s.control(second, "second", Role::Button).unwrap();
    s.render().unwrap();
    let x = |h| s.layout_bounds(h).unwrap().unwrap()[0];
    assert!(x(text) > x(first) && x(first) > x(second));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(first));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(second));
}

#[test]
fn scroll_width_matches_border_box_reflow_without_registration() {
    for direction in [taffy::Direction::Ltr, taffy::Direction::Rtl] {
        for overflow in [
            taffy::Overflow::Visible,
            taffy::Overflow::Hidden,
            taffy::Overflow::Clip,
            taffy::Overflow::Scroll,
        ] {
            let mut s = Scene::new(640, 480, 2.).unwrap();
            let mut style = fixed(120., 60.);
            style.direction = direction;
            style.padding.left = length(8.);
            style.padding.right = length(12.);
            style.border.left = length(2.);
            style.border.right = length(2.);
            style.overflow.x = overflow;
            style.overflow.y = overflow;
            let h = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
            s.append(h, fixed(160., 10.), Visual::Empty).unwrap();
            assert_eq!(s.scroll_width(h).unwrap(), None);
            s.render().unwrap();
            let width = s.scroll_width(h).unwrap().unwrap();
            let expected = match overflow {
                taffy::Overflow::Visible | taffy::Overflow::Clip
                    if direction == taffy::Direction::Ltr =>
                {
                    168.
                }
                taffy::Overflow::Visible | taffy::Overflow::Clip => 172.,
                _ => 180.,
            };
            assert_eq!(width, expected);
            assert!(s.layout_boxes(h).unwrap().unwrap().border_size[0] < width);
            assert!(s.scroll_range(h).is_none());
            style.size.width = length(220.);
            s.apply(vec![Change::Layout(h, Box::new(style.clone()))])
                .unwrap();
            s.render().unwrap();
            assert_eq!(s.scroll_width(h).unwrap(), Some(216.));
        }
    }
}

#[test]
fn scroll_height_uses_vertical_overflow_without_scroll_registration() {
    for scale in [1., 1.25, 2.] {
        for direction in [taffy::Direction::Ltr, taffy::Direction::Rtl] {
            for overflow in [
                taffy::Overflow::Visible,
                taffy::Overflow::Clip,
                taffy::Overflow::Hidden,
                taffy::Overflow::Scroll,
            ] {
                let mut s = Scene::new(640, 640, scale).unwrap();
                let mut style = fixed(60., 120.);
                style.direction = direction;
                style.flex_direction = FlexDirection::Column;
                style.padding.top = length(8.);
                style.padding.bottom = length(12.);
                style.border.top = length(2.);
                style.border.bottom = length(2.);
                style.overflow.y = overflow;
                let h = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
                s.append(h, fixed(10., 160.), Visual::Empty).unwrap();
                assert_eq!(s.scroll_height(h).unwrap(), None);
                s.render().unwrap();
                let expected = match overflow {
                    taffy::Overflow::Visible | taffy::Overflow::Clip => 168.,
                    _ => 180.,
                };
                assert_eq!(s.scroll_height(h).unwrap(), Some(expected));
                assert_eq!(s.scroll_width(h).unwrap(), Some(60.));
                assert!(s.scroll_range(h).is_none());
                style.size.height = length(220.);
                s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
                s.render().unwrap();
                assert_eq!(s.scroll_height(h).unwrap(), Some(216.));
            }
        }
    }
}

#[test]
fn scroll_height_tracks_zero_clips_reverse_and_detached_boxes() {
    let mut s = Scene::new(400, 360, 1.25).unwrap();
    let mut style = fixed(120., 0.);
    style.flex_direction = FlexDirection::Column;
    style.overflow.y = taffy::Overflow::Hidden;
    let h = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
    s.append(h, fixed(20., 40.), Visual::Empty).unwrap();
    s.append(h, fixed(20., 36.), Visual::Empty).unwrap();
    s.render().unwrap();
    assert_eq!(s.client_size(h).unwrap(), Some([120., 0.]));
    assert_eq!(s.scroll_height(h).unwrap(), Some(76.));
    style.size.height = length(40.);
    style.flex_direction = FlexDirection::ColumnReverse;
    s.apply(vec![Change::Layout(h, Box::new(style.clone()))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_height(h).unwrap(), Some(76.));
    style.flex_direction = FlexDirection::Column;
    style.size.height = length(120.5);
    style.overflow.x = taffy::Overflow::Scroll;
    style.scrollbar_width = 8.;
    style.border.top = length(2.);
    style.border.bottom = length(2.);
    s.apply(vec![Change::Layout(h, Box::new(style.clone()))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_height(h).unwrap(), Some(108.5));
    s.set_visibility(h, Some(false)).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_height(h).unwrap(), Some(108.5));
    style.display = Display::None;
    s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_height(h).unwrap(), None);
    s.remove(h).unwrap();
    assert!(s.scroll_height(h).is_err());
}

#[test]
fn client_dimensions_keep_padding_and_exclude_both_gutters() {
    let mut s = Scene::new(400, 180, 1.25).unwrap();
    let mut style = fixed(120.5, 60.25);
    style.overflow.x = taffy::Overflow::Scroll;
    style.overflow.y = taffy::Overflow::Scroll;
    style.scrollbar_width = 8.;
    style.border.left = length(1.);
    style.border.right = length(3.);
    style.border.top = length(2.);
    style.border.bottom = length(4.);
    style.padding.right = length(9.);
    style.padding.bottom = length(7.);
    let h = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
    assert_eq!(s.client_size(h).unwrap(), None);
    s.render().unwrap();
    assert_eq!(s.client_size(h).unwrap(), Some([108.5, 46.25]));
    style.display = Display::None;
    s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
    s.render().unwrap();
    assert_eq!(s.client_size(h).unwrap(), None);
    s.remove(h).unwrap();
    assert!(s.client_size(h).is_err());
}

#[test]
fn scroll_width_tracks_gutters_and_layout_lifetime() {
    let mut s = Scene::new(400, 180, 1.25).unwrap();
    let mut style = fixed(120.5, 60.);
    style.overflow.y = taffy::Overflow::Scroll;
    style.scrollbar_width = 8.;
    style.border.left = length(2.);
    style.border.right = length(2.);
    let h = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
    s.append(h, fixed(40., 20.), Visual::Empty).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_width(h).unwrap(), Some(108.5));
    s.set_visibility(h, Some(false)).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_width(h).unwrap(), Some(108.5));
    style.display = Display::None;
    s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_width(h).unwrap(), None);
    s.remove(h).unwrap();
    assert!(s.scroll_width(h).is_err());
}

#[test]
fn border_box_observer_can_restore_single_line_after_reflow() {
    let mut s = Scene::new(500, 200, 1.).unwrap();
    let mut style = fixed(120., 60.);
    let row = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
    s.append(row, fixed(90., 20.), Visual::Empty).unwrap();
    let action = s.append(row, fixed(70., 20.), Visual::Empty).unwrap();
    s.render().unwrap();
    let threshold = s.scroll_width(row).unwrap().unwrap();
    assert_eq!(threshold, 160.);
    assert!(s.layout_boxes(row).unwrap().unwrap().border_size[0] < threshold);
    // The observer retains the unwrapped width while the layout is wrapped.
    for (width, wrapped) in [(120., true), (159., true), (160., false), (220., false)] {
        style.size.width = length(width);
        style.flex_wrap = if width < threshold {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        };
        s.apply(vec![Change::Layout(row, Box::new(style.clone()))])
            .unwrap();
        s.render().unwrap();
        assert_eq!(s.layout_boxes(row).unwrap().unwrap().border_size[0], width);
        assert_eq!(s.scroll_width(row).unwrap(), Some(width));
        assert_eq!(s.layout_bounds(action).unwrap().unwrap()[1] > 0., wrapped);
    }
}

#[cfg(all(windows, feature = "text-input"))]
#[test]
fn input_columns_follow_font_and_box_model() {
    // Chrome 159, Windows: font advances and final-column bounds round in device pixels.
    for (scale, expected, ten) in [
        (1., [145., 181., 195., 189.], 99.),
        (1.25, [172., 226., 243., 231.], 121.),
        (2., [272., 367., 389., 378.], 198.),
    ] {
        let mut s = Scene::new(960, 240, scale).unwrap();
        let mut style = fixed(0., 32.);
        style.size.width = auto();
        style.padding.left = length(8.);
        style.padding.right = length(8.);
        style.border.left = length(1.);
        style.border.right = length(1.);
        let h = s.append(s.root(), style.clone(), Visual::Empty).unwrap();
        assert!(s.set_input_columns(h, Some(20)).is_err());
        s.text_field(h, "Field", "value").unwrap();
        assert!(s.set_input_columns(h, Some(0)).is_err());
        s.set_input_columns(h, Some(20)).unwrap();
        for (family, size, width) in [
            ("Segoe UI", 12., expected[0]),
            ("Segoe UI", 16., expected[1]),
            ("Arial", 16., expected[2]),
            ("Consolas", 16., expected[3]),
        ] {
            s.set_text_style(
                h,
                TextStyle {
                    families: vec!["unavailable-font-for-test".into(), family.into()],
                    ..Default::default()
                },
            )
            .unwrap();
            s.set_editor_font(h, size, 400).unwrap();
            s.render().unwrap();
            assert_eq!(
                s.layout_bounds(h).unwrap().unwrap()[2],
                width / scale + 18.,
                "{family} {size}"
            );
        }
        s.set_input_columns(h, Some(10)).unwrap();
        s.render().unwrap();
        assert_eq!(s.layout_bounds(h).unwrap().unwrap()[2], ten / scale + 18.);
        style.size.width = length(80.);
        s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
        s.render().unwrap();
        assert_eq!(s.layout_bounds(h).unwrap().unwrap()[2], 80.);
        s.set_input_columns(h, None).unwrap();
        s.text_area(h, "Many", "").unwrap();
        assert!(s.set_input_columns(h, Some(20)).is_err());
    }
}

#[cfg(feature = "text-input")]
#[test]
fn input_columns_do_not_override_stretch_or_survive_editor_removal() {
    let mut s = Scene::new(480, 120, 1.).unwrap();
    let mut col = fixed(310., 90.);
    col.flex_direction = FlexDirection::Column;
    let parent = s.append(s.root(), col, Visual::Empty).unwrap();
    let mut item = fixed(0., 30.);
    item.size.width = auto();
    let h = s.append(parent, item.clone(), Visual::Empty).unwrap();
    s.text_field(h, "Field", "hello").unwrap();
    s.set_input_columns(h, Some(1)).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_boxes(h).unwrap().unwrap().border_size[0], 310.);
    item.align_self = Some(AlignSelf::START);
    s.apply(vec![Change::Layout(h, Box::new(item))]).unwrap();
    s.render().unwrap();
    let intrinsic = s.layout_boxes(h).unwrap().unwrap().border_size[0];
    assert!(intrinsic < 310.);
    s.set_input_columns(h, None).unwrap();
    s.render().unwrap();
    let normal = s.layout_boxes(h).unwrap().unwrap().border_size[0];
    assert_eq!(normal, 0.);
    s.set_input_columns(h, Some(20)).unwrap();
    s.render().unwrap();
    assert!(s.layout_boxes(h).unwrap().unwrap().border_size[0] > intrinsic);
    s.control(h, "Other", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_boxes(h).unwrap().unwrap().border_size[0], normal);
}

#[test]
fn empty_text_collapse_is_opt_in_and_keeps_layout_constraints() {
    for scale in [1., 2.] {
        let mut s = Scene::new(840, 480, scale).unwrap();
        let mut column = fixed(420., 0.);
        column.size.height = auto();
        column.flex_direction = FlexDirection::Column;
        let parent = s.append(s.root(), column, Visual::Empty).unwrap();
        s.append(parent, fixed(420., 128.), Visual::Empty).unwrap();
        let h = s.append(parent, Style::default(), label("")).unwrap();
        s.set_text_style(
            h,
            TextStyle {
                line_height: Some(20.),
                ..Default::default()
            },
        )
        .unwrap();
        let after = s.append(parent, fixed(1., 1.), label("")).unwrap();
        s.set_empty_text_collapse(after, true).unwrap();
        let check = |s: &mut Scene, height: f32| {
            s.render().unwrap();
            assert_eq!(
                s.layout_boxes(h).unwrap().unwrap().border_size,
                [420., height]
            );
            assert_eq!(
                s.layout_bounds(after).unwrap().unwrap(),
                [0., 128. + height, 1., 1.]
            );
        };
        check(&mut s, 20.);
        s.set_empty_text_collapse(h, true).unwrap();
        check(&mut s, 0.);
        assert_eq!(s.text_metrics(h, None).unwrap().height, 20.);
        for (value, height) in [
            ("Private", 20.),
            ("", 0.),
            ("\n", 40.),
            ("a\n\nb", 60.),
            (" ", 20.),
            ("", 0.),
        ] {
            s.apply(vec![Change::Visual(h, label(value))]).unwrap();
            check(&mut s, height);
        }
        s.set_empty_text_collapse(h, false).unwrap();
        check(&mut s, 20.);
        s.set_empty_text_collapse(h, true).unwrap();
        let mut style = Style::default();
        style.margin.top = length(3.);
        style.margin.bottom = length(5.);
        style.padding.top = length(4.);
        style.padding.bottom = length(6.);
        style.border.bottom = length(1.);
        for (min, height) in [(0., 11.), (18., 18.)] {
            style.min_size.height = length(min);
            s.apply(vec![Change::Layout(h, Box::new(style.clone()))])
                .unwrap();
            s.render().unwrap();
            assert_eq!(
                s.layout_boxes(h).unwrap().unwrap().border_size,
                [420., height]
            );
            assert_eq!(s.layout_bounds(after).unwrap().unwrap()[1], 136. + height);
        }
    }
}

#[test]
fn empty_text_collapse_preserves_editor_and_inline_prefix() {
    let mut s = Scene::new(420, 240, 1.).unwrap();
    let mut style = fixed(120., 0.);
    style.size.height = auto();
    style.align_self = Some(AlignSelf::START);
    let h = s.append(s.root(), style.clone(), label("")).unwrap();
    let editor = s.append(s.root(), style, label("")).unwrap();
    s.text_field(editor, "Editor", "").unwrap();
    s.set_inline_prefix(
        h,
        Some(Image::from_rgba8(1, 1, &[255; 4]).unwrap()),
        [16., 16.],
    )
    .unwrap();
    let size = |s: &Scene, h| s.layout_boxes(h).unwrap().unwrap().border_size;
    s.render().unwrap();
    let prefix = size(&s, h);
    let field = size(&s, editor);
    assert!(prefix[1] >= 16.);
    s.set_empty_text_collapse(h, true).unwrap();
    s.set_empty_text_collapse(editor, true).unwrap();
    s.render().unwrap();
    assert_eq!(prefix, size(&s, h));
    assert_eq!(field, size(&s, editor));
    s.set_editor_placeholder(editor, Some("Hint".into()), Ink::Rgb(0))
        .unwrap();
    s.set_inline_prefix(h, None, [0.; 2]).unwrap();
    s.render().unwrap();
    assert_eq!(size(&s, h), [120., 0.]);
    let hinted = size(&s, editor);
    s.set_empty_text_collapse(editor, false).unwrap();
    s.render().unwrap();
    assert_eq!(hinted, size(&s, editor));
}

#[test]
fn empty_text_collapse_keeps_single_binding_styles_and_rejects_multiple_runs() {
    for scale in [1., 2.] {
        let mut s = Scene::new(840, 480, scale).unwrap();
        let mut column = fixed(420., 200.);
        column.flex_direction = FlexDirection::Column;
        let parent = s.append(s.root(), column, Visual::Empty).unwrap();
        let h = s.append(parent, Style::default(), label("")).unwrap();
        let sink = s.append(parent, fixed(1., 1.), label("")).unwrap();
        s.set_text_style(
            h,
            TextStyle {
                line_height: Some(20.),
                ..Default::default()
            },
        )
        .unwrap();
        let bind = |s: &mut Scene, target, values: &[&str]| {
            let runs = values
                .iter()
                .map(|text| TextRun {
                    text: (*text).into(),
                    size: 16.,
                    weight: 400,
                    ink: Ink::Rgb(0),
                    italic: false,
                    underline: false,
                })
                .collect();
            s.set_text_runs(target, runs).unwrap();
            s.set_run_styles(target, vec![RunStyle::default(); values.len()])
                .unwrap();
            s.set_run_typography(target, vec![Typography::default(); values.len()])
                .unwrap();
            s.set_run_paragraphs(target, vec![RunParagraph::default(); values.len()])
                .unwrap();
        };
        s.set_empty_text_collapse(sink, true).unwrap();
        bind(&mut s, sink, &[""]);
        for (enabled, values, height) in [
            (false, &[""][..], 20.),
            (true, &[""][..], 0.),
            (true, &["Private"][..], 20.),
            (true, &[""][..], 0.),
            (true, &["", ""][..], 20.),
            (true, &["\n"][..], 40.),
            (true, &[" "][..], 20.),
            (true, &[""][..], 0.),
            (false, &[""][..], 20.),
        ] {
            s.set_empty_text_collapse(h, enabled).unwrap();
            bind(&mut s, h, values);
            s.render().unwrap();
            assert_eq!(
                s.layout_boxes(h).unwrap().unwrap().border_size,
                [420., height]
            );
            assert_eq!(
                s.layout_bounds(sink).unwrap().unwrap(),
                [0., height, 1., 1.]
            );
        }
    }
}

#[test]
fn absolute_flex_auto_width_retains_intrinsic_contributions() {
    let mut failures = Vec::new();
    for k in [1, 2] {
        for nested in [false, true] {
            for (left, right, width) in [
                (Some(10.), None, None),
                (None, Some(10.), None),
                (Some(10.), Some(20.), None),
                (Some(10.), None, Some(140.)),
            ] {
                for text in [
                    "Small",
                    "A much longer text that will wrap across multiple lines if space runs out",
                ] {
                    let measure = |zero| {
                        let mut s = Scene::new(300 * k, 240 * k, k as f32).unwrap();
                        let h = s
                            .append(
                                s.root(),
                                Style {
                                    position: Position::Absolute,
                                    inset: Rect {
                                        left: left.map_or(auto(), length),
                                        right: right.map_or(auto(), length),
                                        top: length(0.),
                                        bottom: auto(),
                                    },
                                    size: Size {
                                        width: width.map_or(auto(), length),
                                        height: auto(),
                                    },
                                    flex_direction: if nested {
                                        FlexDirection::Column
                                    } else {
                                        FlexDirection::Row
                                    },
                                    ..Default::default()
                                },
                                Visual::Empty,
                            )
                            .unwrap();
                        let line = if nested {
                            s.append(h, Style::default(), Visual::Empty).unwrap()
                        } else {
                            h
                        };
                        s.append(
                            line,
                            Style {
                                flex_grow: 1.,
                                flex_basis: if zero { length(0.) } else { auto() },
                                min_size: Size {
                                    width: length(0.),
                                    height: auto(),
                                },
                                ..Default::default()
                            },
                            Visual::Text(text.into(), 16., 400, Ink::Rgb(0)),
                        )
                        .unwrap();
                        s.render().unwrap();
                        s.layout_bounds(h).unwrap().unwrap()[2]
                    };
                    let natural = measure(false);
                    let expected = width.unwrap_or(if left.is_some() && right.is_some() {
                        270.
                    } else {
                        natural.min(290.)
                    });
                    let actual = measure(true);
                    if (actual - expected).abs() > 0.02 || actual <= 0. {
                        failures.push((
                            k,
                            nested,
                            left,
                            right,
                            width,
                            text.len(),
                            natural,
                            actual,
                            expected,
                        ));
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn absolute_flex_insets_resolve_against_padding_box() {
    for k in [1, 2] {
        for (left, width) in [(percent(0.25), 205.), (length(-10.), 285.)] {
            let mut s = Scene::new(400 * k, 200 * k, k as f32).unwrap();
            let parent = s
                .append(
                    s.root(),
                    Style {
                        border: Rect::length(10.),
                        padding: Rect::length(20.),
                        ..fixed(300., 180.)
                    },
                    Visual::Empty,
                )
                .unwrap();
            let h = s
                .append(
                    parent,
                    Style {
                        position: Position::Absolute,
                        inset: Rect {
                            left,
                            ..Rect::auto()
                        },
                        margin: Rect {
                            left: length(2.),
                            right: length(3.),
                            ..Rect::length(0.)
                        },
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            s.append(
                h,
                Style {
                    flex_grow: 1.,
                    flex_basis: length(0.),
                    min_size: Size {
                        width: length(0.),
                        height: auto(),
                    },
                    ..Default::default()
                },
                Visual::Text(
                    "Wide content repeated to force overflow of the available inline space".into(),
                    16.,
                    400,
                    Ink::Rgb(0),
                ),
            )
            .unwrap();
            s.render().unwrap();
            assert_eq!(s.layout_bounds(h).unwrap().unwrap()[2], width);
        }
    }
}

#[test]
fn absolute_flex_recomputes_on_resize_and_keeps_box_sizing() {
    for sizing in [BoxSizing::ContentBox, BoxSizing::BorderBox] {
        let mut scene = Scene::new(240, 200, 1.).unwrap();
        let style = Style {
            position: Position::Absolute,
            box_sizing: sizing,
            inset: Rect {
                right: percent(0.25),
                ..Rect::auto()
            },
            padding: Rect::length(4.),
            border: Rect::length(2.),
            ..Default::default()
        };
        let panel = scene
            .append(scene.root(), style.clone(), Visual::Empty)
            .unwrap();
        scene
            .append(
                panel,
                Style {
                    flex_basis: length(0.),
                    flex_grow: 1.,
                    min_size: Size {
                        width: length(0.),
                        height: auto(),
                    },
                    ..Default::default()
                },
                Visual::Text(
                    "Long content that needs more room than any of these panels provide.".into(),
                    16.,
                    400,
                    Ink::Rgb(0),
                ),
            )
            .unwrap();
        for width in [240, 320, 240] {
            scene.resize(width, 200, 1.).unwrap();
            scene.render().unwrap();
            assert_eq!(
                scene.layout_bounds(panel).unwrap().unwrap()[2],
                width as f32 * 0.75
            );
        }
        for (min, max, expected) in [(200., 250., 200.), (0., 120., 120.)] {
            let mut next = style.clone();
            next.min_size.width = length(min);
            next.max_size.width = length(max);
            scene
                .apply(vec![Change::Layout(panel, Box::new(next))])
                .unwrap();
            scene.render().unwrap();
            let outer = if sizing == BoxSizing::ContentBox {
                12.
            } else {
                0.
            };
            assert_eq!(
                scene.layout_bounds(panel).unwrap().unwrap()[2],
                expected + outer
            );
        }
    }
}
#[cfg(all(windows, feature = "text-input"))]
#[test]
fn input_columns_refresh_after_scale_change() {
    let mut s = Scene::new(400, 80, 1.).unwrap();
    let parent = s.append(s.root(), fixed(400., 60.), Visual::Empty).unwrap();
    let mut style = fixed(0., 30.);
    style.size.width = auto();
    let h = s.append(parent, style, Visual::Empty).unwrap();
    s.text_field(h, "Contact", "").unwrap();
    s.set_text_style(
        h,
        TextStyle {
            families: vec!["Arial".into()],
            ..Default::default()
        },
    )
    .unwrap();
    s.set_editor_font(h, 853. / 64., 400).unwrap();
    s.set_input_columns(h, Some(12)).unwrap();
    for (d, width) in [(1., 113.), (1.25, 108.8), (2., 109.), (1., 113.)] {
        s.resize((400. * d) as u32, (80. * d) as u32, d).unwrap();
        s.render().unwrap();
        assert!((s.layout_bounds(h).unwrap().unwrap()[2] - width).abs() < 0.001);
    }
}

#[cfg(all(windows, feature = "text-input"))]
#[test]
fn web_area_measures_device_rows_columns_gutter_and_relayout() {
    let mut s = Scene::new(480, 240, 1.).unwrap();
    let parent = s
        .append(s.root(), fixed(400., 100.), Visual::Empty)
        .unwrap();
    let mut style = fixed(0., 0.);
    style.size = Size {
        width: auto(),
        height: auto(),
    };
    style.align_self = Some(AlignSelf::START);
    let h = s.append(parent, style.clone(), Visual::Empty).unwrap();
    s.text_area(h, "Notes", "Alpha\nBeta").unwrap();
    s.set_text_style(
        h,
        TextStyle {
            families: vec!["NSimSun".into()],
            ..Default::default()
        },
    )
    .unwrap();
    s.set_editor_font(h, 853. / 64., 400).unwrap();
    assert!(s.set_editor_metrics(h, Some(0), 1, true, true).is_err());
    assert!(s.set_editor_metrics(h, Some(12), 0, true, true).is_err());
    s.set_editor_metrics(h, Some(12), 3, true, true).unwrap();
    for (scale, width, height) in [
        (1., 99., 45.),
        (1.25, 127., 54.),
        (1.5, 143., 69.),
        (1.75, 170., 78.),
        (2., 190., 93.),
        (1., 99., 45.),
    ] {
        s.resize((480. * scale) as u32, (240. * scale) as u32, scale)
            .unwrap();
        s.render().unwrap();
        let b = s.layout_bounds(h).unwrap().unwrap();
        assert!((b[2] * scale - width).abs() < 0.001, "{scale}: {b:?}");
        assert!((b[3] * scale - height).abs() < 0.001, "{scale}: {b:?}");
    }
    s.set_editor_metrics(h, Some(12), 2, false, true).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap().unwrap()[2..], [84., 30.]);
    style.size = Size {
        width: length(64.),
        height: length(22.),
    };
    s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap().unwrap()[2..], [64., 22.]);
}
