#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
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
fn panel() -> Visual {
    Visual::Panel(Ink::Rgb(0), 0.)
}
fn layout(s: &mut Scene, h: Handle, v: Style) {
    s.apply(vec![Change::Layout(h, Box::new(v))]).unwrap();
}
#[test]
fn logical_grid() {
    assert!(CAPABILITIES.contains(&("native-style", 1)));
    for k in [1, 2] {
        let mut s = Scene::new(180 * k, 120 * k, k as f32).unwrap();
        let mut grid = at(10., 10., 120., 90.);
        grid.display = Display::Grid;
        grid.grid_template_columns = vec![repeat(2u16, vec![length(50.)])];
        grid.grid_template_rows = vec![repeat(2u16, vec![length(30.)])];
        grid.gap = Size {
            width: length(7.),
            height: length(13.),
        };
        grid.justify_items = JustifyItems::END;
        let g = s.append(s.root(), grid, Visual::Empty).unwrap();
        let mut items = vec![];
        for i in 0..4 {
            let mut st = Style {
                size: Size {
                    width: length(10.),
                    height: length(10.),
                },
                ..Default::default()
            };
            if i == 3 {
                st.justify_self = Some(JustifySelf::START);
                st.margin.left = length(-2.);
                st.position = Position::Relative;
                st.inset.top = length(-3.);
            }
            items.push(s.append(g, st, panel()).unwrap());
        }
        s.render().unwrap();
        for (i, expected) in [
            (0, [50, 10, 60, 20]),
            (1, [107, 10, 117, 20]),
            (3, [65, 50, 75, 60]),
        ] {
            assert_eq!(
                s.bounds(items[i]).unwrap().unwrap().edges(),
                expected.map(|v| v * k as i32)
            );
        }
    }
}
#[test]
fn hidden_capture_focus_and_restore() {
    let mut s = Scene::new(140, 80, 1.).unwrap();
    let parent = s
        .append(s.root(), at(0., 0., 50., 50.), Visual::Empty)
        .unwrap();
    let a = s.append(parent, at(0., 0., 40., 40.), panel()).unwrap();
    let b = s.append(s.root(), at(70., 0., 40., 40.), panel()).unwrap();
    for h in [a, b] {
        s.control(h, "Action", Role::Button).unwrap()
    }
    s.render().unwrap();
    s.pointer_move(10, 10);
    assert!(s.control_state(a).unwrap().hover);
    s.dispatch(Input::Down(10, 10));
    assert!(s.control_state(a).unwrap().pressed);
    assert!(!s.control_state(a).unwrap().focus_visible);
    layout(
        &mut s,
        parent,
        Style {
            display: Display::None,
            ..Default::default()
        },
    );
    s.render().unwrap();
    assert_eq!(s.captured(), None);
    assert_eq!(s.focused(), Some(b));
    assert_eq!(s.hit_test(10, 10), None);
    assert!(s.semantics(a).is_none());
    assert_eq!(s.bounds(a).unwrap(), None);
    assert_eq!(s.pixels()[1410], 0xffffff);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(b));
    layout(&mut s, parent, at(0., 0., 50., 50.));
    s.render().unwrap();
    assert!(s.semantics(a).is_some());
    assert_eq!(s.pixels()[1410], 0);
    s.dispatch(Input::Tab(false));
    assert!(s.control_state(a).unwrap().focus_visible);
    s.dispatch(Input::Down(10, 10));
    s.set_disabled(a, true).unwrap();
    assert_eq!(s.captured(), None);
    assert!(s.control_state(a).unwrap().disabled);
    assert_eq!(s.hit_test(10, 10), None);
    s.set_disabled(a, false).unwrap();
    for event in [Input::Cancel, Input::Blur] {
        s.dispatch(Input::Down(10, 10));
        s.dispatch(event);
        assert!(!s.control_state(a).unwrap().pressed);
        assert!(!s.control_state(a).unwrap().hover)
    }
    assert_eq!(s.focused(), None);
    s.set_appearance(Appearance::Dark);
    assert_eq!(s.appearance(), Appearance::Dark);
    s.remove(a).unwrap();
    assert_eq!(s.control_state(a), Err(Error::Stale));
}
#[test]
fn nested_scroll() {
    let mut s = Scene::new(150, 150, 1.).unwrap();
    let outer = s
        .append(s.root(), at(10., 10., 80., 80.), Visual::Empty)
        .unwrap();
    s.scroll_area(outer, 160.).unwrap();
    let mut view = at(10., 10., 100., 50.);
    view.overflow.y = taffy::Overflow::Scroll;
    let inner = s.append(outer, view.clone(), Visual::Empty).unwrap();
    let content = s.append(inner, at(0., 0., 100., 120.), panel()).unwrap();
    s.control(content, "Row", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(95, 25), None);
    assert_eq!(s.pixels()[25 * 150 + 95], 0xffffff);
    assert_eq!(s.hit_test(25, 75), None);
    assert_eq!(s.scroll_range(inner), None);
    s.set_scroll_y(inner, true).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_range(inner), Some((0., 70.)));
    assert!(s.wheel(25, 25, 90.));
    s.render().unwrap();
    assert_eq!(s.scroll_range(inner), Some((70., 70.)));
    assert!(s.wheel(25, 25, 4.));
    s.render().unwrap();
    assert_eq!(s.scroll_range(outer).unwrap().0, 4.);
    s.scroll_to(inner, 0.).unwrap();
    s.render().unwrap();
    assert!(s.wheel(25, 25, -10.));
    assert!(!s.wheel(25, 25, -10.));
    s.scroll_to(inner, 70.).unwrap();
    view.size.height = length(70.);
    layout(&mut s, inner, view);
    s.render().unwrap();
    assert_eq!(s.scroll_range(inner), Some((50., 50.)));
    s.remove(content).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_range(inner), Some((0., 0.)));
    s.set_scroll_y(inner, false).unwrap();
    assert_eq!(s.scroll_range(inner), None);
}
#[test]
fn panel_damage() {
    let mut s = Scene::new(120, 80, 1.).unwrap();
    let mut st = at(10., 10., 40., 40.);
    st.border = Rect::length(3.);
    let h = s
        .append(s.root(), st, Visual::Panel(Ink::Rgba(0xff000080), 0.))
        .unwrap();
    s.control(h, "Panel", Role::Button).unwrap();
    let child = s
        .append(
            h,
            Style {
                size: Size {
                    width: length(1.),
                    height: length(1.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let mut deco = Decoration {
        border: Some(Ink::Rgb(0)),
        radii: [12., 0., 8., 4.],
        shadow: Some(Shadow {
            x: 12.,
            color: Ink::Rgb(0xabcdef),
            ..Default::default()
        }),
    };
    s.set_decoration(h, deco.clone()).unwrap();
    s.render().unwrap();
    assert_eq!(s.bounds(child).unwrap().unwrap().edges(), [13, 13, 14, 14]);
    assert_eq!(s.pixels()[1210], 0xffffff);
    assert_eq!(s.pixels()[1249], 0);
    assert_eq!(s.pixels()[30 * 120 + 20], 0xff7f7f);
    assert_eq!(s.pixels()[30 * 120 + 55], 0xabcdef);
    assert_eq!(s.hit_test(55, 30), None);
    deco.shadow.as_mut().unwrap().x = 45.;
    s.set_decoration(h, deco).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[30 * 120 + 51], 0xffffff);
    assert_eq!(s.pixels()[30 * 120 + 70], 0xabcdef);
    s.remove(h).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[30 * 120 + 70], 0xffffff);
}
#[test]
fn text_metrics_and_pixels() {
    let mut s = Scene::new(160, 180, 1.).unwrap();
    let mut st = at(0., 0., 60., 100.);
    st.size.height = auto();
    let h = s
        .append(
            s.root(),
            st.clone(),
            Visual::Text(
                "Á 中文 abcdefghijklmnop".into(),
                14.,
                400,
                Ink::Rgba(0x00000080),
            ),
        )
        .unwrap();
    let mut text = TextStyle {
        families: vec!["Missing Family".into(), "sans-serif".into()],
        wrap: true,
        line_height: Some(22.),
        ..Default::default()
    };
    s.set_text_style(h, text.clone()).unwrap();
    s.render().unwrap();
    assert!(s.bounds(h).unwrap().unwrap().edges()[3] >= 44);
    assert!(s.pixels().iter().all(|c| c & 255 >= 127));
    assert!(s.pixels()[160 * 22..].iter().any(|p| *p != 0xffffff));
    text.wrap = false;
    text.ellipsis = true;
    text.align = TextAlign::Right;
    s.set_text_style(h, text).unwrap();
    s.render().unwrap();
    assert_eq!(s.bounds(h).unwrap().unwrap().edges()[3], 22);
    assert!(s.pixels().iter().any(|p| *p != 0xffffff));
    assert!(s.pixels()[160 * 22..].iter().all(|p| *p == 0xffffff));
    st.size.width = length(1.);
    layout(&mut s, h, st);
    s.render().unwrap();
    assert!(s.pixels().iter().all(|p| *p == 0xffffff));
}

#[test]
fn text_alignment_and_grapheme_ellipsis() {
    let mut s = Scene::new(160, 60, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            at(0., 0., 160., 60.),
            Visual::Text("ABC".into(), 18., 400, Ink::Rgb(0)),
        )
        .unwrap();
    for (align, start, end) in [
        (TextAlign::Left, 0, 60),
        (TextAlign::Center, 45, 90),
        (TextAlign::Right, 95, 160),
    ] {
        s.set_text_style(
            h,
            TextStyle {
                align,
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let left = s
            .pixels()
            .iter()
            .enumerate()
            .filter(|(_, c)| **c != 0xffffff)
            .map(|(i, _)| i % 160)
            .min()
            .unwrap();
        assert!((start..end).contains(&left));
    }
    s.set_text_style(
        h,
        TextStyle {
            ellipsis: true,
            ..Default::default()
        },
    )
    .unwrap();
    let draw = |s: &mut Scene, value: &str| {
        s.apply(vec![Change::Visual(
            h,
            Visual::Text(value.into(), 18., 400, Ink::Rgb(0)),
        )])
        .unwrap();
        s.render().unwrap();
        s.pixels().to_vec()
    };
    let mut found = false;
    for w in 20..65 {
        layout(&mut s, h, at(0., 0., w as f32, 60.));
        let truncated = draw(&mut s, "ÁWWWWWWWW");
        let expected = draw(&mut s, "Á…");
        if truncated == expected && expected != draw(&mut s, "…") {
            found = true;
            break;
        }
    }
    assert!(found);
}

#[test]
fn stacking_tracks_subtrees_damage_and_modal_priority() {
    assert!(CAPABILITIES.contains(&("stacking", 1)));
    for k in [1, 2] {
        let mut s = Scene::new(100 * k, 100 * k, k as f32).unwrap();
        let parent = s
            .append(s.root(), at(5., 5., 40., 40.), Visual::Empty)
            .unwrap();
        let a = s.append(parent, at(0., 0., 40., 40.), panel()).unwrap();
        let b = s
            .append(
                s.root(),
                at(15., 15., 40., 40.),
                Visual::Panel(Ink::Rgb(0xff0000), 0.),
            )
            .unwrap();
        for h in [a, b] {
            s.control(h, "Target", Role::Button).unwrap();
        }
        let check = |s: &Scene, h, color| {
            let x = 20 * k;
            assert_eq!(s.hit_test(x as i32, x as i32), Some(h));
            assert_eq!(s.pixels()[(x * 100 * k + x) as usize], color);
        };
        s.set_z_index(a, i32::MAX).unwrap();
        s.render().unwrap();
        check(&s, b, 0xff0000);
        let original = s.bounds(b).unwrap();
        s.set_z_index(parent, 1).unwrap();
        assert!(s.render().unwrap().damage.is_some());
        check(&s, a, 0);
        assert_eq!(original, s.bounds(b).unwrap());
        s.set_z_index(parent, 1).unwrap();
        assert!(s.render().unwrap().damage.is_none());
        s.set_z_index(b, 1).unwrap();
        s.render().unwrap();
        check(&s, b, 0xff0000);
        s.set_z_index(b, -1).unwrap();
        s.render().unwrap();
        check(&s, a, 0);
        let popup = s.popup(a, 20., 20., panel()).unwrap();
        s.set_z_index(popup, i32::MIN).unwrap();
        s.render().unwrap();
        assert_eq!(s.display_list().last().unwrap().node, popup);
        s.dismiss();
        s.remove(parent).unwrap();
        s.render().unwrap();
        check(&s, b, 0xff0000);
        assert_eq!(s.set_z_index(a, 0), Err(Error::Stale));
        assert_eq!(s.set_z_index(s.root(), 1), Err(Error::Invalid));
    }
}
