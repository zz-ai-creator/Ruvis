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
fn theme_frame_leaves_corners_clear_without_changing_author_borders() {
    let mut scene = Scene::new(100, 32, 1.).unwrap();
    let h = scene
        .append(
            scene.root(),
            Style {
                border: Rect::length(1.),
                ..at(0., 0., 100., 32.)
            },
            Visual::Panel(Ink::Rgb(0xffffff), 1.),
        )
        .unwrap();
    scene.text_field(h, "Field", "").unwrap();
    scene
        .set_decoration(
            h,
            Decoration {
                radii: [1.; 4],
                border: Some(Ink::Rgb(0x767676)),
                ..Default::default()
            },
        )
        .unwrap();
    for native in [true, false, true] {
        scene
            .set_editor_metrics(h, Some(20), 1, false, native)
            .unwrap();
        scene.render().unwrap();
        for i in [0, 99, 3100, 3199] {
            assert_eq!(scene.pixels()[i] == 0xffffff, native);
        }
        assert_eq!(scene.pixels()[1], 0x767676);
    }
}

#[test]
fn rounded_stroke_quantizes_premultiplied_color_before_composition() {
    let mut scene = Scene::new(120, 48, 1.).unwrap();
    let h = scene
        .append(
            scene.root(),
            Style {
                border: Rect::length(4.),
                ..at(0., 0., 120., 48.)
            },
            Visual::Panel(Ink::Rgba(0), 16.),
        )
        .unwrap();
    scene
        .set_decoration(
            h,
            Decoration {
                radii: [16.; 4],
                border: Some(Ink::Rgb(0x195db1)),
                ..Default::default()
            },
        )
        .unwrap();
    scene.render().unwrap();
    for y in 0..16 {
        for x in 0..16 {
            let r = (15.5 - x as f32).hypot(15.5 - y as f32);
            let t = (16.5 - r).clamp(0., 1.) - (12.5 - r).clamp(0., 1.);
            let [a, b, c] =
                [25., 93., 177.].map(|v| 255 - (255. * t).round() as u32 + (v * t).round() as u32);
            assert_eq!(
                scene.pixels()[y * 120 + x],
                (a << 16) | (b << 8) | c,
                "{x},{y}"
            );
        }
    }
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
fn scrolling_cancels_capture_and_distinguishes_clipping_from_removal() {
    // Identical clips, distinct control lifetimes. No release may activate
    // the new occupant of the same physical location.
    for keyed in [false, true] {
        let mut s = Scene::new(120, 90, 1.).unwrap();
        let before = s.append(s.root(), at(0., 0., 80., 20.), panel()).unwrap();
        s.control(before, "Before", Role::Button).unwrap();
        let v = s
            .append(s.root(), at(0., 20., 100., 40.), Visual::Empty)
            .unwrap();
        let items = [(1, 20.), (2, 20.), (3, 20.), (4, 20.)];
        let mut first = None;
        if keyed {
            s.keyed_list(v, &items, |s, row, k| {
                s.control(row, k.to_string(), Role::Button)
            })
            .unwrap();
        } else {
            s.scroll_area(v, 80.).unwrap();
            for (key, _) in items {
                let row = s
                    .append(v, at(0., (key - 1) as f32 * 20., 100., 20.), panel())
                    .unwrap();
                s.control(row, key.to_string(), Role::Button).unwrap();
                first.get_or_insert(row);
            }
        }
        s.render().unwrap();
        let h = first.or_else(|| s.keyed_row(v, 1)).unwrap();
        let second = s.hit_test(10, 50).unwrap();
        assert_ne!(h, second);
        s.dispatch(Input::Down(10, 30));
        assert_eq!(s.captured(), Some(h));
        assert_eq!(s.focused(), Some(h));
        s.scroll_to(v, 20.).unwrap();
        s.render().unwrap();
        assert_eq!(s.captured(), None);
        assert_eq!(s.hit_test(10, 30), Some(second));
        // Removal advances in navigation order. Clipping leaves the node
        // mounted, so reconciliation selects the first eligible control.
        let expected = if keyed { second } else { before };
        assert_eq!(s.focused(), Some(expected), "keyed={keyed}");
        assert_eq!(s.dispatch(Input::Up(10, 30)), None);
        s.scroll_to(v, 0.).unwrap();
        s.render().unwrap();
        assert_eq!(s.bounds(h).is_err(), keyed);
        let returned = s.hit_test(10, 30).unwrap();
        assert_eq!(returned == h, !keyed);
        assert_eq!(s.semantics(returned).unwrap().0, "1");
    }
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
fn composing_edges_are_observable_only_and_opt_in() {
    let mut s = Scene::new(180, 110, 1.).unwrap();
    let field = s
        .append(s.root(), at(2., 2., 120., 42.), Visual::Empty)
        .unwrap();
    s.text_field(field, "Name", "").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    s.edit(Edit::Preedit("ni".into(), Some((2, 2))));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let out = seen.clone();
    s.on_raw_input(move |scene, raw| {
        if let RawInput::Key {
            target,
            event,
            code,
        } = raw
        {
            assert_eq!(*target, field);
            assert!(scene.editor(*target).unwrap().composing());
            out.borrow_mut().push((event.clone(), code.clone()));
        }
        RawReply {
            prevent_default: true,
            ..Default::default()
        }
    });
    s.on_key(field, |_, _| panic!("IME keys must not bubble"))
        .unwrap();
    let down = KeyInput {
        key: "ArrowRight".into(),
        pressed: true,
        ..Default::default()
    };
    let up = KeyInput {
        pressed: false,
        ..down.clone()
    };
    assert!(!s.route_key(&down));
    assert!(seen.borrow().is_empty());
    s.set_composing_key_preview(true);
    assert!(!s.route_physical_key(&down, Some("ArrowRight")));
    assert!(!s.route_key(&up));
    s.set_composing_key_preview(false);
    assert!(!s.route_key(&down));
    assert_eq!(
        *seen.borrow(),
        vec![(down, Some("ArrowRight".into())), (up, None)]
    );
    assert_eq!(s.editor(field).unwrap().display_text(), "ni");
    s.edit(Edit::Commit("你".into()));
    assert_eq!(s.editor(field).unwrap().text(), "你");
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
fn device_grid_rounds_label_metrics_before_line_alignment() {
    assert!(CAPABILITIES.contains(&("device-pixel-grid", 1)));
    let mut s = Scene::with_device_grid(240, 120, 1.).unwrap();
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
    for (scale, baseline) in [
        (1., 15),
        (1.25, 20),
        (1.5, 24),
        (1.75, 27),
        (2., 31),
        (1., 15),
    ] {
        s.resize(240, 120, scale).unwrap();
        s.render().unwrap();
        let last = s
            .pixels()
            .chunks(240)
            .rposition(|row| row.iter().any(|p| (*p & 255) < 200))
            .unwrap();
        assert_eq!(last + 1, baseline, "DPI scale {scale}");
        assert_eq!(s.text_metrics(h, None).unwrap().baseline, 15.);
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

#[test]
fn independent_overlay_geometry_and_focus() {
    for scale in [1., 2.] {
        let mut s = Scene::new((300. * scale) as u32, (200. * scale) as u32, scale).unwrap();
        let owner = s
            .append(s.root(), at(240., 150., 40., 24.), panel())
            .unwrap();
        let next = s.append(s.root(), at(20., 10., 40., 24.), panel()).unwrap();
        for h in [owner, next] {
            s.control(h, "Trigger", Role::Button).unwrap();
        }
        s.set_has_popup(owner, true).unwrap();
        s.dispatch(Input::Focus(owner));
        assert_eq!(s.focused(), Some(owner));
        for exit in [Input::Cancel, Input::Down(1, 1), Input::Tab(false)] {
            let menu = s
                .anchored_overlay(owner, 138., 70., 0., panel(), false, false)
                .unwrap();
            s.control(menu, "Commands", Role::Menu).unwrap();
            s.set_controls(owner, Some(menu)).unwrap();
            s.set_expanded(owner, Some(true)).unwrap();
            let item = s.append(menu, at(0., 0., 120., 30.), panel()).unwrap();
            s.control(item, "Next", Role::MenuItem).unwrap();
            s.dispatch(Input::Focus(item));
            assert_eq!(s.focused(), Some(item));
            assert_eq!(s.layout_bounds(menu).unwrap(), Some([162., 80., 138., 70.]));
            s.render().unwrap();
            let snap = s.snapshot().unwrap();
            let trigger = snap.views.iter().find(|v| v.draw.node == owner).unwrap();
            assert!(trigger.has_popup);
            assert_eq!(
                (trigger.controls, trigger.expanded),
                (Some(menu), Some(true))
            );
            s.dispatch(exit);
            assert_eq!(s.active_popup(), None);
            assert_eq!(s.controls(owner), None);
            assert_eq!(
                s.focused(),
                Some(if matches!(exit, Input::Tab(_)) {
                    next
                } else {
                    owner
                })
            );
        }
        let side = s
            .anchored_overlay(owner, 120., 80., 6., panel(), false, true)
            .unwrap();
        s.render().unwrap();
        assert_eq!(
            s.layout_bounds(side).unwrap(),
            Some([114., 120., 120., 80.])
        );
        s.resize((300. * scale) as u32, (180. * scale) as u32, scale)
            .unwrap();
        s.render().unwrap();
        assert_eq!(
            s.layout_bounds(side).unwrap(),
            Some([114., 100., 120., 80.])
        );
        assert!(s.dismiss());
        assert_eq!(s.focused(), Some(next));
        assert!(
            s.anchored_overlay(owner, 120., 80., f32::NAN, panel(), false, false)
                .is_err()
        );
    }
}
#[test]
fn disabled_menu_item_accepts_navigation_but_never_activates() {
    let mut s = Scene::new(180, 80, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 120., 32.), panel()).unwrap();
    s.control(h, "Preview", Role::MenuItem).unwrap();
    s.set_focusable_disabled(h, true).unwrap();
    s.set_disabled(h, true).unwrap();
    s.on_key(h, |_, k| k.key == "ArrowDown").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(h));
    assert!(s.route_key(&KeyInput {
        key: "ArrowDown".into(),
        pressed: true,
        ..Default::default()
    }));
    for key in ["Enter", "Space"] {
        for pressed in [true, false] {
            assert_eq!(
                s.button_key(&KeyInput {
                    key: key.into(),
                    pressed,
                    ..Default::default()
                }),
                Some(false)
            );
        }
    }
    for event in [
        Input::Click(h),
        Input::Activate,
        Input::Down(4, 4),
        Input::Up(4, 4),
    ] {
        assert_eq!(s.dispatch(event), None);
        assert_eq!(s.captured(), None);
    }
    s.set_focusable_disabled(h, false).unwrap();
    assert_eq!(s.focused(), None);
}
#[test]
fn height_track_resolves_auto_reverses_and_restores_without_paint() {
    let mut s = Scene::new(180, 80, 1.).unwrap();
    let mut style = at(0., 100., 120., 0.);
    style.size.height = auto();
    let h = s.append(s.root(), style.clone(), panel()).unwrap();
    s.append(
        h,
        Style {
            size: Size {
                width: length(120.),
                height: length(60.),
            },
            ..Default::default()
        },
        panel(),
    )
    .unwrap();
    assert_eq!(s.resolved_height(h).unwrap(), 60.);
    assert_eq!(s.bounds(h).unwrap(), None);
    assert!(s.snapshot().is_none());
    let start = Instant::now();
    let ms = Duration::from_millis;
    s.set_clock_time(Some(start));
    s.transition_height(h, 0., ms(100), Easing::Linear).unwrap();
    assert_eq!(s.sampled_height(h), Some(0.));
    s.tick(start + ms(50));
    assert_eq!(s.sampled_height(h), Some(30.));
    s.set_clock_time(Some(start + ms(50)));
    s.transition(h, Transition::Height(0.), ms(100)).unwrap();
    s.tick(start + ms(100));
    assert_eq!(s.resolved_height(h).unwrap(), 15.);
    s.tick(start + ms(150));
    assert_eq!(s.resolved_height(h).unwrap(), 0.);
    s.apply(vec![Change::Layout(h, Box::new(style))]).unwrap();
    s.set_clock_time(Some(start + ms(150)));
    s.transition_height(h, 0., ms(100), Easing::Linear).unwrap();
    s.tick(start + ms(250));
    assert_eq!(s.properties(h).unwrap().1.size.height, auto());
    assert_eq!(s.resolved_height(h).unwrap(), 60.);
    assert!(s.render().unwrap().damage.is_some());
}

#[test]
fn automatic_content_box_height_does_not_count_insets_twice() {
    let mut s = Scene::new(200, 160, 1.).unwrap();
    let mut style = at(0., 0., 100., 0.);
    style.size.height = auto();
    style.box_sizing = BoxSizing::ContentBox;
    style.padding = Rect::length(5.);
    style.border = Rect::length(2.);
    let h = s.append(s.root(), style, panel()).unwrap();
    s.append(
        h,
        Style {
            size: Size {
                width: length(80.),
                height: length(60.),
            },
            ..Default::default()
        },
        panel(),
    )
    .unwrap();
    let t = Instant::now();
    s.set_clock_time(Some(t));
    assert_eq!(s.resolved_height(h).unwrap(), 74.);
    assert_eq!(s.sampled_height(h), Some(60.));
    s.transition_height(h, 0., Duration::from_millis(100), Easing::Linear)
        .unwrap();
    for (ms, content) in [(0, 0.), (50, 30.), (100, 60.)] {
        s.tick(t + Duration::from_millis(ms));
        assert_eq!(s.resolved_height(h).unwrap(), content + 14.);
        assert_eq!(s.sampled_height(h), Some(content));
    }
}

#[test]
fn focus_transfer_preserves_pointer_until_navigation_is_consumed() {
    let mut s = Scene::new(220, 180, 1.).unwrap();
    let trigger = s
        .append(s.root(), at(10., 10., 100., 32.), panel())
        .unwrap();
    s.control(trigger, "Open", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(trigger));
    s.dispatch(Input::Down(15, 15));
    assert!(s.control_state(trigger).unwrap().focus_visible);
    assert_eq!(s.dispatch(Input::Up(15, 15)), Some(trigger));
    let menu = s
        .anchored_overlay(trigger, 138., 80., 0., panel(), true, false)
        .unwrap();
    let item = s.append(menu, at(0., 0., 110., 30.), panel()).unwrap();
    s.control(item, "First", Role::MenuItem).unwrap();
    s.on_key(item, |_, k| k.key == "ArrowDown").unwrap();
    s.focus_preserving_modality(item).unwrap();
    assert_eq!(s.focused(), Some(item));
    assert!(!s.control_state(item).unwrap().focus_visible);
    assert!(s.route_key(&KeyInput {
        key: "ArrowDown".into(),
        pressed: true,
        ..Default::default()
    }));
    assert!(s.control_state(item).unwrap().focus_visible);
    s.dispatch(Input::Down(15, 15));
    assert_eq!(s.active_popup(), None);
    assert_eq!(s.focused(), Some(trigger));
    assert_eq!(s.dispatch(Input::Up(15, 15)), None);
}

#[test]
fn modeless_overlay_routes_outside_button_and_recovers_after_resize() {
    let mut s = Scene::new(260, 210, 1.).unwrap();
    let trigger = s.append(s.root(), at(8., 8., 70., 30.), panel()).unwrap();
    let other = s.append(s.root(), at(166., 8., 70., 30.), panel()).unwrap();
    for h in [trigger, other] {
        s.control(h, "Action", Role::Button).unwrap();
    }
    s.dispatch(Input::Focus(trigger));
    let menu = s
        .anchored_overlay(trigger, 138., 100., 2., panel(), false, false)
        .unwrap();
    s.resize(120, 96, 1.).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(menu).unwrap(), Some([0., 0., 120., 96.]));
    s.resize(260, 210, 1.).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(menu).unwrap(), Some([8., 40., 138., 100.]));
    s.dispatch(Input::Down(180, 20));
    assert_eq!(s.active_popup(), None);
    assert_eq!(s.focused(), Some(other));
    assert_eq!(s.dispatch(Input::Up(180, 20)), Some(other));
}

#[test]
fn overlay_shadow_order_fallback_and_damage() {
    let mut scene = Scene::new(210, 180, 1.).unwrap();
    let owner = scene
        .append(scene.root(), at(24., 8., 60., 24.), panel())
        .unwrap();
    scene.control(owner, "Open", Role::Button).unwrap();
    scene.render().unwrap();
    let popup = scene
        .anchored_overlay(owner, 110., 70., 0., panel(), false, false)
        .unwrap();
    let ink = |rgb| Shadow {
        y: 12.,
        color: Ink::Rgb(rgb),
        ..Default::default()
    };
    scene
        .set_decoration(
            popup,
            Decoration {
                shadow: Some(ink(0x0000ff)),
                ..Default::default()
            },
        )
        .unwrap();
    scene
        .set_box_shadows(popup, &[ink(0xff0000), ink(0x00ff00)])
        .unwrap();
    scene.render().unwrap();
    let sample = |s: &Scene| s.pixels()[108 * 210 + 70];
    assert_eq!(sample(&scene), 0xff0000);
    assert!(
        scene
            .set_box_shadows(
                popup,
                &[Shadow {
                    blur: -1.,
                    ..Default::default()
                }]
            )
            .is_err()
    );
    assert!(scene.render().unwrap().damage.is_none());
    scene.set_box_shadows(popup, &[]).unwrap();
    scene.render().unwrap();
    assert_eq!(sample(&scene), 0x0000ff);
    scene.dismiss();
    scene.render().unwrap();
    assert_eq!(sample(&scene), 0xffffff);
}

#[test]
fn cubic_bezier_inverts_time_before_sampling_height() {
    let curve = Easing::CubicBezier(0., 0., 0., 1.);
    assert_eq!(curve.sample(0.125), 0.5);
    assert_eq!(curve.sample(0.), 0.);
    assert_eq!(curve.sample(1.), 1.);
    let mut s = Scene::new(180, 160, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 40., 120.), panel()).unwrap();
    let start = Instant::now();
    s.set_clock_time(Some(start));
    assert!(
        s.transition_height(
            h,
            0.,
            Duration::from_millis(400),
            Easing::CubicBezier(-1., 0., 1., 1.)
        )
        .is_err()
    );
    s.transition_height(h, 0., Duration::from_millis(400), curve)
        .unwrap();
    s.tick(start + Duration::from_millis(50));
    assert_eq!(s.sampled_height(h), Some(60.));
}

#[test]
fn reverse_tab_exits_menu_relative_to_its_owner() {
    for with_previous in [false, true] {
        let mut s = Scene::new(320, 240, 1.).unwrap();
        let mut button = |x, name| {
            let h = s.append(s.root(), at(x, 10., 60., 24.), panel()).unwrap();
            s.control(h, name, Role::Button).unwrap();
            h
        };
        let previous = with_previous.then(|| button(0., "Previous"));
        let owner = button(80., "Owner");
        let after = button(160., "After");
        s.dispatch(Input::Focus(owner));
        let menu = s
            .anchored_overlay(owner, 138., 70., 0., panel(), false, false)
            .unwrap();
        s.control(menu, "Commands", Role::Menu).unwrap();
        let item = s.append(menu, at(0., 0., 120., 30.), panel()).unwrap();
        s.control(item, "Item", Role::MenuItem).unwrap();
        s.focus_preserving_modality(item).unwrap();
        assert_eq!(s.focused(), Some(item));
        s.dispatch(Input::Tab(true));
        assert_eq!(s.focused(), Some(previous.unwrap_or(after)));
        assert!(s.layout_bounds(menu).is_err());
    }
}

#[test]
fn nested_anchor_chain_routes_from_leaf_to_owner() {
    for k in [1, 2] {
        for exit in 0..9 {
            let mut s = Scene::new(400 * k, 250 * k, k as f32).unwrap();
            let mut button = |x| {
                let h = s.append(s.root(), at(x, 0., 60., 30.), panel()).unwrap();
                s.control(h, "Action", Role::Button).unwrap();
                h
            };
            let prev = button(0.);
            let owner = button(280.);
            let next = button(100.);
            s.dispatch(Input::Focus(owner));
            let root = s
                .anchored_overlay(owner, 100., 120., 0., panel(), false, false)
                .unwrap();
            s.control(root, "Menu", Role::Menu).unwrap();
            let sub = s.append(root, at(4., 4., 92., 30.), panel()).unwrap();
            s.control(sub, "Submenu", Role::MenuItem).unwrap();
            s.dispatch(Input::Focus(sub));
            let child = s
                .anchored_overlay(sub, 100., 90., 2., panel(), false, true)
                .unwrap();
            s.control(child, "Nested", Role::Menu).unwrap();
            let leaf = s.append(child, at(4., 4., 92., 30.), panel()).unwrap();
            s.control(leaf, "Leaf", Role::MenuItem).unwrap();
            for (anchor, target) in [(owner, root), (sub, child)] {
                s.set_has_popup(anchor, true).unwrap();
                s.set_expanded(anchor, Some(true)).unwrap();
                s.set_controls(anchor, Some(target)).unwrap();
            }
            s.dispatch(Input::Focus(leaf));
            assert_eq!(s.popup_parent(), Some(root));
            assert_eq!(
                s.layout_bounds(child).unwrap(),
                Some([182., 34., 100., 90.])
            );
            assert_eq!(s.controls(sub), Some(child));
            assert_eq!(s.focused(), Some(leaf));
            let k = k as i32;
            match exit {
                7 => {
                    let sibling = s.append(root, at(4., 44., 92., 30.), panel()).unwrap();
                    s.control(sibling, "Sibling", Role::MenuItem).unwrap();
                    s.render().unwrap();
                    s.dispatch(Input::Down(310 * k, 85 * k));
                    assert_eq!(s.active_popup(), Some(root));
                    assert_eq!(s.dispatch(Input::Up(310 * k, 85 * k)), Some(sibling));
                    assert_eq!(s.focused(), Some(sibling));
                    s.dismiss();
                }
                8 => {
                    let top = s
                        .anchored_overlay(leaf, 80., 50., 0., panel(), false, true)
                        .unwrap();
                    assert_eq!(s.popup_parent(), Some(child));
                    s.trace(64);
                    s.remove(root).unwrap();
                    let order: Vec<_> = s
                        .records()
                        .filter_map(|r| match r.event {
                            Event::Dispose(h) if [root, child, top].contains(&h) => Some(h),
                            _ => None,
                        })
                        .collect();
                    assert_eq!(order, [top, child, root]);
                }

                0 => {
                    s.dispatch(Input::Cancel);
                    assert_eq!(s.focused(), Some(sub));
                    assert_eq!(s.active_popup(), Some(root));
                    assert_eq!(s.controls(sub), None);
                    s.dispatch(Input::Cancel);
                }
                1 | 2 => {
                    s.dispatch(Input::Tab(exit == 2));
                }
                3 => {
                    s.dispatch(Input::Down(110 * k, 10 * k));
                    assert_eq!(s.dispatch(Input::Up(110 * k, 10 * k)), Some(next));
                }
                4 => {
                    s.remove(root).unwrap();
                }
                5 => {
                    assert_eq!(s.dismiss_chain(), 2);
                }
                _ => {
                    s.dispatch(Input::Down(399 * k, 249 * k));
                }
            }
            assert_eq!(s.active_popup(), None);
            assert_eq!(s.controls(owner), None);
            assert_eq!(
                s.focused(),
                Some(match exit {
                    1 | 3 => next,
                    2 => prev,
                    _ => owner,
                })
            );
        }
    }
}

#[test]
fn required_description_is_distinct_from_name_and_value() {
    let mut s = Scene::new(200, 60, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 180., 36.), panel()).unwrap();
    s.text_field(h, "Name", "Ada").unwrap();
    s.set_required(h, true).unwrap();
    s.set_accessible_description(h, Some("Full name".into()))
        .unwrap();
    s.render().unwrap();
    let snap = s.snapshot().unwrap();
    let v = snap.views.iter().find(|v| v.draw.node == h).unwrap();
    assert!(v.required);
    assert_eq!(v.description.as_deref(), Some("Full name"));
    assert_eq!(v.value.as_deref(), Some("Ada"));
    s.remove(h).unwrap();
    assert!(!s.required(h));
    assert_eq!(s.accessible_description(h), None);
    assert!(s.set_required(h, true).is_err());
}

#[test]
fn percentage_width_track_follows_resize_and_restarts_from_current_fraction() {
    let mut s = Scene::new(600, 120, 1.).unwrap();
    let parent = s
        .append(s.root(), at(0., 0., 200., 80.), Visual::Empty)
        .unwrap();
    let bar = |fraction| {
        let mut style = at(0., 0., 0., 20.);
        style.size.width = percent(fraction);
        style
    };
    let h = s.append(parent, bar(0.75), panel()).unwrap();
    let ms = Duration::from_millis;
    let start = Instant::now();
    s.set_clock_time(Some(start));
    let old = s
        .transition_width_percent(h, 0.25, ms(100), Easing::Linear)
        .unwrap();
    assert_eq!(s.sampled_width_percent(h), Some(0.25));
    assert_eq!(s.resolved_width(h).unwrap(), 50.);
    s.tick(start + ms(50));
    assert_eq!(s.sampled_width_percent(h), Some(0.5));
    s.apply(vec![Change::Layout(
        parent,
        Box::new(at(0., 0., 400., 80.)),
    )])
    .unwrap();
    assert_eq!(s.resolved_width(h).unwrap(), 200.);
    let from = s.sampled_width_percent(h).unwrap();
    s.apply(vec![Change::Layout(h, Box::new(bar(0.)))]).unwrap();
    s.set_clock_time(Some(start + ms(50)));
    s.transition_width_percent(h, from, ms(100), Easing::Linear)
        .unwrap();
    assert!(!s.stop(old));
    s.tick(start + ms(100));
    assert_eq!(s.resolved_width(h).unwrap(), 100.);
    s.tick(start + ms(150));
    assert_eq!(s.sampled_width_percent(h), Some(0.));
    assert_eq!(s.resolved_width(h).unwrap(), 0.);
    assert!(s.snapshot().is_none());
}

#[test]
fn width_track_restores_percentage_and_respects_box_sizing() {
    let ms = Duration::from_millis;
    for sizing in [BoxSizing::ContentBox, BoxSizing::BorderBox] {
        let mut s = Scene::new(500, 200, 1.).unwrap();
        let p = s
            .append(s.root(), at(0., 0., 200., 100.), Visual::Empty)
            .unwrap();
        let mut style = at(0., 0., 0., 40.);
        style.size.width = percent(0.5);
        style.box_sizing = sizing;
        style.padding = Rect::length(5.);
        style.border = Rect::length(2.);
        let h = s.append(p, style, panel()).unwrap();
        let extra = if sizing == BoxSizing::ContentBox {
            14.
        } else {
            0.
        };
        let start = Instant::now();
        s.set_clock_time(Some(start));
        s.transition_width(h, 20., ms(100), Easing::Linear).unwrap();
        s.transition_height(h, 20., ms(100), Easing::Linear)
            .unwrap();
        assert_eq!(s.sampled_width(h), Some(20.));
        s.tick(start + ms(50));
        assert_eq!(s.sampled_width(h), Some(60.));
        assert_eq!(s.resolved_width(h).unwrap(), 60. + extra);
        assert_eq!(s.sampled_height(h), Some(30.));
        s.tick(start + ms(100));
        assert_eq!(s.sampled_width_percent(h), Some(0.5));
        s.apply(vec![Change::Layout(p, Box::new(at(0., 0., 400., 100.)))])
            .unwrap();
        assert_eq!(s.resolved_width(h).unwrap(), 200. + extra);
        assert_eq!(s.sampled_width(h), Some(200.));
    }
}

#[test]
fn width_track_cancellation_preserves_new_layout() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 100., 30.), panel()).unwrap();
    let ms = Duration::from_millis;
    let start = Instant::now();
    s.set_clock_time(Some(start));
    assert!(
        s.transition_width_percent(h, 0., ms(100), Easing::Linear)
            .is_err()
    );
    assert!(
        s.transition_width(h, f32::NAN, ms(100), Easing::Linear)
            .is_err()
    );
    let clock = s.transition_width(h, 0., ms(100), Easing::In).unwrap();
    s.tick(start + ms(50));
    assert_eq!(s.sampled_width(h), Some(25.));
    assert!(s.stop(clock));
    s.apply(vec![Change::Layout(h, Box::new(at(0., 0., 77., 30.)))])
        .unwrap();
    s.tick(start + ms(100));
    assert_eq!(s.resolved_width(h).unwrap(), 77.);
}

#[test]
fn navigation_source_and_focus_visibility_are_independent() {
    use InputModality::{Keyboard, Pointer};
    let mut s = Scene::new(160, 60, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 64., 32.), panel()).unwrap();
    s.control(h, "Action", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(s.last_input_modality(), None);
    s.pointer_move(10, 10);
    assert_eq!(s.last_input_modality(), None);
    s.dispatch(Input::Focus(h));
    assert_eq!(s.last_input_modality(), None);
    assert!(s.control_state(h).unwrap().focus_visible);
    s.focus_preserving_modality(h).unwrap();
    assert!(!s.control_state(h).unwrap().focus_visible);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.last_input_modality(), Some(Keyboard));
    s.pointer_leave();
    s.pointer_move(10, 10);
    assert_eq!(s.last_input_modality(), Some(Keyboard));
    assert!(s.control_state(h).unwrap().focus_visible);
    s.dispatch(Input::Down(10, 10));
    assert_eq!(s.last_input_modality(), Some(Pointer));
    let state = s.control_state(h).unwrap();
    assert!(state.pressed && state.focus_visible);
    assert_eq!(s.dispatch(Input::Up(10, 10)), Some(h));
    assert_eq!(s.last_input_modality(), Some(Pointer));
    let state = s.control_state(h).unwrap();
    assert!(!state.pressed && state.focus_visible);
    s.dispatch(Input::Focus(h));
    assert_eq!(s.last_input_modality(), Some(Pointer));
    for (key, pressed, ctrl) in [
        ("ArrowRight", false, false),
        ("Shift", true, false),
        ("a", true, true),
    ] {
        s.route_key(&KeyInput {
            key: key.into(),
            pressed,
            ctrl,
            ..Default::default()
        });
        assert_eq!(s.last_input_modality(), Some(Pointer));
    }
    assert!(!s.route_key(&KeyInput {
        key: "ArrowRight".into(),
        pressed: true,
        ..Default::default()
    }));
    assert_eq!(s.last_input_modality(), Some(Keyboard));
    assert!(s.control_state(h).unwrap().focus_visible);
    s.dispatch(Input::Down(10, 10));
    s.dispatch(Input::Up(10, 10));
    s.focus_preserving_modality(h).unwrap();
    assert!(!s.control_state(h).unwrap().focus_visible);
    s.dispatch(Input::Activate);
    assert_eq!(s.last_input_modality(), Some(Keyboard));
}

#[test]
fn hidden_label_bindings_survive_layout_changes() {
    let mut s = Scene::new(200, 80, 1.).unwrap();
    let shown = at(0., 0., 80., 30.);
    let hidden = Style {
        display: Display::None,
        ..shown.clone()
    };
    let parent = s.append(s.root(), hidden.clone(), panel()).unwrap();
    let label = s.append(parent, shown.clone(), panel()).unwrap();
    let first = s.append(s.root(), at(100., 0., 40., 30.), panel()).unwrap();
    let second = s.append(s.root(), at(150., 0., 40., 30.), panel()).unwrap();
    s.control(label, "Choice", Role::Label).unwrap();
    assert_eq!(s.semantics(label), None);
    s.set_label_target(label, Some(first)).unwrap();
    s.control(first, "First", Role::Button).unwrap();
    s.control(second, "Second", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(12, 12), None);
    s.apply(vec![Change::Layout(parent, Box::new(shown.clone()))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(12, 12), Some(first));
    s.apply(vec![Change::Layout(parent, Box::new(hidden))])
        .unwrap();
    s.set_label_target(label, None).unwrap();
    s.set_label_target(label, Some(second)).unwrap();
    assert!(s.set_label_target(label, Some(label)).is_err());
    assert!(s.set_label_target(first, Some(second)).is_err());
    let other = Scene::new(100, 60, 1.).unwrap();
    assert!(s.set_label_target(label, Some(other.root())).is_err());
    assert_eq!(s.hit_test(12, 12), None);
    s.render().unwrap();
    s.dispatch(Input::Down(12, 12));
    assert_eq!(s.dispatch(Input::Up(12, 12)), None);
    s.apply(vec![Change::Layout(parent, Box::new(shown))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.semantics(label), Some(("Choice", &Role::Label)));
    s.dispatch(Input::Down(12, 12));
    assert_eq!(s.dispatch(Input::Up(12, 12)), Some(second));
    assert_eq!(s.focused(), Some(second));
}

#[test]
fn anchored_height_updates_preserve_subtrees_and_recompute_placement() {
    for z in [1, 2] {
        for independent in [false, true] {
            let mut s = Scene::new(240 * z, 160 * z, z as f32).unwrap();
            let owner = s.append(s.root(), at(20., 90., 80., 20.), panel()).unwrap();
            s.control(owner, "Open", Role::Button).unwrap();
            s.render().unwrap();
            s.dispatch(Input::Focus(owner));
            let root = if independent {
                s.anchored_overlay(owner, 100., 30., 6., panel(), false, false)
                    .unwrap()
            } else {
                s.anchored_popup(owner, 30., panel()).unwrap()
            };
            let width = if independent { 100. } else { 80. };
            let gap = if independent { 6. } else { 4. };
            let item = s.append(root, at(0., 0., 60., 18.), panel()).unwrap();
            s.control(item, "Action", Role::Button).unwrap();
            s.set_controls(owner, Some(root)).unwrap();
            s.render().unwrap();
            if independent {
                s.dispatch(Input::Focus(item));
            }
            let focus = if independent { item } else { owner };
            for bad in [0., -1., f32::NAN, f32::INFINITY] {
                assert!(s.set_anchored_height(root, bad).is_err());
            }
            assert!(s.set_anchored_height(owner, 10.).is_err());
            for (height, y) in [(30., 110. + gap), (70., 90. - gap - 70.), (24., 110. + gap)] {
                s.set_anchored_height(root, height).unwrap();
                s.render().unwrap();
                assert_eq!(s.active_popup(), Some(root));
                assert_eq!(s.controls(owner), Some(root));
                assert_eq!(s.focused(), Some(focus));
                assert_eq!(
                    s.layout_bounds(root).unwrap(),
                    Some([20., y, width, height])
                );
                assert_eq!(s.layout_bounds(item).unwrap().unwrap()[1], y);
                s.set_anchored_height(root, height).unwrap();
                assert!(s.render().unwrap().damage.is_none());
            }
            s.set_anchored_height(root, 200.).unwrap();
            s.render().unwrap();
            assert_eq!(s.layout_bounds(root).unwrap().unwrap()[3], 160.);
            s.resize(240 * z, 340 * z, z as f32).unwrap();
            s.render().unwrap();
            assert_eq!(
                s.layout_bounds(root).unwrap(),
                Some([20., 110. + gap, width, 200.])
            );
            assert!(s.dismiss());
            assert_eq!(s.focused(), Some(owner));
            assert!(s.set_anchored_height(root, 10.).is_err());
            let plain = s.popup(owner, 60., 20., panel()).unwrap();
            assert!(s.set_anchored_height(plain, 10.).is_err());
        }
    }
}

#[test]
fn separator_pointer_click_is_independent_of_focus_and_keyboard_activation() {
    let mut s = Scene::new(200, 80, 1.).unwrap();
    let h = s.append(s.root(), at(40., 0., 12., 40.), panel()).unwrap();
    s.control(h, "Resize column", Role::Separator).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(45, 12), None);
    s.set_accessibility_hidden(h, true).unwrap();
    s.set_pointer_click(h, true).unwrap();
    s.dispatch(Input::Down(45, 12));
    assert_eq!(s.focused(), None);
    assert_eq!(s.dispatch(Input::Up(45, 12)), Some(h));
    assert_eq!(s.dispatch(Input::Up(45, 12)), None);
    s.set_accessibility_hidden(h, false).unwrap();
    s.set_focusable(h, Some(true)).unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(h));
    for key in ["Enter", "Space"] {
        for pressed in [true, false] {
            assert_eq!(
                s.button_key(&KeyInput {
                    key: key.into(),
                    pressed,
                    ..Default::default()
                }),
                Some(false)
            );
        }
    }
    assert_eq!(s.dispatch(Input::Activate), None);
    s.dispatch(Input::Down(45, 12));
    assert_eq!(s.captured(), Some(h));
    s.set_pointer_click(h, false).unwrap();
    assert_eq!(s.captured(), None);
    assert_eq!(s.dispatch(Input::Up(45, 12)), None);
    assert_eq!(s.focused(), Some(h));
    s.set_focusable(h, None).unwrap();
    assert_eq!(s.focused(), None);
}

#[test]
fn pointer_group_is_not_a_button_and_respects_nested_controls() {
    let mut s = Scene::new(240, 100, 1.).unwrap();
    let group = s.append(s.root(), at(0., 0., 200., 80.), panel()).unwrap();
    let label = s
        .append(
            group,
            at(4., 4., 72., 22.),
            Visual::Text("Message".into(), 14., 400, Ink::Rgb(0)),
        )
        .unwrap();
    let child = s.append(group, at(100., 4., 80., 30.), panel()).unwrap();
    s.control(group, "", Role::Group).unwrap();
    s.control(child, "Action", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(10, 10), None);
    assert!(s.set_pointer_click(child, true).is_err());
    assert!(s.set_pointer_click(label, true).is_err());
    s.set_pointer_click(group, true).unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(child));
    s.dispatch(Input::Down(10, 10));
    assert_eq!(s.focused(), None);
    assert_eq!(s.pressed_node(), Some(label));
    assert_eq!(s.captured(), Some(group));
    s.apply(vec![Change::Visual(group, panel())]).unwrap();
    s.render().unwrap();
    assert_eq!(s.dispatch(Input::Up(10, 50)), Some(group));
    assert_eq!(s.dispatch(Input::Up(10, 50)), None);
    assert_eq!(s.dispatch(Input::Click(group)), None);
    s.dispatch(Input::Focus(group));
    assert_eq!(s.focused(), None);
    assert_eq!(s.dispatch(Input::Activate), None);
    for key in ["Enter", "Space"] {
        assert_eq!(
            s.button_key(&KeyInput {
                key: key.into(),
                pressed: true,
                ..Default::default()
            }),
            None
        );
    }
    for end in [
        Input::Cancel,
        Input::Blur,
        Input::Up(220, 90),
        Input::Up(125, 15),
    ] {
        s.dispatch(Input::Down(15, 45));
        assert_eq!(s.dispatch(end), None);
        assert_eq!(s.dispatch(Input::Up(15, 45)), None);
    }
    s.dispatch(Input::Down(125, 15));
    assert_eq!(s.dispatch(Input::Up(125, 15)), Some(child));
    assert_eq!(s.focused(), Some(child));
    s.set_disabled(child, true).unwrap();
    assert_eq!(s.hit_test(125, 15), None);
    s.dispatch(Input::Down(125, 15));
    assert_eq!(s.dispatch(Input::Up(125, 15)), None);
    s.dispatch(Input::Down(10, 10));
    s.set_pointer_click(group, false).unwrap();
    assert_eq!(s.captured(), None);
    s.set_pointer_click(group, true).unwrap();
    assert_eq!(s.dispatch(Input::Up(10, 10)), None);
    s.set_disabled(group, true).unwrap();
    assert_eq!(s.hit_test(10, 10), None);
    s.set_disabled(group, false).unwrap();
    s.control(group, "", Role::Navigation).unwrap();
    assert!(s.set_pointer_click(group, true).is_err());
    assert_eq!(s.hit_test(10, 10), None);
}

#[test]
fn intrinsic_overlay_repositions_without_replacing_focus() {
    for z in [1, 2] {
        let mut s = Scene::new(400 * z, 320 * z, z as f32).unwrap();
        let owner = s
            .append(s.root(), at(160., 128., 80., 32.), panel())
            .unwrap();
        s.control(owner, "Open", Role::Button).unwrap();
        let after = s
            .append(s.root(), at(300., 270., 60., 32.), panel())
            .unwrap();
        s.control(after, "Other", Role::Button).unwrap();
        s.render().unwrap();
        for restore in [false, true] {
            for exit in [
                Input::Cancel,
                Input::Down(1, 1),
                Input::Down(310 * z as i32, 280 * z as i32),
            ] {
                s.dispatch(Input::Tab(false));
                s.dispatch(Input::Focus(owner));
                let h = s
                    .anchored_overlay_with(
                        owner,
                        panel(),
                        OverlayOptions {
                            placement: OverlayPlacement::TopCenter,
                            restore_on_outside: restore,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                let body = s
                    .append(
                        h,
                        Style {
                            flex_direction: FlexDirection::Column,
                            padding: Rect::length(12.),
                            gap: Size {
                                width: length(8.),
                                height: length(8.),
                            },
                            ..Default::default()
                        },
                        Visual::Empty,
                    )
                    .unwrap();
                let item = |width| Style {
                    size: Size {
                        width: length(width),
                        height: length(32.),
                    },
                    ..Default::default()
                };
                let skip = s.append(body, item(60.), panel()).unwrap();
                s.control(skip, "Unavailable", Role::Button).unwrap();
                s.set_disabled(skip, true).unwrap();
                s.set_focusable_disabled(skip, true).unwrap();
                assert_eq!(s.focus_first_descendant(h).unwrap(), None);
                assert_eq!(s.focused(), Some(owner));
                let review = s.append(body, item(80.), panel()).unwrap();
                s.control(review, "Review", Role::Button).unwrap();
                assert_eq!(s.focus_first_descendant(h).unwrap(), Some(review));
                assert_eq!(s.layout_bounds(h).unwrap(), Some([148., 32., 104., 96.]));
                s.set_overlay_placement(h, OverlayPlacement::BottomStart)
                    .unwrap();
                s.render().unwrap();
                assert_eq!(s.layout_bounds(h).unwrap(), Some([160., 160., 104., 96.]));
                assert_eq!(s.focused(), Some(review));
                s.apply(vec![Change::Layout(review, Box::new(item(100.)))])
                    .unwrap();
                s.render().unwrap();
                assert_eq!(s.layout_bounds(h).unwrap(), Some([160., 160., 124., 96.]));
                s.trace(32);
                s.dispatch(exit);
                assert_eq!(s.active_popup(), None);
                match exit {
                    Input::Cancel => assert_eq!(s.focused(), Some(owner)),
                    Input::Down(1, 1) => assert_eq!(s.focused(), restore.then_some(owner)),
                    Input::Down(x, y) => {
                        assert_eq!(s.focused(), Some(after));
                        assert_eq!(s.dispatch(Input::Up(x, y)), Some(after));
                        if !restore {
                            assert!(!s.records().any(|r| r.event == Event::Focus(Some(owner))));
                        }
                    }
                    _ => unreachable!(),
                }
                assert!(
                    s.set_overlay_placement(h, OverlayPlacement::TopCenter)
                        .is_err()
                );
            }
        }
    }
}

#[test]
fn overlay_snaps_fractional_owner_once_and_respects_visible_edges() {
    const LEFT: f32 = 392. + 23. / 64.;
    use OverlayPlacement::{BottomLeft, BottomRight, LeftStart, RightStart};
    for scale in [1., 1.25, 1.5, 2.] {
        let mut s = Scene::new((900. * scale) as u32, (360. * scale) as u32, scale).unwrap();
        let owner = s
            .append(s.root(), at(LEFT, 72., 115.265625, 32.), panel())
            .unwrap();
        s.control(owner, "Anchor", Role::Button).unwrap();
        s.render().unwrap();
        let root = s
            .anchored_overlay_with(
                owner,
                panel(),
                OverlayOptions {
                    width: Some(300.),
                    height: Some(144.),
                    placement: BottomLeft,
                    ..Default::default()
                },
            )
            .unwrap();
        let item = s.append(root, at(5., 5., 290., 66.), panel()).unwrap();
        s.control(item, "Item", Role::Button).unwrap();
        s.render().unwrap();
        let legacy = s.layout_bounds(root).unwrap();
        let nested = s
            .anchored_overlay_with(
                item,
                panel(),
                OverlayOptions {
                    width: Some(138.),
                    height: Some(76.),
                    placement: RightStart,
                    ..Default::default()
                },
            )
            .unwrap();
        s.set_overlay_pixel_snap(root, true).unwrap();
        s.set_overlay_pixel_snap(nested, true).unwrap();
        let snap = |v: f32| (v * scale).round() / scale;
        for (below, side, x, dx) in [
            (BottomRight, LeftStart, 207.625, -133.),
            (BottomLeft, RightStart, LEFT, 295.),
        ] {
            s.set_overlay_placement(root, below).unwrap();
            s.set_overlay_placement(nested, side).unwrap();
            s.render().unwrap();
            let pos = |h| s.layout_bounds(h).unwrap().unwrap()[0];
            assert!(
                (pos(root) - snap(x)).abs() < 0.001,
                "{scale} {below:?} {}",
                pos(root)
            );
            assert!((pos(nested) - snap(snap(x) + dx)).abs() < 0.001);
            assert_eq!(
                s.bounds(root).unwrap().unwrap().edges()[0],
                (x * scale).round() as i32
            );
        }
        s.set_overlay_pixel_snap(root, false).unwrap();
        s.render().unwrap();
        assert_eq!(s.layout_bounds(root).unwrap(), legacy);
    }
    let mut s = Scene::new(800, 480, 2.).unwrap();
    let frame = s
        .append(s.root(), at(50., 80., 100., 150.), panel())
        .unwrap();
    let owner = s
        .append(frame, at(-20.375, 100., 60., 26.), panel())
        .unwrap();
    s.control(owner, "Anchor", Role::Button).unwrap();
    s.render().unwrap();
    let overlay = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(80.),
                height: Some(70.),
                placement: BottomLeft,
                ..Default::default()
            },
        )
        .unwrap();
    s.set_overlay_pixel_snap(overlay, true).unwrap();
    s.render().unwrap();
    assert_eq!(
        s.layout_bounds(overlay).unwrap(),
        Some([50., 110., 80., 70.])
    );
    s.set_transform(
        owner,
        Affine {
            translate: [40., 0.],
            ..Default::default()
        },
    )
    .unwrap();
    s.render().unwrap();
    let left = s.bounds(owner).unwrap().unwrap().edges()[0] as f32 / 2.;
    assert!(left > 50.);
    assert_eq!(s.layout_bounds(overlay).unwrap().unwrap()[0], left);
}

#[test]
fn ordered_overlay_candidates_track_resize_and_report_the_unshifted_choice() {
    use OverlayAlign::{Center, Max, Min};
    use OverlayShift::{CrossAxis, Free, Tethered};
    use OverlaySide::{Left, Right, Top};
    assert!(CAPABILITIES.contains(&("overlay-candidates", 1)));
    for scale in [1., 2.] {
        let mut s = Scene::new((900. * scale) as u32, (360. * scale) as u32, scale).unwrap();
        let mut style = at(252., 109., 128., 32.);
        style.direction = taffy::Direction::Rtl;
        let owner = s.append(s.root(), style, panel()).unwrap();
        s.control(owner, "Anchor", Role::Button).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(owner));
        let root = s
            .anchored_overlay_with(
                owner,
                panel(),
                OverlayOptions {
                    width: Some(300.),
                    height: Some(110.),
                    placement: OverlayPlacement::LeftStart,
                    ..Default::default()
                },
            )
            .unwrap();
        let mut order = vec![];
        for side in [Right, Left] {
            for align in [Min, Center, Max] {
                order.push(OverlayCandidate { side, align });
            }
        }
        order.push(OverlayCandidate {
            side: Top,
            align: Center,
        });
        assert_eq!(s.selected_overlay_candidate(owner), Err(Error::Invalid));
        assert_eq!(
            s.set_overlay_candidates(owner, &order, CrossAxis),
            Err(Error::Invalid)
        );
        s.set_overlay_candidates(root, &order, CrossAxis).unwrap();
        assert_eq!(s.selected_overlay_candidate(root).unwrap(), None);
        let check = |s: &mut Scene, i: usize, x, y| {
            s.render().unwrap();
            assert_eq!(s.layout_bounds(root).unwrap(), Some([x, y, 300., 110.]));
            assert_eq!(
                s.selected_overlay_candidate(root).unwrap(),
                Some((i, order[i]))
            );
            assert_eq!(s.focused(), Some(owner));
        };
        check(&mut s, 0, 380., 109.);
        s.resize((590. * scale) as u32, (360. * scale) as u32, scale)
            .unwrap();
        check(&mut s, 6, 166., -1.);
        s.set_overlay_candidates(root, &order, CrossAxis).unwrap();
        assert_eq!(
            s.selected_overlay_candidate(root).unwrap(),
            Some((6, order[6]))
        );
        for policy in [Tethered, Free] {
            s.set_overlay_candidates(root, &order, policy).unwrap();
            assert_eq!(s.selected_overlay_candidate(root).unwrap(), None);
            check(&mut s, 6, 166., 0.);
        }
        // Equal overflow preserves caller order when the choices are reversed.
        s.set_overlay_point(root, Some([295., 40.])).unwrap();
        for choices in [[order[0], order[3]], [order[3], order[0]]] {
            s.set_overlay_candidates(root, &choices, Free).unwrap();
            s.render().unwrap();
            assert_eq!(
                s.selected_overlay_candidate(root).unwrap(),
                Some((0, choices[0]))
            );
        }
        s.set_overlay_point(root, None).unwrap();
        s.set_overlay_candidates(root, &[], CrossAxis).unwrap();
        s.render().unwrap();
        assert_eq!(s.selected_overlay_candidate(root).unwrap(), None);
        assert_eq!(s.layout_bounds(root).unwrap(), Some([0., 109., 300., 110.]));
        assert!(s.dismiss());
        assert_eq!(s.selected_overlay_candidate(root), Err(Error::Stale));
    }
}

#[test]
fn overlay_snapping_preserves_fit_but_not_at_the_expense_of_candidate_selection() {
    let mut s = Scene::new(500, 300, 1.25).unwrap();
    let owner = s
        .append(s.root(), at(352., 180., 32., 20.), panel())
        .unwrap();
    s.render().unwrap();
    let popup = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(98.),
                height: Some(74.),
                placement: OverlayPlacement::BottomLeft,
                gap: 0.,
                ..Default::default()
            },
        )
        .unwrap();
    s.set_overlay_pixel_snap(popup, true).unwrap();
    s.render().unwrap();
    let rect = |s: &Scene| s.layout_bounds(popup).unwrap().unwrap();
    assert_eq!(s.overlay_geometry(popup).unwrap().unwrap().bounds[0], 302.);
    // The last legal layout origin lies at physical 377.5. Rounding the
    // origin inward to 377 would leave an unnecessary gap at the far edge.
    assert_eq!(rect(&s)[0], 302.);
    assert_eq!(rect(&s)[0] + rect(&s)[2], 400.);
    let [left, _, right, _] = s.clip_bounds(popup).unwrap().unwrap().edges();
    assert_eq!([left, right], [378, 500]);
    let right = OverlayCandidate {
        side: OverlaySide::Right,
        align: OverlayAlign::Min,
    };
    s.set_overlay_candidates(popup, &[right], OverlayShift::CrossAxis)
        .unwrap();
    s.render().unwrap();
    // Only the cross axis may shift. The overflowing primary axis stays put.
    assert_eq!(rect(&s), [384., 166., 98., 74.]);
    let [_, top, _, bottom] = s.clip_bounds(popup).unwrap().unwrap().edges();
    assert_eq!([top, bottom], [208, 300]);
    assert_eq!(
        s.selected_overlay_candidate(popup).unwrap(),
        Some((0, right))
    );
    s.resize(650, 350, 1.25).unwrap();
    s.render().unwrap();
    assert_eq!(rect(&s), [384., 180., 98., 74.]);
}

#[test]
fn overlay_geometry_distinguishes_edge_shift_from_snap() {
    for scale in [1., 1.25, 1.5, 2.] {
        for left in [
            1.25, 1.5, 1.75, 2., 2.25, 2.5, 25.25, 101.75, 102., 102.25, 102.5, 102.75,
        ] {
            let mut s = Scene::new((200. * scale) as u32, (160. * scale) as u32, scale).unwrap();
            let owner = s
                .append(s.root(), at(left, 80., 96., 32.), panel())
                .unwrap();
            s.render().unwrap();
            let h = s
                .anchored_hint(
                    owner,
                    panel(),
                    HintOptions {
                        width: Some(100.),
                        height: Some(28.),
                        gap: 10.,
                        ..Default::default()
                    },
                )
                .unwrap();
            s.set_overlay_pixel_snap(h, true).unwrap();
            assert_eq!(s.overlay_geometry(h).unwrap(), None);
            s.render().unwrap();
            let x = (left - 2.).clamp(0., 100.);
            assert_eq!(
                s.overlay_geometry(h).unwrap(),
                Some(OverlayGeometry {
                    side: OverlaySide::Top,
                    anchor: [left, 80., 96., 32.],
                    bounds: [x, 42., 100., 28.],
                })
            );
            assert_eq!(
                s.layout_bounds(h).unwrap().unwrap()[0],
                (x * scale).round() / scale
            );
            assert_eq!(s.selected_overlay_candidate(h).unwrap(), None);
            s.set_overlay_point(h, Some([40., 1.])).unwrap();
            s.render().unwrap();
            let flipped = s.overlay_geometry(h).unwrap().unwrap();
            assert_eq!(flipped.side, OverlaySide::Bottom);
            assert_eq!(flipped.anchor, [40., 1., 0., 0.]);
            assert_eq!(flipped.bounds, [0., 11., 100., 28.]);
        }
    }
}

#[test]
fn candidate_hint_resolves_before_snap_and_handles_coincident_origins() {
    use OverlayAlign::{Center, Min};
    use OverlaySide::{Bottom, Left, Right};
    let mut s = Scene::new(400, 240, 2.).unwrap();
    let owner = s.append(s.root(), at(10., 10., 24., 14.), panel()).unwrap();
    s.render().unwrap();
    let h = s
        .anchored_hint(
            owner,
            panel(),
            HintOptions {
                width: Some(80.),
                height: Some(28.),
                gap: 2.,
                ..Default::default()
            },
        )
        .unwrap();
    let below = OverlayCandidate {
        side: Bottom,
        align: Center,
    };
    s.set_overlay_candidates(h, &[below], OverlayShift::CrossAxis)
        .unwrap();
    s.set_overlay_cross_offset(h, 3.).unwrap();
    s.set_overlay_pixel_snap(h, true).unwrap();
    s.set_overlay_point(h, Some([90.375, 40.375])).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap(), Some([53.5, 42.5, 80., 28.]));
    assert_eq!(
        s.overlay_geometry(h).unwrap().unwrap().bounds,
        [53.375, 42.375, 80., 28.]
    );
    assert_eq!(s.selected_overlay_candidate(h).unwrap(), Some((0, below)));
    s.set_overlay_point(h, Some([40., 40.])).unwrap();
    s.resize(160, 240, 2.).unwrap();
    let left = OverlayCandidate {
        side: Left,
        align: Min,
    };
    let right = OverlayCandidate {
        side: Right,
        align: Min,
    };
    for choices in [[left, right], [right, left]] {
        s.set_overlay_candidates(h, &choices, OverlayShift::Free)
            .unwrap();
        assert_eq!(s.overlay_geometry(h).unwrap(), None);
        s.render().unwrap();
        assert_eq!(s.layout_bounds(h).unwrap(), Some([0., 43., 80., 28.]));
        let geometry = s.overlay_geometry(h).unwrap().unwrap();
        assert_eq!(geometry.side, choices[0].side);
        assert_eq!(geometry.bounds, [0., 43., 80., 28.]);
        assert_eq!(
            s.selected_overlay_candidate(h).unwrap(),
            Some((0, choices[0]))
        );
    }
    assert!(s.dismiss_hint());
    assert_eq!(s.overlay_geometry(h), Err(Error::Stale));
    assert_eq!(
        s.set_overlay_candidates(h, &[below], OverlayShift::Free),
        Err(Error::Stale)
    );
}

#[test]
fn overlay_physical_edges_ignore_local_direction_at_both_levels() {
    use OverlayPlacement::{BottomLeft, BottomRight, BottomStart, LeftStart, RightStart};
    assert!(CAPABILITIES.contains(&("overlay-physical-placement", 1)));
    for scale in [1., 2.] {
        for local in [taffy::Direction::Ltr, taffy::Direction::Rtl] {
            for (below, side, x, child_x) in [
                (BottomLeft, RightStart, 402., 535.),
                (BottomRight, LeftStart, 360., 227.),
            ] {
                let mut s =
                    Scene::new((900. * scale) as u32, (360. * scale) as u32, scale).unwrap();
                let mut anchor = at(402., 72., 96., 32.);
                anchor.direction = local;
                let owner = s.append(s.root(), anchor, panel()).unwrap();
                s.control(owner, "Anchor", Role::Button).unwrap();
                s.render().unwrap();
                s.dispatch(Input::Focus(owner));
                let root = s
                    .anchored_overlay_with(
                        owner,
                        panel(),
                        OverlayOptions {
                            width: Some(138.),
                            height: Some(110.),
                            placement: below,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                let mut inside = at(5., 5., 128., 32.);
                inside.direction = local;
                let item = s.append(root, inside, panel()).unwrap();
                s.control(item, "Child", Role::Button).unwrap();
                s.render().unwrap();
                assert_eq!(s.layout_bounds(root).unwrap(), Some([x, 104., 138., 110.]));
                assert_eq!(
                    s.layout_bounds(item).unwrap(),
                    Some([x + 5., 109., 128., 32.])
                );
                s.dispatch(Input::Focus(item));
                let nested = s
                    .anchored_overlay_with(
                        item,
                        panel(),
                        OverlayOptions {
                            width: Some(138.),
                            height: Some(76.),
                            placement: side,
                            ..Default::default()
                        },
                    )
                    .unwrap();
                s.render().unwrap();
                assert_eq!(
                    s.layout_bounds(nested).unwrap(),
                    Some([child_x, 109., 138., 76.])
                );
                s.set_overlay_placement(root, BottomStart).unwrap();
                s.render().unwrap();
                let logical_x = if local == taffy::Direction::Rtl {
                    360.
                } else {
                    402.
                };
                assert_eq!(
                    s.layout_bounds(root).unwrap(),
                    Some([logical_x, 104., 138., 110.])
                );
                assert_eq!(
                    s.layout_bounds(nested).unwrap(),
                    Some([child_x + logical_x - x, 109., 138., 76.])
                );
                assert_eq!(s.focused(), Some(item));
                assert!(s.dismiss());
                assert_eq!(s.focused(), Some(item));
                assert!(s.dismiss());
                assert_eq!(s.focused(), Some(owner));
            }
        }
    }
}

#[test]
fn overlay_physical_placements_share_collision_offset_and_snap() {
    use OverlayPlacement::{BottomLeft, BottomRight, LeftStart};
    let mut s = Scene::new(250, 150, 1.25).unwrap();
    let owner = s.append(s.root(), at(4., 96., 28., 20.), panel()).unwrap();
    s.control(owner, "Anchor", Role::Button).unwrap();
    s.render().unwrap();
    let p = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(80.),
                height: Some(32.),
                gap: 4.,
                placement: LeftStart,
                ..Default::default()
            },
        )
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(p).unwrap(), Some([36., 88., 80., 32.]));
    s.set_overlay_point(p, Some([192., 112.])).unwrap();
    s.set_overlay_cross_offset(p, 1.25).unwrap();
    for (placement, x, y) in [
        (LeftStart, 108., 88.),
        (BottomLeft, 120., 76.),
        (BottomRight, 113.25, 76.),
    ] {
        s.set_overlay_placement(p, placement).unwrap();
        s.render().unwrap();
        assert_eq!(s.layout_bounds(p).unwrap(), Some([x, y, 80., 32.]));
    }
    s.set_overlay_pixel_snap(p, true).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(p).unwrap(), Some([113.6, 76., 80., 32.]));
    s.set_overlay_placement(p, LeftStart).unwrap();
    s.set_overlay_point(p, Some([100., 40.])).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(p).unwrap(), Some([16., 41.6, 80., 32.]));
}

#[test]
fn overlay_preference_flips_and_clamps_intrinsic_axes() {
    let mut s = Scene::new(200, 120, 1.).unwrap();
    let owner = s.append(s.root(), at(160., 4., 32., 20.), panel()).unwrap();
    s.control(owner, "Anchor", Role::Button).unwrap();
    s.render().unwrap();
    let h = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                placement: OverlayPlacement::TopCenter,
                gap: 4.,
                height: Some(40.),
                ..Default::default()
            },
        )
        .unwrap();
    let body = s
        .append(
            h,
            Style {
                size: Size {
                    width: length(100.),
                    height: length(20.),
                },
                ..Default::default()
            },
            panel(),
        )
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap(), Some([100., 28., 100., 40.]));
    s.set_overlay_placement(h, OverlayPlacement::RightStart)
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap(), Some([56., 4., 100., 40.]));
    let mut rtl = at(100., 90., 32., 20.);
    rtl.direction = taffy::Direction::Rtl;
    s.apply(vec![Change::Layout(owner, Box::new(rtl))]).unwrap();
    s.set_overlay_placement(h, OverlayPlacement::BottomStart)
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap(), Some([32., 46., 100., 40.]));
    s.apply(vec![Change::Layout(
        body,
        Box::new(Style {
            size: Size {
                width: length(350.),
                height: length(20.),
            },
            ..Default::default()
        }),
    )])
    .unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(h).unwrap(), Some([0., 46., 200., 40.]));
    let popup = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(60.),
                ..Default::default()
            },
        )
        .unwrap();
    s.render().unwrap();
    s.set_anchored_height(popup, 180.).unwrap();
    s.resize(300, 240, 1.).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(popup).unwrap().unwrap()[3], 180.);
}

#[test]
fn hint_hover_is_independent_of_click_focus_and_lifetime() {
    let mut s = Scene::new(320, 240, 1.).unwrap();
    let owner = s
        .append(s.root(), at(100., 100., 80., 30.), panel())
        .unwrap();
    let under = s
        .append(s.root(), at(100., 70., 80., 30.), panel())
        .unwrap();
    s.control(owner, "Owner", Role::Button).unwrap();
    s.control(under, "Under", Role::Button).unwrap();
    s.render().unwrap();
    let log = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let out = log.clone();
    s.on_hint_closed(move |h| out.borrow_mut().push(h));
    let opts = HintOptions {
        width: Some(80.),
        height: Some(30.),
        ..Default::default()
    };
    s.dispatch(Input::Down(120, 80));
    let a = s.anchored_hint(owner, panel(), opts).unwrap();
    let leaf = s.append(a, at(0., 0., 80., 30.), panel()).unwrap();
    s.control(a, "Description", Role::Tooltip).unwrap();
    s.render().unwrap();
    assert_eq!(s.captured(), Some(under));
    s.pointer_move(120, 80);
    assert_eq!(s.hovered_node(), Some(leaf));
    assert_eq!(s.hit_test(120, 80), Some(under));
    assert_eq!(s.dispatch(Input::Up(120, 80)), Some(under));
    assert_eq!(s.focused(), Some(under));
    s.on_raw_input(move |_, raw| {
        if let RawInput::Pointer {
            contact,
            hit,
            target,
            ..
        } = raw
        {
            let expected = if contact.phase == PointerPhase::Move {
                leaf
            } else {
                under
            };
            assert_eq!(*hit, Some(expected));
            assert_eq!(*target, Some(expected));
        }
        RawReply::default()
    });
    for phase in [PointerPhase::Move, PointerPhase::Start, PointerPhase::End] {
        assert!(!s.preview_pointer(
            Contact {
                id: 1,
                device: PointerDevice::Mouse,
                phase,
                position: [120., 80.],
                pressure: None,
                tilt: None
            },
            0,
            Default::default()
        ));
    }
    s.clear_raw_input();
    assert!(
        s.anchored_hint(owner, panel(), HintOptions { gap: -1., ..opts })
            .is_err()
    );
    assert_eq!(s.active_hint(), Some(a));
    let b = s.anchored_hint(owner, panel(), opts).unwrap();
    assert_eq!(*log.borrow(), [a]);
    assert!(s.bounds(leaf).is_err());
    s.render().unwrap();
    assert_eq!(s.focused(), Some(under));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(owner));
    assert_eq!(s.active_hint(), Some(b));
    s.set_overlay_placement(b, OverlayPlacement::BottomStart)
        .unwrap();
    s.set_anchored_height(b, 48.).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(b).unwrap(), Some([100., 130., 80., 48.]));
    assert_eq!(s.focused(), Some(owner));
    s.remove(owner).unwrap();
    assert!(!s.dismiss_hint());
    assert_eq!(*log.borrow(), [a, b]);
}

#[test]
fn hint_escape_precedes_focused_handlers_and_popup_dismissal() {
    let mut s = Scene::new(320, 240, 1.).unwrap();
    let owner = s
        .append(s.root(), at(100., 100., 80., 30.), panel())
        .unwrap();
    s.control(owner, "Owner", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(owner));
    let popup = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(80.),
                height: Some(40.),
                ..Default::default()
            },
        )
        .unwrap();
    s.render().unwrap();
    let opts = HintOptions {
        width: Some(80.),
        height: Some(30.),
        ..Default::default()
    };
    s.anchored_hint(owner, panel(), opts).unwrap();
    s.render().unwrap();
    s.on_key(owner, |_, _| {
        panic!("hint must handle Escape before the focus target")
    })
    .unwrap();
    for (pressed, repeat) in [(true, false), (true, true), (false, false)] {
        assert!(s.route_key(&KeyInput {
            key: "Escape".into(),
            pressed,
            repeat,
            ..Default::default()
        }));
        assert_eq!(s.active_hint(), None);
        assert_eq!(s.active_popup(), Some(popup));
        assert_eq!(s.focused(), Some(owner));
    }
    s.anchored_hint(popup, panel(), opts).unwrap();
    s.dispatch(Input::Cancel);
    assert_eq!(s.active_hint(), None);
    assert_eq!(s.active_popup(), Some(popup));
    s.anchored_hint(popup, panel(), opts).unwrap();
    s.dismiss();
    assert_eq!(s.active_hint(), None);
    assert_eq!(s.active_popup(), None);
}

#[test]
fn modal_hint_retires_once_when_anchor_disappears() {
    let mut s = Scene::new(320, 240, 1.).unwrap();
    let trigger = s
        .append(s.root(), at(80., 100., 100., 20.), panel())
        .unwrap();
    s.render().unwrap();
    let modal = s.overlay(trigger, 100., 80., panel(), true, false).unwrap();
    let owner = s.append(modal, at(0., 0., 80., 20.), panel()).unwrap();
    s.control(owner, "Field", Role::Button).unwrap();
    s.render().unwrap();
    let calls = std::rc::Rc::new(std::cell::Cell::new(0));
    let counter = calls.clone();
    s.on_hint_closed(move |_| counter.set(counter.get() + 1));
    let h = s
        .anchored_hint(
            owner,
            panel(),
            HintOptions {
                width: Some(80.),
                height: Some(25.),
                ..Default::default()
            },
        )
        .unwrap();
    s.render().unwrap();
    let [x, y, ..] = s.layout_bounds(h).unwrap().unwrap();
    s.pointer_move(x as i32 + 1, y as i32 + 1);
    assert_eq!(s.hovered_node(), Some(h));
    let mut hidden = at(0., 0., 80., 20.);
    hidden.display = taffy::Display::None;
    s.apply(vec![Change::Layout(owner, Box::new(hidden))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.active_hint(), None);
    assert_eq!(s.active_popup(), Some(modal));
    s.dispatch(Input::Blur);
    assert_eq!(calls.get(), 1);
}

#[test]
fn modal_viewport_tracks_dpi_and_nested_focus_boundaries() {
    fn open(s: &mut Scene, owner: Handle) -> (Handle, Handle, Handle) {
        let root = s.modal_layer(owner, Visual::Empty).unwrap();
        let bg = s.append(root, at(0., 0., 480., 320.), panel()).unwrap();
        s.control(bg, "", Role::Group).unwrap();
        s.set_pointer_click(bg, true).unwrap();
        s.set_modal_backdrop(bg, true).unwrap();
        let dialog = s
            .append(
                root,
                Style {
                    size: Size {
                        width: length(220.),
                        height: length(140.),
                    },
                    margin: taffy::Rect::auto(),
                    ..Default::default()
                },
                panel(),
            )
            .unwrap();
        s.control(dialog, "Options", Role::Dialog).unwrap();
        s.set_aria_modal(dialog, Some(true)).unwrap();
        let first = s.append(dialog, at(20., 20., 90., 30.), panel()).unwrap();
        s.control(first, "Next", Role::Button).unwrap();
        s.render().unwrap();
        assert_eq!(s.focused(), Some(first));
        (root, dialog, first)
    }
    let mut s = Scene::new(480, 320, 1.).unwrap();
    let trigger = s.append(s.root(), at(20., 20., 80., 20.), panel()).unwrap();
    s.control(trigger, "Open", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(trigger));
    let (outer, dialog, first) = open(&mut s, trigger);
    s.set_aria_modal(dialog, Some(true)).unwrap();
    for role in [Role::AlertDialog, Role::Dialog] {
        s.control(dialog, "Options", role).unwrap();
        s.render().unwrap();
        assert_eq!(s.aria_modal(dialog), Some(true));
        assert_eq!(s.focused(), Some(first));
        assert!(!s.focus_eligible(trigger));
        assert!(!s.focus_eligible(dialog));
    }
    assert!(s.set_modal_backdrop(first, true).is_err());
    assert!(s.set_aria_modal(first, Some(true)).is_err());
    let second = s.append(dialog, at(20., 60., 90., 30.), panel()).unwrap();
    s.control(second, "Close", Role::Button).unwrap();
    for (w, h, dpi) in [(480, 320, 1.), (750, 500, 1.25), (800, 600, 2.)] {
        s.resize(w, h, dpi).unwrap();
        s.render().unwrap();
        let [x, y] = s.logical_size();
        assert_eq!(s.layout_bounds(outer).unwrap(), Some([0., 0., x, y]));
        assert_eq!(
            s.layout_bounds(dialog).unwrap(),
            Some([(x - 220.) / 2., (y - 140.) / 2., 220., 140.])
        );
        assert_eq!(
            s.hit_test((x * dpi / 2.) as i32 + 60, (y * dpi / 2.) as i32),
            None
        );
    }
    for (reverse, target) in [(true, second), (false, first)] {
        s.dispatch(Input::Tab(reverse));
        assert_eq!(s.focused(), Some(target));
    }
    for backdrop in [false, true] {
        let (inner, _, back) = open(&mut s, first);
        for rev in [true, false] {
            s.dispatch(Input::Tab(rev));
            assert_eq!(s.focused(), Some(back));
            assert_eq!(s.active_popup(), Some(inner));
        }
        if backdrop {
            s.dispatch(Input::Down(8, 8));
            assert!(s.dispatch(Input::Up(8, 8)).is_some());
            s.remove(inner).unwrap();
        } else {
            s.dispatch(Input::Cancel);
        }
        assert_eq!(s.focused(), Some(first));
        assert_eq!(s.active_popup(), Some(outer));
        s.render().unwrap();
    }
    s.dispatch(Input::Blur);
    assert_eq!(s.active_popup(), Some(outer));
    s.dispatch(Input::Cancel);
    assert_eq!(s.focused(), Some(trigger));
    s.render().unwrap();
    let (last, _, _) = open(&mut s, trigger);
    s.dispatch(Input::Down(8, 8));
    assert!(s.dispatch(Input::Up(8, 8)).is_some());
    s.remove(last).unwrap();
    assert_eq!(s.focused(), None);
}

#[test]
fn focus_eligibility_before_layout_tracks_live_scope() {
    let mut s = Scene::new(240, 120, 1.).unwrap();
    let owner = s.append(s.root(), at(0., 0., 20., 20.), panel()).unwrap();
    assert!(!s.focus_eligible(owner));
    s.control(owner, "Open", Role::Button).unwrap();
    s.set_tab_stop(owner, false).unwrap();
    assert!(s.focus_eligible(owner));
    assert!(!Scene::new(240, 120, 1.).unwrap().focus_eligible(owner));
    let root = s.modal_layer(owner, Visual::Empty).unwrap();
    assert!(!s.focus_eligible(owner));
    let item = s.append(root, at(0., 0., 20., 20.), panel()).unwrap();
    s.control(item, "", Role::Group).unwrap();
    assert!(!s.focus_eligible(item));
    s.set_focusable(item, Some(true)).unwrap();
    assert!(s.focus_eligible(item));
    s.set_disabled(item, true).unwrap();
    assert!(!s.focus_eligible(item));
    s.set_focusable_disabled(item, true).unwrap();
    assert!(s.focus_eligible(item));
    s.set_visibility(root, Some(false)).unwrap();
    assert!(!s.focus_eligible(item));
    s.set_visibility(root, None).unwrap();
    assert!(s.focus_eligible(item));
    assert_eq!(s.focused(), None);
    s.dismiss();
    assert!(!s.focus_eligible(item));
    assert!(s.focus_eligible(owner));
    s.set_focusable(owner, Some(false)).unwrap();
    assert!(!s.focus_eligible(owner));
}

#[test]
fn viewport_layer_survives_hidden_owner_but_not_disposal() {
    let mut s = Scene::new(240, 120, 1.).unwrap();
    let owner = s.append(s.root(), at(0., 0., 20., 20.), panel()).unwrap();
    s.control(owner, "Open", Role::Button).unwrap();
    let h = s.modal_layer(owner, Visual::Empty).unwrap();
    let mut style = at(0., 0., 20., 20.);
    style.display = taffy::Display::None;
    s.apply(vec![Change::Layout(owner, Box::new(style))])
        .unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), None);
    assert_eq!(s.active_popup(), Some(h));
    s.remove(owner).unwrap();
    assert_eq!(s.active_popup(), None);
}

#[test]
fn pointer_group_gestures_require_opt_in_and_active_scope() {
    let mut s = Scene::new(240, 100, 1.).unwrap();
    let g = s.append(s.root(), at(0., 0., 200., 80.), panel()).unwrap();
    let c = s.append(g, at(100., 4., 80., 30.), panel()).unwrap();
    s.control(g, "", Role::Group).unwrap();
    s.control(c, "Child", Role::Button).unwrap();
    s.render().unwrap();
    let events = Rc::new(RefCell::new(vec![]));
    let out = events.clone();
    s.on_gesture(g, move |h, e| {
        out.borrow_mut().push((h, e.clone()));
        true
    })
    .unwrap();
    assert!(!s.gesture(g, Gesture::Context(8, 9)));
    s.set_pointer_click(g, true).unwrap();
    let t = Instant::now();
    for e in [
        Input::Down(8, 9),
        Input::Up(8, 9),
        Input::Down(8, 9),
        Input::Up(8, 9),
    ] {
        s.dispatch_at(e, t);
    }
    assert!(s.gesture(s.hit_test(8, 9).unwrap(), Gesture::Context(8, 9)));
    assert_eq!(s.focused(), None);
    assert!(!s.gesture(g, Gesture::Shortcut("a".into(), false)));
    s.on_gesture(c, |_, _| true).unwrap();
    assert!(s.gesture(s.hit_test(125, 15).unwrap(), Gesture::Context(125, 15)));
    s.set_disabled(c, true).unwrap();
    assert_eq!(s.hit_test(125, 15), None);
    s.set_disabled(g, true).unwrap();
    assert!(!s.gesture(g, Gesture::Double(8, 9)));
    s.set_disabled(g, false).unwrap();
    s.set_pointer_click(g, false).unwrap();
    assert!(!s.gesture(g, Gesture::Context(8, 9)));
    s.set_pointer_click(g, true).unwrap();
    let mut hidden = at(0., 0., 200., 80.);
    hidden.display = taffy::Display::None;
    s.apply(vec![Change::Layout(g, Box::new(hidden))]).unwrap();
    s.render().unwrap();
    assert!(!s.gesture(g, Gesture::Context(8, 9)));
    s.apply(vec![Change::Layout(g, Box::new(at(0., 0., 200., 80.)))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(8, 9), Some(g));
    s.modal_layer(g, panel()).unwrap();
    assert!(!s.gesture(g, Gesture::Context(8, 9)));
    assert_eq!(
        *events.borrow(),
        vec![(g, Gesture::Double(8, 9)), (g, Gesture::Context(8, 9))]
    );
}

#[test]
fn physical_key_shares_slot_and_bubbles_original_code() {
    let mut s = Scene::new(120, 80, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 100., 40.), panel()).unwrap();
    s.control(h, "Action", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let stale = s.listen_key(h, |_, _| panic!("replaced")).unwrap();
    let id = s
        .listen_physical_key(h, move |target, key, code| {
            assert_eq!(target, h);
            assert_eq!(key.key, "a");
            assert_eq!(code, Some("KeyQ"));
            key.pressed
        })
        .unwrap();
    assert!(!s.unlisten(stale));
    s.on_physical_key(s.root(), move |target, key, code| {
        assert_eq!(target, h);
        assert!(!key.pressed);
        assert_eq!(code, Some("KeyQ"));
        true
    })
    .unwrap();
    let mut event = KeyInput {
        key: "a".into(),
        pressed: true,
        ..Default::default()
    };
    assert!(s.route_physical_key(&event, Some("KeyQ")));
    event.pressed = false;
    assert!(s.route_physical_key(&event, Some("KeyQ")));
    assert!(s.unlisten(id));
    s.on_physical_key(h, |_, _, code| code.is_none()).unwrap();
    assert!(s.route_key(&event));
    s.on_key(h, |_, _| true).unwrap();
    assert!(s.route_physical_key(&event, Some("KeyA")));
}

#[test]
fn overlay_point_preserves_owner_and_flips_in_client_space() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new((320. * scale) as u32, (200. * scale) as u32, scale).unwrap();
        let owner = s.append(s.root(), at(20., 20., 80., 32.), panel()).unwrap();
        s.control(owner, "Owner", Role::Button).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(owner));
        let p = s
            .anchored_overlay_with(
                owner,
                panel(),
                OverlayOptions {
                    width: Some(80.),
                    height: Some(40.),
                    gap: 4.,
                    ..Default::default()
                },
            )
            .unwrap();
        assert!(s.set_overlay_point(owner, None).is_err());
        s.set_overlay_point(p, Some([160., 96.])).unwrap();
        assert!(s.set_overlay_point(p, Some([f32::NAN, 0.])).is_err());
        s.render().unwrap();
        let check = |s: &Scene, x: f32, y: f32| {
            assert_eq!(
                s.bounds(p).unwrap().unwrap().edges(),
                [x, y, x + 80., y + 40.].map(|v| (v * scale) as i32)
            );
        };
        check(&s, 160., 100.);
        s.set_overlay_point(p, Some([312., 192.])).unwrap();
        s.render().unwrap();
        check(&s, 240., 148.);
        s.set_overlay_placement(p, OverlayPlacement::RightStart)
            .unwrap();
        s.render().unwrap();
        check(&s, 228., 160.);
        s.set_overlay_placement(p, OverlayPlacement::BottomStart)
            .unwrap();
        s.set_overlay_point(p, None).unwrap();
        s.render().unwrap();
        check(&s, 20., 56.);
        assert_eq!(s.focused(), Some(owner));
    }
}

#[test]
fn popup_cancel_veto_and_nested_disposal_order() {
    use PopupCloseReason::*;
    let mut s = Scene::new(400, 240, 1.).unwrap();
    let owner = s.append(s.root(), at(0., 0., 80., 24.), panel()).unwrap();
    s.control(owner, "Open", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(owner));
    let open = |s: &mut Scene, h| {
        let root = s.modal_layer(h, Visual::Empty).unwrap();
        let button = s.append(root, at(10., 10., 60., 24.), panel()).unwrap();
        s.control(button, "Action", Role::Button).unwrap();
        s.render().unwrap();
        (root, button)
    };
    let (outer, first) = open(&mut s, owner);
    let (inner, second) = open(&mut s, first);
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    s.on_popup_closed(move |h, r| log.borrow_mut().push((h, Some(r))));
    let log = events.clone();
    s.on_popup_cancel_request(move |scene, h| {
        assert_eq!(scene.active_popup(), Some(h));
        assert_eq!(scene.focused(), Some(second));
        log.borrow_mut().push((h, None));
        log.borrow().len() == 1
    });
    s.anchored_hint(
        second,
        panel(),
        HintOptions {
            width: Some(30.),
            height: Some(15.),
            ..Default::default()
        },
    )
    .unwrap();
    s.dispatch(Input::Cancel);
    assert!(s.active_hint().is_none());
    assert!(events.borrow().is_empty());
    s.dispatch(Input::Cancel);
    assert_eq!(s.active_popup(), Some(inner));
    assert_eq!(s.focused(), Some(second));
    assert_eq!(*events.borrow(), [(inner, None)]);
    s.dispatch(Input::Cancel);
    assert_eq!(
        *events.borrow(),
        [(inner, None), (inner, None), (inner, Some(Cancel))]
    );
    assert_eq!(s.focused(), Some(first));
    assert!(s.bounds(inner).is_err());
    s.clear_popup_cancel_request();
    let (child, _) = open(&mut s, first);
    events.borrow_mut().clear();
    s.remove(outer).unwrap();
    assert_eq!(
        *events.borrow(),
        [(child, Some(OwnerRemoved)), (outer, Some(Removed))]
    );
    assert_eq!(s.focused(), Some(owner));
    assert!(s.remove(outer).is_err());
    s.clear_popup_closed();
    open(&mut s, owner);
    s.dispatch(Input::Cancel);
    assert_eq!(s.active_popup(), None);
    assert_eq!(events.borrow().len(), 2);
}

#[test]
fn popup_closing_paths_do_not_request_cancel() {
    use PopupCloseReason::*;
    let mut s = Scene::new(400, 240, 1.).unwrap();
    let owner = s.append(s.root(), at(0., 0., 80., 24.), panel()).unwrap();
    s.control(owner, "Open", Role::Button).unwrap();
    s.render().unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let events = log.clone();
    s.on_popup_cancel_request(|_, _| panic!("unexpected cancel"));
    s.on_popup_closed(move |h, r| events.borrow_mut().push((h, r)));
    for why in [Tab, Blur, Outside, Dismiss, Removed, OwnerRemoved] {
        let root = s
            .anchored_overlay_with(
                owner,
                panel(),
                OverlayOptions {
                    width: Some(80.),
                    height: Some(32.),
                    ..Default::default()
                },
            )
            .unwrap();
        s.render().unwrap();
        match why {
            Tab => {
                s.dispatch(Input::Tab(false));
            }
            Blur => {
                s.dispatch(Input::Blur);
            }
            Outside => {
                s.dispatch(Input::Down(390, 230));
                s.dispatch(Input::Up(390, 230));
            }
            Dismiss => assert_eq!(s.dismiss_chain(), 1),
            Removed => s.remove(root).unwrap(),
            OwnerRemoved => s.remove(owner).unwrap(),
            Cancel => unreachable!(),
        }
        assert_eq!(s.active_popup(), None);
        assert_eq!(log.take(), [(root, why)]);
    }
}

#[test]
fn keyed_dense_reverse_sparse_and_idle() {
    let mut s = Scene::new(120, 120, 1.).unwrap();
    let h = s
        .append(s.root(), at(0., 0., 120., 120.), Visual::Empty)
        .unwrap();
    let mut data: Vec<_> = (0..10000).map(|i| (u64::MAX - i, 20.)).collect();
    s.keyed_list(h, &data, |_, _, _| Ok(())).unwrap();
    s.scroll_to_key(h, u64::MAX - 5000, ListAlign::Start)
        .unwrap();
    s.render().unwrap();
    let anchor = s.keyed_row(h, u64::MAX - 5000).unwrap();
    s.update_keyed(h, &data).unwrap();
    assert_eq!(s.render().unwrap().layout_passes, 0);
    data.reverse();
    s.update_keyed(h, &data).unwrap();
    s.render().unwrap();
    assert_eq!(s.keyed_row(h, u64::MAX - 5000), Some(anchor));
    data[0] = (0, 10.25);
    s.update_keyed(h, &data).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_range(h).unwrap().0, 4999. * 20. - 9.75);
    data[1] = data[0];
    assert!(s.update_keyed(h, &data).is_err());
    assert_eq!(s.keyed_row(h, u64::MAX - 5000), Some(anchor));
    s.trim_window_caches();
    assert_eq!(s.text_cache_entries(), (0, 0));
    assert_eq!(s.keyed_row(h, u64::MAX - 5000), Some(anchor));
}

#[test]
fn delayed_child_dismiss_preserves_new_parent_focus() {
    let mut s = Scene::new(400, 320, 1.).unwrap();
    let trigger = s.append(s.root(), at(0., 0., 90., 30.), panel()).unwrap();
    s.control(trigger, "Open", Role::Button).unwrap();
    s.focus_preserving_modality(trigger).unwrap();
    let parent = s
        .anchored_overlay(trigger, 138., 120., 0., panel(), false, false)
        .unwrap();
    let owner = s.append(parent, at(0., 0., 120., 30.), panel()).unwrap();
    let next = s.append(parent, at(0., 32., 120., 30.), panel()).unwrap();
    s.control(owner, "Submenu", Role::MenuItem).unwrap();
    s.control(next, "Sibling", Role::MenuItem).unwrap();
    for mode in 0..3 {
        s.focus_preserving_modality(owner).unwrap();
        let child = s
            .anchored_overlay(owner, 100., 60., 0., panel(), false, false)
            .unwrap();
        let leaf = s.append(child, at(0., 0., 80., 30.), panel()).unwrap();
        s.control(leaf, "Leaf", Role::MenuItem).unwrap();
        s.focus_preserving_modality(leaf).unwrap();
        match mode {
            0 => {
                s.focus_preserving_modality(next).unwrap();
                s.remove(child).unwrap();
            }
            1 => {
                s.dispatch(Input::Cancel);
            }
            _ => {
                s.blur_if_focused(leaf).unwrap();
                s.dismiss();
            }
        }
        assert_eq!(s.active_popup(), Some(parent));
        assert_eq!(s.focused(), Some(if mode == 0 { next } else { owner }));
    }
}

#[test]
fn busy_state_is_optional_and_role_independent() {
    let mut s = Scene::new(120, 60, 1.).unwrap();
    let h = s
        .append(s.root(), at(0., 0., 40., 32.), Visual::Empty)
        .unwrap();
    s.set_busy(h, Some(false)).unwrap();
    s.control(h, "Loading", Role::ProgressBar).unwrap();
    s.render().unwrap();
    s.trace(32);
    for value in [Some(false), Some(true), Some(true), Some(false), None, None] {
        let previous = s.busy(h);
        s.set_busy(h, value).unwrap();
        assert_eq!(s.busy(h), value);
        assert_eq!(
            s.drain_records().map(|r| r.event).collect::<Vec<_>>(),
            if previous == value {
                vec![]
            } else {
                vec![Event::Semantics(h)]
            }
        );
        let snapshot = s.snapshot().unwrap();
        let v = snapshot.views.iter().find(|v| v.draw.node == h).unwrap();
        assert_eq!(v.busy, value);
        assert_eq!(v.control, Some(("Loading".into(), Role::ProgressBar)));
        assert_eq!(s.focused(), None);
    }
    let other = Scene::new(10, 10, 1.).unwrap();
    assert!(s.set_busy(other.root(), Some(true)).is_err());
    s.set_busy(h, Some(true)).unwrap();
    s.remove(h).unwrap();
    assert_eq!(s.busy(h), None);
    assert!(s.set_busy(h, None).is_err());
}

#[test]
fn modeless_overlay_can_keep_tab_navigation_without_changing_dismissal() {
    let mut s = Scene::new(400, 240, 1.).unwrap();
    let button = |s: &mut Scene, parent, x, name: &str| {
        let h = s.append(parent, at(x, 0., 50., 24.), panel()).unwrap();
        s.control(h, name, Role::Button).unwrap();
        h
    };

    let root = s.root();
    let owner = button(&mut s, root, 0., "Open");
    let after = button(&mut s, root, 100., "After");
    s.set_tab_boundary(TabBoundary::Exit);
    s.render().unwrap();
    s.dispatch(Input::Focus(owner));
    let layer = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(180.),
                height: Some(32.),
                ..Default::default()
            },
        )
        .unwrap();
    s.set_overlay_dismiss_on_tab(layer, false).unwrap();
    let first = button(&mut s, layer, 0., "First");
    let last = button(&mut s, layer, 60., "Last");
    s.render().unwrap();
    s.dispatch(Input::Focus(first));
    for (rev, expected) in [
        (false, Some(last)),
        (true, Some(first)),
        (true, Some(after)),
        (false, Some(first)),
        (false, Some(last)),
        (false, None),
        (false, Some(owner)),
    ] {
        s.dispatch(Input::Tab(rev));
        assert_eq!(s.focused(), expected);
        assert_eq!(s.active_popup(), Some(layer));
    }
    s.dispatch(Input::Focus(last));
    s.pointer_move(5, 5);
    s.dispatch_escape();
    assert_eq!(s.hovered(), Some(owner));
    s.dispatch(Input::Cancel);
    assert_eq!(s.hovered(), None);
    assert_eq!(s.focused(), Some(owner));
    assert_eq!(s.active_popup(), None);
    assert_eq!(
        s.set_overlay_dismiss_on_tab(layer, false),
        Err(Error::Stale)
    );
}

#[test]
fn note_in_manual_overlay_can_take_focus_without_becoming_a_tab_stop() {
    let mut s = Scene::new(400, 240, 1.).unwrap();
    let owner = s.append(s.root(), at(0., 0., 80., 24.), panel()).unwrap();
    s.control(owner, "Information", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(owner));
    let layer = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(180.),
                height: Some(48.),
                ..Default::default()
            },
        )
        .unwrap();
    s.set_overlay_manual(layer, true).unwrap();
    s.set_overlay_dismiss_on_tab(layer, false).unwrap();
    let note = s.append(layer, at(0., 0., 90., 32.), panel()).unwrap();
    s.control(note, "", Role::Note).unwrap();
    let link = s.append(layer, at(95., 0., 75., 32.), panel()).unwrap();
    s.control(link, "Details", Role::Button).unwrap();
    s.render().unwrap();
    assert!(!s.focus_eligible(note));
    s.set_focusable(note, Some(true)).unwrap();
    s.set_tab_stop(note, false).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(link));
    s.dispatch(Input::Tab(true));
    assert_eq!(s.focused(), Some(owner));
    s.focus_preserving_modality(note).unwrap();
    assert_eq!(s.focused(), Some(note));
    s.dispatch_escape();
    assert_eq!(s.focused(), Some(note));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(link));
    assert_eq!(s.active_popup(), Some(layer));
}

#[test]
fn manual_overlay_preserves_subtree_and_outside_activation() {
    let mut s = Scene::new(400, 240, 1.).unwrap();
    let button = |s: &mut Scene, parent, x, name: &str| {
        let h = s.append(parent, at(x, 0., 50., 24.), panel()).unwrap();
        s.control(h, name, Role::Button).unwrap();
        h
    };

    let root = s.root();
    let owner = button(&mut s, root, 0., "Open");
    let after = button(&mut s, root, 100., "After");
    s.set_tab_boundary(TabBoundary::Exit);
    s.render().unwrap();
    s.dispatch(Input::Focus(owner));
    let layer = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(180.),
                height: Some(32.),
                ..Default::default()
            },
        )
        .unwrap();

    let first = button(&mut s, layer, 0., "First");
    let last = button(&mut s, layer, 60., "Last");
    s.render().unwrap();
    s.dispatch(Input::Focus(first));
    assert!(s.set_overlay_manual(owner, true).is_err());
    s.dispatch(Input::Down(5, 5));
    assert_eq!(s.active_popup(), Some(layer));
    assert_eq!(s.dispatch(Input::Up(5, 5)), Some(owner));
    assert_eq!(s.active_popup(), Some(layer));
    s.set_overlay_manual(layer, true).unwrap();
    s.dispatch(Input::Focus(first));
    for _ in 0..2 {
        s.dispatch_escape();
        assert_eq!(s.focused(), Some(first));
    }
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(last));
    s.dispatch(Input::Down(105, 5));
    assert_eq!(s.dispatch(Input::Up(105, 5)), Some(after));
    s.dispatch_escape();
    assert_eq!(s.focused(), Some(after));
    s.dispatch(Input::Blur);
    assert_eq!(s.active_popup(), Some(layer));
    s.dispatch(Input::Focus(first));
    assert_eq!(s.focused(), Some(first));
    s.set_overlay_manual(layer, false).unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.active_popup(), None);
}

#[test]
fn initial_modeless_overlay_before_render() {
    let mut s = Scene::new(400, 240, 1.).unwrap();
    let button = |s: &mut Scene, parent, x, name: &str| {
        let h = s.append(parent, at(x, 0., 50., 24.), panel()).unwrap();
        s.control(h, name, Role::Button).unwrap();
        h
    };

    let root = s.root();
    let owner = button(&mut s, root, 0., "Open");

    s.set_tab_boundary(TabBoundary::Exit);

    let layer = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(180.),
                height: Some(32.),
                ..Default::default()
            },
        )
        .unwrap();

    let first = button(&mut s, layer, 0., "First");
    s.dispatch(Input::Focus(first));
    assert_eq!(s.focused(), Some(first));
    s.dispatch_escape();
    assert_eq!(s.active_popup(), None);
    assert_eq!(s.focused(), None);
}

#[test]
fn canceled_key_updates_modality_before_preview() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    s.dispatch(Input::Down(1, 1));
    s.on_raw_input(|scene, event| {
        if let RawInput::Key { event, .. } = event {
            let expected = if event.key == "Shift" {
                InputModality::Pointer
            } else {
                InputModality::Keyboard
            };
            assert_eq!(scene.last_input_modality(), Some(expected));
        }
        RawReply {
            prevent_default: true,
            capture: None,
        }
    });
    for key in ["Shift", "Escape"] {
        assert!(s.route_key(&KeyInput {
            key: key.into(),
            pressed: true,
            ..Default::default()
        }));
    }
    assert_eq!(s.last_input_modality(), Some(InputModality::Keyboard));
}

#[test]
fn overlay_gap_repositions_live_roots() {
    let mut s = Scene::new(400, 240, 2.).unwrap();
    let owner = s.append(s.root(), at(20., 80., 60., 24.), panel()).unwrap();
    s.control(owner, "Open", Role::Button).unwrap();
    s.render().unwrap();
    assert!(s.set_overlay_gap(owner, 2.).is_err());
    for hint in [false, true] {
        let opts = OverlayOptions {
            width: Some(60.),
            height: Some(24.),
            gap: 0.,
            placement: OverlayPlacement::BottomStart,
            ..Default::default()
        };
        let h = if hint {
            s.anchored_hint(
                owner,
                panel(),
                HintOptions {
                    width: opts.width,
                    height: opts.height,
                    gap: opts.gap,
                    placement: opts.placement,
                },
            )
            .unwrap()
        } else {
            s.anchored_overlay_with(owner, panel(), opts).unwrap()
        };
        if !hint {
            s.control(h, "Action", Role::Button).unwrap();
            s.dispatch(Input::Focus(h));
        }
        s.render().unwrap();
        // The 120px logical viewport forces placement above the owner.
        let y = s.bounds(h).unwrap().unwrap().edges()[1];
        for gap in [-1., f32::NAN, f32::INFINITY] {
            assert!(s.set_overlay_gap(h, gap).is_err());
        }
        s.set_overlay_gap(h, 6.).unwrap();
        s.render().unwrap();
        assert_eq!(s.bounds(h).unwrap().unwrap().edges()[1], y - 12);
        if !hint {
            assert_eq!(s.focused(), Some(h));
            s.dismiss();
        }
    }
}

#[test]
fn overlay_pixel_snap_is_optional_and_reversible() {
    for scale in [1., 1.25, 2.] {
        for hint in [true, false] {
            let mut s = Scene::new(600, 400, scale).unwrap();
            let owner = s
                .append(s.root(), at(64., 110., 96., 30.), panel())
                .unwrap();
            s.render().unwrap();
            let width = Some(95.46875);
            let height = Some(28.);
            let placement = OverlayPlacement::TopCenter;
            let h = if hint {
                s.anchored_hint(
                    owner,
                    panel(),
                    HintOptions {
                        width,
                        height,
                        placement,
                        gap: 4.,
                    },
                )
                .unwrap()
            } else {
                s.anchored_overlay_with(
                    owner,
                    panel(),
                    OverlayOptions {
                        width,
                        height,
                        placement,
                        gap: 4.,
                        ..Default::default()
                    },
                )
                .unwrap()
            };
            s.render().unwrap();
            let initial = s.layout_bounds(h).unwrap().unwrap();
            assert_eq!(initial[0], 64.265625);
            for enabled in [true, false] {
                s.set_overlay_pixel_snap(h, enabled).unwrap();
                s.render().unwrap();
                let b = s.layout_bounds(h).unwrap().unwrap();
                if enabled {
                    assert_eq!(
                        s.bounds(h).unwrap().unwrap().edges()[0],
                        (b[0] * scale).round() as i32
                    );
                }
                assert_eq!(
                    b[0],
                    if enabled {
                        (initial[0] * scale).round() / scale
                    } else {
                        initial[0]
                    }
                );
                assert_eq!(b[2..], initial[2..]);
            }
        }
    }
}

#[test]
fn initial_hint_resolves_pending_anchor_before_first_frame() {
    let mut s = Scene::new(320, 240, 1.).unwrap();
    let owner = s
        .append(s.root(), at(100., 100., 80., 30.), panel())
        .unwrap();
    s.control(owner, "Owner", Role::Button).unwrap();
    let opts = HintOptions {
        width: Some(80.),
        height: Some(30.),
        gap: 4.,
        placement: OverlayPlacement::TopCenter,
    };
    assert!(s.bounds(owner).unwrap().is_none());
    let hint = s.anchored_hint(owner, panel(), opts).unwrap();
    s.render().unwrap();
    assert_eq!(s.bounds(hint).unwrap().unwrap().edges(), [100, 66, 180, 96]);
    assert_eq!(s.focused(), None);
    let hidden = s
        .append(
            s.root(),
            Style {
                display: Display::None,
                ..Default::default()
            },
            panel(),
        )
        .unwrap();
    assert!(s.anchored_hint(hidden, panel(), opts).is_err());
    assert_eq!(s.active_hint(), Some(hint));
    s.dispatch_escape();
    assert_eq!(s.active_hint(), None);
    assert_eq!(s.focused(), None);
}

#[test]
fn nested_backdrop_can_clear_without_leaking_modal_focus() {
    let mut s = Scene::new(320, 240, 1.).unwrap();
    let button = |s: &mut Scene, parent, x, name: &str| {
        let h = s.append(parent, at(x, 10., 60., 25.), panel()).unwrap();
        s.control(h, name, Role::Button).unwrap();
        h
    };
    let root = s.root();
    let trigger = button(&mut s, root, 200., "Open");
    s.render().unwrap();
    s.dispatch(Input::Focus(trigger));
    let outer = s.modal_layer(trigger, Visual::Empty).unwrap();
    let more = button(&mut s, outer, 10., "More");
    let last = button(&mut s, outer, 80., "Last");
    s.render().unwrap();
    assert!(s.set_modal_backdrop_within(more, true).is_err());
    for reverse in [false, true] {
        s.dispatch(Input::Focus(more));
        let inner = s.modal_layer(more, Visual::Empty).unwrap();
        let bg = s.append(inner, at(0., 0., 320., 240.), panel()).unwrap();
        s.control(bg, "", Role::Group).unwrap();
        s.set_pointer_click(bg, true).unwrap();
        s.set_modal_backdrop_within(bg, true).unwrap();
        let back = button(&mut s, inner, 10., "Back");
        s.render().unwrap();
        assert_eq!(s.focused(), Some(back));
        s.trace(64);
        s.dispatch(Input::Down(150, 100));
        assert_eq!(s.dispatch(Input::Up(150, 100)), Some(bg));
        s.remove(inner).unwrap();
        s.render().unwrap();
        assert_eq!(s.active_popup(), Some(outer));
        assert_ne!(s.hit_test(215, 18), Some(trigger));
        s.dispatch(Input::Focus(trigger));
        s.render().unwrap();
        assert_eq!(s.focused(), None);
        assert!(
            !s.records()
                .any(|r| matches!(r.event, Event::Focus(Some(_))))
        );
        let requests = std::rc::Rc::new(std::cell::Cell::new(0));
        let log = requests.clone();
        s.on_popup_cancel_request(move |scene, target| {
            assert_eq!(target, outer);
            assert_eq!(scene.focused(), None);
            log.set(log.get() + 1);
            true
        });
        s.dispatch_escape();
        s.clear_popup_cancel_request();
        s.render().unwrap();
        assert_eq!(requests.get(), 1);
        assert_eq!(s.active_popup(), Some(outer));
        assert_eq!(s.focused(), None);
        s.dispatch(Input::Tab(reverse));
        assert_eq!(s.focused(), Some(if reverse { last } else { more }));
    }
    s.dispatch_escape();
    assert_eq!(s.focused(), Some(trigger));
}

#[test]
fn sequential_origin_tracks_the_gap_without_focusing_the_anchor() {
    let mut s = Scene::new(400, 240, 1.).unwrap();
    let button = |s: &mut Scene, parent, x, name: &str| {
        let h = s.append(parent, at(x, 0., 50., 24.), panel()).unwrap();
        s.control(h, name, Role::Button).unwrap();
        h
    };

    let root = s.root();
    let group = s.append(root, at(0., 0., 120., 32.), panel()).unwrap();
    let open = button(&mut s, group, 0., "Open");
    let more = button(&mut s, group, 60., "More");
    let allow = button(&mut s, root, 140., "Allow");
    s.render().unwrap();
    s.set_tab_boundary(TabBoundary::Exit);
    for (rev, h) in [(false, allow), (true, more)] {
        s.set_tab_origin_after(Some(group)).unwrap();
        assert_eq!(s.focused(), None);
        s.dispatch(Input::Tab(rev));
        assert_eq!(s.focused(), Some(h));
        s.blur_if_focused(h).unwrap();
    }
    s.set_tab_origin_after(Some(allow)).unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.take_tab_exit(), Some(false));
    assert_eq!(s.focused(), None);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(open));
    s.blur_if_focused(open).unwrap();
    s.set_tab_origin_after(Some(group)).unwrap();
    s.set_tab_origin_after(None).unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(open));
}

#[test]
fn programmatic_scroll_clip_keeps_focus_until_detach() {
    use taffy::Overflow;
    for (navigate, overflow, keep) in [
        (true, Overflow::Hidden, true),
        (false, Overflow::Hidden, false),
        (true, Overflow::Clip, false),
    ] {
        let mut s = Scene::new(200, 150, 1.).unwrap();
        s.set_scroll_navigation(navigate);
        let first = s.append(s.root(), at(0., 0., 90., 25.), panel()).unwrap();
        s.control(first, "First", Role::Button).unwrap();
        let mut layout = at(0., 30., 100., 60.);
        layout.overflow.x = overflow;
        layout.overflow.y = overflow;
        let clip = s.append(s.root(), layout.clone(), panel()).unwrap();
        let row = s.append(clip, at(0., 0., 100., 60.), panel()).unwrap();
        let b = s.append(row, at(0., 10., 90., 25.), panel()).unwrap();
        s.control(b, "Child", Role::Button).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Focus(b));
        assert_eq!(s.focused(), Some(b));
        for height in [2., 0., 0.] {
            layout.size.height = length(height);
            s.apply(vec![Change::Layout(clip, Box::new(layout.clone()))])
                .unwrap();
            s.render().unwrap();
            assert_eq!(s.bounds(b).unwrap(), None);
            assert_ne!(s.hit_test(20, 45), Some(b));
            assert_eq!(s.focused(), Some(if keep { b } else { first }));
        }
        if keep {
            assert!(s.blur_if_focused(b).unwrap());
            s.set_tab_origin_after(Some(first)).unwrap();
            s.remove(clip).unwrap();
            s.render().unwrap();
            assert!(s.focused().is_none());
            s.dispatch(Input::Tab(true));
            assert_eq!(s.focused(), Some(first));
            continue;
        }
        s.set_inert(clip, true).unwrap();
        s.render().unwrap();
        assert_ne!(s.focused(), Some(b));
        s.dispatch(Input::Focus(b));
        assert_ne!(s.focused(), Some(b));
    }
}

#[test]
fn scroll_navigation_preserves_offscreen_focus_without_pointer_capture() {
    let mut s = Scene::new(300, 200, 1.).unwrap();
    s.set_scroll_navigation(true);
    let v = s
        .append(s.root(), at(10., 20., 100., 40.), panel())
        .unwrap();
    s.scroll_area(v, 160.).unwrap();
    let row = s.append(v, at(0., 120., 100., 40.), panel()).unwrap();
    let b = s.append(row, at(0., 0., 80., 30.), panel()).unwrap();
    s.control(b, "Bottom", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(s.layout_bounds(b).unwrap(), None);
    assert_eq!(
        s.scroll_layout_bounds(b).unwrap(),
        Some([10., 140., 80., 30.])
    );
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(b));
    assert!(s.reveal(v, b).unwrap());
    s.render().unwrap();
    assert_eq!(
        s.scroll_layout_bounds(b).unwrap(),
        s.layout_bounds(b).unwrap()
    );
    s.dispatch(Input::Down(20, 40));
    assert_eq!(s.captured(), Some(b));
    s.scroll_to(v, 0.).unwrap();
    s.render().unwrap();
    assert_eq!(s.captured(), None);
    assert_eq!(s.focused(), Some(b));
    assert_ne!(s.hit_test(20, 40), Some(b));
    assert_eq!(s.bounds(b).unwrap(), None);
    let mut hidden = at(0., 0., 40., 40.);
    hidden.display = Display::None;
    let parent = s.append(v, hidden, panel()).unwrap();
    let child = s.append(parent, at(0., 0., 30., 30.), panel()).unwrap();
    s.control(child, "Hidden", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_layout_bounds(child).unwrap(), None);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(b));
    s.set_scroll_navigation(false);
    s.render().unwrap();
    assert_ne!(s.focused(), Some(b));
}

#[test]
fn nested_centering_resolves_odd_layout_units_per_axis_before_accumulation() {
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(240, 240, scale).unwrap();
        let unit = 1. / 64.;
        let centered = |side| Style {
            display: Display::Flex,
            size: Size {
                width: length(side),
                height: length(side),
            },
            justify_content: JustifyContent::CENTER,
            align_items: AlignItems::CENTER,
            ..Default::default()
        };
        let mut outer = centered(60. + unit);
        outer.position = Position::Absolute;
        let outer = s.append(s.root(), outer, Visual::Empty).unwrap();
        let inner = s.append(outer, centered(40.), Visual::Empty).unwrap();
        let size = 20. - unit;
        let child = s.append(inner, centered(size), panel()).unwrap();
        s.control(child, "Center", Role::Button).unwrap();
        let fixed = s
            .append(s.root(), at(80. + unit / 2., 0., 16., 16.), panel())
            .unwrap();
        s.render().unwrap();
        let expected = [20., 20., size, size];
        assert_eq!(s.layout_bounds(child).unwrap(), Some(expected));
        assert_eq!(s.scroll_layout_bounds(child).unwrap(), Some(expected));
        assert_eq!(
            s.layout_boxes(child).unwrap().unwrap().border_size,
            [size, size]
        );
        assert_eq!(
            s.intersection_geometry(child, None, [0.; 4])
                .unwrap()
                .unwrap()
                .target_rect,
            expected
        );
        assert_eq!(s.layout_bounds(fixed).unwrap().unwrap()[0], 80. + unit / 2.);
        assert_eq!(
            s.hit_test((25. * scale) as i32, (25. * scale) as i32),
            Some(child)
        );
    }
}

#[test]
fn centered_flex_item_uses_inline_start_and_ignores_out_of_flow_siblings() {
    use ruvis::ui::taffy::{Direction, FlexDirection};
    for (direction, x) in [(Direction::Ltr, 6.875), (Direction::Rtl, 6.890625)] {
        for flex_direction in [
            FlexDirection::Row,
            FlexDirection::RowReverse,
            FlexDirection::Column,
            FlexDirection::ColumnReverse,
        ] {
            let mut s = Scene::new(128, 128, 2.).unwrap();
            let parent = s
                .append(
                    s.root(),
                    Style {
                        direction,
                        flex_direction,
                        display: Display::Flex,
                        position: Position::Absolute,
                        size: Size {
                            width: length(28.),
                            height: length(28.),
                        },
                        justify_content: JustifyContent::CENTER,
                        align_items: AlignItems::CENTER,
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            s.append(
                parent,
                Style {
                    display: Display::None,
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
            s.append(
                parent,
                Style {
                    position: Position::Absolute,
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
            let item = s
                .append(
                    parent,
                    Style {
                        size: Size {
                            width: length(14.234375),
                            height: length(14.234375),
                        },
                        ..Default::default()
                    },
                    panel(),
                )
                .unwrap();
            s.render().unwrap();
            assert_eq!(
                s.layout_bounds(item).unwrap(),
                Some([x, 6.875, 14.234375, 14.234375])
            );
        }
    }
}

#[test]
fn wrapped_flex_shrink_debits_rounded_shares_in_reverse_source_order() {
    use ruvis::ui::taffy::{Direction, FlexDirection};
    for direction in [Direction::Ltr, Direction::Rtl] {
        for flex_direction in [FlexDirection::Row, FlexDirection::RowReverse] {
            let mut scene = Scene::new(400, 240, 2.).unwrap();
            let mut line = at(0., 0., 148., 100.);
            line.direction = direction;
            line.flex_direction = flex_direction;
            line.gap.width = length(4.);
            let row = scene
                .append(scene.root(), line.clone(), Visual::Empty)
                .unwrap();
            let items = [(); 3].map(|_| {
                let mut style = Style::default();
                style.padding.left = length(2.);
                style.padding.right = length(2.);
                style.min_size.width = length(0.);
                let h = scene
                    .append(
                        row,
                        style,
                        Visual::Text("One two three four".into(), 14., 400, Ink::Rgb(0)),
                    )
                    .unwrap();
                scene
                    .set_text_style(
                        h,
                        TextStyle {
                            wrap: true,
                            line_height: Some(20.),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                h
            });
            // At 128px, assigning the last share leaves precisely half
            // a layout unit for the next reduction. Reflow invalidates it.
            for (width, units) in [
                (148., [2731., 2730., 2731.]),
                (147., [2710., 2709., 2709.]),
                (146., [2688.; 3]),
            ] {
                line.size.width = length(width);
                scene
                    .apply(vec![Change::Layout(row, Box::new(line.clone()))])
                    .unwrap();
                scene.render().unwrap();
                let mut edge = 0.;
                for (item, u) in items.into_iter().zip(units) {
                    let [x, _, w, _] = scene.layout_bounds(item).unwrap().unwrap();
                    assert_eq!(w, u / 64. + 4.);
                    let rtl = direction == Direction::Rtl;
                    assert_eq!(
                        x,
                        if rtl != (flex_direction == FlexDirection::RowReverse) {
                            width - edge - w
                        } else {
                            edge
                        }
                    );
                    edge += w + 4.;
                }
                assert_eq!(edge, width + 4.);
            }
        }
    }
}

#[test]
fn centered_flex_line_splits_only_positive_free_space_from_inline_start() {
    use ruvis::ui::taffy::{Direction, FlexDirection};
    for direction in [Direction::Ltr, Direction::Rtl] {
        for flex_direction in [FlexDirection::Row, FlexDirection::RowReverse] {
            let mut s = Scene::new(240, 80, 2.).unwrap();
            let mut line = at(0., 0., 96., 30.);
            line.direction = direction;
            line.flex_direction = flex_direction;
            line.justify_content = JustifyContent::CENTER;
            line.gap.width = length(4.);
            line.padding.left = length(5.);
            line.padding.right = length(7.);
            let p = s.append(s.root(), line, Visual::Empty).unwrap();
            let item = |w| Style {
                size: Size {
                    width: length(w),
                    height: length(16.),
                },
                flex_shrink: 0.,
                ..Default::default()
            };
            let a = s.append(p, item(31.015625), panel()).unwrap();
            s.append(p, at(0., 0., 3., 3.), Visual::Empty).unwrap();
            let mut b_style = item(13.);
            b_style.margin.left = length(2.);
            let b = s.append(p, b_style, panel()).unwrap();
            let forward = (direction == Direction::Ltr) == (flex_direction == FlexDirection::Row);
            let (first, second) = if forward { (a, b) } else { (b, a) };
            for (width, gap, added) in [
                (None, 16.984375, 0.),
                (Some(4.), 12.984375, 8.),
                (Some(32.), -5.0078125, 44.),
            ] {
                if let Some(w) = width {
                    s.append(p, item(w), panel()).unwrap();
                }
                s.render().unwrap();
                let leading = if direction == Direction::Rtl && gap > 0. {
                    gap + 1. / 64.
                } else {
                    gap
                };
                let x = s.layout_bounds(first).unwrap().unwrap();
                let y = s.layout_bounds(second).unwrap().unwrap();
                let before = if forward { 0. } else { 2. + added };
                assert_eq!(x[0], 5. + leading + before);
                assert_eq!(y[0] - x[0] - x[2], if forward { 6. } else { 4. });
            }
        }
    }
}

#[test]
fn modal_restore_policy_survives_toggle_and_preserves_outer_scope() {
    let mut s = Scene::new(320, 240, 1.).unwrap();
    let button = |s: &mut Scene, parent, x, name: &str| {
        let h = s.append(parent, at(x, 10., 60., 25.), panel()).unwrap();
        s.control(h, name, Role::Button).unwrap();
        h
    };
    let root = s.root();
    let open = button(&mut s, root, 10., "Open");
    let after = button(&mut s, root, 100., "After");
    s.render().unwrap();
    assert!(s.set_modal_restore_focus(open, false).is_err());
    for restore in [true, false] {
        s.dispatch(Input::Focus(open));
        let outer = s.modal_layer(open, Visual::Empty).unwrap();
        let more = button(&mut s, outer, 10., "More");
        s.render().unwrap();
        s.set_modal_restore_focus(outer, false).unwrap();
        if restore {
            s.set_modal_restore_focus(outer, true).unwrap();
        }
        assert_eq!(s.focused(), Some(more));
        let inner = s.modal_layer(more, Visual::Empty).unwrap();
        s.set_modal_restore_focus(inner, false).unwrap();
        let close = button(&mut s, inner, 10., "Close");
        s.render().unwrap();
        assert_eq!(s.focused(), Some(close));
        s.trace(64);
        s.remove(inner).unwrap();
        s.render().unwrap();
        assert!(s.set_modal_restore_focus(inner, true).is_err());
        assert_eq!(s.focused(), None);
        assert!(
            !s.records()
                .any(|r| matches!(r.event, Event::Focus(Some(_))))
        );
        assert!(!s.focus_eligible(after));
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(more));
        s.trace(64);
        s.dispatch_escape();
        s.render().unwrap();
        assert_eq!(s.focused(), restore.then_some(open));
        if !restore {
            assert!(
                !s.records()
                    .any(|r| matches!(r.event, Event::Focus(Some(_))))
            );
            s.set_tab_origin_after(Some(open)).unwrap();
            s.dispatch(Input::Tab(false));
            assert_eq!(s.focused(), Some(after));
        }
    }
}

#[test]
fn button_keys_are_independent_of_radio_semantics() {
    let mut s = Scene::new(200, 80, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 100., 32.), panel()).unwrap();
    s.control(h, "Edit", Role::Radio(false)).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let edge = |key: &str, pressed| KeyInput {
        key: key.into(),
        pressed,
        ..Default::default()
    };
    let enter = edge("Enter", true);
    assert_eq!(s.button_key(&enter), Some(false));
    s.set_button_activation(h, true).unwrap();
    assert_eq!(s.button_key(&enter), Some(true));
    assert_eq!(s.button_key(&edge("Enter", false)), Some(false));
    assert_eq!(s.button_key(&edge("ArrowLeft", true)), None);
    assert_eq!(s.button_key(&edge("Space", true)), Some(false));
    s.set_button_activation(h, true).unwrap();
    assert_eq!(s.button_key(&edge("Space", false)), Some(true));
    s.set_keyboard_activation(h, false).unwrap();
    assert_eq!(s.button_key(&enter), Some(false));
    s.set_keyboard_activation(h, true).unwrap();
    assert_eq!(s.button_key(&edge("Space", true)), Some(false));
    s.set_button_activation(h, false).unwrap();
    assert_eq!(s.button_key(&edge("Space", false)), Some(false));
    assert_eq!(s.button_key(&enter), Some(false));
    assert!(matches!(s.semantics(h), Some((_, Role::Radio(false)))));
}
#[test]
fn search_escape_is_one_cancelable_edit() {
    let mut s = Scene::new(180, 64, 1.).unwrap();
    let h = s
        .append(s.root(), at(0., 0., 150., 32.), Visual::Empty)
        .unwrap();
    s.text_field(h, "Query", "abc").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let esc = KeyInput {
        key: "Escape".into(),
        pressed: true,
        ..Default::default()
    };
    assert!(!s.route_key(&esc));
    assert!(!s.edit(Edit::ClearSearch));
    s.control(h, "Query", Role::SearchBox).unwrap();
    s.set_editor_read_only(h, true).unwrap();
    assert!(!s.route_key(&esc));
    s.set_editor_read_only(h, false).unwrap();
    s.edit(Edit::Preedit("xy".into(), None));
    assert!(!s.route_key(&esc));
    assert!(s.editor(h).unwrap().composing());
    s.edit(Edit::Cancel);
    assert!(s.can_clear_search(h));
    let log = Rc::new(RefCell::new(Vec::new()));
    let before = log.clone();
    s.on_edit_preview(move |_, _, cmd| {
        if matches!(cmd, Edit::ClearSearch) {
            before.borrow_mut().push("preview");
        }
        false
    });
    let after = log.clone();
    s.on_edit_result(move |_, _, cmd, result| {
        if matches!(cmd, Edit::ClearSearch) {
            assert!(matches!(result, EditOutcome::Changed));
            after.borrow_mut().push("changed");
        }
    });
    s.on_raw_input(|_, _| RawReply {
        prevent_default: true,
        capture: None,
    });
    assert!(s.route_key(&esc));
    s.clear_raw_input();
    assert!(log.borrow().is_empty());
    assert_eq!(s.editor(h).unwrap().text(), "abc");
    assert!(s.route_key(&esc));
    assert_eq!(s.editor(h).unwrap().text(), "");
    assert_eq!(s.focused(), Some(h));
    assert!(!s.route_key(&esc));
    assert_eq!(*log.borrow(), ["preview", "changed"]);
    s.edit(Edit::Undo);
    assert_eq!(s.editor(h).unwrap().text(), "abc");
    s.on_edit_preview(|_, _, _| true);
    s.clear_edit_result();
    assert!(s.route_key(&esc));
    assert_eq!(s.editor(h).unwrap().text(), "abc");
}

#[test]
fn overlay_anchor_order_preserves_focus_and_fractional_cross_offset() {
    for scale in [1., 2.] {
        let mut s = Scene::new((400. * scale) as u32, (240. * scale) as u32, scale).unwrap();
        let anchor = s
            .append(s.root(), at(59.8125, 130., 20., 20.), panel())
            .unwrap();
        s.control(anchor, "Info", Role::Button).unwrap();
        let after = s
            .append(s.root(), at(110., 130., 70., 20.), panel())
            .unwrap();
        s.control(after, "After", Role::Button).unwrap();
        s.set_tab_boundary(TabBoundary::Exit);
        s.render().unwrap();
        let root = s
            .anchored_overlay_with(
                anchor,
                panel(),
                OverlayOptions {
                    width: Some(114.),
                    height: Some(42.),
                    gap: 6.,
                    placement: OverlayPlacement::TopStart,
                    ..Default::default()
                },
            )
            .unwrap();
        s.set_overlay_manual(root, true).unwrap();
        s.set_overlay_pixel_snap(root, true).unwrap();
        assert!(s.set_overlay_cross_offset(root, f32::NAN).is_err());
        assert!(s.set_overlay_tab_anchor(anchor, true).is_err());
        s.set_overlay_cross_offset(root, -3.).unwrap();
        let note = s.append(root, at(0., 0., 110., 42.), panel()).unwrap();
        s.control(note, "", Role::Note).unwrap();
        s.set_focusable(note, Some(true)).unwrap();
        s.set_tab_stop(note, false).unwrap();
        s.render().unwrap();
        assert_eq!(s.layout_bounds(root).unwrap(), Some([57., 82., 114., 42.]));
        s.focus_preserving_modality(note).unwrap();
        s.dispatch(Input::Tab(true));
        assert_eq!(s.focused(), Some(after));
        s.focus_preserving_modality(note).unwrap();
        s.set_overlay_tab_anchor(root, true).unwrap();
        s.render().unwrap();
        assert_eq!(s.focused(), Some(note));
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(after));
        s.focus_preserving_modality(note).unwrap();
        s.dispatch(Input::Tab(true));
        assert_eq!(s.focused(), Some(anchor));
        for (offset, x) in [
            (-100., 0.),
            (500., 286.),
            (-2.5, if scale == 1. { 57. } else { 57.5 }),
        ] {
            s.set_overlay_cross_offset(root, offset).unwrap();
            s.render().unwrap();
            assert_eq!(s.layout_bounds(root).unwrap(), Some([x, 82., 114., 42.]));
            assert_eq!(s.focused(), Some(anchor));
        }
        s.set_overlay_tab_anchor(root, false).unwrap();
        s.render().unwrap();
        s.focus_preserving_modality(note).unwrap();
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), None);
    }
}

#[test]
fn closing_manual_overlay_during_outside_press_preserves_activation() {
    let mut s = Scene::new(320, 200, 1.).unwrap();
    let owner = s.append(s.root(), at(0., 0., 80., 32.), panel()).unwrap();
    s.control(owner, "Owner", Role::Button).unwrap();
    let outside = s.append(s.root(), at(120., 0., 80., 32.), panel()).unwrap();
    s.control(outside, "Outside", Role::Button).unwrap();
    s.render().unwrap();
    let layer = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(80.),
                height: Some(40.),
                ..Default::default()
            },
        )
        .unwrap();
    s.set_overlay_manual(layer, true).unwrap();
    let note = s.append(layer, at(0., 0., 60., 24.), panel()).unwrap();
    s.control(note, "", Role::Note).unwrap();
    s.set_focusable(note, Some(true)).unwrap();
    s.render().unwrap();
    s.focus_preserving_modality(note).unwrap();
    s.dispatch(Input::Down(140, 16));
    assert_eq!(s.focused(), Some(outside));
    assert_eq!(s.captured(), Some(outside));
    s.remove(layer).unwrap();
    s.render().unwrap();
    assert_eq!(s.captured(), Some(outside));
    assert_eq!(s.dispatch(Input::Up(140, 16)), Some(outside));
    assert_eq!(s.captured(), None);
}

#[test]
fn overlay_tab_trap_is_local_and_preserves_outside_activation() {
    let mut s = Scene::new(320, 200, 1.).unwrap();
    s.set_tab_boundary(TabBoundary::Exit);
    let owner = s.append(s.root(), at(0., 0., 80., 32.), panel()).unwrap();
    s.control(owner, "Owner", Role::Button).unwrap();
    let outside = s.append(s.root(), at(120., 0., 80., 32.), panel()).unwrap();
    s.control(outside, "Outside", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(owner));
    let layer = s
        .anchored_overlay_with(
            owner,
            panel(),
            OverlayOptions {
                width: Some(100.),
                height: Some(60.),
                ..Default::default()
            },
        )
        .unwrap();
    assert!(s.set_overlay_trap_focus(owner, true).is_err());
    s.set_overlay_manual(layer, true).unwrap();
    s.set_overlay_trap_focus(layer, true).unwrap();
    let surface = s.append(layer, at(0., 0., 100., 60.), panel()).unwrap();
    s.control(surface, "Dialog", Role::Dialog).unwrap();
    s.set_focusable(surface, Some(true)).unwrap();
    s.set_tab_stop(surface, true).unwrap();
    s.render().unwrap();
    s.focus_preserving_modality(surface).unwrap();
    for reverse in [false, true] {
        s.dispatch(Input::Tab(reverse));
        assert_eq!(s.focused(), Some(surface));
        assert_eq!(s.take_tab_exit(), None);
    }
    let item = s.append(surface, at(5., 5., 40., 24.), panel()).unwrap();
    s.control(item, "Item", Role::Button).unwrap();
    s.render().unwrap();
    for reverse in [false, true] {
        for target in [item, surface] {
            s.dispatch(Input::Tab(reverse));
            assert_eq!(s.focused(), Some(target));
        }
    }
    s.dispatch(Input::Down(140, 16));
    assert_eq!(s.focused(), Some(outside));
    assert_eq!(s.dispatch(Input::Up(140, 16)), Some(outside));
    s.dispatch(Input::Tab(true));
    assert_eq!(s.focused(), Some(owner));
    s.focus_preserving_modality(item).unwrap();
    s.set_overlay_trap_focus(layer, false).unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.take_tab_exit(), Some(false));
}

#[test]
fn blank_pointer_dismissal_does_not_establish_new_focus_visibility() {
    for keyboard in [false, true] {
        let mut s = Scene::new(320, 200, 1.).unwrap();
        let owner = s.append(s.root(), at(0., 0., 80., 32.), panel()).unwrap();
        let other = s.append(s.root(), at(120., 0., 80., 32.), panel()).unwrap();
        s.control(owner, "Open", Role::Button).unwrap();
        s.control(other, "Other", Role::Button).unwrap();
        s.render().unwrap();
        if keyboard {
            s.dispatch(Input::Tab(false));
        } else {
            s.dispatch(Input::Down(8, 8));
            s.dispatch(Input::Up(8, 8));
        }
        assert_eq!(s.focused(), Some(owner));
        let layer = s
            .anchored_overlay_with(
                owner,
                panel(),
                OverlayOptions {
                    width: Some(100.),
                    height: Some(60.),
                    ..Default::default()
                },
            )
            .unwrap();
        s.set_overlay_manual(layer, true).unwrap();
        let item = s.append(layer, at(0., 0., 80., 32.), panel()).unwrap();
        s.control(item, "Action", Role::Button).unwrap();
        s.focus_preserving_modality(item).unwrap();
        assert_eq!(s.control_state(item).unwrap().focus_visible, keyboard);
        s.dispatch(Input::Down(290, 180));
        s.dispatch(Input::Up(290, 180));
        assert_eq!(s.focused(), None);
        s.remove(layer).unwrap();
        assert_eq!(s.last_input_modality(), Some(InputModality::Pointer));
        assert_eq!(s.focused(), Some(owner));
        assert_eq!(s.control_state(owner).unwrap().focus_visible, keyboard);
        s.dispatch(Input::Down(130, 10));
        assert_eq!(s.focused(), Some(other));
        assert!(!s.control_state(other).unwrap().focus_visible);
    }
}

#[test]
fn overlay_tab_trap_flips_above_center_and_retains_manual_restore() {
    for scale in [1, 2] {
        let mut s = Scene::new(420 * scale, 320 * scale, scale as f32).unwrap();
        let owner = s
            .append(s.root(), at(108., 72., 32., 32.), panel())
            .unwrap();
        s.control(owner, "Owner", Role::Button).unwrap();
        s.render().unwrap();
        for blank in [false, true] {
            s.dispatch(Input::Focus(owner));
            let layer = s
                .anchored_overlay_with(
                    owner,
                    panel(),
                    OverlayOptions {
                        width: Some(238.),
                        height: Some(146.),
                        placement: OverlayPlacement::TopCenter,
                        gap: 0.,
                        ..Default::default()
                    },
                )
                .unwrap();
            s.set_overlay_manual(layer, true).unwrap();
            s.set_overlay_trap_focus(layer, true).unwrap();
            let surface = s.append(layer, at(0., 0., 238., 146.), panel()).unwrap();
            s.control(surface, "Panel", Role::Dialog).unwrap();
            s.set_focusable(surface, Some(true)).unwrap();
            s.set_tab_stop(surface, true).unwrap();
            s.render().unwrap();
            assert_eq!(
                s.layout_bounds(layer).unwrap(),
                Some([5., 104., 238., 146.])
            );
            s.focus_preserving_modality(surface).unwrap();
            s.dispatch(Input::Down(30 * scale as i32, 150 * scale as i32));
            s.dispatch(Input::Up(30 * scale as i32, 150 * scale as i32));
            assert_eq!(s.focused(), Some(surface));
            if blank {
                s.dispatch(Input::Down(360 * scale as i32, 200 * scale as i32));
                s.dispatch(Input::Up(360 * scale as i32, 200 * scale as i32));
            } else {
                s.dispatch_escape();
                assert_eq!(s.focused(), Some(surface));
            }
            assert_eq!(s.active_popup(), Some(layer));
            s.remove(layer).unwrap();
            assert_eq!(s.focused(), Some(owner));
        }
    }
}

#[test]
fn link_keys_keep_menu_semantics_and_do_not_arm_space() {
    let mut s = Scene::new(220, 80, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 100., 32.), panel()).unwrap();
    let next = s
        .append(s.root(), at(110., 0., 100., 32.), panel())
        .unwrap();
    s.control(h, "Copy", Role::MenuItem).unwrap();
    s.control(next, "After", Role::Link).unwrap();
    s.set_tab_stop(h, false).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(next));
    let edge = |key: &str, pressed| KeyInput {
        key: key.into(),
        pressed,
        ..Default::default()
    };
    let check_link = |s: &mut Scene| {
        assert_eq!(s.button_key(&edge("Enter", true)), Some(true));
        assert_eq!(s.button_key(&edge("Enter", false)), Some(false));
        for key in ["Space", " "] {
            assert_eq!(s.button_key(&edge(key, true)), Some(false));
            assert_eq!(s.button_key(&edge(key, false)), Some(false));
        }
        assert_eq!(s.button_key(&edge("ArrowDown", true)), None);
    };
    check_link(&mut s);
    s.dispatch(Input::Focus(h));
    assert_eq!(s.focused(), Some(h));
    assert_eq!(s.button_key(&edge("Space", true)), Some(false));
    s.set_link_activation(h, true).unwrap();
    s.set_button_activation(h, false).unwrap();
    assert_eq!(s.button_key(&edge("Space", false)), Some(false));
    check_link(&mut s);
    assert!(matches!(s.semantics(h), Some((_, Role::MenuItem))));
    s.set_keyboard_activation(h, false).unwrap();
    assert_eq!(s.button_key(&edge("Enter", true)), Some(false));
    s.set_keyboard_activation(h, true).unwrap();
    s.set_focusable_disabled(h, true).unwrap();
    s.set_disabled(h, true).unwrap();
    assert_ne!(s.button_key(&edge("Enter", true)), Some(true));
    s.set_disabled(h, false).unwrap();
    s.dispatch(Input::Focus(h));
    s.set_link_activation(h, false).unwrap();
    assert_eq!(s.button_key(&edge("Space", true)), Some(false));
    assert_eq!(s.button_key(&edge("Space", false)), Some(true));
}

#[test]
fn link_menu_key_and_click_defaults_are_cancelable() {
    let mut s = Scene::new(120, 48, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 100., 32.), panel()).unwrap();
    s.control(h, "Copy", Role::MenuItem).unwrap();
    s.set_link_activation(h, true).unwrap();
    s.set_tab_stop(h, false).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let enter = KeyInput {
        key: "Enter".into(),
        pressed: true,
        ..Default::default()
    };
    for (cancel_key, cancel_click, disabled) in [
        (true, false, false),
        (false, true, false),
        (false, false, false),
        (false, false, true),
    ] {
        s.set_disabled(h, disabled).unwrap();
        s.on_raw_input(move |_, event| RawReply {
            prevent_default: cancel_key && matches!(event, RawInput::Key { .. }),
            capture: None,
        });
        s.on_activation_preview(move |_, target, _, _| {
            assert_eq!(target, h);
            cancel_click
        });
        let expected = (!disabled && !cancel_click).then_some(h);
        let activation = if !s.route_key(&enter) && s.button_key(&enter) == Some(true) {
            s.dispatch(Input::Activate)
        } else {
            None
        };
        assert_eq!(activation, if cancel_key { None } else { expected });
        s.dispatch(Input::Down(12, 12));
        assert_eq!(s.dispatch(Input::Up(12, 12)), expected);
    }
}

#[test]
fn auto_width_column_measures_flexible_row_before_sharing_space() {
    let mut s = Scene::new(400, 160, 1.).unwrap();
    let page = s
        .append(
            s.root(),
            Style {
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::FLEX_START,
                ..at(0., 0., 400., 160.)
            },
            Visual::Empty,
        )
        .unwrap();
    let column = Style {
        flex_direction: FlexDirection::Column,
        ..Style::default()
    };
    let group = s.append(page, column.clone(), Visual::Empty).unwrap();
    let mut rows = Vec::new();
    for widths in [[24., 32., 16.], [90., 36., 51.]] {
        let wrapper = s
            .append(
                group,
                Style {
                    display: Display::Block,
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
        let row = s.append(wrapper, Style::default(), Visual::Empty).unwrap();
        let mut cells = vec![];
        for width in widths {
            let cell = s
                .append(
                    row,
                    Style {
                        flex_grow: 1.,
                        flex_basis: length(0.),
                        min_size: Size {
                            width: length(0.),
                            height: auto(),
                        },
                        padding: Rect {
                            left: length(8.),
                            right: length(8.),
                            top: length(0.),
                            bottom: length(0.),
                        },
                        ..Default::default()
                    },
                    Visual::Empty,
                )
                .unwrap();
            s.append(
                cell,
                Style {
                    size: Size {
                        width: length(width),
                        height: length(20.),
                    },
                    ..Default::default()
                },
                Visual::Empty,
            )
            .unwrap();
            cells.push(cell);
        }
        rows.push(cells);
    }
    for (width, expected) in [(auto(), 225.), (length(300.), 300.), (auto(), 225.)] {
        s.apply(vec![Change::Layout(
            group,
            Box::new(Style {
                size: Size {
                    width,
                    height: auto(),
                },
                ..column.clone()
            }),
        )])
        .unwrap();
        s.render().unwrap();
        assert_eq!(s.layout_bounds(group).unwrap().unwrap()[2], expected);
        for cell in rows.iter().flatten() {
            assert_eq!(s.layout_bounds(*cell).unwrap().unwrap()[2], expected / 3.);
        }
    }
}

#[test]
fn pointer_background_origin_tracks_tree_order_and_expires_on_removal() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let page = s.append(s.root(), at(0., 0., 400., 200.), panel()).unwrap();
    let button = |s: &mut Scene, parent, x, name: &str| {
        let h = s.append(parent, at(x, 0., 30., 24.), panel()).unwrap();
        s.control(h, name, Role::Button).unwrap();
        h
    };
    let before = button(&mut s, page, 0., "Before");
    let middle = s.append(page, at(50., 0., 150., 50.), panel()).unwrap();
    let one = button(&mut s, middle, 0., "One");
    let inner = s.append(middle, at(40., 0., 30., 24.), panel()).unwrap();
    let two = button(&mut s, middle, 80., "Two");
    let after = button(&mut s, page, 220., "After");
    s.append(page, at(260., 0., 30., 24.), panel()).unwrap();
    s.set_tab_boundary(TabBoundary::Exit);
    s.render().unwrap();
    let press = |s: &mut Scene, x| {
        s.dispatch(Input::Down(x, 10));
        s.dispatch(Input::Up(x, 10));
        assert_eq!(s.focused(), None);
    };
    press(&mut s, 95);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(before));
    s.set_pointer_tab_origin(true);
    for (x, next, prev) in [
        (330, Some(before), None),
        (180, Some(one), Some(before)),
        (95, Some(two), Some(one)),
        (270, None, Some(after)),
    ] {
        for (reverse, target) in [(false, next), (true, prev)] {
            s.dispatch(Input::Focus(two));
            press(&mut s, x);
            s.dispatch(Input::Tab(reverse));
            assert_eq!(s.focused(), target);
            assert_eq!(s.take_tab_exit(), target.is_none().then_some(reverse));
        }
    }
    press(&mut s, 95);
    s.on_raw_input(|_, _| RawReply {
        prevent_default: true,
        capture: None,
    });
    assert!(s.preview_pointer(
        Contact {
            id: 1,
            device: PointerDevice::Mouse,
            phase: PointerPhase::Start,
            position: [330., 10.],
            pressure: None,
            tilt: None
        },
        0,
        Default::default()
    ));
    s.clear_raw_input();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(two));
    press(&mut s, 95);
    s.remove(inner).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(before));
    s.dispatch(Input::Down(135, 10));
    assert_eq!(s.focused(), Some(two));
}

#[test]
fn focusable_option_keeps_button_activation_inside_listbox() {
    let mut s = Scene::new(200, 80, 1.).unwrap();
    let list = s.append(s.root(), at(0., 0., 180., 60.), panel()).unwrap();
    s.control(list, "Chosen", Role::ListBox).unwrap();
    let h = s.append(list, at(0., 0., 100., 32.), panel()).unwrap();
    s.control(h, "Ben", Role::Option(false)).unwrap();
    s.set_focusable(h, Some(true)).unwrap();
    s.set_button_activation(h, true).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Down(10, 10));
    assert_eq!(s.focused(), Some(h));
    assert_eq!(s.dispatch(Input::Up(10, 10)), Some(h));
    let edge = |key: &str, pressed| KeyInput {
        key: key.into(),
        pressed,
        ..Default::default()
    };
    for (key, down, up) in [("Enter", true, false), ("Space", false, true)] {
        assert_eq!(s.button_key(&edge(key, true)), Some(down));
        assert_eq!(s.button_key(&edge(key, false)), Some(up));
    }
    assert_eq!(s.button_key(&edge("ArrowLeft", true)), None);
    assert!(matches!(s.semantics(h), Some((_, Role::Option(false)))));
}

#[test]
fn between_gaps_distribute_layout_units_from_logical_start() {
    use ruvis::ui::taffy::{Direction, FlexDirection};
    for (dir, row, reverse) in [
        (Direction::Ltr, true, false),
        (Direction::Rtl, true, false),
        (Direction::Ltr, true, true),
        (Direction::Rtl, true, true),
        (Direction::Rtl, false, true),
        (Direction::Ltr, false, false),
    ] {
        for (n, extra) in [(3, 1), (4, 1), (4, 2), (5, 2), (6, 3)] {
            let mut s = Scene::new(400, 400, 1.25).unwrap();
            let span = 30. * n as f32 - 20. + extra as f32 / 64.;
            let mut style = at(0., 0., span, span);
            style.display = Display::Flex;
            style.direction = dir;
            style.justify_content = JustifyContent::SPACE_BETWEEN;
            style.flex_direction = match (row, reverse) {
                (true, false) => FlexDirection::Row,
                (true, true) => FlexDirection::RowReverse,
                (false, false) => FlexDirection::Column,
                (false, true) => FlexDirection::ColumnReverse,
            };
            let parent = s.append(s.root(), style, Visual::Empty).unwrap();
            let mut items = Vec::new();
            for _ in 0..n {
                let item = Style {
                    size: Size {
                        width: length(10.),
                        height: length(10.),
                    },
                    ..Default::default()
                };
                items.push(s.append(parent, item, Visual::Empty).unwrap());
            }
            s.render().unwrap();
            let mut xs: Vec<_> = items
                .iter()
                .map(|h| s.layout_bounds(*h).unwrap().unwrap()[usize::from(!row)])
                .collect();
            xs.sort_by(f32::total_cmp);
            for (i, x) in xs.iter().enumerate() {
                let bias = if row && dir == Direction::Rtl {
                    (n - 2) / 2
                } else {
                    (n - 1) / 2
                };
                assert_eq!(
                    *x,
                    30. * i as f32 + ((extra * i + bias) / (n - 1)) as f32 / 64.
                );
            }
        }
    }
}

#[test]
fn pointer_origin_on_nonfocusable_control() {
    let mut s = Scene::new(300, 90, 1.).unwrap();
    let r = s.root();
    let mut add = |x, label, role| {
        let h = s.append(r, at(x, 0., 50., 40.), panel()).unwrap();
        s.control(h, label, role).unwrap();
        h
    };
    let before = add(0., "Before", Role::Button);
    let list = add(70., "Colors", Role::ListBox);
    let after = add(140., "After", Role::Button);
    let item = s.append(list, at(0., 0., 50., 40.), panel()).unwrap();
    s.control(item, "Coral", Role::Option(false)).unwrap();
    s.set_focusable(item, Some(false)).unwrap();
    s.set_accessible_disabled(item, Some(true)).unwrap();
    s.render().unwrap();
    assert_eq!(s.hit_test(80, 12), Some(item));
    for (enable, reverse, target) in [
        (false, false, before),
        (true, false, after),
        (true, true, before),
    ] {
        s.set_pointer_tab_origin(enable);
        s.dispatch(Input::Focus(before));
        s.dispatch(Input::Down(80, 12));
        s.dispatch(Input::Up(80, 12));
        assert_eq!(s.focused(), None);
        s.dispatch(Input::Tab(reverse));
        assert_eq!(s.focused(), Some(target));
    }
    s.set_focusable(list, Some(true)).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Down(80, 12));
    assert_eq!(s.focused(), Some(list));
}
#[test]
fn one_shot_end_origin_resolves_live_tab_stops_in_both_directions() {
    for reverse in [false, true] {
        let mut s = Scene::new(360, 120, 1.).unwrap();
        s.set_tab_boundary(TabBoundary::Exit);
        let add = |s: &mut Scene, x, name: &str| {
            let h = s.append(s.root(), at(x, 0., 64., 28.), panel()).unwrap();
            s.control(h, name, Role::Button).unwrap();
            h
        };
        s.set_tab_origin_end();
        s.dispatch(Input::Tab(reverse));
        assert_eq!(s.take_tab_exit(), Some(reverse));
        let first = add(&mut s, 0., "First");
        let middle = add(&mut s, 80., "Middle");
        s.render().unwrap();
        s.set_tab_origin_end();
        assert_eq!(s.focused(), None);
        let last = add(&mut s, 160., "New");
        let skip = add(&mut s, 240., "Excluded");
        s.set_tab_stop(skip, false).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(reverse));
        assert_eq!(s.focused(), Some(last));
        s.dispatch(Input::Tab(true));
        assert_eq!(s.focused(), Some(middle));
        s.blur_if_focused(middle).unwrap();
        s.set_tab_origin_end();
        s.set_disabled(last, true).unwrap();
        s.dispatch(Input::Tab(reverse));
        assert_eq!(s.focused(), Some(middle));
        s.blur_if_focused(middle).unwrap();
        s.set_disabled(last, false).unwrap();
        s.set_tab_origin_end();
        s.remove(last).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(reverse));
        assert_eq!(s.focused(), Some(middle));
        s.blur_if_focused(middle).unwrap();
        s.set_tab_origin_end();
        s.set_tab_origin_after(None).unwrap();
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(first));
        s.set_tab_origin_end();
        s.dispatch(Input::Tab(true));
        assert_eq!(s.take_tab_exit(), Some(true));
        for reset in [Input::Blur, Input::Down(335, 60)] {
            s.set_tab_origin_end();
            s.dispatch(reset);
            s.dispatch(Input::Tab(false));
            assert_eq!(s.focused(), Some(first));
            s.blur_if_focused(first).unwrap();
        }
    }
}
#[test]
fn disabled_blur_releases_pointer_and_forgets_removed_origin() {
    let mut s = Scene::new(240, 64, 1.).unwrap();
    let mut add = |x| {
        let h = s.append(s.root(), at(x, 0., 48., 28.), panel()).unwrap();
        s.control(h, "Command", Role::Button).unwrap();
        h
    };
    let first = add(0.);
    let pressed = add(60.);
    let next = add(120.);
    s.set_disabled_blur(true);
    s.set_pointer_tab_origin(true);
    s.render().unwrap();
    s.dispatch(Input::Focus(first));
    s.dispatch(Input::Down(68, 8));
    assert_eq!(s.captured(), Some(pressed));
    s.set_disabled(pressed, true).unwrap();
    assert_eq!(s.captured(), None);
    assert_eq!(s.focused(), None);
    assert_eq!(s.dispatch(Input::Up(68, 8)), None);
    assert_eq!(s.focused(), None);
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(next));
    s.set_disabled(pressed, false).unwrap();
    s.dispatch(Input::Focus(pressed));
    s.set_disabled(pressed, true).unwrap();
    s.remove(pressed).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(first));
}

#[test]
fn disabled_blur_keeps_tab_position_and_respects_modal_scope() {
    for modal in [false, true] {
        for reverse in [false, true] {
            let mut s = Scene::new(320, 120, 1.).unwrap();
            let add = |s: &mut Scene, parent, x, name: &str| {
                let h = s.append(parent, at(x, 0., 50., 26.), panel()).unwrap();
                s.control(h, name, Role::Button).unwrap();
                h
            };
            let root = s.root();
            let outside = add(&mut s, root, 240., "Outside");
            s.render().unwrap();
            let parent = if modal {
                s.modal_layer(outside, Visual::Empty).unwrap()
            } else {
                root
            };
            let before = add(&mut s, parent, 0., "Before");
            let current = add(&mut s, parent, 60., "Current");
            let after = add(&mut s, parent, 120., "After");
            s.render().unwrap();
            s.dispatch(Input::Focus(current));
            s.set_disabled(current, true).unwrap();
            assert_eq!(s.focused(), Some(if modal { before } else { outside }));
            s.set_disabled(current, false).unwrap();
            s.set_disabled_blur(true);
            for reenable in [false, true] {
                s.dispatch(Input::Focus(current));
                s.set_disabled(after, true).unwrap();
                assert_eq!(s.focused(), Some(current));
                s.set_disabled(after, false).unwrap();
                s.set_disabled(current, true).unwrap();
                assert_eq!(s.focused(), None);
                if reenable {
                    s.set_disabled(current, false).unwrap();
                }
                s.render().unwrap();
                assert_eq!(s.focused(), None);
                s.dispatch(Input::Tab(reverse));
                assert_eq!(s.focused(), Some(if reverse { before } else { after }));
                s.set_disabled(current, false).unwrap();
            }
            s.dispatch(Input::Focus(current));
            s.set_disabled(current, true).unwrap();
            s.dispatch(Input::Focus(before));
            s.set_disabled(current, false).unwrap();
            s.dispatch(Input::Tab(false));
            assert_eq!(s.focused(), Some(current));
            s.set_focusable_disabled(current, true).unwrap();
            s.set_disabled(current, true).unwrap();
            assert_eq!(s.focused(), Some(current));
            if modal {
                s.set_disabled(before, true).unwrap();
                s.set_disabled(after, true).unwrap();
                s.set_disabled(current, false).unwrap();
                s.set_focusable_disabled(current, false).unwrap();
                s.set_disabled(current, true).unwrap();
                s.dispatch(Input::Tab(reverse));
                assert_eq!(s.focused(), None);
            }
        }
    }
}

#[test]
fn modal_close_can_request_the_last_stop_without_redirecting_restored_focus() {
    for reverse in [false, true] {
        for restore in [false, true] {
            let mut s = Scene::new(320, 120, 1.).unwrap();
            let root = s.root();
            let add = |s: &mut Scene, parent, x, name: &str| {
                let h = s.append(parent, at(x, 0., 60., 26.), panel()).unwrap();
                s.control(h, name, Role::Button).unwrap();
                h
            };
            let open = add(&mut s, root, 0., "Open");
            let middle = add(&mut s, root, 80., "Middle");
            s.render().unwrap();
            if restore {
                s.dispatch(Input::Focus(open));
            }
            let modal = s.modal_layer(open, Visual::Empty).unwrap();
            s.set_modal_restore_focus(modal, restore).unwrap();
            let close = add(&mut s, modal, 10., "Close");
            s.render().unwrap();
            assert_eq!(s.focused(), Some(close));
            s.dispatch_escape();
            s.render().unwrap();
            s.set_tab_origin_end();
            assert_eq!(s.focused(), restore.then_some(open));
            let last = add(&mut s, root, 160., "Last");
            s.render().unwrap();
            if restore {
                s.dispatch(Input::Tab(false));
                assert_eq!(s.focused(), Some(middle));
            } else {
                s.dispatch(Input::Tab(reverse));
                assert_eq!(s.focused(), Some(last));
                s.dispatch(Input::Tab(false));
                assert_eq!(s.focused(), Some(open));
            }
        }
    }
}

#[test]
fn key_value_request_precedes_default_without_replaying_canceled_or_ime_keys() {
    for (cancel, ime) in [(false, false), (true, false), (false, true), (true, true)] {
        let mut s = Scene::new(180, 110, 1.).unwrap();
        let field = s
            .append(s.root(), at(2., 2., 120., 42.), Visual::Empty)
            .unwrap();
        s.text_field(field, "Name", "Base").unwrap();
        s.render().unwrap();
        s.dispatch(Input::Tab(false));
        if ime {
            s.edit(Edit::Preedit("ni".into(), None));
        }
        s.set_composing_key_preview(true);
        let slot = Rc::new(RefCell::new(None));
        let out = slot.clone();
        s.on_raw_input(move |_, raw| {
            if let RawInput::Key { event, .. } = raw {
                *out.borrow_mut() = Some(if event.pressed {
                    "Q😀".to_owned()
                } else {
                    "Up".to_owned()
                });
            }
            RawReply {
                prevent_default: cancel,
                ..Default::default()
            }
        });
        s.on_key_value_request(move |_, h| {
            assert_eq!(h, field);
            slot.borrow_mut().take()
        });
        let mut key = KeyInput {
            key: "ArrowLeft".into(),
            pressed: true,
            ..Default::default()
        };
        let composing = s.editor(field).unwrap().composing();
        let handled = s.route_physical_key(&key, Some("ArrowLeft"));
        assert_eq!(handled, cancel && !ime);
        assert_eq!(s.editor(field).unwrap().selection_offsets(), [5, 5]);
        // Desktop dispatches unhandled navigation after routing and preserves
        // the IME ownership captured before preview.
        if !handled && !composing {
            s.edit(Edit::Left(false));
        }
        let e = s.editor(field).unwrap();
        assert_eq!(e.text(), "Q😀");
        assert!(!e.composing());
        assert_eq!(
            e.selection_offsets(),
            if cancel || ime { [5, 5] } else { [1, 1] }
        );
        key.pressed = false;
        s.route_key(&key);
        assert_eq!(s.editor(field).unwrap().text(), "Up");
        s.clear_key_value_request();
        key.pressed = true;
        s.route_key(&key);
        assert_eq!(s.editor(field).unwrap().text(), "Up");
        s.set_password(field, true).unwrap();
        s.on_key_value_request(|_, _| panic!("protected editor"));
        s.route_key(&key);
    }
}

#[test]
fn key_value_batch_preserves_round_trips_and_ime_ownership() {
    for ime in [false, true] {
        for round_trip in [false, true] {
            let mut s = Scene::new(180, 110, 1.).unwrap();
            let h = s
                .append(s.root(), at(2., 2., 120., 42.), Visual::Empty)
                .unwrap();
            s.text_field(h, "Name", "Base").unwrap();
            s.render().unwrap();
            s.dispatch(Input::Focus(h));
            s.set_editor_selection(h, 1, 3).unwrap();
            if ime {
                s.edit(Edit::Preedit("as".into(), Some((1, 1))));
            }
            s.set_composing_key_preview(true);
            s.on_raw_input(|_, _| RawReply::default());
            s.on_key_value_request(|_, _| panic!("replaced"));
            s.on_key_value_requests(move |s, target| {
                assert_eq!(h, target);
                assert_eq!(s.editor(h).unwrap().display_text(), "Base");
                if round_trip {
                    vec!["Q😀".into(), "Base".into()]
                } else {
                    vec!["Base".into(), "Base".into()]
                }
            });
            let key = KeyInput {
                key: "ArrowLeft".into(),
                pressed: true,
                ..Default::default()
            };
            assert!(!s.route_key(&key));
            let e = s.editor(h).unwrap();
            assert_eq!(e.text(), "Base");
            assert_eq!(
                e.selection_offsets(),
                if round_trip { [4, 4] } else { [1, 3] }
            );
            assert_eq!(e.composing(), ime && !round_trip);
            s.on_key_value_requests(|_, _| vec!["first".into(), "last".into()]);
            s.route_key(&key);
            assert_eq!(s.editor(h).unwrap().text(), "last");
            s.on_key_value_requests(|_, _| panic!("cleared"));
            s.clear_key_value_request();
            s.route_key(&key);
        }
    }
}

#[test]
fn newly_eligible_hover_preserves_only_style_until_input_or_layout() {
    for scale in [1., 2.] {
        let mut s = Scene::new(320, 160, scale).unwrap();
        let row = s.append(s.root(), at(0., 0., 140., 60.), panel()).unwrap();
        let h = s.append(row, at(0., 0., 60., 40.), panel()).unwrap();
        s.control(h, "Action", Role::Button).unwrap();
        s.set_pointer_events(h, false).unwrap();
        s.set_opacity(h, 0.).unwrap();
        s.render().unwrap();
        s.pointer_move(30, 20);
        assert_eq!(s.hovered_node(), Some(row));
        s.set_pointer_events(h, true).unwrap();
        assert_eq!(s.retained_hovered_node(), Some(h));
        s.set_retained_hover(true);
        for action in 0..5 {
            s.set_pointer_events(h, false).unwrap();
            s.set_opacity(h, 0.).unwrap();
            s.render().unwrap();
            s.pointer_move(30, 20);
            s.set_opacity(h, 1.).unwrap();
            s.set_pointer_events(h, true).unwrap();
            for _ in 0..2 {
                s.render().unwrap();
                assert_eq!(s.hovered_node(), Some(h));
                assert_eq!(s.hovered(), Some(h));
                assert_eq!(s.retained_hovered_node(), Some(row));
            }
            match action {
                0 => s.pointer_move(30, 20),
                1 => s.pointer_move(31, 20),
                2 => {
                    s.dispatch(Input::Down(30, 20));
                    assert_eq!(s.retained_hovered_node(), Some(h));
                    assert_eq!(s.dispatch(Input::Up(30, 20)), Some(h));
                }
                3 => {
                    s.apply(vec![Change::Layout(h, Box::new(at(0., 0., 70., 40.)))])
                        .unwrap();
                    s.render().unwrap();
                }
                _ => {
                    s.remove(h).unwrap();
                    s.render().unwrap();
                    assert_eq!(s.retained_hovered_node(), Some(row));
                    break;
                }
            }
            assert_eq!(s.retained_hovered_node(), Some(h));
        }
    }
}

#[test]
fn stationary_hover_tracks_real_movement_and_resize() {
    let mut s = Scene::new(160, 80, 1.).unwrap();
    s.set_retained_hover(true);
    let row = s.append(s.root(), at(0., 0., 140., 60.), panel()).unwrap();
    let h = s.append(row, at(80., 0., 60., 40.), panel()).unwrap();
    s.render().unwrap();
    s.pointer_move(30, 20);
    for outside in [at(80., 0., 60., 40.), at(0., 0., 6., 40.)] {
        s.apply(vec![Change::Layout(h, Box::new(outside))]).unwrap();
        s.render().unwrap();
        assert_eq!(s.retained_hovered_node(), Some(row));
        s.apply(vec![Change::Layout(h, Box::new(at(0., 0., 60., 40.)))])
            .unwrap();
        s.render().unwrap();
        assert_eq!(s.retained_hovered_node(), Some(h));
    }
}

#[test]
fn extra_hover_nested_order_and_hit_changes() {
    for reverse in [false, true] {
        let mut s = Scene::new(140, 80, 1.).unwrap();
        s.set_retained_hover(true);
        let base = s.append(s.root(), at(0., 0., 120., 70.), panel()).unwrap();
        let h = s.append(base, at(0., 0., 80., 60.), panel()).unwrap();
        s.control(h, "Button", Role::Button).unwrap();
        let icon = s.append(h, at(0., 0., 40., 40.), panel()).unwrap();
        s.set_pointer_events(h, false).unwrap();
        s.set_pointer_events(icon, false).unwrap();
        s.render().unwrap();
        s.pointer_move(20, 20);
        for node in if reverse { [icon, h] } else { [h, icon] } {
            s.set_pointer_events(node, true).unwrap();
        }
        s.render().unwrap();
        assert_eq!(s.hovered_node(), Some(icon));
        assert_eq!(s.retained_hovered_node(), Some(base));
        s.dispatch(Input::Down(20, 20));
        assert_eq!(s.captured(), Some(h));
        s.set_pointer_events(icon, false).unwrap();
        s.set_pointer_events(h, false).unwrap();
        assert_eq!(s.captured(), Some(h));
        assert_eq!(s.hovered_node(), Some(base));
        assert_eq!(s.dispatch(Input::Up(20, 20)), None);
        assert_eq!(s.captured(), None);
    }
}

#[test]
fn extra_hover_overlay_cannot_steal_press() {
    let mut s = Scene::new(140, 80, 1.).unwrap();
    s.set_retained_hover(true);
    let base = s.append(s.root(), at(0., 0., 120., 70.), panel()).unwrap();
    s.control(base, "Base", Role::Button).unwrap();
    let top = s.append(s.root(), at(0., 0., 80., 60.), panel()).unwrap();
    s.control(top, "Top", Role::Button).unwrap();
    s.set_pointer_events(top, false).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Down(20, 20));
    s.set_pointer_events(top, true).unwrap();
    assert_eq!(s.captured(), Some(base));
    assert_eq!(s.hovered_node(), Some(top));
    assert_eq!(s.retained_hovered_node(), Some(base));
    assert_eq!(s.dispatch(Input::Up(20, 20)), None);
    assert_eq!(s.retained_hovered_node(), Some(top));
}

#[test]
fn extra_hover_scroll() {
    let mut s = Scene::new(140, 80, 1.).unwrap();
    s.set_retained_hover(true);
    let base = s.append(s.root(), at(0., 0., 120., 40.), panel()).unwrap();
    s.scroll_area(base, 100.).unwrap();
    let h = s.append(base, at(0., 0., 80., 40.), panel()).unwrap();
    s.set_pointer_events(h, false).unwrap();
    s.render().unwrap();
    s.pointer_move(20, 20);
    s.set_pointer_events(h, true).unwrap();
    assert_eq!(s.retained_hovered_node(), Some(base));
    s.scroll_to(base, 5.).unwrap();
    s.render().unwrap();
    assert_eq!(s.retained_hovered_node(), Some(h));
}

#[test]
fn extra_hover_unrelated_sibling_disabled_later() {
    let mut s = Scene::new(140, 80, 1.).unwrap();
    s.set_retained_hover(true);
    let base = s.append(s.root(), at(0., 0., 120., 70.), panel()).unwrap();
    let top = s.append(base, at(0., 0., 40., 40.), panel()).unwrap();
    let other = s.append(base, at(80., 0., 40., 40.), panel()).unwrap();
    s.set_pointer_events(top, false).unwrap();
    s.render().unwrap();
    s.pointer_move(20, 20);
    s.set_pointer_events(top, true).unwrap();
    assert_eq!(s.retained_hovered_node(), Some(base));
    s.set_pointer_events(other, false).unwrap();
    assert_eq!(s.retained_hovered_node(), Some(base));
}

#[test]
fn style_press_is_independent_of_pointer_defaults() {
    use PointerPhase::*;
    let mut s = Scene::new(200, 80, 1.).unwrap();
    let before = s.append(s.root(), at(0., 0., 50., 40.), panel()).unwrap();
    let button = s.append(s.root(), at(60., 0., 60., 40.), panel()).unwrap();
    let icon = s.append(button, at(0., 0., 20., 20.), panel()).unwrap();
    s.control(before, "Before", Role::Button).unwrap();
    s.control(button, "Action", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    let mouse = Contact {
        id: 1,
        device: PointerDevice::Mouse,
        phase: Start,
        position: [70., 10.],
        pressure: None,
        tilt: None,
    };
    s.on_raw_input(|_, ev| RawReply {
        prevent_default: matches!(
            ev,
            RawInput::Pointer {
                contact: Contact { phase: Start, .. },
                ..
            }
        ),
        capture: None,
    });
    for end in 0..6 {
        s.pointer_move(70, 10);
        assert!(s.preview_pointer(mouse, 0, Default::default()));
        s.dispatch_escape();
        assert_eq!(s.style_pressed_node(), Some(icon));
        assert_eq!(s.pressed_node(), None);
        assert_eq!(s.focused(), Some(before));
        assert_eq!(s.captured(), None);
        assert_eq!(s.pointer_capture(1), None);
        assert!(!s.control_state(button).unwrap().pressed);
        s.pointer_move(10, 10);
        s.pointer_leave();
        s.render().unwrap();
        assert_eq!(s.style_pressed_node(), Some(icon));
        match end {
            0 => {
                for phase in [Start, End] {
                    s.preview_pointer(Contact { phase, ..mouse }, 2, Default::default());
                    assert_eq!(s.style_pressed_node(), Some(icon));
                }
                for phase in [Start, End] {
                    for id in [2, 3] {
                        s.preview_pointer(
                            Contact {
                                phase,
                                id,
                                device: PointerDevice::Touch,
                                ..mouse
                            },
                            0,
                            Default::default(),
                        );
                        assert_eq!(s.style_pressed_node(), Some(icon));
                    }
                }
                s.preview_pointer(mouse, 2, Default::default());
                s.preview_pointer(
                    Contact {
                        phase: End,
                        ..mouse
                    },
                    0,
                    Default::default(),
                );
                assert_eq!(s.style_pressed_node(), None);
                assert_eq!(s.dispatch(Input::Up(70, 10)), None);
            }
            1 => {
                s.preview_pointer(
                    Contact {
                        phase: Cancel,
                        ..mouse
                    },
                    -1,
                    Default::default(),
                );
            }
            2 => {
                s.dispatch(Input::Cancel);
            }
            3 => {
                s.cancel_raw_pointers();
            }
            4 => {
                s.dispatch(Input::Blur);
            }
            _ => {
                s.remove(icon).unwrap();
                s.render().unwrap();
            }
        }
        assert_eq!(s.style_pressed_node(), None);
        s.cancel_raw_pointers();
        if s.focused() != Some(before) {
            s.focus_preserving_modality(before).unwrap();
        }
    }
    assert!(s.preview_pointer(mouse, 2, Default::default()));
    assert_eq!(s.style_pressed_node(), None);
    assert!(s.preview_pointer(mouse, 0, Default::default()));
    assert_eq!(s.style_pressed_node(), Some(button));
    s.clear_raw_input();
    assert_eq!(s.style_pressed_node(), None);
    s.dispatch(Input::Down(70, 10));
    assert_eq!(s.style_pressed_node(), Some(button));
    assert_eq!(s.pressed_node(), Some(button));
    assert_eq!(s.dispatch(Input::Up(70, 10)), Some(button));
    assert_eq!(s.style_pressed_node(), None);
}

#[test]
fn unconsumed_escape_preserves_an_ordinary_press() {
    for button in [false, true] {
        for mode in ["plain", "escape", "cancel", "blur"] {
            let mut s = Scene::new(180, 110, 1.).unwrap();
            let h = s
                .append(s.root(), at(2., 2., 120., 42.), Visual::Empty)
                .unwrap();
            if button {
                s.control(h, "Test", Role::Button).unwrap();
            } else {
                s.text_field(h, "Test", "abc").unwrap();
            }
            s.render().unwrap();
            s.dispatch(Input::Down(12, 15));
            assert_eq!(s.captured(), Some(h));
            match mode {
                "escape" => {
                    let key = KeyInput {
                        key: "Escape".into(),
                        pressed: true,
                        ..Default::default()
                    };
                    assert!(!s.route_physical_key(&key, Some("Escape")));
                    s.dispatch_escape();
                    s.route_physical_key(
                        &KeyInput {
                            pressed: false,
                            ..key
                        },
                        Some("Escape"),
                    );
                }
                "cancel" => {
                    s.dispatch(Input::Cancel);
                }
                "blur" => {
                    s.dispatch(Input::Blur);
                }
                _ => {}
            }
            let state = (
                s.pressed_node() == Some(h),
                s.captured() == Some(h),
                s.focused() == Some(h),
            );
            let click = s.dispatch(Input::Up(12, 15)) == Some(h);
            let kept = matches!(mode, "plain" | "escape");
            assert_eq!(state, (kept, kept, mode != "blur"));
            assert_eq!(click, kept);
            assert_eq!(s.dispatch(Input::Up(12, 15)), None);
        }
    }
}

#[test]
fn escape_does_not_create_clicks_or_preserve_drag_capture() {
    for mode in [
        "outside",
        "drag",
        "late_drag",
        "selection",
        "composition",
        "cancel",
        "blur",
        "space",
        "popup",
    ] {
        let mut s = Scene::new(180, 110, 1.).unwrap();
        let root = s.root();
        let base = s.append(root, at(140., 2., 30., 30.), panel()).unwrap();
        s.control(base, "Open", Role::Button).unwrap();
        let parent = if mode == "popup" {
            s.modal_layer(base, Visual::Empty).unwrap()
        } else {
            root
        };
        let h = s.append(parent, at(2., 2., 120., 42.), panel()).unwrap();
        if matches!(mode, "selection" | "composition") {
            s.text_field(h, "Name", "abcdef").unwrap();
        } else {
            s.control(h, "Test", Role::Button).unwrap();
        }
        s.render().unwrap();
        if mode == "space" {
            s.dispatch(Input::Focus(h));
            let mut key = KeyInput {
                key: "Space".into(),
                pressed: true,
                ..Default::default()
            };
            assert_eq!(s.button_key(&key), Some(false));
            s.dispatch_escape();
            key.pressed = false;
            assert_ne!(s.button_key(&key), Some(true));
            assert_eq!(s.captured(), None);
            key.key = "Enter".into();
            key.pressed = true;
            assert_eq!(s.button_key(&key), Some(true));
            continue;
        }
        s.dispatch(Input::Down(12, 15));
        assert_eq!(s.captured(), Some(h), "{mode}");
        if matches!(mode, "drag" | "late_drag") {
            s.on_gesture(h, |_, g| matches!(g, Gesture::Drag(..)))
                .unwrap();
            if mode == "drag" {
                s.pointer_move(50, 15);
            }
        }
        if mode == "selection" {
            s.place_caret_at(90, 15, true);
            assert!(!s.editor(h).unwrap().selected().is_empty());
        }
        if mode == "composition" {
            s.edit(Edit::Preedit("ni".into(), None));
            assert!(s.editor(h).unwrap().composing());
        }
        assert_eq!(s.dispatch_escape(), None);
        match mode {
            "outside" => {
                assert_eq!(s.captured(), Some(h));
                assert_eq!(s.dispatch(Input::Up(160, 15)), None);
                continue;
            }
            "late_drag" => s.pointer_move(50, 15),
            "cancel" => {
                s.dispatch(Input::Cancel);
            }
            "blur" => {
                s.dispatch(Input::Blur);
            }
            "popup" => assert_eq!(s.active_popup(), None),
            "composition" => assert!(!s.editor(h).unwrap().composing()),
            _ => {}
        }
        if mode != "late_drag" {
            assert_eq!(s.captured(), None, "{mode}");
        }
        assert_eq!(s.dispatch(Input::Up(12, 15)), None, "{mode}");
    }
}

fn replacement_field(multi: bool, value: &str) -> (Scene, Handle) {
    let mut s = Scene::new(180, 110, 1.).unwrap();
    let h = s
        .append(s.root(), at(2., 2., 150., 42.), Visual::Empty)
        .unwrap();
    if multi {
        s.text_area(h, "Name", value).unwrap();
    } else {
        s.text_field(h, "Name", value).unwrap();
    }
    s.render().unwrap();
    assert!(!s.cancel_composition_replacement());
    s.dispatch(Input::Focus(h));
    (s, h)
}

#[test]
fn rtl_field_selection_and_ime_share_the_painted_stops() {
    let (mut s, h) = replacement_field(false, "Morning?");
    s.set_editor_layout_padding(h, true).unwrap();
    s.set_editor_metrics(h, Some(20), 1, false, false).unwrap();
    s.set_paragraph_direction(h, Some(taffy::Direction::Rtl))
        .unwrap();
    s.set_text_style(
        h,
        TextStyle {
            align: TextAlign::Right,
            line_height: Some(20.),
            ..Default::default()
        },
    )
    .unwrap();
    for scale in [1., 1.25, 2., 1.] {
        s.resize((180. * scale) as u32, (110. * scale) as u32, scale)
            .unwrap();
        s.set_editor_selection(h, 2, 2).unwrap();
        s.render().unwrap();
        let [x, y, height] = s.caret_area().unwrap();
        s.edit(Edit::Right(true));
        s.render().unwrap();
        assert_eq!(s.editor(h).unwrap().selection_offsets(), [2, 3]);
        assert!(s.caret_area().unwrap()[0] > x);
        s.place_caret_at(x, y + height / 2, false);
        assert_eq!(s.editor(h).unwrap().selection_offsets(), [2, 2]);
        s.set_editor_selection(h, 8, 7).unwrap();
        s.render().unwrap();
        let boxes = s.accessible_text_boxes(h).unwrap();
        let anchor = s.ime_anchor().unwrap();
        for cancel in [true, false] {
            s.edit(Edit::Preedit("…".into(), Some((3, 3))));
            s.render().unwrap();
            let pending = s.ime_anchor().unwrap();
            assert!(s.accessible_text_boxes(h).is_none());
            assert_eq!(s.editor(h).unwrap().selection_offsets(), [8, 7]);
            if cancel {
                s.edit(Edit::Cancel);
            } else {
                s.edit(Edit::Commit("…".into()));
                s.render().unwrap();
                assert_eq!(s.editor(h).unwrap().text(), "Morning…");
                assert_eq!(s.editor(h).unwrap().selection_offsets(), [10, 10]);
                assert_eq!(s.ime_anchor(), Some(pending));
                s.edit(Edit::Undo);
            }
            s.render().unwrap();
            assert_eq!(s.editor(h).unwrap().text(), "Morning?");
            assert_eq!(s.editor(h).unwrap().selection_offsets(), [8, 7]);
            assert_eq!(s.ime_anchor(), Some(anchor));
            assert_eq!(s.accessible_text_boxes(h).unwrap(), boxes);
        }
    }
}

#[test]
fn replacement_cancel_deletes_once_and_restores_directed_selection() {
    for multi in [false, true] {
        for (value, range, expected) in [
            ("A😀文Z", [8, 1], "AZ"),
            ("A😀文Z", [1, 8], "AZ"),
            ("Blue", [3, 4], "Blu"),
            ("b", [0, 1], ""),
        ] {
            let (mut s, h) = replacement_field(multi, value);
            s.set_editor_selection(h, range[0], range[1]).unwrap();
            let seen = Rc::new(RefCell::new(Vec::new()));
            let out = seen.clone();
            s.on_edit_result(move |_, _, cmd, result| {
                if matches!(cmd, Edit::Cancel) {
                    out.borrow_mut().push(result)
                }
            });
            s.edit(Edit::Preedit("x".into(), None));
            s.edit(Edit::Preedit("e".into(), Some((1, 1))));
            assert!(s.cancel_composition_replacement());
            let start = range[0].min(range[1]);
            assert_eq!(s.editor(h).unwrap().selection_offsets(), [start, start]);
            assert_eq!(s.editor(h).unwrap().text(), expected);
            assert!(!s.editor(h).unwrap().composing());
            s.cancel_composition_replacement();
            assert_eq!(
                *seen.borrow(),
                [EditOutcome::Changed, EditOutcome::Unchanged]
            );
            s.edit(Edit::Undo);
            assert_eq!(s.editor(h).unwrap().text(), value);
            assert_eq!(s.editor(h).unwrap().selection_offsets(), range);
            s.edit(Edit::Redo);
            assert_eq!(s.editor(h).unwrap().text(), expected);
            assert_eq!(s.editor(h).unwrap().selection_offsets(), [start, start]);
        }
    }
}

#[test]
fn replacement_cancel_reconcile_accept_reject_and_correct() {
    for answer in ["ABC", "AC", "A!C"] {
        let (mut s, h) = replacement_field(false, "ABC");
        s.set_editor_controlled(h, true).unwrap();
        s.set_editor_selection(h, 2, 1).unwrap();
        s.edit(Edit::Preedit("x".into(), None));
        s.cancel_composition_replacement();
        assert_eq!(s.editor(h).unwrap().text(), "AC");
        s.reconcile_editor(h, answer).unwrap();
        assert_eq!(s.editor(h).unwrap().text(), answer);
        assert!(!s.editor(h).unwrap().composing());
        if answer == "ABC" {
            assert_eq!(s.editor(h).unwrap().selection_offsets(), [2, 1]);
            s.edit(Edit::Redo);
            assert_eq!(s.editor(h).unwrap().text(), "ABC");
        } else {
            s.edit(Edit::Undo);
            assert_eq!(s.editor(h).unwrap().text(), "ABC");
            assert_eq!(s.editor(h).unwrap().selection_offsets(), [2, 1]);
            s.reconcile_editor(h, "ABC").unwrap();
            s.edit(Edit::Redo);
            assert_eq!(s.editor(h).unwrap().text(), answer);
        }
    }
}

#[test]
fn replacement_cancel_excludes_passive_and_protected_paths() {
    for mode in [
        "password",
        "readonly",
        "start_veto",
        "commit_veto",
        "cancel",
        "blur",
        "empty",
        "caret",
        "absent",
        "set_value",
        "empty_commit",
    ] {
        let (mut s, h) = replacement_field(false, "ABC");
        if mode == "password" {
            s.set_password(h, true).unwrap();
        }
        if mode == "readonly" {
            s.set_editor_read_only(h, true).unwrap();
        }
        if mode == "start_veto" {
            s.on_composition_start(|_, _| true);
        }
        if mode == "commit_veto" {
            s.on_edit_preview(|_, _, cmd| matches!(cmd, Edit::Commit(_)));
        }
        s.set_editor_selection(h, 1, if mode == "caret" { 1 } else { 2 })
            .unwrap();
        if mode != "absent" {
            s.edit(Edit::Preedit("x".into(), None));
        }
        match mode {
            "empty" => {
                s.edit(Edit::Preedit(String::new(), None));
            }
            "empty_commit" => {
                s.edit(Edit::Commit(String::new()));
            }
            "cancel" => {
                s.edit(Edit::Cancel);
            }
            "blur" => {
                s.dispatch(Input::Blur);
                assert!(!s.cancel_composition_replacement());
                s.dispatch(Input::Focus(h));
            }
            "commit_veto" => {
                s.edit(Edit::Commit("q".into()));
            }
            "set_value" => {
                s.set_editor_value(h, "new").unwrap();
            }
            _ => {}
        }
        assert!(s.cancel_composition_replacement());
        assert!(!s.editor(h).unwrap().composing(), "{mode}");
        assert_eq!(
            s.editor(h).unwrap().text(),
            if mode == "set_value" { "new" } else { "ABC" },
            "{mode}"
        );
        if mode == "empty" {
            s.edit(Edit::Commit("q".into()));
            assert_eq!(s.editor(h).unwrap().text(), "AqC");
        }
    }
}

#[test]
fn backdrop_press_can_leave_the_active_modal_unfocused() {
    let mut s = Scene::new(320, 240, 1.).unwrap();
    s.set_pointer_tab_origin(true);
    let open = s.append(s.root(), at(0., 0., 60., 30.), panel()).unwrap();
    s.control(open, "Open", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(open));
    let root = s.modal_layer(open, Visual::Empty).unwrap();
    let bg = s.append(root, at(0., 0., 320., 240.), panel()).unwrap();
    s.control(bg, "", Role::Group).unwrap();
    s.set_pointer_click(bg, true).unwrap();
    let first = s.append(root, at(0., 0., 60., 30.), panel()).unwrap();
    let last = s.append(root, at(0., 40., 60., 30.), panel()).unwrap();
    s.control(first, "First", Role::Button).unwrap();
    s.control(last, "Last", Role::Button).unwrap();
    s.set_modal_backdrop(bg, true).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Down(200, 100));
    // Recompute layout to exercise modal focus reconciliation.
    s.resize(321, 240, 1.).unwrap();
    s.render().unwrap();
    assert_eq!(s.focused(), Some(first));
    assert_eq!(s.dispatch(Input::Up(200, 100)), Some(bg));
    s.set_modal_backdrop_within(bg, true).unwrap();
    let mouse = Contact {
        id: 1,
        device: PointerDevice::Mouse,
        phase: PointerPhase::Start,
        position: [200., 100.],
        pressure: None,
        tilt: None,
    };
    s.on_raw_input(|_, _| RawReply {
        prevent_default: true,
        ..Default::default()
    });
    assert!(s.preview_pointer(mouse, 0, Default::default()));
    s.render().unwrap();
    assert_eq!(s.focused(), Some(first));
    assert_eq!(s.captured(), None);
    s.clear_raw_input();
    for reverse in [false, true] {
        for outside in [true, false, false] {
            s.dispatch(Input::Down(200, 100));
            s.resize(320, 240, 1.).unwrap();
            s.render().unwrap();
            assert_eq!(s.focused(), None);
            assert_eq!(s.captured(), Some(bg));
            if outside {
                s.pointer_move(10, 10);
                assert_eq!(s.dispatch(Input::Up(10, 10)), None);
            } else {
                assert_eq!(s.dispatch(Input::Up(200, 100)), Some(bg));
            }
            s.resize(321, 240, 1.).unwrap();
            s.render().unwrap();
            assert_eq!(s.active_popup(), Some(root));
            assert_eq!(s.focused(), None);
            assert_eq!(s.captured(), None);
        }
        s.dispatch(Input::Tab(reverse));
        assert_eq!(s.focused(), Some(if reverse { last } else { first }));
        s.dispatch(Input::Tab(!reverse));
        assert_eq!(s.focused(), Some(if reverse { first } else { last }));
    }
    s.set_modal_restore_focus(root, false).unwrap();
    s.dispatch(Input::Down(200, 100));
    s.render().unwrap();
    assert_eq!(s.dispatch(Input::Up(200, 100)), Some(bg));
    s.remove(root).unwrap();
    s.render().unwrap();
    assert_eq!(s.focused(), None);
    assert_eq!(s.active_popup(), None);
}

#[test]
fn preedit_pointer_moves_display_selection_without_retargeting_commit() {
    for multi in [false, true] {
        for reverse in [false, true] {
            for draft in ["e", "文😀"] {
                let (mut s, h) = replacement_field(multi, "Blue");
                let original = if reverse { [4, 3] } else { [3, 4] };
                s.set_editor_selection(h, original[0], original[1]).unwrap();
                s.edit(Edit::Preedit(draft.into(), None));
                s.render().unwrap();
                let end = 3 + draft.len();
                s.dispatch(Input::Down(120, 15));
                let e = s.editor(h).unwrap();
                assert_eq!(e.preedit_offsets(), Some(([3, end], Some([end, end]))));
                assert_eq!(e.selection_offsets(), original);
                s.place_caret_at(2, 15, true);
                let e = s.editor(h).unwrap();
                assert_eq!(e.preedit_offsets(), Some(([3, end], Some([end, 0]))));
                assert_eq!(e.text(), "Blue");
                s.render().unwrap();
                assert_eq!(s.dispatch(Input::Up(120, 15)), Some(h));
                s.edit(Edit::Commit("e".into()));
                let e = s.editor(h).unwrap();
                assert_eq!(e.text(), "Blue");
                assert_eq!(e.selection_offsets(), [4, 4]);
                assert!(!e.composing());
            }
        }
    }
}

#[test]
fn preedit_pointer_update_replaces_display_cursor_and_preserves_history() {
    for cancel in [false, true] {
        let (mut s, h) = replacement_field(false, "A😀Z");
        s.set_editor_selection(h, 5, 1).unwrap();
        s.edit(Edit::Preedit("x".into(), Some((0, 1))));
        s.place_caret(2, false);
        s.place_caret(140, true);
        assert_eq!(
            s.editor(h).unwrap().preedit_offsets(),
            Some(([1, 2], Some([0, 3])))
        );
        s.edit(Edit::Preedit("xyz".into(), Some((3, 1))));
        assert_eq!(
            s.editor(h).unwrap().preedit_offsets(),
            Some(([1, 4], Some([4, 2])))
        );
        s.place_caret(140, false);
        assert_eq!(
            s.editor(h).unwrap().preedit_offsets(),
            Some(([1, 4], Some([5, 5])))
        );
        if cancel {
            assert!(s.cancel_composition_replacement());
        } else {
            s.edit(Edit::Commit("!".into()));
        }
        let output = if cancel { "AZ" } else { "A!Z" };
        assert_eq!(s.editor(h).unwrap().text(), output);
        s.edit(Edit::Undo);
        assert_eq!(s.editor(h).unwrap().text(), "A😀Z");
        assert_eq!(s.editor(h).unwrap().selection_offsets(), [5, 1]);
        s.edit(Edit::Redo);
        assert_eq!(s.editor(h).unwrap().text(), output);
    }
}

#[test]
fn preedit_pointer_inside_and_outside_preserves_insert_and_cancel_targets() {
    for mode in ["commit", "cancel", "explicit", "blur", "update"] {
        let (mut s, h) = replacement_field(false, "AZ");
        s.set_editor_selection(h, 1, 1).unwrap();
        s.edit(Edit::Preedit("abcdef".into(), None));
        s.render().unwrap();
        let mut inside = false;
        for x in 2..120 {
            s.place_caret_at(x, 15, false);
            let (span, selection) = s.editor(h).unwrap().preedit_offsets().unwrap();
            assert_eq!(span, [1, 7]);
            if selection == Some([4, 4]) {
                inside = true;
                break;
            }
        }
        assert!(inside);
        s.place_caret_at(2, 15, true);
        s.render().unwrap();
        assert_eq!(
            s.editor(h).unwrap().preedit_offsets(),
            Some(([1, 7], Some([4, 0])))
        );
        match mode {
            "commit" => {
                s.edit(Edit::Commit("b".into()));
            }
            "cancel" => {
                s.edit(Edit::Cancel);
            }
            "explicit" => {
                s.cancel_composition_replacement();
            }
            "blur" => {
                s.dispatch(Input::Blur);
            }
            _ => {
                s.edit(Edit::Preedit("q".into(), None));
                assert_eq!(s.editor(h).unwrap().preedit_offsets(), Some(([1, 2], None)));
                s.edit(Edit::Preedit(String::new(), None));
                s.edit(Edit::Commit("b".into()));
            }
        }
        let e = s.editor(h).unwrap();
        assert_eq!(e.preedit_offsets(), None);
        if matches!(mode, "commit" | "update") {
            assert_eq!(e.text(), "AbZ");
            assert_eq!(e.selection_offsets(), [2, 2]);
        } else {
            assert_eq!(e.text(), "AZ");
            assert_eq!(e.selection_offsets(), [1, 1]);
        }
    }
}

#[test]
fn composing_key_decision_is_once_per_edge_and_separate_from_propagation() {
    for mode in [
        "prevent", "stop", "off", "rewrite", "redirect", "release", "arrow", "explicit", "legacy",
    ] {
        let (mut s, h) = replacement_field(false, "Blue");
        let other = s
            .append(s.root(), at(2., 55., 150., 40.), Visual::Empty)
            .unwrap();
        s.text_field(other, "Other", "Z").unwrap();
        s.render().unwrap();
        s.set_editor_selection(h, 3, 4).unwrap();
        let key = if mode == "arrow" {
            "ArrowRight"
        } else {
            "Escape"
        };
        let edge = KeyInput {
            key: key.into(),
            pressed: mode != "release",
            ..Default::default()
        };
        s.set_composing_key_preview(mode != "off");
        let count = Rc::new(std::cell::Cell::new(0));
        let events = count.clone();
        s.on_raw_input(move |scene, raw| {
            if let RawInput::Key { target, code, .. } = raw {
                assert_eq!(*target, h);
                assert_eq!(code.as_deref(), Some(key));
                assert!(scene.editor(h).unwrap().composing());
                events.set(events.get() + 1);
            }
            RawReply {
                prevent_default: matches!(mode, "prevent" | "explicit" | "legacy"),
                ..Default::default()
            }
        });
        s.on_key(h, |_, _| {
            panic!("ordinary handlers must not receive composing keys")
        })
        .unwrap();
        assert_eq!(s.route_composing_key(&edge, Some(key)), None);
        s.edit(Edit::Preedit("x".into(), None));
        if mode == "rewrite" {
            s.on_key_value_requests(|_, _| vec!["new".into()]);
        }
        if mode == "legacy" {
            assert!(!s.route_physical_key(&edge, Some(key)));
            assert!(s.editor(h).unwrap().composing());
            assert_eq!(count.get(), 1);
            continue;
        }
        let original = s.focused();
        let prevented = s.route_composing_key(&edge, Some(key)).unwrap();
        assert_eq!(prevented, matches!(mode, "prevent" | "explicit"));
        assert_eq!(count.get(), usize::from(mode != "off"));
        if mode == "redirect" {
            s.dispatch(Input::Focus(other));
            s.edit(Edit::Preedit("q".into(), None));
        }
        if !prevented
            && edge.pressed
            && key == "Escape"
            && s.focused() == original
            && s.editor(h).unwrap().composing()
        {
            s.edit(Edit::Cancel);
        }
        if mode == "redirect" {
            assert!(s.editor(other).unwrap().composing());
        }
        assert_eq!(
            s.editor(h).unwrap().composing(),
            matches!(mode, "prevent" | "explicit" | "release" | "arrow"),
            "{mode}"
        );
        if mode == "explicit" {
            assert!(s.cancel_composition_replacement());
        }
        assert_eq!(
            s.editor(h).unwrap().text(),
            match mode {
                "explicit" => "Blu",
                "rewrite" => "new",
                _ => "Blue",
            }
        );
    }
}

#[test]
fn canceled_mouse_start_changes_only_the_navigation_source() {
    use InputModality::{Keyboard, Pointer};
    use PointerDevice::{Mouse, Pen, Touch};
    use PointerPhase::{Cancel, End, Move, Start};
    let mut s = Scene::new(160, 60, 1.).unwrap();
    let h = s.append(s.root(), at(0., 0., 60., 40.), panel()).unwrap();
    s.control(h, "Action", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let log = seen.clone();
    s.on_raw_input(move |scene, ev| {
        if let RawInput::Pointer { contact, .. } = ev {
            log.borrow_mut().push(scene.last_input_modality());
            return RawReply {
                prevent_default: contact.id != 5,
                capture: None,
            };
        }
        RawReply::default()
    });
    let sample = |id, device, phase| Contact {
        id,
        device,
        phase,
        position: [10., 10.],
        pressure: None,
        tilt: None,
    };
    for (id, device, phase, button) in [
        (1, Mouse, Move, -1),
        (1, Mouse, Start, 2),
        (1, Mouse, End, 2),
        (2, Touch, Start, 0),
        (3, Touch, Start, 0),
        (2, Touch, Cancel, 0),
        (3, Touch, End, 0),
        (4, Pen, Start, 0),
        (4, Pen, Cancel, 0),
        (5, Mouse, Start, 0),
        (5, Mouse, End, 0),
    ] {
        assert_eq!(
            s.preview_pointer(sample(id, device, phase), button, Default::default()),
            id != 5
        );
        assert_eq!(s.last_input_modality(), Some(Keyboard));
        assert_eq!(s.style_pressed_node(), None);
    }
    seen.borrow_mut().clear();
    assert!(s.preview_pointer(
        sample(1, Mouse, Start),
        0,
        ActivationModifiers {
            shift: true,
            ..Default::default()
        }
    ));
    assert_eq!(&*seen.borrow(), &[Some(Keyboard)]);
    assert_eq!(s.last_input_modality(), Some(Pointer));
    assert_eq!(s.focused(), Some(h));
    assert!(s.control_state(h).unwrap().focus_visible);
    assert_eq!(s.style_pressed_node(), Some(h));
    assert_eq!(s.pressed_node(), None);
    assert_eq!(s.captured(), None);
    assert_eq!(s.pointer_capture(1), None);
    assert!(s.preview_pointer(sample(1, Mouse, Cancel), 0, Default::default()));
    assert_eq!(s.style_pressed_node(), None);
    assert_eq!(seen.borrow().len(), 2);
    for key in ["Shift", "ArrowRight"] {
        s.route_key(&KeyInput {
            key: key.into(),
            pressed: true,
            ..Default::default()
        });
        assert_eq!(
            s.last_input_modality(),
            Some(if key == "Shift" { Pointer } else { Keyboard })
        );
    }
}

#[cfg(feature = "text-input")]
#[test]
fn canceled_mouse_start_allows_host_write_and_focus_redirect() {
    use PointerPhase::{End, Start};
    let mut s = Scene::new(180, 60, 1.).unwrap();
    let field = s.append(s.root(), at(0., 0., 70., 40.), panel()).unwrap();
    let button = s.append(s.root(), at(80., 0., 60., 40.), panel()).unwrap();
    s.text_field(field, "Field", "a").unwrap();
    s.control(button, "Action", Role::Button).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    let pending = Rc::new(RefCell::new(None));
    let out = pending.clone();
    s.on_raw_input(move |scene, ev| {
        if let RawInput::Pointer {
            contact: Contact { phase: Start, .. },
            ..
        } = ev
        {
            assert_eq!(scene.focused(), Some(field));
            *out.borrow_mut() = Some(("b", button));
            return RawReply {
                prevent_default: true,
                capture: Some(Some(field)),
            };
        }
        RawReply::default()
    });
    let mouse = Contact {
        id: 1,
        device: PointerDevice::Mouse,
        phase: Start,
        position: [90., 10.],
        pressure: None,
        tilt: None,
    };
    assert!(s.preview_pointer(mouse, 0, Default::default()));
    assert_eq!(s.pointer_capture(1), Some(field));
    assert_eq!(s.focused(), Some(field));
    // The host applies synchronous listener requests after releasing &Scene.
    let (text, target) = pending.borrow_mut().take().unwrap();
    s.set_editor_value(field, text).unwrap();
    s.focus_preserving_modality(field).unwrap();
    assert!(!s.control_state(field).unwrap().focus_visible);
    s.focus_preserving_modality(target).unwrap();
    assert_eq!(s.focused(), Some(button));
    assert!(!s.control_state(button).unwrap().focus_visible);
    assert_eq!(s.editor(field).unwrap().text(), "b");
    assert!(!s.preview_pointer(
        Contact {
            phase: End,
            ..mouse
        },
        0,
        Default::default()
    ));
    assert_eq!(s.pointer_capture(1), None);
    assert_eq!(s.style_pressed_node(), None);
    assert_eq!(s.last_input_modality(), Some(InputModality::Pointer));
}

#[test]
fn focus_transfer_commits_once_before_focus_without_input() {
    for mode in [
        "same",
        "different",
        "rejected",
        "redirect",
        "write",
        "remove",
        "undo",
        "pointer_selection",
    ] {
        let (mut s, h) = replacement_field(false, "Blue");
        let other = s
            .append(s.root(), at(2., 60., 150., 40.), Visual::Empty)
            .unwrap();
        s.control(other, "After", Role::Button).unwrap();
        s.render().unwrap();
        s.set_editor_controlled(h, mode == "rejected").unwrap();
        s.set_editor_selection(h, 4, 3).unwrap();
        let draft = if mode == "same" { "e" } else { "😀" };
        let expected = if mode == "same" { "Blue" } else { "Blu😀" };
        s.edit(Edit::Preedit(draft.into(), None));
        if mode == "pointer_selection" {
            s.place_caret(140, false);
            s.place_caret(2, true);
        }
        let seen = Rc::new(std::cell::Cell::new(0));
        let calls = seen.clone();
        s.on_composition_focus_transfer(move |scene, target, text, changed, prior| {
            assert_eq!(target, h);
            assert_eq!(scene.focused(), Some(h));
            let e = scene.editor(h).unwrap();
            assert_eq!(e.text(), expected);
            assert!(!e.composing());
            assert_eq!((text, changed, prior), (draft, mode != "same", "Blue"));
            if mode == "pointer_selection" {
                assert_eq!(e.selection_offsets(), [7, 0]);
            }
            calls.set(calls.get() + 1);
        });
        s.on_edit_preview(|_, _, _| panic!("no extra beforeinput"));
        s.on_edit_result(|_, _, _, _| panic!("no extra input"));
        if mode == "different" {
            s.focus_preserving_modality(other).unwrap();
        } else {
            s.dispatch(Input::Focus(other));
        }
        assert_eq!(s.focused(), Some(other));
        assert_eq!(seen.get(), 1);
        s.clear_edit_preview();
        s.clear_edit_result();
        match mode {
            "rejected" => {
                s.reconcile_editor(h, "Blue").unwrap();
                assert_eq!(s.editor(h).unwrap().selection_offsets(), [4, 3]);
            }
            "write" => {
                s.set_editor_value(h, "written").unwrap();
                assert_eq!(s.editor(h).unwrap().text(), "written");
            }
            "remove" => {
                s.remove(h).unwrap();
                assert!(s.editor(h).is_none());
            }
            "redirect" => {
                s.dispatch(Input::Focus(h));
                assert_eq!(s.focused(), Some(h));
            }
            "undo" => {
                s.dispatch(Input::Focus(h));
                s.edit(Edit::Undo);
                assert_eq!(s.editor(h).unwrap().text(), "Blue");
                assert_eq!(s.editor(h).unwrap().selection_offsets(), [4, 3]);
                s.edit(Edit::Redo);
                assert_eq!(s.editor(h).unwrap().text(), expected);
            }
            _ => {}
        }
        assert_eq!(seen.get(), 1);
    }
}

#[test]
fn focus_transfer_excludes_pointer_blur_cancel_and_invalid_targets() {
    for mode in [
        "default", "off", "password", "blur", "clear", "pointer", "click", "tab", "cancel", "veto",
        "same", "invalid", "removed",
    ] {
        let (mut s, h) = replacement_field(false, "b");
        let other = s
            .append(s.root(), at(2., 60., 150., 40.), Visual::Empty)
            .unwrap();
        if mode != "invalid" {
            s.control(other, "After", Role::Button).unwrap();
        }
        s.render().unwrap();
        if mode == "password" {
            s.set_password(h, true).unwrap();
        }
        if mode == "veto" {
            s.on_composition_start(|_, _| true);
        }
        s.set_editor_selection(h, 1, 1).unwrap();
        s.edit(Edit::Preedit("l".into(), None));
        if mode != "default" {
            s.on_composition_focus_transfer(|_, _, _, _, _| panic!("unexpected transfer"));
        }
        if mode == "off" {
            s.clear_composition_focus_transfer();
        }
        match mode {
            "blur" => {
                s.dispatch(Input::Blur);
            }
            "clear" => {
                s.blur_if_focused(h).unwrap();
            }
            "pointer" => {
                s.dispatch(Input::Down(20, 70));
                assert_eq!(s.focused(), Some(other));
            }
            "click" => {
                s.dispatch(Input::Click(other));
            }
            "tab" => {
                s.dispatch(Input::Tab(false));
            }
            "same" => {
                s.dispatch(Input::Focus(h));
                s.focus_preserving_modality(h).unwrap();
            }
            "invalid" => {
                s.dispatch(Input::Focus(other));
                assert!(s.focus_preserving_modality(other).is_err());
            }
            "removed" => {
                s.remove(other).unwrap();
                assert!(s.focus_preserving_modality(other).is_err());
            }
            _ => {
                if mode == "cancel" {
                    s.cancel_composition_replacement();
                }
                s.dispatch(Input::Focus(other));
            }
        }
        let e = s.editor(h).unwrap();
        assert_eq!(e.text(), "b", "{mode}");
        assert_eq!(
            e.composing(),
            matches!(mode, "same" | "invalid" | "removed"),
            "{mode}"
        );
    }
}

#[test]
fn focus_transfer_inserts_draft_before_moving_to_another_editor() {
    for (prior, draft, expected) in [("", "b", "b"), ("b", "l", "bl")] {
        let (mut s, h) = replacement_field(false, prior);
        let next = s
            .append(s.root(), at(2., 60., 150., 40.), Visual::Empty)
            .unwrap();
        s.text_field(next, "Next", "other").unwrap();
        s.render().unwrap();
        s.set_editor_selection(h, prior.len(), prior.len()).unwrap();
        s.edit(Edit::Preedit(draft.into(), None));
        let log = Rc::new(RefCell::new(Vec::new()));
        let seen = log.clone();
        s.on_composition_focus_transfer(move |scene, target, text, changed, old| {
            assert_eq!(scene.focused(), Some(h));
            assert_eq!(target, h);
            assert_eq!((text, changed, old), (draft, true, prior));
            let editor = scene.editor(h).unwrap();
            assert_eq!(editor.text(), expected);
            assert_eq!(editor.selection_offsets(), [expected.len(); 2]);
            seen.borrow_mut().push(target);
        });
        s.dispatch(Input::Focus(next));
        assert_eq!(s.focused(), Some(next));
        assert_eq!(s.editor(next).unwrap().text(), "other");
        s.dispatch(Input::Focus(h));
        s.edit(Edit::Undo);
        assert_eq!(s.editor(h).unwrap().text(), prior);
        assert_eq!(*log.borrow(), [h]);
    }
}

#[test]
fn before_focus_settles_once_and_rechecks_the_outer_target() {
    for mode in [
        "redirect", "refocus", "disabled", "removed", "write", "reject",
    ] {
        let (mut s, h) = replacement_field(false, "b");
        let after = s
            .append(s.root(), at(2., 55., 72., 35.), Visual::Empty)
            .unwrap();
        let inner = s
            .append(s.root(), at(90., 55., 72., 35.), Visual::Empty)
            .unwrap();
        s.control(after, "After", Role::Button).unwrap();
        s.control(inner, "Final", Role::Button).unwrap();
        s.set_editor_controlled(h, mode == "reject").unwrap();
        s.set_editor_selection(h, 1, 1).unwrap();
        s.edit(Edit::Preedit("l".into(), None));
        let requests = Rc::new(RefCell::new(Vec::new()));
        let queue = requests.clone();
        s.on_composition_focus_transfer(move |scene, owner, text, changed, prior| {
            assert_eq!(scene.focused(), Some(owner));
            assert_eq!(scene.editor(owner).unwrap().text(), "bl");
            assert_eq!((text, changed, prior), ("l", true, "b"));
            queue
                .borrow_mut()
                .push(if mode == "refocus" { h } else { inner });
        });
        assert!(s.finish_composition_before_focus(after));
        assert_eq!(s.focused(), Some(h));
        assert!(!s.finish_composition_before_focus(after));
        let nested = requests.borrow_mut().pop().unwrap();
        if mode == "write" {
            s.set_editor_value(h, "q").unwrap();
        }
        if mode == "reject" {
            s.reconcile_editor(h, "b").unwrap();
        }
        assert!(!s.finish_composition_before_focus(nested));
        s.focus_preserving_modality(nested).unwrap();
        assert_eq!(s.focused(), Some(nested));
        if mode == "disabled" {
            s.set_disabled(after, true).unwrap();
        }
        if mode == "removed" {
            s.remove(after).unwrap();
        }
        let invalid = matches!(mode, "disabled" | "removed");
        assert_eq!(s.focus_preserving_modality(after).is_err(), invalid);
        assert_eq!(s.focused(), Some(if invalid { inner } else { after }));
        assert!(requests.borrow().is_empty());
        assert_eq!(
            s.editor(h).unwrap().text(),
            match mode {
                "write" => "q",
                "reject" => "b",
                _ => "bl",
            }
        );
    }
}

#[test]
fn before_focus_skips_ineligible_or_unarmed_transfers() {
    for mode in [
        "same",
        "disabled",
        "removed",
        "foreign",
        "nonfocusable",
        "password",
        "unregistered",
        "cancel",
        "empty",
    ] {
        let (mut s, h) = replacement_field(false, "b");
        let foreign = Scene::new(80, 80, 1.).unwrap();
        let other = s
            .append(s.root(), at(2., 55., 80., 35.), Visual::Empty)
            .unwrap();
        if mode != "nonfocusable" {
            s.control(other, "After", Role::Button).unwrap();
        }
        if mode == "password" {
            s.set_password(h, true).unwrap();
        }
        s.set_editor_selection(h, 1, 1).unwrap();
        s.edit(Edit::Preedit("l".into(), None));
        if mode != "unregistered" {
            s.on_composition_focus_transfer(|_, _, _, _, _| panic!("invalid transfer"));
        }
        let target = match mode {
            "same" => h,
            "foreign" => foreign.root(),
            "removed" => {
                s.remove(other).unwrap();
                other
            }
            "disabled" => {
                s.set_disabled(other, true).unwrap();
                other
            }
            "cancel" => {
                s.cancel_composition_replacement();
                other
            }
            "empty" => {
                s.edit(Edit::Preedit(String::new(), None));
                other
            }
            _ => other,
        };
        assert!(!s.finish_composition_before_focus(target), "{mode}");
        assert_eq!(s.focused(), Some(h));
        let e = s.editor(h).unwrap();
        assert_eq!(e.text(), "b");
        assert_eq!(e.composing(), !matches!(mode, "cancel" | "empty"));
    }
}

#[test]
fn composing_key_route_keeps_the_original_editor_and_allows_nested_focus() {
    for remove in [false, true] {
        let (mut s, h) = replacement_field(false, "b");
        let after = s
            .append(s.root(), at(2., 55., 150., 40.), Visual::Empty)
            .unwrap();
        s.text_field(after, "After", "Z").unwrap();
        s.render().unwrap();
        s.set_editor_selection(h, 0, 1).unwrap();
        s.edit(Edit::Preedit("x".into(), None));
        let edge = KeyInput {
            key: "Escape".into(),
            pressed: true,
            ..Default::default()
        };
        let calls = Rc::new(RefCell::new(Vec::new()));
        let log = calls.clone();
        s.on_raw_input(move |_, raw| {
            if matches!(raw, RawInput::Key { .. }) {
                log.borrow_mut().push("raw");
            }
            RawReply::default()
        });
        let log = calls.clone();
        s.on_composition_focus_transfer(move |scene, owner, _, _, _| {
            assert_eq!(scene.focused(), Some(h));
            assert_eq!(owner, h);
            log.borrow_mut().push("end");
        });
        let log = calls.clone();
        s.on_key_value_requests(move |_, owner| {
            assert_eq!(owner, h);
            log.borrow_mut().push("writes");
            vec!["q".into(), "last".into()]
        });
        let log = calls.clone();
        s.on_composing_key_route(move |scene, owner, key, code| {
            assert_eq!(
                (owner, key.key.as_str(), code),
                (h, "Escape", Some("Escape"))
            );
            log.borrow_mut().push("inner");
            assert!(scene.finish_composition_before_focus(after));
            scene.focus_preserving_modality(after).unwrap();
            assert_eq!(scene.editor(h).unwrap().text(), "x");
            log.borrow_mut().push("outer");
            if remove {
                scene.remove(h).unwrap();
            }
            assert!(!scene.route_physical_key(key, code));
            remove
        });
        assert_eq!(s.route_composing_key(&edge, None), Some(false));
        assert!(calls.borrow().is_empty());
        s.set_composing_key_preview(true);
        assert_eq!(s.route_composing_key(&edge, Some("Escape")), Some(remove));
        assert_eq!(s.focused(), Some(after));
        assert_eq!(s.editor(after).unwrap().text(), "Z");
        if remove {
            assert_eq!(*calls.borrow(), ["inner", "end", "outer"]);
        } else {
            assert_eq!(*calls.borrow(), ["inner", "end", "outer", "writes"]);
            assert_eq!(s.editor(h).unwrap().text(), "last");
        }
    }
}

#[test]
fn composing_key_route_can_replace_and_clear_itself() {
    let (mut s, _) = replacement_field(false, "b");
    s.set_composing_key_preview(true);
    s.edit(Edit::Preedit("x".into(), None));
    let edge = KeyInput {
        key: "ArrowRight".into(),
        ..Default::default()
    };
    let calls = Rc::new(RefCell::new(Vec::new()));
    let log = calls.clone();
    s.on_raw_input(move |_, _| {
        log.borrow_mut().push("raw");
        RawReply::default()
    });
    let log = calls.clone();
    s.on_composing_key_route(move |scene, _, _, _| {
        log.borrow_mut().push("first");
        let second = log.clone();
        scene.on_composing_key_route(move |scene, _, _, _| {
            second.borrow_mut().push("second");
            scene.clear_composing_key_route();
            true
        });
        false
    });
    for expected in [false, true, false] {
        assert_eq!(s.route_composing_key(&edge, None), Some(expected));
    }
    assert_eq!(*calls.borrow(), ["first", "second", "raw"]);
}

#[test]
fn delayed_focus_settles_only_an_eligible_live_composition() {
    for mode in [
        "withdraw", "disable", "cancel", "explicit", "empty", "replace", "blur", "unhook",
        "reject", "accept",
    ] {
        let (mut s, h) = replacement_field(false, "AB");
        let to = s
            .append(s.root(), at(2., 60., 150., 40.), Visual::Empty)
            .unwrap();
        s.control(to, "After", Role::Button).unwrap();
        s.render().unwrap();
        s.set_editor_controlled(h, true).unwrap();
        s.set_editor_selection(h, 2, 2).unwrap();
        s.edit(Edit::Type("C".into()));
        s.reconcile_editor(h, "ABC").unwrap();
        s.set_editor_selection(h, 2, 1).unwrap();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let out = seen.clone();
        s.on_composition_focus_transfer(move |s, target, text, changed, old| {
            assert_eq!(s.focused(), Some(h));
            assert_eq!(target, h);
            assert_eq!(old, "ABC");
            assert!(changed);
            out.borrow_mut().push(text.to_owned());
        });
        s.edit(Edit::Preedit("x".into(), None));
        for _ in 0..3 {
            assert!(!s.finish_composition_before_focus(h));
            s.dispatch(Input::Focus(h));
            s.render().unwrap();
            assert_eq!(s.editor(h).unwrap().display_text(), "AxC");
            assert_eq!(s.editor(h).unwrap().selection_offsets(), [2, 1]);
            assert!(seen.borrow().is_empty());
        }
        match mode {
            "withdraw" => continue,
            "disable" => {
                s.set_disabled(to, true).unwrap();
            }
            "cancel" => {
                s.edit(Edit::Cancel);
            }
            "explicit" => {
                s.cancel_composition_replacement();
            }
            "empty" => {
                s.edit(Edit::Preedit(String::new(), None));
                s.edit(Edit::Commit("v".into()));
            }
            "replace" => {
                s.set_editor_value(h, "replaced").unwrap();
            }
            "blur" => {
                s.dispatch(Input::Blur);
            }
            "unhook" => s.clear_composition_focus_transfer(),
            _ => {
                s.edit(Edit::Preedit("yz".into(), None));
            }
        }
        let transferred = matches!(mode, "reject" | "accept");
        assert_eq!(s.finish_composition_before_focus(to), transferred, "{mode}");
        if mode == "disable" {
            assert!(s.focus_preserving_modality(to).is_err());
            assert_eq!(s.editor(h).unwrap().display_text(), "AxC");
            continue;
        }
        if transferred {
            assert_eq!(&*seen.borrow(), &["yz"]);
            s.reconcile_editor(h, if mode == "reject" { "ABC" } else { "AyzC" })
                .unwrap();
        }
        assert!(!s.finish_composition_before_focus(to));
        s.focus_preserving_modality(to).unwrap();
        assert_eq!(seen.borrow().len(), usize::from(transferred));
        let expected = match mode {
            "explicit" => "AC",
            "empty" => "AvC",
            "replace" => "replaced",
            "accept" => "AyzC",
            _ => "ABC",
        };
        assert_eq!(s.editor(h).unwrap().text(), expected, "{mode}");
        if transferred {
            s.dispatch(Input::Focus(h));
            if mode == "reject" {
                assert_eq!(s.editor(h).unwrap().selection_offsets(), [2, 1]);
            }
            s.edit(Edit::Undo);
            let undo = if mode == "reject" { "AB" } else { "ABC" };
            assert_eq!(s.editor(h).unwrap().text(), undo);
            s.reconcile_editor(h, undo).unwrap();
            s.edit(Edit::Redo);
            assert_eq!(s.editor(h).unwrap().text(), expected);
        }
    }
}

#[test]
fn controlled_tabs_delegate_navigation_and_preserve_selection() {
    fn rect(w: f32) -> Style {
        Style {
            size: Size {
                width: length(w),
                height: length(32.),
            },
            ..Default::default()
        }
    }

    for vertical in [false, true] {
        let mut s = Scene::new(360, 180, 1.).unwrap();
        let list = s.append(s.root(), rect(300.), Visual::Empty).unwrap();
        s.control(list, "Tabs", Role::TabList).unwrap();
        s.set_orientation_vertical(list, vertical).unwrap();
        let [one, two, three] = [
            ("One", Role::Tab(true)),
            ("Two", Role::Tab(false)),
            ("Three", Role::TabUnspecified),
        ]
        .map(|(label, role)| {
            let h = s.append(list, rect(80.), Visual::Empty).unwrap();
            s.control(h, label, role).unwrap();
            h
        });
        s.set_disabled(three, true).unwrap();
        s.set_tab_stop(two, false).unwrap();
        s.render().unwrap();
        assert_eq!(s.orientation_vertical(list), Some(vertical));
        s.dispatch(Input::Tab(false));
        assert_eq!(s.focused(), Some(one));
        let key = |k: &str| KeyInput {
            key: k.into(),
            pressed: true,
            ..Default::default()
        };
        for k in [
            "ArrowLeft",
            "ArrowRight",
            "ArrowUp",
            "ArrowDown",
            "Home",
            "End",
        ] {
            assert!(!s.route_key(&key(k)));
            assert_eq!(s.button_key(&key(k)), None);
            assert_eq!(s.focused(), Some(one));
        }
        let next = if vertical { "ArrowDown" } else { "ArrowRight" };
        s.on_key(list, move |h, e| h == one && e.key == next)
            .unwrap();
        assert!(s.route_key(&key(next)));
        assert_eq!(s.focused(), Some(one));
        s.focus_preserving_modality(two).unwrap();
        assert!(s.focus_preserving_modality(three).is_err());
        assert_eq!(s.focused(), Some(two));
        assert_eq!(s.dispatch(Input::Click(three)), None);
        assert_eq!(s.dispatch(Input::Activate), Some(two));
        assert_eq!(s.semantics(one).unwrap().1, &Role::Tab(true));
        assert_eq!(s.semantics(two).unwrap().1, &Role::Tab(false));
        assert_eq!(s.semantics(three).unwrap().1, &Role::TabUnspecified);
        s.set_tab_stop(one, false).unwrap();
        s.set_tab_stop(two, true).unwrap();
        s.dispatch(Input::Tab(true));
        assert_eq!(s.focused(), Some(two));
    }
}
