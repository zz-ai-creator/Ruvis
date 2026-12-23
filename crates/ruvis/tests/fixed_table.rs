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
                let c = s.append(row, st, Visual::Empty).unwrap();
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
        cells.push(cell);
    }
    scene.set_fixed_table(table, Some(2)).unwrap();
    for (width, height) in [(480, 24.), (150, 40.), (480, 24.)] {
        scene.resize(width, 200, 1.).unwrap();
        scene.render().unwrap();
        for &cell in &cells {
            assert_eq!(scene.layout_bounds(cell).unwrap().unwrap()[3], height);
        }
    }
}
