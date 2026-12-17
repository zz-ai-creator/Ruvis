#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};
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
#[test]
fn multiline_visual_navigation_and_ime() {
    let mut s = Scene::new(220, 160, 1.).unwrap();
    let h = s
        .append(s.root(), at(10., 10., 170., 120.), Visual::Empty)
        .unwrap();
    s.text_area(h, "Notes", "one\r\ntwo\nאבג").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    s.render().unwrap();
    let last = s.caret_area().unwrap();
    s.edit(Edit::Up(true));
    s.render().unwrap();
    assert!(s.caret_area().unwrap()[1] < last[1]);
    assert!(!s.editor(h).unwrap().selected().is_empty());
    s.edit(Edit::All);
    s.edit(Edit::Commit(
        "Á\n漢字\nhello world hello world hello world".into(),
    ));
    s.render().unwrap();
    assert!(s.caret_area().unwrap()[1] > last[1]);
    s.edit(Edit::Undo);
    assert_eq!(s.editor(h).unwrap().text(), "one\ntwo\nאבג");
    s.edit(Edit::Redo);
    s.render().unwrap();
    s.place_caret_at(21, 21, false);
    assert_eq!(s.editor(h).unwrap().position(), 0);
    s.edit(Edit::Preedit("かな".into(), Some((3, 3))));
    s.render().unwrap();
    assert!(s.editor(h).unwrap().composing());
    s.edit(Edit::Cancel);
    s.edit(Edit::Commit("a\nb".into()));
    assert!(s.editor(h).unwrap().text().starts_with("a\nb"));
    s.edit(Edit::All);
    s.edit(Edit::Commit("אבג".into()));
    s.render().unwrap();
    let a = s.caret_area().unwrap()[0];
    s.edit(Edit::Right(false));
    s.render().unwrap();
    assert!(s.caret_area().unwrap()[0] > a);
    s.edit(Edit::All);
    s.edit(Edit::Commit("a👩‍💻".into()));
    s.render().unwrap();
    s.edit(Edit::Left(false));
    assert_eq!(s.editor(h).unwrap().position(), 1);
}
#[test]
fn reveal_and_drag_both_axes() {
    let mut s = Scene::new(200, 160, 1.).unwrap();
    let mut v = at(0., 0., 100., 80.);
    v.overflow.x = taffy::Overflow::Scroll;
    v.overflow.y = taffy::Overflow::Scroll;
    let h = s.append(s.root(), v, Visual::Empty).unwrap();
    let far = s.append(h, at(180., 140., 20., 20.), panel()).unwrap();
    s.scroll_axes(h, true, true).unwrap();
    s.render().unwrap();
    assert_eq!(s.horizontal_range(h), Some((0., 100.)));
    assert!(s.reveal(h, far).unwrap());
    s.render().unwrap();
    assert_eq!(s.bounds(far).unwrap().unwrap().edges(), [80, 60, 100, 80]);
    assert!(s.wheel_xy(10, 10, -100., -80.));
    s.render().unwrap();
    assert_eq!(s.scroll_range(h).unwrap().0, 0.);
    s.dispatch(Input::Down(10, 78));
    s.pointer_move(70, 78);
    s.dispatch(Input::Up(70, 78));
    s.render().unwrap();
    assert_eq!(s.horizontal_range(h).unwrap().0, 100.);
    s.dispatch(Input::Down(98, 10));
    s.pointer_move(98, 60);
    s.dispatch(Input::Up(98, 60));
    assert_eq!(s.scroll_range(h).unwrap().0, 80.);
}
#[test]
fn bounded_composite_rows_retain_keys() {
    let mut s = Scene::new(120, 90, 1.).unwrap();
    let v = s
        .append(s.root(), at(0., 0., 100., 80.), Visual::Empty)
        .unwrap();
    let mut keys: Vec<_> = (0..10000).map(|i| (i, 20. + (i % 3) as f32)).collect();
    s.keyed_list(v, &keys, |s, row, key| {
        let child = s.append(row, at(0., 0., 80., 18.), panel())?;
        s.control(child, key.to_string(), Role::Button)
    })
    .unwrap();
    s.render().unwrap();
    let old = s.keyed_row(v, 1).unwrap();
    keys.insert(0, (10001, 31.));
    s.update_keyed(v, &keys).unwrap();
    s.render().unwrap();
    assert_eq!(s.keyed_row(v, 1), Some(old));
    assert_eq!(s.scroll_range(v).unwrap().0, 31.);
    keys.remove(0);
    keys[1].1 = 33.;
    s.update_keyed(v, &keys).unwrap();
    s.render().unwrap();
    assert_eq!(s.keyed_row(v, 1), Some(old));
    for i in 1..200 {
        s.scroll_to(v, i as f64 * 999.).unwrap();
        s.render().unwrap();
        assert!(s.display_list().len() <= 12)
    }
    assert!(s.bounds(old).is_err());
    assert_eq!(
        s.update_keyed(v, &[(2, 20.), (2, 40.)]),
        Err(Error::Invalid)
    );
    s.remove(v).unwrap();
    s.render().unwrap();
    assert_eq!(s.display_list().len(), 1);
}
#[test]
fn stacked_menus_and_modeless_overlay() {
    let mut s = Scene::new(300, 200, 1.).unwrap();
    let a = s
        .append(s.root(), at(240., 100., 50., 30.), panel())
        .unwrap();
    s.control(a, "Menu", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(a));
    let p = s.popup(a, 80., 80., panel()).unwrap();
    let item = s.append(p, at(0., 0., 80., 30.), panel()).unwrap();
    s.control(item, "More", Role::Button).unwrap();
    s.render().unwrap();
    let next = s.overlay(item, 90., 90., panel(), true, true).unwrap();
    s.render().unwrap();
    assert!(s.bounds(next).unwrap().unwrap().edges()[2] <= 220);
    s.dispatch(Input::Cancel);
    s.render().unwrap();
    assert_eq!(s.focused(), Some(item));
    s.dismiss();
    s.render().unwrap();
    assert_eq!(s.focused(), Some(a));
    let tip = s.overlay(a, 50., 24., panel(), false, false).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(250, 110), Some(a));
    s.remove(a).unwrap();
    assert!(s.bounds(tip).is_err());
}
#[test]
fn gestures_bubble_and_cancel() {
    let mut s = Scene::new(100, 100, 1.).unwrap();
    let a = s.append(s.root(), at(0., 0., 80., 80.), panel()).unwrap();
    s.control(a, "Drag", Role::Button).unwrap();
    s.render().unwrap();
    let events = Rc::new(RefCell::new(vec![]));
    let log = events.clone();
    s.on_gesture(s.root(), move |_, e| {
        log.borrow_mut().push(e.clone());
        true
    })
    .unwrap();
    s.on_gesture(a, |_, e| matches!(e, Gesture::Shortcut(..)))
        .unwrap();
    let now = Instant::now();
    for ev in [Input::Down(5, 5), Input::Up(5, 5), Input::Down(5, 5)] {
        s.dispatch_at(ev, now);
    }
    s.pointer_move(15, 10);
    s.dispatch(Input::Cancel);
    s.gesture(a, Gesture::Context(4, 4));
    s.gesture(a, Gesture::Shortcut("a".into(), false));
    assert_eq!(
        events.borrow().as_slice(),
        &[
            Gesture::Double(5, 5),
            Gesture::Drag(10, 5),
            Gesture::Cancel,
            Gesture::Context(4, 4)
        ]
    );
}
#[test]
fn resize_dispose_stress() {
    let mut s = Scene::new(200, 200, 1.).unwrap();
    for (w, h) in [(0, 1), (u32::MAX, u32::MAX)] {
        assert!(s.resize(w, h, 1.).is_err())
    }
    for i in 1..=300 {
        let h = s.append(s.root(), at(-5., 1., 60., 40.), panel()).unwrap();
        s.set_clip_radius(h, 9.).unwrap();
        s.transition_eased(
            h,
            Transition::Opacity(0.2),
            Duration::from_secs(1),
            Easing::Smooth,
        )
        .unwrap();
        s.resize(1 + i % 100, 1 + i % 71, 1. + (i % 2) as f32)
            .unwrap();
        s.render().unwrap();
        s.remove(h).unwrap();
        s.render().unwrap();
        assert_eq!(s.deadline(), None);
        assert!(s.pixels().iter().all(|c| *c == 0xffffff));
    }
}

#[test]
fn unclaimed_motion_preserves_click_and_accepted_drag_suppresses_it() {
    let mut s = Scene::new(150, 80, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 100., 50.), panel()).unwrap();
    s.control(h, "Action", Role::Button).unwrap();
    s.render().unwrap();
    for dx in [3, 4, 12] {
        s.dispatch(Input::Down(10, 10));
        s.pointer_move(10 + dx, 10);
        assert_eq!(s.dispatch(Input::Up(10 + dx, 10)), Some(h), "dx={dx}");
        assert_eq!(s.dispatch(Input::Up(10 + dx, 10)), None);
    }
    s.on_gesture(h, |_, _| false).unwrap();
    s.dispatch(Input::Down(10, 10));
    s.pointer_move(14, 10);
    assert_eq!(s.dispatch(Input::Up(14, 10)), Some(h));
    s.dispatch(Input::Down(10, 10));
    s.pointer_move(125, 10);
    assert_eq!(s.dispatch(Input::Up(125, 10)), None);
    let log = Rc::new(RefCell::new(Vec::new()));
    let recorded = log.clone();
    s.on_gesture(h, move |_, g| {
        if matches!(g, Gesture::Drag(..) | Gesture::Drop(..) | Gesture::Cancel) {
            recorded.borrow_mut().push(g.clone());
            return true;
        }
        false
    })
    .unwrap();
    s.dispatch(Input::Down(10, 10));
    s.pointer_move(13, 10);
    assert!(log.borrow().is_empty());
    s.pointer_move(14, 10);
    s.pointer_move(11, 10);
    assert_eq!(s.dispatch(Input::Up(11, 10)), None);
    assert_eq!(s.captured(), None);
    assert_eq!(
        &*log.borrow(),
        &[
            Gesture::Drag(4, 0),
            Gesture::Drag(1, 0),
            Gesture::Drop(11, 10)
        ]
    );
}

#[test]
fn key_routing_preserves_edges_and_modifiers_and_respects_composition() {
    let mut s = Scene::new(180, 110, 1.).unwrap();
    let root = s.root();
    let button = s.append(root, at(2., 2., 120., 34.), panel()).unwrap();
    let field = s
        .append(root, at(2., 48., 120., 42.), Visual::Empty)
        .unwrap();
    s.control(button, "Action", Role::Button).unwrap();
    s.text_field(field, "Name", "").unwrap();
    s.render().unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let sink = events.clone();
    s.on_key(root, move |h, k| {
        sink.borrow_mut().push((h, k.clone()));
        true
    })
    .unwrap();
    s.on_key(button, |_, key| key.key == "Space").unwrap();
    s.dispatch(Input::Focus(button));
    for direction in ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown"] {
        for (pressed, repeat) in [(true, false), (true, true), (false, false)] {
            let key = KeyInput {
                key: direction.into(),
                pressed,
                repeat,
                shift: true,
                ctrl: true,
                alt: true,
                meta: true,
            };
            assert!(s.route_key(&key));
            assert_eq!(events.borrow().last(), Some(&(button, key)));
        }
    }
    assert!(s.route_key(&KeyInput {
        key: "Space".into(),
        pressed: true,
        ..Default::default()
    }));
    assert_eq!(events.borrow().len(), 12);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(field));
    s.edit(Edit::Preedit("かな".into(), Some((0, 0))));
    let enter = KeyInput {
        key: "Enter".into(),
        pressed: true,
        ..Default::default()
    };
    assert!(!s.route_key(&enter));
    assert_eq!(events.borrow().len(), 12);
    assert!(s.editor(field).unwrap().composing());
    s.edit(Edit::Commit("仮名".into()));
    assert_eq!(s.editor(field).unwrap().text(), "仮名");
    assert!(s.route_key(&enter));
    assert_eq!(events.borrow().last(), Some(&(field, enter)));
    s.edit(Edit::Preedit("候補".into(), None));
    s.dispatch(Input::Blur);
    assert_eq!(s.focused(), None);
    assert!(!s.editor(field).unwrap().composing());
    assert_eq!(s.editor(field).unwrap().text(), "仮名");
}

#[test]
fn release_hit_matches_browser_across_scales() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(300, 120, scale).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    align_items: AlignItems::CENTER,
                    justify_content: JustifyContent::CENTER,
                    border: Rect::length(1.),
                    padding: Rect {
                        left: length(12.),
                        right: length(12.),
                        top: length(5.),
                        bottom: length(5.),
                    },
                    ..at(0., 0., 100., 32.)
                },
                panel(),
            )
            .unwrap();
        s.control(h, "Action", Role::Button).unwrap();
        let label = s
            .append(
                h,
                Style::default(),
                Visual::Text("Action".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
        s.set_text_style(
            label,
            TextStyle {
                families: vec!["Segoe UI".into()],
                line_height: Some(20.),
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let px = |x: i32| (x as f32 * scale).round() as i32;
        assert_eq!(
            s.bounds(h).unwrap().unwrap().edges(),
            [0, 0, px(100), px(32)]
        );
        let m = s.text_metrics(label, None).unwrap();
        let edges = s.bounds(label).unwrap().unwrap().edges();
        assert!((edges[1] as f32 - 6. * scale).abs() <= 1.);
        assert!((edges[3] as f32 - 26. * scale).abs() <= 1.);
        assert!((0. ..20.).contains(&m.baseline));
        assert_eq!(m.height, 20.);
        for (path, action) in [
            (&[14][..], Some(h)),
            (&[26], Some(h)),
            (&[120, 26], Some(h)),
            (&[120], None),
        ] {
            s.dispatch(Input::Down(px(10), px(10)));
            for &x in path {
                s.pointer_move(px(x), px(10));
                s.render().unwrap();
                assert_eq!(s.captured(), Some(h));
            }
            let up = Input::Up(px(*path.last().unwrap()), px(10));
            assert_eq!(s.dispatch(up), action);
            assert_eq!(s.captured(), None);
            assert_eq!(s.dispatch(up), None);
        }
    }
}

#[test]
fn space_requires_both_edges_on_the_same_button() {
    let mut s = Scene::new(200, 80, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 100., 32.), panel()).unwrap();
    s.control(h, "Action", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let edge = |key: &str, pressed, repeat| KeyInput {
        key: key.into(),
        pressed,
        repeat,
        ..Default::default()
    };
    let space =
        |s: &mut Scene, pressed, repeat| s.button_key(&edge("Space", pressed, repeat)).unwrap();
    assert_eq!(s.button_key(&edge("Enter", true, false)), Some(true));
    assert_eq!(s.button_key(&edge("Enter", false, false)), Some(false));
    assert_eq!(s.button_key(&edge("ArrowDown", true, false)), None);
    assert!(!space(&mut s, false, false));
    assert!(!space(&mut s, true, false));
    assert!(s.control_state(h).unwrap().pressed);
    assert!(!space(&mut s, true, true));
    assert!(space(&mut s, false, false));
    assert!(!s.control_state(h).unwrap().pressed);
    assert!(!space(&mut s, false, false));
    for cancel in [Input::Blur, Input::Cancel] {
        assert!(!space(&mut s, true, false));
        s.dispatch(cancel);
        s.dispatch(Input::Focus(h));
        assert!(!space(&mut s, true, true));
        assert!(!space(&mut s, false, false));
    }
    assert!(!space(&mut s, true, false));
    s.on_key(h, |_, k| k.key == "Space" && !k.pressed).unwrap();
    assert!(s.route_key(&KeyInput {
        key: "Space".into(),
        ..Default::default()
    }));
    assert!(!s.control_state(h).unwrap().pressed);
}

#[test]
fn semantic_values_and_decorated_editor() {
    let mut s = Scene::new(240, 120, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                border: Rect::length(1.),
                ..at(16., 16., 200., 32.)
            },
            Visual::Panel(Ink::Rgb(0x292929), 0.),
        )
        .unwrap();
    s.text_field(h, "Name", "Alex").unwrap();
    s.set_editor_color(h, Ink::Rgb(0xffffff)).unwrap();
    s.set_decoration(
        h,
        Decoration {
            border: Some(Ink::Rgb(0x666666)),
            ..Default::default()
        },
    )
    .unwrap();
    let select = s
        .append(s.root(), at(16., 60., 200., 32.), panel())
        .unwrap();
    s.control(select, "Choice", Role::Select(false)).unwrap();
    s.set_accessible_value(select, Some("One".into())).unwrap();
    s.set_accessible_value(h, Some("ignored".into())).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels()[30 * 240 + 16], 0x666666);
    assert_eq!(s.pixels()[30 * 240 + 18], 0x292929);
    assert!((18..46).any(|y| {
        s.pixels()[y * 240 + 20..y * 240 + 90]
            .iter()
            .any(|p| *p > 0xaaaaaa)
    }));
    for (node, value) in [(select, "One"), (h, "Alex")] {
        assert_eq!(s.accessible_value(node), Some(value));
        assert_eq!(
            s.snapshot()
                .unwrap()
                .views
                .iter()
                .find(|v| v.draw.node == node)
                .unwrap()
                .value
                .as_deref(),
            Some(value)
        );
    }
    s.set_accessible_value(select, None).unwrap();
    assert_eq!(s.accessible_value(select), None);
}

#[test]
fn fractional_flex_edges_preserve_the_gap() {
    for scale in [1, 2] {
        let mut s = Scene::new(320 * scale, 60 * scale, scale as f32).unwrap();
        let row = s
            .append(
                s.root(),
                Style {
                    padding: Rect::length(16.),
                    gap: Size {
                        width: length(9.),
                        height: length(0.),
                    },
                    ..at(0., 0., 320., 60.)
                },
                Visual::Empty,
            )
            .unwrap();
        let [a, b] = [0, 1].map(|_| {
            s.append(
                row,
                Style {
                    flex_grow: 1.,
                    flex_basis: length(0.),
                    ..Default::default()
                },
                panel(),
            )
            .unwrap()
        });
        s.render().unwrap();
        let k = scale as i32;
        let left = s.bounds(a).unwrap().unwrap().edges()[2];
        let right = s.bounds(b).unwrap().unwrap().edges()[0];
        assert_eq!((left, right), (156 * k, 165 * k));
        let y = 20 * scale as usize * 320 * scale as usize;
        assert!(
            s.pixels()[y + left as usize..y + right as usize]
                .iter()
                .all(|p| *p == 0xffffff)
        );
    }
}

#[cfg(target_os = "windows")]
#[test]
fn logical_and_painted_baselines_match_at_device_scale() {
    for (scale, top, bottom) in [(1., 5, 15), (1.25, 6, 19), (2., 10, 30)] {
        let mut s = Scene::new(200, 100, scale).unwrap();
        let h = s
            .append(
                s.root(),
                at(0., 0., 100., 20.),
                Visual::Text("H".into(), 14., 400, Ink::Rgb(0)),
            )
            .unwrap();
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
        let m = s.text_metrics(h, None).unwrap();
        assert_eq!(m.baseline, 15.);
        let rows: Vec<_> = s
            .pixels()
            .chunks(200)
            .enumerate()
            .filter_map(|(y, row)| row.iter().any(|p| (*p & 255) < 200).then_some(y))
            .collect();
        assert_eq!(rows, (top..bottom).collect::<Vec<_>>());
    }
}

#[test]
fn editor_caret_and_selection_use_the_configured_line_box() {
    let mut s = Scene::new(240, 160, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 200., 100.), panel()).unwrap();
    s.text_area(h, "Message", "One\nTwo").unwrap();
    s.set_text_style(
        h,
        TextStyle {
            line_height: Some(30.),
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    s.render().unwrap();
    let [_, y, height] = s.caret_area().unwrap();
    assert_eq!((y, height), (40, 30));
    s.edit(Edit::All);
    s.render().unwrap();
    assert_eq!(s.caret_area().unwrap()[2], 30);
}

#[test]
fn custom_focus_ring_preserves_visibility_and_border() {
    let mut s = Scene::new(120, 60, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                border: Rect::length(1.),
                ..at(0., 0., 100., 32.)
            },
            panel(),
        )
        .unwrap();
    s.control(h, "Action", Role::Button).unwrap();
    s.set_decoration(
        h,
        Decoration {
            border: Some(Ink::Rgb(0x884422)),
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    for event in [Input::Down(10, 10), Input::Up(10, 10)] {
        s.dispatch(event);
        s.render().unwrap();
        assert_eq!(s.focused(), Some(h));
        assert!(!s.control_state(h).unwrap().focus_visible);
        assert_eq!(s.pixels()[20], 0x884422);
    }
    s.dispatch(Input::Focus(h));
    for enabled in [true, false, true] {
        s.set_focus_ring(h, enabled).unwrap();
        s.render().unwrap();
        assert!(s.control_state(h).unwrap().focus_visible);
        assert_eq!(s.pixels()[20], if enabled { s.accent() } else { 0x884422 });
    }
}

#[test]
fn pointer_preserves_keyboard_visibility_only_on_the_same_target() {
    let mut s = Scene::new(200, 60, 1.).unwrap();
    let [a, b] = [0., 100.].map(|x| {
        let h = s.append(s.root(), at(x, 0., 90., 40.), panel()).unwrap();
        s.control(h, "Choice", Role::Button).unwrap();
        h
    });
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    for (x, h, visible) in [(10, a, true), (110, b, false), (110, b, false)] {
        for event in [Input::Down(x, 10), Input::Up(x, 10)] {
            s.dispatch(event);
            s.render().unwrap();
            assert_eq!(s.focused(), Some(h));
            assert_eq!(s.control_state(h).unwrap().focus_visible, visible);
        }
    }
}

#[test]
fn editor_content_box_tracks_font_alignment_and_hit_testing() {
    for k in [1, 2] {
        let mut s = Scene::new(240 * k, 80 * k, k as f32).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    border: Rect::length(1.),
                    padding: Rect {
                        left: length(7.),
                        right: length(13.),
                        top: length(4.),
                        bottom: length(8.),
                    },
                    ..at(0., 0., 200., 40.)
                },
                panel(),
            )
            .unwrap();
        s.text_field(h, "Value", "Alex").unwrap();
        s.set_editor_layout_padding(h, true).unwrap();
        s.set_editor_font(h, 14., 600).unwrap();
        assert!(s.set_editor_font(h, f32::NAN, 400).is_err());
        assert!(s.set_editor_font(h, 14., 0).is_err());
        s.set_editor_color(h, Ink::Rgb(0xffffff)).unwrap();
        s.set_text_style(
            h,
            TextStyle {
                align: TextAlign::Right,
                line_height: Some(20.),
                ..Default::default()
            },
        )
        .unwrap();
        s.render().unwrap();
        let scale = k as i32;
        s.dispatch(Input::Focus(h));
        s.render().unwrap();
        assert_eq!(s.caret_area(), Some([185 * scale, 8 * scale, 20 * scale]));
        s.place_caret(10 * scale, false);
        assert_eq!(s.editor(h).unwrap().position(), 0);
        s.render().unwrap();
        let first = s.caret_area().unwrap()[0];
        assert!(first > 100 * scale && first < 185 * scale);
        s.place_caret_at(190 * scale, 20 * scale, false);
        assert_eq!(s.editor(h).unwrap().position(), 4);
        s.set_editor_font(h, 24., 700).unwrap();
        s.render().unwrap();
        s.place_caret(0, false);
        s.render().unwrap();
        assert!(s.caret_area().unwrap()[0] < first);
        s.set_text_style(h, TextStyle::default()).unwrap();
        s.render().unwrap();
        assert_eq!(s.caret_area().unwrap()[0], 8 * scale);
        s.set_editor_layout_padding(h, false).unwrap();
        s.render().unwrap();
        assert_eq!(s.caret_area().unwrap()[0], 10 * scale);
        s.text_field(h, "Value", "").unwrap();
        s.set_editor_layout_padding(h, true).unwrap();
        s.render().unwrap();
        assert_eq!(s.caret_area().unwrap()[0], 8 * scale);
    }
}

#[test]
fn right_aligned_arabic_stops_follow_visual_order() {
    for k in [1, 2] {
        let mut s = Scene::new(360 * k, 60 * k, k as f32).unwrap();
        let h = s.append(s.root(), at(0., 0., 328., 32.), panel()).unwrap();
        let text = "\u{645}\u{631}\u{62d}\u{628}\u{627}";
        s.text_field(h, "Value", text).unwrap();
        s.set_editor_font(h, 14., 400).unwrap();
        s.set_text_style(
            h,
            TextStyle {
                align: TextAlign::Right,
                ..Default::default()
            },
        )
        .unwrap();
        s.set_editor_color(h, Ink::Rgb(0xffffff)).unwrap();
        s.render().unwrap();
        let scale = k as usize;
        let mut pixels = s
            .pixels()
            .chunks(360 * scale)
            .take(32 * scale)
            .flat_map(|row| {
                row[..328 * scale]
                    .iter()
                    .enumerate()
                    .filter_map(|(x, &v)| (v != 0).then_some(x))
            });
        assert!(pixels.next().is_some());
        assert!(pixels.all(|x| x > 164 * scale && x < 318 * scale));
        s.dispatch(Input::Focus(h));
        s.render().unwrap();
        s.place_caret(325 * k as i32, false);
        assert_eq!(s.editor(h).unwrap().position(), 0);
        s.place_caret(0, false);
        assert_eq!(s.editor(h).unwrap().position(), text.len());
    }
}

#[cfg(target_os = "windows")]
#[test]
fn single_line_font_box_is_centered_independently_of_leading() {
    for k in [1, 2] {
        let mut s = Scene::new(240 * k, 80 * k, k as f32).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    border: Rect::length(1.),
                    padding: Rect {
                        left: length(8.),
                        right: length(8.),
                        top: length(0.),
                        bottom: length(0.),
                    },
                    ..at(12., 12., 200., 40.)
                },
                panel(),
            )
            .unwrap();
        s.text_field(h, "Value", "HHHH").unwrap();
        s.set_editor_layout_padding(h, true).unwrap();
        s.set_editor_color(h, Ink::Rgb(0xffffff)).unwrap();
        for weight in [400, 600] {
            s.set_editor_font(h, 14., weight).unwrap();
            for align in [TextAlign::Left, TextAlign::Right] {
                for height in [19., 20., 21., 22.] {
                    s.set_text_style(
                        h,
                        TextStyle {
                            align,
                            families: vec!["Segoe UI".into()],
                            line_height: Some(height),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                    s.render().unwrap();
                    let scale = k as usize;
                    if height == 20. && weight == 600 && align == TextAlign::Right {
                        let row = s.pixels().chunks(240 * scale).nth(32 * scale).unwrap();
                        let mut ink = (12 * scale..212 * scale).filter(|&x| row[x] & 255 >= 128);
                        assert_eq!(ink.next(), Some(163 * scale));
                        assert_eq!(ink.next_back(), Some(202 * scale - 1));
                    }
                    let rows: Vec<_> = s
                        .pixels()
                        .chunks(240 * scale)
                        .enumerate()
                        .filter_map(|(y, row)| {
                            ((12 * scale..52 * scale).contains(&y)
                                && row[12 * scale..212 * scale]
                                    .iter()
                                    .any(|p| (*p & 255) > 100))
                            .then_some(y)
                        })
                        .collect();
                    assert_eq!(
                        rows,
                        (28 * scale..38 * scale).collect::<Vec<_>>(),
                        "{weight} {height} {align:?} {k}"
                    );
                }
            }
        }
    }
}

#[test]
fn focus_uses_the_configured_contrast_even_while_pressed() {
    for (bg, fg) in [(0, 0xffffff), (0xffffff, 0), (0, 0x1aebff)] {
        let mut s = Scene::new(120, 60, 1.).unwrap();
        let h = s
            .append(
                s.root(),
                at(0., 0., 100., 32.),
                Visual::Panel(Ink::Rgb(bg), 0.),
            )
            .unwrap();
        s.control(h, "Action", Role::Button).unwrap();
        s.apply(vec![Change::Accent(fg)]).unwrap();
        s.render().unwrap();
        for event in [Input::Tab(false), Input::Down(20, 12), Input::Up(20, 12)] {
            s.dispatch(event);
            s.render().unwrap();
            assert!(s.control_state(h).unwrap().focus_visible);
            assert_eq!(s.pixels()[30], fg);
        }
        s.set_disabled(h, true).unwrap();
        s.render().unwrap();
        assert!(!s.control_state(h).unwrap().focus_visible);
        assert_eq!(s.pixels()[30], bg);
    }
}

#[test]
fn modal_popup_tracks_anchor_hover_and_dismissal() {
    for k in [1, 2] {
        let mut s = Scene::new(240 * k, 160 * k, k as f32).unwrap();
        let owner = s
            .append(s.root(), at(170., 116., 60., 32.), panel())
            .unwrap();
        s.control(owner, "Choice", Role::Select(true)).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(owner));
        let k = k as i32;
        for close in [Input::Cancel, Input::Down(180 * k, 124 * k), Input::Blur] {
            let popup = s.popup(owner, 120., 64., panel()).unwrap();
            let item = s.append(popup, at(0., 0., 120., 32.), panel()).unwrap();
            s.control(item, "First", Role::Option(true)).unwrap();
            s.render().unwrap();
            assert_eq!(
                s.bounds(popup).unwrap().unwrap().edges(),
                [120 * k, 48 * k, 240 * k, 112 * k]
            );
            assert_eq!(s.focused(), Some(item));
            s.pointer_move(130 * k, 60 * k);
            assert_eq!(s.hovered(), Some(item));
            s.dispatch(Input::Down(130 * k, 60 * k));
            s.pointer_move(180 * k, 124 * k);
            assert_eq!(s.captured(), Some(item));
            assert_eq!(s.hovered(), None);
            s.pointer_move(130 * k, 60 * k);
            assert_eq!(s.dispatch(Input::Up(130 * k, 60 * k)), Some(item));
            assert_eq!(s.dispatch(close), None);
            assert!(s.active_popup().is_none());
            assert_eq!(s.captured(), None);
            assert_eq!(s.dispatch(Input::Up(180 * k, 124 * k)), None);
            assert_eq!(
                s.focused(),
                if matches!(close, Input::Blur) {
                    None
                } else {
                    Some(owner)
                }
            );
            s.pointer_leave();
            assert_eq!(s.hovered(), None);
            s.render().unwrap();
        }
    }
}

#[test]
fn anchored_list_follows_layout_and_routes_actions_without_stealing_focus() {
    let mut s = Scene::new(320, 180, 1.).unwrap();
    let owner = s
        .append(s.root(), at(20., 12., 100., 32.), panel())
        .unwrap();
    let other = s
        .append(s.root(), at(248., 12., 60., 32.), panel())
        .unwrap();
    s.control(owner, "Choice", Role::Select(true)).unwrap();
    s.control(other, "Other", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(owner));
    let p = s.anchored_popup(owner, 60., panel()).unwrap();
    let item = s.append(p, at(0., 0., 80., 30.), panel()).unwrap();
    s.control(item, "Choice A", Role::Option(false)).unwrap();
    s.render().unwrap();
    assert_eq!(s.bounds(p).unwrap().unwrap().edges(), [20, 48, 120, 108]);
    s.apply(vec![Change::Layout(
        owner,
        Box::new(at(20., 120., 160., 32.)),
    )])
    .unwrap();
    for k in [1, 2, 1] {
        s.resize(320 * k, 180 * k, k as f32).unwrap();
        s.render().unwrap();
        let k = k as i32;
        assert_eq!(
            s.bounds(p).unwrap().unwrap().edges(),
            [20 * k, 56 * k, 180 * k, 116 * k]
        );
        s.dispatch(Input::Down(35 * k, 67 * k));
        assert_eq!(s.captured(), Some(item));
        assert_eq!(s.hovered(), Some(item));
        assert_eq!(s.focused(), Some(owner));
        assert_eq!(s.dispatch(Input::Up(35 * k, 67 * k)), Some(item));
        assert_eq!(s.focused(), Some(owner));
        assert_eq!(s.dispatch(Input::Activate), Some(owner));
        s.dispatch(Input::Down(35 * k, 130 * k));
        assert_eq!(s.active_popup(), Some(p));
        assert_eq!(s.dispatch(Input::Up(35 * k, 130 * k)), Some(owner));
        assert_eq!(s.active_popup(), Some(p));
    }
    s.dispatch(Input::Down(260, 20));
    assert_eq!(s.active_popup(), None);
    assert_eq!(s.focused(), Some(other));
    assert_eq!(s.dispatch(Input::Up(260, 20)), Some(other));
    s.render().unwrap();
    s.anchored_popup(owner, 60., panel()).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Cancel);
    assert_eq!(s.active_popup(), None);
    assert_eq!(s.focused(), Some(owner));
}

#[test]
fn pointer_boxes_are_independent_of_activation_capture_and_modal_scope() {
    let mut s = Scene::new(200, 160, 1.).unwrap();
    let trigger = s
        .append(s.root(), at(10., 10., 100., 40.), panel())
        .unwrap();
    s.control(trigger, "Choice", Role::Select(false)).unwrap();
    let surface = s
        .append(trigger, at(0., 0., 100., 40.), Visual::Empty)
        .unwrap();
    let plain = s
        .append(s.root(), at(120., 10., 60., 40.), panel())
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.hovered_node(), None);
    s.dispatch(Input::Down(20, 20));
    assert_eq!(s.hovered_node(), Some(surface));
    assert_eq!(s.pressed_node(), Some(surface));
    assert_eq!(s.hovered(), Some(trigger));
    assert_eq!(s.captured(), Some(trigger));
    s.pointer_move(130, 20);
    assert_eq!(s.hovered_node(), Some(plain));
    assert_eq!(s.hovered(), None);
    assert_eq!(s.pressed_node(), Some(surface));
    s.pointer_leave();
    assert_eq!(s.hovered_node(), None);
    assert_eq!(s.pressed_node(), Some(surface));
    assert_eq!(s.dispatch(Input::Up(20, 20)), Some(trigger));
    assert_eq!(s.pressed_node(), None);
    for event in [Input::Cancel, Input::Blur, Input::Up(130, 20)] {
        s.dispatch(Input::Down(130, 20));
        assert_eq!(s.pressed_node(), Some(plain));
        assert_eq!(s.captured(), None);
        assert_eq!(s.dispatch(event), None);
        assert_eq!(s.pressed_node(), None);
    }
    s.dispatch(Input::Down(130, 20));
    s.remove(plain).unwrap();
    assert_eq!(s.pressed_node(), None);
    s.dispatch(Input::Cancel);
    let popup = s.popup(trigger, 100., 60., panel()).unwrap();
    s.render().unwrap();
    s.pointer_move(20, 20);
    assert_eq!(s.hovered_node(), None);
    s.pointer_move(20, 60);
    assert_eq!(s.hovered_node(), Some(popup));
    s.dismiss();
    s.render().unwrap();
    s.on_gesture(trigger, |_, g| matches!(g, Gesture::Drag(..)))
        .unwrap();
    s.dispatch(Input::Down(20, 20));
    s.pointer_move(35, 20);
    assert_eq!(s.pressed_node(), Some(surface));
    assert_eq!(s.dispatch(Input::Up(35, 20)), None);
    assert_eq!(s.pressed_node(), None);
}

#[test]
fn labels_forward_pointer_and_choices_activate_on_space_release() {
    for role in [
        Role::Checkbox(false),
        Role::Radio(false),
        Role::Switch(false),
        Role::Switch(true),
    ] {
        let mut s = Scene::new(200, 80, 1.).unwrap();
        let label = s.append(s.root(), at(0., 0., 80., 30.), panel()).unwrap();
        let target = s.append(s.root(), at(100., 0., 40., 30.), panel()).unwrap();
        s.control(label, "Choice", Role::Label).unwrap();
        s.set_label_target(label, Some(target)).unwrap();
        s.control(target, "Choice", role).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(target));
        for (key, pressed, active) in [
            ("Enter", true, false),
            ("Enter", false, false),
            ("Space", true, false),
            ("Space", false, true),
            ("Space", false, false),
        ] {
            assert_eq!(
                s.button_key(&KeyInput {
                    key: key.into(),
                    pressed,
                    ..Default::default()
                }),
                Some(active)
            );
        }
        s.dispatch(Input::Blur);
        s.dispatch(Input::Down(12, 12));
        assert_eq!(s.hovered_node(), Some(label));
        assert_eq!(s.focused(), Some(target));
        assert_eq!(s.dispatch(Input::Up(12, 12)), Some(target));
        s.dispatch(Input::Down(12, 12));
        assert_eq!(s.dispatch(Input::Up(180, 60)), None);
        s.set_disabled(target, true).unwrap();
        assert_eq!(s.hit_test(12, 12), None);
        s.remove(target).unwrap();
        assert_eq!(s.hit_test(12, 12), None);
    }
}

#[test]
fn sequential_focus_uses_display_order_even_from_an_excluded_tab() {
    let mut s = Scene::new(360, 80, 1.).unwrap();
    let mut items = Vec::new();
    for (i, role) in [
        Role::Button,
        Role::TabList,
        Role::Tab(true),
        Role::Tab(false),
        Role::RadioGroup,
        Role::ProgressBar,
        Role::CheckboxMixed,
    ]
    .into_iter()
    .enumerate()
    {
        let h = s
            .append(s.root(), at(i as f32 * 50., 0., 44., 40.), panel())
            .unwrap();
        s.control(h, "Item", role).unwrap();
        items.push(h);
    }
    s.set_tab_stop(items[3], false).unwrap();
    s.render().unwrap();
    for i in [0, 2, 6, 0] {
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(items[i]));
    }
    s.dispatch(Input::Down(155, 15));
    assert_eq!(s.dispatch(Input::Up(155, 15)), Some(items[3]));
    s.dispatch(Input::Tab(true));
    assert_eq!(s.focused(), Some(items[2]));
    s.set_tab_stop(items[2], false).unwrap();
    s.set_tab_stop(items[3], true).unwrap();
    s.dispatch(Input::Focus(items[2]));
    assert_eq!(s.focused(), Some(items[2]));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(items[3]));
    s.dispatch(Input::Tab(true));
    assert_eq!(s.focused(), Some(items[0]));
}
