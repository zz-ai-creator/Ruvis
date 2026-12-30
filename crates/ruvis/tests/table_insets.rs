#![cfg(feature = "ui-core")]

use ruvis::ui::{taffy::prelude::*, *};

#[test]
fn collapsed_rules_bound_absolute_insets_across_row_groups() {
    for k in [1, 2] {
        let mut s = Scene::new(120 * k, 96 * k, k as f32).unwrap();
        let table = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: length(120.),
                        height: auto(),
                    },
                    align_self: Some(AlignSelf::START),
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        s.set_fixed_table(table, Some(1)).unwrap();
        let mut pairs = Vec::new();
        for height in [32., 44.] {
            let group = s.append(table, Style::default(), Visual::Empty).unwrap();
            let mut rs = Style::default();
            rs.border.bottom = length(1.);
            let row = s
                .append(group, rs, Visual::Panel(Ink::Rgba(0), 0.))
                .unwrap();
            s.set_decoration(
                row,
                Decoration {
                    border: Some(Ink::Rgb(0x123456)),
                    ..Default::default()
                },
            )
            .unwrap();
            // Like a positioned table header, the cell owns the absolute
            // containing block, not just the paint order of its children.
            let mut cs = Style {
                position: Position::Relative,
                ..Default::default()
            };
            cs.size.height = length(height);
            cs.padding.top = length(2.);
            cs.padding.bottom = length(3.);
            cs.border.left = length(2.);
            let cell = s
                .append(row, cs, Visual::Panel(Ink::Rgb(0xeeeeee), 0.))
                .unwrap();
            s.set_positioned_paint(cell, true).unwrap();
            s.set_decoration(
                cell,
                Decoration {
                    border: Some(Ink::Rgb(0x336699)),
                    ..Default::default()
                },
            )
            .unwrap();
            let mut abs = Style {
                position: Position::Absolute,
                ..Default::default()
            };
            abs.inset.top = length(0.);
            abs.inset.bottom = length(0.);
            abs.inset.right = length(0.);
            abs.size.width = length(8.);
            let h = s
                .append(cell, abs, Visual::Panel(Ink::Rgb(0x55aaee), 0.))
                .unwrap();
            s.set_positioned_paint(h, true).unwrap();
            s.set_z_index(h, 1).unwrap();
            s.control(h, "Resize", Role::Separator).unwrap();
            s.set_pointer_click(h, true).unwrap();
            pairs.push((cell, h));
        }
        s.render().unwrap();
        let bounds = |h| s.layout_bounds(h).unwrap().unwrap();
        assert_eq!(bounds(table), [0., 0., 120., 78.]);
        assert_eq!(bounds(pairs[0].0), [0., 0., 120., 32.5]);
        assert_eq!(bounds(pairs[1].0), [0., 32.5, 120., 45.]);
        assert_eq!(bounds(pairs[0].1), [112., 0., 8., 32.]);
        assert_eq!(bounds(pairs[1].1), [112., 33., 8., 44.]);
        let px = |x: u32, y: u32| s.pixels()[((y * 120 * k + x) * k) as usize] & 0xffffff;
        assert_eq!(px(0, 12), 0x336699);
        assert_eq!(px(60, 33), 0xeeeeee);
        for y in [32, 77] {
            assert_eq!(px(116, y - 1), 0x55aaee);
            assert_eq!(px(116, y), 0x123456);
        }
        for &(cell, h) in &pairs {
            assert_eq!(s.properties(cell).unwrap().1.padding.top, length(2.));
            assert_eq!(s.properties(h).unwrap().1.inset.bottom, length(0.));
        }
        let k = k as i32;
        s.pointer_move(116 * k, 32 * k - 1);
        assert_eq!(s.hovered_node(), Some(pairs[0].1));
        s.pointer_move(116 * k, 32 * k);
        assert!(!pairs.iter().any(|(_, h)| s.hovered_node() == Some(*h)));
        s.pointer_move(116 * k, 33 * k);
        assert_eq!(s.hovered_node(), Some(pairs[1].1));
    }
}

#[test]
fn bottom_anchor_keeps_the_authored_offset_when_the_rule_changes() {
    let mut s = Scene::new(100, 64, 1.).unwrap();
    let table = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(100.),
                    height: auto(),
                },
                align_self: Some(AlignSelf::START),
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.set_fixed_table(table, Some(1)).unwrap();
    let group = s.append(table, Style::default(), Visual::Empty).unwrap();
    let row = s.append(group, Style::default(), Visual::Empty).unwrap();
    let mut cell_style = Style {
        position: Position::Relative,
        ..Default::default()
    };
    cell_style.size.height = length(32.);
    let cell = s.append(row, cell_style, Visual::Empty).unwrap();
    s.set_positioned_paint(cell, true).unwrap();
    let mut anchors = Vec::new();
    for offset in [2., -1.] {
        let mut style = Style {
            position: Position::Absolute,
            size: Size {
                width: length(5.),
                height: length(4.),
            },
            ..Default::default()
        };
        style.inset.bottom = length(offset);
        style.inset.left = length(4.);
        let child = s.append(cell, style, Visual::Empty).unwrap();
        anchors.push((child, offset));
    }
    for width in [0., 2., 3., 1., 0.] {
        let mut style = Style::default();
        style.border.bottom = length(width);
        s.apply(vec![Change::Layout(row, Box::new(style))]).unwrap();
        s.render().unwrap();
        for &(child, offset) in &anchors {
            assert_eq!(
                s.layout_bounds(child).unwrap().unwrap(),
                [4., 28. - offset, 5., 4.]
            );
            let inset = s.properties(child).unwrap().1.inset;
            assert!(inset.top.is_auto());
            assert_eq!(inset.bottom, length(offset));
        }
    }
}
