#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};

#[test]
fn equal_columns_and_shared_rules() {
    let mut s = Scene::new(608, 300, 1.).unwrap();
    let table = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: percent(1.),
                    height: auto(),
                },
                align_self: Some(AlignSelf::START),
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.set_fixed_table(table, Some(3)).unwrap();
    s.control(table, "Files", Role::Table([3, 3])).unwrap();
    let mut rows = vec![];
    let mut cells = vec![];
    for n in [1, 2] {
        let g = s.append(table, Style::default(), Visual::Empty).unwrap();
        for _ in 0..n {
            let mut st = Style::default();
            st.border.bottom = length(1.);
            let row = s.append(g, st, Visual::Panel(Ink::Rgba(0), 0.)).unwrap();
            s.set_decoration(
                row,
                Decoration {
                    border: Some(Ink::Rgb(0x123456)),
                    ..Default::default()
                },
            )
            .unwrap();
            s.control(row, "", Role::Row(rows.len())).unwrap();
            for j in 0..3 {
                let mut st = Style::default();
                st.padding.left = length(8.);
                st.padding.right = length(8.);
                if !rows.is_empty() {
                    st.size.height = length(44.);
                }
                let c = s
                    .append(row, st, Visual::Panel(Ink::Rgb(0xf5f5f5), 0.))
                    .unwrap();
                let cell = GridCell {
                    range: GridRange {
                        start: [rows.len(), j],
                        end: [rows.len() + 1, j + 1],
                    },
                    selected: false,
                };
                s.control(
                    c,
                    "",
                    if rows.is_empty() {
                        Role::ColumnHeader(cell)
                    } else {
                        Role::Cell(cell)
                    },
                )
                .unwrap();
                let mut content = Style::default();
                content.size.height = length(if rows.is_empty() { 32. } else { 20. });
                s.append(c, content, Visual::Empty).unwrap();
                cells.push(c);
            }
            rows.push(row);
        }
    }
    s.render().unwrap();
    let bounds = |h| s.layout_bounds(h).unwrap().unwrap();
    assert_eq!(bounds(table), [0., 0., 608., 123.]);
    assert_eq!(bounds(rows[0]), [0., 0., 608., 32.5]);
    assert_eq!(bounds(cells[3]), [0., 32.5, 202.65625, 45.]);
    assert_eq!(bounds(cells[8]), [405.3125, 77.5, 202.6875, 45.]);
    let lines: Vec<_> = (0..124)
        .filter(|y| s.pixels()[y * 608 + 2] & 0xffffff == 0x123456)
        .collect();
    assert_eq!(lines, [32, 77, 122]);
    assert_eq!(s.pixels()[31 * 608 + 2] & 0xffffff, 0xf5f5f5);
    s.resize(300, 300, 1.).unwrap();
    s.render().unwrap();
    assert_eq!(
        s.layout_bounds(cells[8]).unwrap().unwrap(),
        [200., 77.5, 100., 45.]
    );
    s.set_fixed_table(table, None).unwrap();
    s.render().unwrap();
    assert_ne!(
        s.layout_bounds(rows[0]).unwrap(),
        Some([0., 0., 300., 32.5])
    );
}

#[test]
fn empty_then_wrapped_cells_share_the_tallest_content() {
    let mut scene = Scene::new(480, 200, 1.).unwrap();
    let table = scene
        .append(
            scene.root(),
            Style {
                size: Size {
                    width: percent(1.),
                    height: auto(),
                },
                align_self: Some(AlignSelf::START),
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    scene.set_fixed_table(table, Some(0)).unwrap();
    scene.render().unwrap();
    let group = scene
        .append(table, Style::default(), Visual::Empty)
        .unwrap();
    let row = scene
        .append(group, Style::default(), Visual::Empty)
        .unwrap();
    scene.render().unwrap();
    let mut cells = vec![];
    for value in ["Research notes", "Ada"] {
        let mut cs = Style::default();
        cs.size.height = length(24.);
        let cell = scene.append(row, cs, Visual::Empty).unwrap();
        let text = scene
            .append(
                cell,
                Style::default(),
                Visual::Text(value.into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        scene
            .set_text_style(
                text,
                TextStyle {
                    wrap: true,
                    line_height: Some(20.),
                    ..Default::default()
                },
            )
            .unwrap();
        cells.push((cell, text));
    }
    scene.set_fixed_table(table, Some(2)).unwrap();
    for (width, height) in [(480, 24.), (150, 40.), (480, 24.)] {
        scene.resize(width, 200, 1.).unwrap();
        scene.render().unwrap();
        for &(cell, text) in &cells {
            let [_, y, _, h] = scene.layout_bounds(cell).unwrap().unwrap();
            assert_eq!(h, height);
            let [_, ty, _, th] = scene.layout_bounds(text).unwrap().unwrap();
            assert_eq!(ty - y, (h - th) / 2.);
        }
    }
}

#[test]
fn header_sort_distinguishes_absence_and_clears_on_role_change() {
    let mut scene = Scene::new(120, 60, 1.).unwrap();
    let h = scene
        .append(
            scene.root(),
            Style {
                size: Size {
                    width: length(80.),
                    height: length(30.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let cell = GridCell {
        range: GridRange {
            start: [0, 0],
            end: [1, 1],
        },
        selected: false,
    };
    assert!(scene.set_aria_sort(h, Some(AriaSort::Ascending)).is_err());
    for role in [
        Role::ColumnHeader(cell.clone()),
        Role::RowHeader(cell.clone()),
        Role::GridColumnHeader(cell.range),
    ] {
        scene.control(h, "Name", role.clone()).unwrap();
        scene.render().unwrap();
        scene.trace(32);
        scene.drain_records().for_each(drop);
        for value in [
            None,
            Some(AriaSort::None),
            Some(AriaSort::Ascending),
            Some(AriaSort::Ascending),
            Some(AriaSort::Descending),
            Some(AriaSort::Other),
            None,
        ] {
            let old = scene.aria_sort(h);
            scene.set_aria_sort(h, value).unwrap();
            let events: Vec<_> = scene.drain_records().map(|r| r.event).collect();
            assert_eq!(
                events,
                if old == value {
                    vec![]
                } else {
                    vec![Event::Semantics(h)]
                }
            );
            let snapshot = scene.snapshot().unwrap();
            let view = snapshot.views.iter().find(|v| v.draw.node == h).unwrap();
            assert_eq!(view.aria_sort, value);
            assert_eq!(view.control, Some(("Name".into(), role.clone())));
            assert_eq!(scene.focused(), None);
        }
        scene.set_aria_sort(h, Some(AriaSort::Other)).unwrap();
        scene.control(h, "Renamed", role.clone()).unwrap();
        assert_eq!(scene.aria_sort(h), Some(AriaSort::Other));
        scene.control(h, "", Role::Cell(cell.clone())).unwrap();
        assert_eq!(scene.aria_sort(h), None);
        assert!(scene.set_aria_sort(h, Some(AriaSort::None)).is_err());
    }
    scene.control(h, "", Role::RowHeader(cell)).unwrap();
    scene.set_aria_sort(h, Some(AriaSort::Descending)).unwrap();
    scene.remove(h).unwrap();
    assert_eq!(scene.aria_sort(h), None);
    assert!(scene.set_aria_sort(h, None).is_err());
}

#[test]
fn block_cells_center_intrinsic_content_and_ignore_child_flex_basis() {
    for (minimum, expected) in [(44., 44.), (34., 36.), (24., 36.)] {
        let mut s = Scene::new(300, 150, 1.).unwrap();
        let table = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: percent(1.),
                        height: auto(),
                    },
                    align_self: Some(AlignSelf::START),
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        s.set_fixed_table(table, Some(2)).unwrap();
        let group = s.append(table, Style::default(), Visual::Empty).unwrap();
        let row = s.append(group, Style::default(), Visual::Empty).unwrap();
        let mut cs = Style::default();
        cs.size.height = length(minimum);
        let cell = s.append(row, cs.clone(), Visual::Empty).unwrap();
        let other = s.append(row, cs, Visual::Empty).unwrap();
        let content = s
            .append(
                cell,
                Style {
                    flex_grow: 1.,
                    flex_shrink: 1.,
                    flex_basis: length(0.),
                    flex_direction: FlexDirection::Column,
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        for (label, height) in [("Draft", 20.), ("Document", 16.)] {
            let h = s
                .append(
                    content,
                    Style::default(),
                    Visual::Text(label.into(), 12., 400, Ink::Rgb(0)),
                )
                .unwrap();
            s.set_text_style(
                h,
                TextStyle {
                    line_height: Some(height),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        s.render().unwrap();
        let bounds = |h| s.layout_bounds(h).unwrap().unwrap();
        assert_eq!(bounds(row)[3], expected);
        assert_eq!(bounds(other)[3], expected);
        assert_eq!(bounds(content), [0., (expected - 36.) / 2., 150., 36.]);
        assert_eq!(s.properties(content).unwrap().1.flex_basis, length(0.));
    }
}

#[test]
fn first_row_widths_are_shared_across_groups_and_resolved_after_resize() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new((608. * scale) as u32, 240, scale).unwrap();
        let table = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: percent(1.),
                        height: auto(),
                    },
                    align_self: Some(AlignSelf::START),
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        s.set_fixed_table(table, Some(4)).unwrap();
        let mut cells = vec![];
        for row in 0..2 {
            let g = s.append(table, Style::default(), Visual::Empty).unwrap();
            let mut rs = Style::default();
            rs.border.bottom = length(1.);
            let r = s.append(g, rs, Visual::Panel(Ink::Rgba(0), 0.)).unwrap();
            s.set_decoration(
                r,
                Decoration {
                    border: Some(Ink::Rgb(0x123456)),
                    ..Default::default()
                },
            )
            .unwrap();
            for col in 0..4 {
                let mut style = Style::default();
                style.size.height = length(32.);
                style.padding.left = length(8.);
                style.padding.right = length(8.);
                if row == 0 && col == 0 {
                    style.size.width = length(44.);
                }
                if row == 1 && col == 1 {
                    style.size.width = length(90.);
                }
                cells.push(s.append(r, style, Visual::Empty).unwrap());
            }
        }
        let verify = |s: &mut Scene, expected: [f32; 4]| {
            s.render().unwrap();
            for (row, items) in cells.chunks(4).enumerate() {
                let mut x = 0.;
                for (&c, w) in items.iter().zip(expected) {
                    let [left, _, width, height] = s.layout_bounds(c).unwrap().unwrap();
                    assert_eq!(
                        [left, width, height],
                        [x, w, if row == 0 { 32.5 } else { 33. }]
                    );
                    x += w;
                }
            }
            let [_, _, width, height] = s.layout_bounds(table).unwrap().unwrap();
            assert_eq!(height, 66.);
            let [w, h] = s.physical_size();
            let stride = w as usize;
            assert_eq!(stride, (width * scale).round() as usize);
            // Independent flex groups reproduce the row clips, including
            // the half-rule reserved on each side of the shared boundary.
            let mut reference = Scene::new(w, h, scale).unwrap();
            let column = Style {
                flex_direction: FlexDirection::Column,
                size: Size {
                    width: length(width),
                    height: length(66.),
                },
                ..Default::default()
            };
            let container = reference
                .append(reference.root(), column, Visual::Empty)
                .unwrap();
            for height in [32.5, 33.] {
                let mut group = Style::default();
                group.size.height = length(height);
                let parent = reference.append(container, group, Visual::Empty).unwrap();
                let mut style = Style {
                    size: Size {
                        width: length(width),
                        height: length(height),
                    },
                    ..Default::default()
                };
                style.border.bottom = length(1.);
                let panel = reference
                    .append(parent, style, Visual::Panel(Ink::Rgba(0), 0.))
                    .unwrap();
                reference
                    .set_decoration(
                        panel,
                        Decoration {
                            border: Some(Ink::Rgb(0x123456)),
                            ..Default::default()
                        },
                    )
                    .unwrap();
            }
            reference.render().unwrap();
            for edge in [33., 66.] {
                let y = (edge * scale).round() as usize - 1;
                let band = (y - 2) * stride..(y + 3) * stride;
                let expected = &reference.pixels()[band.clone()];
                assert!(
                    expected
                        .chunks_exact(stride)
                        .any(|line| line.iter().all(|v| v & 0xffffff != 0xffffff))
                );
                if scale.fract() == 0. {
                    assert!(
                        expected
                            .chunks_exact(stride)
                            .any(|line| line.iter().all(|v| v & 0xffffff == 0x123456))
                    );
                }
                assert_eq!(&s.pixels()[band], expected, "scale={scale} edge={edge}");
            }
        };
        verify(&mut s, [44., 188., 188., 188.]);
        s.resize((300. * scale) as u32, 240, scale).unwrap();
        verify(&mut s, [44., 85.328125, 85.328125, 85.34375]);
        let mut first = s.properties(cells[0]).unwrap().1.clone();
        first.box_sizing = taffy::BoxSizing::ContentBox;
        s.apply(vec![Change::Layout(cells[0], Box::new(first.clone()))])
            .unwrap();
        verify(&mut s, [60., 80., 80., 80.]);
        first.size.width = auto();
        let mut last = s.properties(cells[3]).unwrap().1.clone();
        last.size.width = length(44.);
        s.apply(vec![
            Change::Layout(cells[0], Box::new(first)),
            Change::Layout(cells[3], Box::new(last)),
        ])
        .unwrap();
        verify(&mut s, [85.328125, 85.328125, 85.34375, 44.]);
        let assign = |s: &mut Scene, widths: [Option<f32>; 4]| {
            let changes = cells
                .iter()
                .take(4)
                .zip(widths)
                .map(|(&c, w)| {
                    let mut st = s.properties(c).unwrap().1.clone();
                    st.box_sizing = taffy::BoxSizing::BorderBox;
                    st.size.width = w.map_or_else(auto, length);
                    Change::Layout(c, Box::new(st))
                })
                .collect();
            s.apply(changes).unwrap();
        };
        assign(&mut s, [Some(44.), Some(50.), None, None]);
        verify(&mut s, [44., 50., 103., 103.]);
        assign(&mut s, [Some(44.), Some(50.), Some(60.), Some(70.)]);
        verify(&mut s, [58.921875, 66.953125, 80.34375, 93.78125]);
        assign(&mut s, [None; 4]);
        verify(&mut s, [75.; 4]);
    }
}

#[test]
fn transparent_rule_and_positioned_outline() {
    for scale in [1., 2.] {
        let mut s = Scene::new(120, 120, scale).unwrap();
        let table = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(60.),
                        height: auto(),
                    },
                    align_self: Some(AlignSelf::START),
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb(0xffffff), 0.),
            )
            .unwrap();
        s.set_fixed_table(table, Some(2)).unwrap();
        let mut cells = vec![];
        let mut parents = vec![];
        for color in [0x112233, 0x445566] {
            let group = s.append(table, Style::default(), Visual::Empty).unwrap();
            let mut rs = Style::default();
            rs.border.bottom = length(1.);
            let row = s
                .append(group, rs, Visual::Panel(Ink::Rgb(color), 0.))
                .unwrap();
            s.set_decoration(
                row,
                Decoration {
                    border: Some(Ink::Rgba(0)),
                    ..Default::default()
                },
            )
            .unwrap();
            parents.extend([group, row]);
            for positioned in [false, true] {
                let mut style = Style::default();
                style.size.height = length(20.);
                let cell = s.append(row, style, Visual::Empty).unwrap();
                s.set_positioned_paint(cell, positioned).unwrap();
                cells.push(cell);
            }
        }
        s.render().unwrap();
        let k = scale as usize;
        let pixel = |s: &Scene, x: usize, y: usize| s.pixels()[120 * y * k + x * k] & 0xffffff;
        assert_eq!(pixel(&s, 10, 20), 0x112233);
        assert_eq!(pixel(&s, 40, 20), 0xffffff);
        assert_eq!(pixel(&s, 40, 21), 0x445566);
        s.set_outer_outline(cells[1], Some((2., Ink::Rgb(0xff0000))))
            .unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 40, 21), 0x445566);
        for parent in parents {
            s.set_overflow_visible(parent, true, true).unwrap();
        }
        s.render().unwrap();
        assert_eq!(pixel(&s, 40, 21), 0xff0000);
        s.set_outer_outline(cells[1], None).unwrap();
        s.render().unwrap();
        assert_eq!(pixel(&s, 40, 21), 0x445566);
    }
}

#[test]
fn positive_positioned_cell_child_crosses_sibling_without_moving_tab_stops() {
    for k in [1, 2] {
        let mut s = Scene::new(120 * k, 60 * k, k as f32).unwrap();
        let table = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(120.),
                        height: auto(),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        s.set_fixed_table(table, Some(2)).unwrap();
        let group = s.append(table, Style::default(), Visual::Empty).unwrap();
        let row = s.append(group, Style::default(), Visual::Empty).unwrap();
        let mut cell = Style::default();
        cell.size.height = length(40.);
        let left = s.append(row, cell.clone(), Visual::Empty).unwrap();
        let right = s
            .append(row, cell, Visual::Panel(Ink::Rgb(0xabcdef), 0.))
            .unwrap();
        for h in [left, right] {
            s.set_positioned_paint(h, true).unwrap();
            s.set_overflow_visible(h, true, true).unwrap();
        }
        let mut style = Style {
            position: Position::Absolute,
            ..Default::default()
        };
        style.size = Size {
            width: length(16.),
            height: length(32.),
        };
        style.inset.left = length(52.);
        style.inset.top = length(0.);
        let h = s
            .append(left, style, Visual::Panel(Ink::Rgb(0x123456), 0.))
            .unwrap();
        s.set_positioned_paint(h, true).unwrap();
        s.set_outer_outline(left, Some((2., Ink::Rgb(0xff0000))))
            .unwrap();
        s.control(h, "Handle", Role::Separator).unwrap();
        s.set_focusable(h, Some(true)).unwrap();
        s.set_pointer_click(h, true).unwrap();
        s.control(right, "Next", Role::Button).unwrap();
        let x = 60 * k as i32;
        let pixel = |s: &Scene| s.pixels()[120 * k as usize * 10 + x as usize] & 0xffffff;
        s.render().unwrap();
        s.pointer_move(x, 10);
        assert_eq!(s.hovered_node(), Some(right));
        s.set_z_index(h, 1).unwrap();
        s.render().unwrap();
        assert_eq!(s.hovered_node(), Some(h));
        assert_eq!(pixel(&s), 0x123456);
        // A layout change under a stationary pointer must update CSS hover too.
        s.set_retained_hover(true);
        for (offset, expected) in [(32., right), (52., h)] {
            let mut moved = s.properties(h).unwrap().1.clone();
            moved.inset.left = length(offset);
            s.apply(vec![Change::Layout(h, Box::new(moved))]).unwrap();
            s.render().unwrap();
            assert_eq!(s.hovered_node(), Some(expected));
            assert_eq!(s.retained_hovered_node(), Some(expected));
        }
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(h));
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(right));
        s.set_z_index(right, 2).unwrap();
        s.render().unwrap();
        assert_eq!(s.hovered_node(), Some(right));
        s.set_z_index(right, 0).unwrap();
        s.set_opacity(left, 0.5).unwrap();
        s.render().unwrap();
        assert_eq!(s.hovered_node(), Some(right));
        s.set_opacity(left, 1.).unwrap();
        s.set_overflow_visible(left, false, false).unwrap();
        s.render().unwrap();
        assert_eq!(s.hovered_node(), Some(right));
    }
}
