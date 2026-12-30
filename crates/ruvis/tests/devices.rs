#![cfg(feature = "ui")]
use ruvis::ui::{taffy::prelude::*, *};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};
fn node(s: &mut Scene, y: f32, v: Visual) -> Handle {
    s.append(
        s.root(),
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: length(0.),
                top: length(y),
                right: auto(),
                bottom: auto(),
            },
            size: Size {
                width: length(180.),
                height: length(32.),
            },
            ..Default::default()
        },
        v,
    )
    .unwrap()
}
fn button(s: &mut Scene, y: f32) -> Handle {
    let h = node(s, y, Visual::Panel(Ink::Rgb(0xeeeeee), 0.));
    s.control(h, "Test", Role::Button).unwrap();
    h
}
#[test]
fn clipboard_roundtrips_and_failed_writes_are_atomic() {
    let mut c = MemoryClipboard::default();
    for v in [
        Transfer::Text("text 中文".into()),
        Transfer::Files(vec!["a b".into()]),
        Transfer::Image(1, 1, vec![1, 2, 3, 4].into()),
        Transfer::Custom("app/shape".into(), vec![5].into()),
    ] {
        c.write(v.clone()).unwrap();
        assert!(
            c.write(Transfer::Image(u32::MAX, u32::MAX, vec![0].into()))
                .is_err()
        );
        assert_eq!(c.read(v.format()).unwrap(), v);
    }
    assert!(c.read("text/plain").is_err());
}
#[test]
fn contact_capture_and_loss() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    let log = Rc::new(RefCell::new(Vec::new()));
    let a = log.clone();
    s.on_contact(h, move |c| a.borrow_mut().push((c.id, c.phase)))
        .unwrap();
    s.render().unwrap();
    let mut c = Contact {
        id: 1,
        device: PointerDevice::Pen,
        position: [8.5, 9.],
        phase: PointerPhase::Start,
        pressure: Some(0.3),
        tilt: Some([70., -21.]),
    };
    s.dispatch_contact(c).unwrap();
    assert!(s.dispatch_contact(c).is_err());
    s.dispatch_contact(Contact {
        id: 2,
        device: PointerDevice::Touch,
        ..c
    })
    .unwrap();
    c.phase = PointerPhase::Move;
    c.position = [250., 110.];
    s.dispatch_contact(c).unwrap();
    assert_eq!(s.contact(1), Some(c));
    c.phase = PointerPhase::End;
    s.dispatch_contact(c).unwrap();
    s.dispatch(Input::Blur);
    assert_eq!(log.borrow().len(), 5);
    assert_eq!(log.borrow()[4], (2, PointerPhase::Cancel));
    assert!(s.contact(2).is_none());
    c.phase = PointerPhase::Start;
    c.pressure = Some(f32::NAN);
    assert!(s.dispatch_contact(c).is_err());
}
#[test]
fn primary_touch_click_and_cursor() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    s.set_cursor(s.root(), Some(Cursor::Text)).unwrap();
    s.pointer_move(10, 10);
    assert_eq!(s.cursor(), Cursor::Text);
    assert!(
        s.set_cursor(
            h,
            Some(Cursor::Custom {
                width: 2,
                height: 1,
                rgba: vec![0; 8].into(),
                hotspot: [2, 0]
            })
        )
        .is_err()
    );
    let c = Contact {
        id: 9,
        device: PointerDevice::Touch,
        position: [10., 10.],
        phase: PointerPhase::Start,
        pressure: None,
        tilt: None,
    };
    s.dispatch_contact(c).unwrap();
    assert_eq!(
        s.dispatch_contact(Contact {
            phase: PointerPhase::End,
            ..c
        })
        .unwrap(),
        Some(h)
    );
}
#[test]
fn shortcuts_respect_scope_repeat_and_ime() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = node(&mut s, 0., Visual::Empty);
    s.text_field(h, "Field", "").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let log = Rc::new(RefCell::new(Vec::new()));
    for (scope, key) in [
        (h, KeyMatch::Physical("KeyQ".into())),
        (s.root(), KeyMatch::Logical("a".into())),
    ] {
        let a = log.clone();
        s.on_shortcut(
            scope,
            Shortcut {
                key,
                ctrl: true,
                alt: false,
                shift: false,
                meta: false,
                repeat: false,
            },
            move |_| a.borrow_mut().push(scope),
        )
        .unwrap()
    }
    let mut e = KeyInput {
        key: "A".into(),
        pressed: true,
        ctrl: true,
        ..Default::default()
    };
    assert!(s.route_physical_key(&e, Some("KeyQ")));
    e.repeat = true;
    assert!(s.route_physical_key(&e, Some("KeyQ")));
    e.repeat = false;
    assert!(s.route_key(&e));
    assert_eq!(*log.borrow(), [h, s.root()]);
    s.edit(Edit::Preedit("拼".into(), None));
    assert!(!s.route_key(&e));
    assert!(s.set_editor_selection(h, 0, 0).is_err());
}
#[test]
fn drag_across_scenes_and_cancel() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    let mut t = Scene::new(200, 100, 1.).unwrap();
    let k = button(&mut t, 0.);
    t.render().unwrap();
    let o = DragOffer::new(
        Transfer::Text("Data".into()),
        Some(Transfer::Image(1, 1, vec![1; 4].into())),
    )
    .unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let a = log.clone();
    t.on_drop(k, move |p, _, d| {
        a.borrow_mut().push(p);
        matches!(d, Transfer::Text(_))
    })
    .unwrap();
    s.set_drag_source(h, Some(o.clone())).unwrap();
    s.dispatch(Input::Down(4, 4));
    s.pointer_move(6, 4);
    assert!(s.drag_offer().is_none());
    s.pointer_move(13, 4);
    assert_eq!(s.drag_offer(), Some(&o));
    assert_eq!(s.cursor(), Cursor::Grabbing);
    assert!(t.drag_over(&o, [3, 4]));
    assert!(!t.drag_over(&o, [2, 70]));
    assert!(t.drop_offer(&o, [20, 20]));
    assert_eq!(
        *log.borrow(),
        [
            DropPhase::Enter,
            DropPhase::Leave,
            DropPhase::Enter,
            DropPhase::Drop
        ]
    );
    s.cancel_drag();
    assert_eq!(s.dispatch(Input::Up(13, 4)), None);
    t.set_disabled(k, true).unwrap();
    assert!(!t.drop_offer(&o, [4, 4]));
    s.dispatch(Input::Down(4, 4));
    s.pointer_move(13, 4);
    s.remove(h).unwrap();
    assert!(s.drag_offer().is_none());
}
#[test]
fn unicode_selection_and_accessible_offsets() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = node(&mut s, 0., Visual::Empty);
    s.text_field(h, "Field", "a\u{301}中文").unwrap();
    s.set_editor_selection(h, 6, 0).unwrap();
    assert_eq!(s.editor(h).unwrap().selected(), "a\u{301}中");
    assert!(s.set_editor_selection(h, 1, 0).is_err());
    assert_eq!(s.editor(h).unwrap().selection_offsets(), [6, 0]);
    s.announce("Saved", false);
    s.announce("Saved", true);
    assert_eq!(s.announcement(), Some(("Saved", true, 2)));
}
#[test]
fn plain_selection_at_two_scales() {
    for scale in [1., 2.] {
        let mut s = Scene::new(400, 200, scale).unwrap();
        let label = |v: &str| Visual::Text(v.into(), 16., 400, Ink::Rgb(0));
        let a = node(&mut s, 0., label("hello world"));
        let b = node(&mut s, 36., label("中文"));
        s.set_selectable(a, true).unwrap();
        s.set_selectable(b, true).unwrap();
        s.render().unwrap();
        let before = s.pixels().to_vec();
        s.select_text((b, 3), (a, 6)).unwrap();
        assert_eq!(s.selected_text("\n"), "world\n中");
        s.render().unwrap();
        assert_ne!(before, s.pixels());
        s.clear_text_selection();
        s.render().unwrap();
        assert_eq!(before, s.pixels());
        let x = (9. * scale) as i32;
        for i in 0..3 {
            s.dispatch(Input::Down(x, x));
            s.dispatch(Input::Up(x, x));
            if i == 1 {
                assert_eq!(s.selected_text(""), "hello")
            }
        }
        assert_eq!(s.selected_text(""), "hello world");
        s.remove(a).unwrap();
        assert_eq!(s.selected_text(""), "");
    }
}
#[test]
fn held_grid_drag_scrolls_both_axes_and_stops() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(200.),
                    height: length(100.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.virtual_grid(
        h,
        "Grid",
        VirtualGrid::new(1000, 100, 20., 50.).unwrap(),
        |_| "cell".into(),
    )
    .unwrap();
    s.render().unwrap();
    let now = Instant::now();
    s.set_clock_time(Some(now));
    s.dispatch(Input::Down(14, 10));
    s.pointer_move(198, 98);
    assert_eq!(s.deadline(), Some(now + Duration::from_millis(16)));
    s.tick(now + Duration::from_millis(50));
    s.render().unwrap();
    assert!(s.scroll_range(h).unwrap().0 > 0. && s.horizontal_range(h).unwrap().0 > 0.);
    assert!(s.grid_selection(h).unwrap().end[0] > 5);
    s.dispatch(Input::Up(198, 98));
    assert_eq!(s.deadline(), None);
}

#[cfg(all(windows, feature = "skia-gpu"))]
#[test]
#[ignore = "requires Skia GPU and a matching hardware adapter"]
fn selected_label_skia_gpu() {
    for scale in [1., 2.] {
        let mut s = Scene::new(400, 200, scale).unwrap();
        let h = node(
            &mut s,
            0.,
            Visual::Text("Selected".into(), 16., 400, Ink::Rgb(0)),
        );
        s.set_selectable(h, true).unwrap();
        s.render().unwrap();
        s.select_text((h, 0), (h, 8)).unwrap();
        s.render().unwrap();
        let cpu = s.pixels().to_vec();
        let id = std::env::var("RUVIS_TEST_LUID").unwrap().parse().unwrap();
        s.set_skia_gpu_adapter(Some(id));
        let frame = s.render_skia_gpu().unwrap();
        assert!(frame.gpu_fallback.is_none());
        let renderer = frame.gpu_renderer.unwrap();
        let diff = cpu
            .iter()
            .zip(s.pixels())
            .filter(|(a, b)| (*a ^ *b) & 0xffffff != 0)
            .count();
        let peak = [0, 8, 16].map(|shift: u32| {
            cpu.iter()
                .zip(s.pixels())
                .map(|(a, b)| ((a >> shift) as u8).abs_diff((b >> shift) as u8))
                .max()
                .unwrap()
        });
        println!("{renderer} {scale}x selected differences {diff} BGR {peak:?}");
        assert_eq!(diff, 0);
    }
}

#[test]
fn virtual_query_does_not_mount_or_scroll() {
    let mut s = Scene::new(400, 200, 2.).unwrap();
    let h = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: length(200.),
                    height: length(100.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    let mut g = VirtualGrid::new(1_000_000, 100, 20., 50.).unwrap();
    g.merges.push(GridRange {
        start: [999998, 98],
        end: [1000000, 100],
    });
    s.virtual_grid(h, "Grid", g, |[r, c]| format!("{r}/{c}"))
        .unwrap();
    s.render().unwrap();
    let n = s.grid_cells(h).unwrap().count();
    let (role, value) = s.accessible_grid_cell(h, [999999, 99]).unwrap();
    assert_eq!(value, "999998/98");
    assert!(matches!(role, Role::Cell(_)));
    assert_eq!(s.grid_cells(h).unwrap().count(), n);
    assert_eq!(s.scroll_range(h).unwrap().0, 0.);
    assert!(s.wheel_pixels(25, 25, 0.25, 0.5));
    assert_eq!(s.horizontal_range(h).unwrap().0, 0.125);
    assert_eq!(s.scroll_range(h).unwrap().0, 0.25);
    s.set_accessibility_hidden(h, true).unwrap();
    assert!(s.accessible_grid_cell(h, [2, 3]).is_none());
}
#[test]
fn drag_rejection_and_escape_do_not_activate() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    let o = DragOffer::new(Transfer::Text("drag".into()), None).unwrap();
    s.set_drag_source(h, Some(o.clone())).unwrap();
    s.on_drop(h, |phase, _, _| {
        assert_ne!(phase, DropPhase::Drop);
        false
    })
    .unwrap();
    s.render().unwrap();
    assert!(!s.drop_offer(&o, [5, 5]));
    s.dispatch(Input::Down(5, 5));
    s.pointer_move(12, 5);
    assert!(s.route_key(&KeyInput {
        key: "Escape".into(),
        pressed: true,
        ..Default::default()
    }));
    assert!(s.drag_offer().is_none());
    assert_eq!(s.dispatch(Input::Up(12, 5)), None);
}

#[test]
fn listener_tokens_are_independent_and_scoped() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let chord = |k: &str| Shortcut {
        key: KeyMatch::Logical(k.into()),
        ctrl: true,
        alt: false,
        shift: false,
        meta: false,
        repeat: false,
    };
    let key = |k: &str| KeyInput {
        key: k.into(),
        ctrl: true,
        pressed: true,
        ..Default::default()
    };
    let old = s.listen_shortcut(h, chord("a"), |_| panic!()).unwrap();
    let a = s.listen_shortcut(h, chord("a"), |_| {}).unwrap();
    let b = s.listen_shortcut(h, chord("b"), |_| {}).unwrap();
    let mut other = Scene::new(200, 100, 1.).unwrap();
    assert!(!other.unlisten(a));
    assert!(!s.unlisten(old));
    assert!(s.route_key(&key("a")));
    assert!(s.unlisten(a));
    assert!(!s.unlisten(a));
    assert!(!s.route_key(&key("a")));
    assert!(s.route_key(&key("b")));
    let k = s.listen_key(h, |_, _| true).unwrap();
    s.clear_shortcuts(h);
    assert!(!s.unlisten(b));
    assert!(s.route_key(&key("a")));
    assert!(s.unlisten(k));
    assert!(!s.route_key(&key("a")));
    let g = s.listen_gesture(h, |_, _| true).unwrap();
    assert!(s.gesture(h, Gesture::Context(1, 1)));
    assert!(s.unlisten(g));
    assert!(!s.gesture(h, Gesture::Context(1, 1)));
    let stale = s.listen_key(h, |_, _| true).unwrap();
    s.remove(h).unwrap();
    assert!(!s.unlisten(stale));
}

#[test]
fn contact_and_arena_have_separate_capture_lifetimes() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let raw = events.clone();
    let pointer = s
        .listen_contact(h, move |c| raw.borrow_mut().push(c.phase))
        .unwrap();
    let actions = Rc::new(RefCell::new(Vec::new()));
    let out = actions.clone();
    let arena = s
        .listen_touch_gesture(
            h,
            TouchArena::new(2., Duration::from_secs(2)).unwrap(),
            move |a| out.borrow_mut().push(a),
        )
        .unwrap();
    let c = Contact {
        id: 42,
        device: PointerDevice::Touch,
        phase: PointerPhase::Start,
        position: [8., 8.],
        pressure: None,
        tilt: None,
    };
    s.dispatch_contact(c).unwrap();
    assert!(s.unlisten(pointer));
    assert_eq!(
        *events.borrow(),
        [PointerPhase::Start, PointerPhase::Cancel]
    );
    let new = s
        .listen_contact(h, |_| panic!("received a previous contact"))
        .unwrap();
    s.dispatch_contact(Contact {
        phase: PointerPhase::Move,
        position: [16., 8.],
        ..c
    })
    .unwrap();
    assert!(s.unlisten(arena));
    assert!(matches!(
        actions.borrow().as_slice(),
        [TouchAction::Pan(_), TouchAction::Cancel]
    ));
    assert!(s.contact(42).is_none());
    assert!(s.unlisten(new));
    s.dispatch_contact(c).unwrap();
    assert_eq!(
        s.dispatch_contact(Contact {
            phase: PointerPhase::End,
            ..c
        })
        .unwrap(),
        Some(h)
    );
}
#[test]
fn removed_gesture_cancels_claimed_drag_without_clicking() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let out = events.clone();
    let id = s
        .listen_gesture(s.root(), move |_, g| {
            out.borrow_mut().push(g.clone());
            true
        })
        .unwrap();
    s.dispatch(Input::Down(5, 5));
    s.pointer_move(25, 5);
    assert_eq!(s.captured(), Some(h));
    assert!(s.unlisten(id));
    assert_eq!(s.captured(), None);
    assert_eq!(*events.borrow(), [Gesture::Drag(20, 0), Gesture::Cancel]);
    assert_eq!(s.dispatch(Input::Up(25, 5)), None);
}
#[test]
fn detached_drop_receiver_leaves_once_and_parent_takes_over() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    let offer = DragOffer::new(Transfer::Text("data".into()), None).unwrap();
    let source = s.listen_drag_source(h, offer.clone()).unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let a = events.clone();
    let receiver = s
        .listen_drop(h, move |p, _, _| {
            a.borrow_mut().push(p);
            true
        })
        .unwrap();
    let b = events.clone();
    let parent = s
        .listen_drop(s.root(), move |p, _, _| {
            b.borrow_mut().push(p);
            true
        })
        .unwrap();
    s.dispatch(Input::Down(5, 5));
    s.pointer_move(25, 5);
    assert!(s.unlisten(receiver));
    assert!(!s.unlisten(receiver));
    assert_eq!(s.drag_offer(), Some(&offer));
    s.dispatch(Input::Up(25, 5));
    assert_eq!(
        *events.borrow(),
        [
            DropPhase::Enter,
            DropPhase::Leave,
            DropPhase::Enter,
            DropPhase::Drop
        ]
    );
    assert!(s.unlisten(parent));
    s.dispatch(Input::Down(5, 5));
    assert!(s.unlisten(source));
    s.set_drag_source(h, Some(offer)).unwrap();
    s.pointer_move(25, 5);
    assert!(s.drag_offer().is_none());
}

#[test]
fn touch_unsubscribe_preserves_raw_stream_and_cancels_hold() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    let phases = Rc::new(RefCell::new(Vec::new()));
    let a = phases.clone();
    let raw = s
        .listen_contact(h, move |c| a.borrow_mut().push(c.phase))
        .unwrap();
    let arena = || TouchArena::new(2., Duration::from_millis(100)).unwrap();
    let touch = s
        .listen_touch_gesture(h, arena(), |_| panic!("hold after removal"))
        .unwrap();
    let c = Contact {
        id: 3,
        device: PointerDevice::Touch,
        phase: PointerPhase::Start,
        position: [5., 5.],
        pressure: None,
        tilt: None,
    };
    s.dispatch_contact(c).unwrap();
    assert!(s.deadline().is_some());
    assert!(s.unlisten(touch));
    assert!(s.deadline().is_none());
    s.dispatch_contact(Contact {
        phase: PointerPhase::End,
        ..c
    })
    .unwrap();
    assert_eq!(*phases.borrow(), [PointerPhase::Start, PointerPhase::End]);
    s.on_touch_gesture(h, arena(), |_| panic!("hold after blur"))
        .unwrap();
    s.dispatch_contact(c).unwrap();
    s.dispatch(Input::Blur);
    assert!(s.deadline().is_none());
    assert!(s.unlisten(raw));
    assert_eq!(phases.borrow().last(), Some(&PointerPhase::Cancel));
}

#[test]
fn replacing_legacy_listener_drops_resources_and_invalidates_token() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    let resource = Rc::new(());
    let weak = Rc::downgrade(&resource);
    let token = s
        .listen_contact(h, move |_| {
            let _ = &resource;
        })
        .unwrap();
    s.on_contact(h, |_| {}).unwrap();
    assert!(weak.upgrade().is_none());
    assert!(!s.unlisten(token));
    let offer = DragOffer::new(Transfer::Text("data".into()), None).unwrap();
    let source = s.listen_drag_source(h, offer).unwrap();
    s.dispatch(Input::Down(4, 4));
    s.pointer_move(30, 4);
    assert!(s.drag_offer().is_some());
    assert!(s.unlisten(source));
    assert!(s.drag_offer().is_none());
    assert_eq!(s.dispatch(Input::Up(30, 4)), None);
}

#[test]
fn activation_modifiers_follow_the_triggering_edge_only() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    let ctrl = ActivationModifiers {
        ctrl: true,
        ..Default::default()
    };
    let other = ActivationModifiers {
        shift: true,
        meta: true,
        alt: true,
        ..Default::default()
    };
    for flags in [ctrl, other] {
        s.dispatch_with_modifiers(Input::Down(10, 10), ctrl);
        assert_eq!(s.activation_modifiers(), ActivationModifiers::default());
        assert_eq!(s.dispatch_with_modifiers(Input::Up(10, 10), flags), Some(h));
        assert_eq!(s.activation_modifiers(), flags);
        assert_eq!(s.dispatch(Input::Click(h)), Some(h));
        assert_eq!(s.activation_modifiers(), ActivationModifiers::default());
        assert_eq!(s.dispatch_with_modifiers(Input::Activate, flags), Some(h));
        assert_eq!(s.activation_modifiers(), flags);
        s.dispatch_with_modifiers(Input::Cancel, flags);
        assert_eq!(s.activation_modifiers(), ActivationModifiers::default());
    }
}

#[test]
fn file_offer_crosses_sibling_regions_without_click() {
    let mut s = Scene::new(400, 120, 1.25).unwrap();
    let source = button(&mut s, 0.);
    let target = button(&mut s, 40.);
    let mut style = s.properties(target).unwrap().1.clone();
    style.inset.left = length(190.);
    style.inset.top = length(0.);
    style.size.width = length(120.);
    s.apply(vec![Change::Layout(target, Box::new(style))])
        .unwrap();
    s.render().unwrap();
    let data = Transfer::Files(vec!["first.txt".into(), "second.txt".into()]);
    s.listen_drag_source(source, DragOffer::new(data.clone(), None).unwrap())
        .unwrap();
    let delivered = Rc::new(RefCell::new(Vec::new()));
    let log = delivered.clone();
    s.listen_drop(target, move |phase, point, offer| {
        if phase == DropPhase::Drop {
            log.borrow_mut().push((point, offer.clone()));
        }
        true
    })
    .unwrap();
    s.dispatch(Input::Down(10, 10));
    s.pointer_move(250, 12);
    assert!(s.drag_offer().is_some());
    assert_eq!(s.dispatch(Input::Up(250, 12)), None);
    assert_eq!(*delivered.borrow(), vec![([250, 12], data)]);
    assert!(s.drag_offer().is_none());
}

#[test]
fn claimed_drag_survives_render_but_not_listener_replacement() {
    for replace in [false, true] {
        let mut s = Scene::new(1000, 480, 1.25).unwrap();
        let h = button(&mut s, 0.);
        let events = Rc::new(RefCell::new(Vec::new()));
        let bind = |scene: &mut Scene| {
            let out = events.clone();
            scene
                .on_gesture(h, move |target, event| {
                    assert_eq!(target, h);
                    out.borrow_mut().push(event.clone());
                    true
                })
                .unwrap();
        };
        bind(&mut s);
        s.render().unwrap();
        s.dispatch(Input::Down(10, 10));
        s.pointer_move(40, 25);
        assert_eq!(s.captured(), Some(h));
        let focus = s.focused();
        s.apply(vec![Change::Visual(
            h,
            Visual::Panel(Ink::Rgb(0x112233), 0.),
        )])
        .unwrap();
        s.render().unwrap();
        assert_eq!(s.captured(), Some(h));
        if replace {
            bind(&mut s);
        }
        assert_eq!(s.focused(), focus);
        assert_eq!(s.captured(), (!replace).then_some(h));
        s.pointer_move(510, 210);
        s.render().unwrap();
        assert_eq!(s.dispatch(Input::Up(510, 210)), None);
        assert_eq!(s.captured(), None);
        let expected = if replace {
            vec![Gesture::Drag(30, 15), Gesture::Cancel]
        } else {
            vec![
                Gesture::Drag(30, 15),
                Gesture::Drag(500, 200),
                Gesture::Drop(510, 210),
            ]
        };
        assert_eq!(*events.borrow(), expected);
    }
}

#[test]
fn pointer_group_drag_context_and_double_press_use_physical_edges() {
    let mut s = Scene::new(400, 200, 1.25).unwrap();
    let h = node(&mut s, 0., Visual::Empty);
    s.control(h, "", Role::Group).unwrap();
    s.set_pointer_click(h, true).unwrap();
    s.render().unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let id = s
        .listen_gesture(h, move |target, event| {
            assert_eq!(target, h);
            log.borrow_mut().push(event.clone());
            true
        })
        .unwrap();
    let t = Instant::now();
    s.dispatch_at(Input::Down(25, 13), t);
    assert_eq!(s.dispatch_at(Input::Up(25, 13), t), Some(h));
    assert!(events.borrow().is_empty());
    s.dispatch_at(Input::Down(25, 13), t);
    assert_eq!(*events.borrow(), [Gesture::Double(25, 13)]);
    assert_eq!(s.dispatch_at(Input::Up(25, 13), t), Some(h));
    assert!(s.gesture(s.hit_test(44, 38).unwrap(), Gesture::Context(44, 38)));
    assert!(!s.gesture(h, Gesture::Shortcut("x".into(), false)));
    s.dispatch(Input::Down(10, 15));
    s.pointer_move(20, 22);
    s.render().unwrap();
    s.pointer_move(270, 75);
    assert_eq!(s.dispatch(Input::Up(280, 83)), None);
    assert_eq!(
        *events.borrow(),
        [
            Gesture::Double(25, 13),
            Gesture::Context(44, 38),
            Gesture::Drag(10, 7),
            Gesture::Drag(260, 60),
            Gesture::Drop(280, 83)
        ]
    );
    assert_eq!(s.focused(), None);
    for edge in [Input::Cancel, Input::Blur] {
        events.borrow_mut().clear();
        s.dispatch(Input::Down(10, 15));
        s.pointer_move(18, 15);
        s.dispatch(edge);
        assert_eq!(s.dispatch(Input::Up(18, 15)), None);
        assert_eq!(*events.borrow(), [Gesture::Drag(8, 0), Gesture::Cancel]);
    }
    assert!(s.unlisten(id));
    s.dispatch(Input::Down(8, 10));
    s.pointer_move(30, 10);
    assert_eq!(s.dispatch(Input::Up(30, 10)), Some(h));
}

#[test]
fn release_rechecks_dragover_before_drop() {
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    let o = DragOffer::new(Transfer::Text("offer".into()), None).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let out = log.clone();
    s.listen_drop(h, move |phase, p, _| {
        out.borrow_mut().push(phase);
        p[0] < 10
    })
    .unwrap();
    assert!(s.drag_over(&o, [2, 2]));
    assert!(!s.drop_offer(&o, [20, 2]));
    assert!(!s.drag_over(&o, [20, 2]));
    assert!(s.drop_offer(&o, [2, 2]));
    use DropPhase::*;
    assert_eq!(*log.borrow(), [Enter, Over, Leave, Enter, Over, Drop]);
}

#[test]
fn activation_veto_precedes_trace_and_business_delivery() {
    use ruvis::ui::{Event, KeyInput};
    let mut s = Scene::new(200, 100, 1.).unwrap();
    let h = button(&mut s, 0.);
    s.render().unwrap();
    s.trace(100);
    let events = Rc::new(RefCell::new(Vec::new()));
    let out = events.clone();
    let ctrl = ActivationModifiers {
        ctrl: true,
        ..Default::default()
    };
    s.on_activation_preview(move |scene, target, input, m| {
        assert_eq!(target, h);
        assert_eq!(scene.captured(), None);
        assert!(!scene.control_state(h).unwrap().pressed);
        assert!(
            !scene
                .records()
                .any(|r| matches!(r.event, Event::Activate(_)))
        );
        out.borrow_mut().push((input, m));
        true
    });
    s.dispatch(Input::Down(5, 5));
    assert_eq!(s.dispatch(Input::Up(250, 5)), None);
    assert!(events.borrow().is_empty());
    s.dispatch(Input::Down(5, 5));
    assert_eq!(s.dispatch_with_modifiers(Input::Up(5, 5), ctrl), None);
    assert_eq!(s.activation_modifiers(), ActivationModifiers::default());
    for (key, pressed, activate) in [
        ("Enter", true, true),
        ("Enter", false, false),
        ("Space", true, false),
        ("Space", false, true),
    ] {
        let edge = KeyInput {
            key: key.into(),
            pressed,
            ctrl: true,
            ..Default::default()
        };
        assert!(!s.route_physical_key(&edge, Some(key)));
        assert_eq!(s.button_key(&edge), Some(activate));
        if activate {
            assert_eq!(s.dispatch_with_modifiers(Input::Activate, ctrl), None);
        }
    }
    assert_eq!(s.dispatch(Input::Click(h)), None);
    assert_eq!(
        *events.borrow(),
        [
            (Input::Up(5, 5), ctrl),
            (Input::Activate, ctrl),
            (Input::Activate, ctrl),
            (Input::Click(h), Default::default())
        ]
    );
    s.clear_activation_preview();
    assert_eq!(s.dispatch(Input::Click(h)), Some(h));
    assert_eq!(
        s.records()
            .filter(|r| matches!(r.event, Event::Activate(_)))
            .count(),
        1
    );
}

#[test]
fn directed_selection_events_are_atomic_and_distinguish_detach() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let h = node(&mut s, 0., Visual::Empty);
    let a = node(&mut s, 36., Visual::Text("a".into(), 16., 400, Ink::Rgb(0)));
    let b = node(
        &mut s,
        72.,
        Visual::Text("中".into(), 16., 400, Ink::Rgb(0)),
    );
    for leaf in [a, b] {
        s.set_selectable(leaf, true).unwrap();
    }
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    s.on_selection_change(move |s, c| {
        match c {
            SelectionChange::Editor(h, v) => assert_eq!(s.editor_selection(h), v),
            SelectionChange::Text(v) => assert_eq!(s.text_selection(), v),
        }
        log.borrow_mut().push(c);
    });
    s.text_area(h, "field", "中😀").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    assert!(changes.borrow().is_empty());
    s.set_editor_selection(h, 7, 3).unwrap();
    s.set_editor_selection(h, 7, 3).unwrap();
    assert!(s.set_editor_selection(h, 7, 4).is_err());
    s.set_editor_selection(h, 3, 7).unwrap();
    s.set_editor_selection(h, 7, 3).unwrap();
    assert_eq!(changes.borrow().len(), 3);
    s.edit(Edit::Preedit("文".into(), None));
    s.edit(Edit::Preedit("文字".into(), None));
    assert!(s.editor_selection(h).unwrap().composing);
    s.dispatch(Input::Blur);
    assert!(!s.editor_selection(h).unwrap().composing);
    assert_eq!(changes.borrow().len(), 5);
    s.dispatch(Input::Focus(h));
    s.edit(Edit::Preedit("文".into(), None));
    changes.borrow_mut().clear();
    s.remove(h).unwrap();
    assert_eq!(changes.borrow().len(), 1);
    assert_eq!(
        changes.borrow().last(),
        Some(&SelectionChange::Editor(h, None))
    );
    changes.borrow_mut().clear();
    s.select_text((b, 3), (a, 0)).unwrap();
    assert_eq!(s.text_selection().unwrap().anchor, (b, 3));
    s.select_text((a, 0), (b, 3)).unwrap();
    s.select_text((a, 0), (b, 3)).unwrap();
    assert_eq!(changes.borrow().len(), 2);
    s.select_text((a, 0), (a, 0)).unwrap();
    assert_eq!(s.selected_text(""), "");
    s.remove(a).unwrap();
    s.clear_text_selection();
    assert_eq!(changes.borrow().len(), 4);
    assert_eq!(changes.borrow().last(), Some(&SelectionChange::Text(None)));
    s.clear_selection_change();
    s.select_text((b, 0), (b, 3)).unwrap();
    assert_eq!(changes.borrow().len(), 4);
}

#[test]
fn selected_text_waits_for_release_only_for_an_ordinary_click_inside() {
    for multi in [false, true] {
        for (x, at) in [(1, 0), (150, 6)] {
            let mut s = Scene::new(400, 200, 1.).unwrap();
            let h = node(&mut s, 0., Visual::Empty);
            if multi {
                s.text_area(h, "field", "abcdef").unwrap();
            } else {
                s.text_field(h, "field", "abcdef").unwrap();
            }
            s.dispatch(Input::Focus(h));
            s.set_editor_selection(h, 6, 0).unwrap();
            s.render().unwrap();
            let selections = Rc::new(RefCell::new(Vec::new()));
            let log = selections.clone();
            s.on_selection_change(move |s, _| {
                log.borrow_mut()
                    .push(s.editor(h).unwrap().selection_offsets())
            });
            let now = Instant::now();
            s.dispatch_at(Input::Down(x, 10), now);
            assert_eq!(s.editor(h).unwrap().selection_offsets(), [6, 0]);
            assert!(selections.borrow().is_empty());
            s.render().unwrap();
            s.dispatch_at(Input::Up(x, 10), now);
            assert_eq!(*selections.borrow(), [[at, at]]);
            s.set_editor_selection(h, 2, 4).unwrap();
            let later = now + s.double_click_settings().interval + Duration::from_millis(1);
            s.dispatch_at(Input::Down(x, 10), later);
            assert_eq!(s.editor(h).unwrap().selection_offsets(), [at, at]);
            s.dispatch_at(Input::Up(x, 10), later);
            s.dispatch_at(Input::Down(x, 10), later);
            assert_eq!(s.editor(h).unwrap().selected(), "abcdef");
            s.dispatch_at(Input::Up(x, 10), later);
            assert_eq!(s.editor(h).unwrap().selected(), "abcdef");
        }
    }
}

#[test]
fn selected_text_press_yields_to_drag_cancel_selection_changes_and_ime() {
    enum Action {
        Drag,
        Cancel,
        Reselect,
        Blur,
        Compose,
    }
    use Action::*;
    for action in [Drag, Cancel, Reselect, Blur, Compose] {
        let mut s = Scene::new(400, 200, 1.).unwrap();
        let h = node(&mut s, 0., Visual::Empty);
        s.text_field(h, "field", "abcdef").unwrap();
        s.dispatch(Input::Focus(h));
        s.set_editor_selection(h, 0, 6).unwrap();
        s.render().unwrap();
        s.dispatch(Input::Down(150, 10));
        assert_eq!(s.editor(h).unwrap().selected(), "abcdef");
        match action {
            Drag => s.place_caret_at(1, 10, true),
            Cancel => s.cancel_pointer_action(),
            Reselect => s.set_editor_selection(h, 1, 3).unwrap(),
            Blur => {
                s.dispatch(Input::Blur);
            }
            Compose => {
                s.edit(Edit::Preedit("文".into(), None));
            }
        }
        s.dispatch(Input::Up(1, 10));
        let e = s.editor(h).unwrap();
        match action {
            Drag => assert_eq!(e.selection_offsets(), [6, 0]),
            Reselect => assert_eq!(e.selected(), "bc"),
            Compose => assert!(e.composing()),
            Cancel | Blur => assert_eq!(e.selected(), "abcdef"),
        }
    }
}

#[test]
fn pointer_selection_and_edit_result_notification_order() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let h = node(&mut s, 0., Visual::Empty);
    s.text_field(h, "field", "abcdef").unwrap();
    s.render().unwrap();
    let order = Rc::new(RefCell::new(Vec::new()));
    let log = order.clone();
    s.on_selection_change(move |_, _| log.borrow_mut().push("selection"));
    let log = order.clone();
    s.on_edit_result(move |_, _, _, _| log.borrow_mut().push("result"));
    s.dispatch(Input::Down(2, 10));
    s.place_caret_at(45, 10, true);
    s.dispatch(Input::Up(45, 10));
    assert_eq!(*order.borrow(), ["selection", "selection"]);
    order.borrow_mut().clear();
    s.edit(Edit::Home(false));
    assert_eq!(*order.borrow(), ["selection", "result"]);
}

#[test]
fn node_parent_preserves_raw_ancestry_and_checks_ownership() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let parent = node(&mut s, 0., Visual::Empty);
    let child = s.append(parent, Style::default(), Visual::Empty).unwrap();
    let leaf = s.append(child, Style::default(), Visual::Empty).unwrap();
    s.set_accessibility_hidden(parent, true).unwrap();
    assert_eq!(s.node_parent(s.root()), None);
    assert_eq!(s.node_parent(leaf), Some(child));
    assert_eq!(s.node_parent(child), Some(parent));
    assert_eq!(s.node_parent(parent), Some(s.root()));
    let mut other = Scene::new(400, 200, 1.).unwrap();
    let foreign = node(&mut other, 0., Visual::Empty);
    assert_eq!(s.node_parent(foreign), None);
    s.render().unwrap();
    assert_eq!(s.node_parent(leaf), Some(child));
    s.remove(child).unwrap();
    assert_eq!(s.node_parent(child), None);
    assert_eq!(s.node_parent(leaf), None);
}

#[test]
fn focus_policy_does_not_imply_keyboard_or_pointer_activation() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let button = node(&mut s, 0., Visual::Empty);
    let group = node(&mut s, 40., Visual::Empty);
    let next = node(&mut s, 80., Visual::Empty);
    s.control(button, "Action", Role::Button).unwrap();
    s.control(group, "", Role::Group).unwrap();
    s.control(next, "Next", Role::Button).unwrap();
    s.set_focusable(button, Some(false)).unwrap();
    s.set_keyboard_activation(button, false).unwrap();
    s.set_focusable(group, Some(true)).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(group));
    assert_eq!(s.dispatch(Input::Activate), None);
    s.dispatch(Input::Down(4, 44));
    assert_eq!(s.dispatch(Input::Up(4, 44)), None);
    s.set_pointer_click(group, true).unwrap();
    s.dispatch(Input::Down(4, 44));
    assert_eq!(s.dispatch(Input::Up(4, 44)), Some(group));
    assert_eq!(s.focused(), Some(group));
    s.dispatch(Input::Down(4, 4));
    assert_eq!(s.dispatch(Input::Up(4, 4)), Some(button));
    assert_eq!(s.focused(), None);
    s.dispatch(Input::Focus(button));
    assert_eq!(s.focused(), None);
    s.set_tab_stop(group, false).unwrap();
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(next));
    s.dispatch(Input::Focus(group));
    assert_eq!(s.focused(), Some(group));
    s.set_focusable(group, None).unwrap();
    assert_eq!(s.focused(), None);
    s.set_focusable(button, None).unwrap();
    s.dispatch(Input::Focus(button));
    assert_eq!(s.focused(), Some(button));
    for key in ["Space", "Enter"] {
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
    assert_eq!(s.dispatch(Input::Click(button)), Some(button));
    s.set_keyboard_activation(button, true).unwrap();
    assert_eq!(s.dispatch(Input::Activate), Some(button));
    s.set_disabled(button, true).unwrap();
    assert_eq!(s.dispatch(Input::Click(button)), None);
    s.remove(button).unwrap();
    assert!(s.set_focusable(button, None).is_err());
    assert!(s.set_keyboard_activation(button, true).is_err());
}

#[test]
fn drag_source_probes_and_release_follow_session_order() {
    for accept in [false, true] {
        let mut s = Scene::new(500, 250, 1.25).unwrap();
        let source = node(&mut s, 0., Visual::Empty);
        let target = node(&mut s, 50., Visual::Empty);
        s.render().unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let offer = DragOffer::new(Transfer::Text("old".into()), None).unwrap();
        s.listen_drag_source(source, offer).unwrap();
        let log = events.clone();
        s.on_drag_start(move |h, p, o| {
            assert_eq!(h, source);
            assert_eq!(o.data(), &Transfer::Text("old".into()));
            *o = DragOffer::new(Transfer::Text("new".into()), None).unwrap();
            log.borrow_mut().push(("start", p));
            false
        });
        let log = events.clone();
        s.on_drag_move(move |h, p| {
            assert_eq!(h, source);
            log.borrow_mut().push(("move", p));
        });
        let log = events.clone();
        s.on_drag_end(move |h, p, ok| {
            assert_eq!(h, source);
            assert_eq!(ok, accept);
            log.borrow_mut().push(("end", p));
        });
        let log = events.clone();
        s.listen_drop(target, move |phase, p, data| {
            assert_eq!(data, &Transfer::Text("new".into()));
            log.borrow_mut().push((
                match phase {
                    DropPhase::Enter => "enter",
                    DropPhase::Over => "over",
                    DropPhase::Drop => "drop",
                    DropPhase::Leave => "leave",
                },
                p,
            ));
            phase != DropPhase::Drop || accept
        })
        .unwrap();
        for _ in 0..2 {
            s.dispatch(Input::Down(10, 10));
            s.pointer_move(14, 10);
            assert!(events.borrow().is_empty());
            s.pointer_move(10, 70);
            s.pointer_move(20, 72);
            assert_eq!(s.dispatch(Input::Up(30, 74)), None);
            s.cancel_drag();
            assert_eq!(
                events.take(),
                [
                    ("start", [10, 70]),
                    ("enter", [10, 70]),
                    ("move", [20, 72]),
                    ("over", [20, 72]),
                    ("move", [30, 74]),
                    ("over", [30, 74]),
                    ("drop", [30, 74]),
                    ("end", [30, 74])
                ]
            );
        }
    }
}

#[test]
fn drag_veto_and_all_teardown_paths_never_click() {
    for mode in 0..10 {
        let mut s = Scene::new(400, 200, 1.).unwrap();
        let h = button(&mut s, 0.);
        s.render().unwrap();
        let offer = DragOffer::new(Transfer::Text("test".into()), None).unwrap();
        let id = s.listen_drag_source(h, offer.clone()).unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        s.on_drag_end(move |owner, p, ok| log.borrow_mut().push((owner, p, ok)));
        s.on_drag_start(move |_, _, _| mode == 0);
        s.dispatch(Input::Down(6, 6));
        s.pointer_move(10, 6);
        assert_eq!(s.drag_offer().is_some(), mode != 0);
        match mode {
            0 => {}
            1 => assert!(s.route_key(&KeyInput {
                pressed: true,
                key: "Escape".into(),
                ..Default::default()
            })),
            2 => {
                s.dispatch(Input::Blur);
            }
            3 => assert!(s.unlisten(id)),
            4 => s.remove(h).unwrap(),
            5 => s.set_drag_source(h, Some(offer)).unwrap(),
            6 => {
                s.dispatch(Input::Cancel);
            }
            7 => s.set_disabled(h, true).unwrap(),
            8 => s = Scene::new(400, 200, 1.).unwrap(),
            _ => {}
        }
        assert_eq!(s.dispatch(Input::Up(10, 6)), None);
        s.cancel_drag();
        if mode == 0 {
            assert!(events.borrow().is_empty());
        } else {
            assert_eq!(events.take(), [(h, [10, 6], false)]);
        }
        s.clear_drag_start();
        s.clear_drag_move();
        s.clear_drag_end();
    }
}

#[test]
fn drag_effects_recheck_modifiers_and_protect_formats() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let h = node(&mut s, 0., Visual::Empty);
    let dest = node(&mut s, 50., Visual::Empty);
    s.render().unwrap();
    let base = DragOffer::new(Transfer::Text("hello".into()), None).unwrap();
    let html = Transfer::Custom("text/html".into(), b"<b>hello</b>"[..].into());
    assert!(
        base.clone()
            .with_formats(vec![Transfer::Custom("TEXT/PLAIN".into(), vec![1].into())])
            .is_err()
    );
    assert!(base.clone().with_formats(vec![html.clone(); 32]).is_err());
    let offer = base.with_formats(vec![html.clone()]).unwrap();
    s.listen_drag_source(h, offer.clone()).unwrap();
    let log = Rc::new(RefCell::new(Vec::new()));
    let probe = log.clone();
    let id = s
        .listen_drop_effect(dest, move |phase, _, v| {
            assert_eq!(v.types().collect::<Vec<_>>(), ["text/plain", "text/html"]);
            if phase == DropPhase::Drop {
                assert_eq!(v.get("TEXT/HTML"), Some(&html));
                assert_eq!(v.get("text/plain"), Some(&Transfer::Text("hello".into())));
            } else {
                assert!(v.get("text/plain").is_none());
            }
            probe.borrow_mut().push((phase, v.suggested));
            v.suggested
        })
        .unwrap();
    let end = Rc::new(RefCell::new(Vec::new()));
    let result = end.clone();
    s.on_drag_end_effect(move |owner, p, e| {
        assert_eq!(owner, h);
        result.borrow_mut().push((p, e));
    });
    s.dispatch(Input::Down(5, 5));
    s.pointer_move(5, 60);
    s.set_drag_modifiers(ActivationModifiers {
        shift: true,
        ..Default::default()
    });
    s.pointer_move(6, 60);
    s.set_drag_modifiers(ActivationModifiers {
        ctrl: true,
        shift: true,
        ..Default::default()
    });
    s.dispatch(Input::Up(7, 60));
    use DragEffect::*;
    assert_eq!(
        log.take(),
        [
            (DropPhase::Enter, Some(Copy)),
            (DropPhase::Over, Some(Move)),
            (DropPhase::Over, Some(Link)),
            (DropPhase::Drop, Some(Link))
        ]
    );
    assert_eq!(end.take(), [([7, 60], Some(Link))]);
    s.set_drag_source(
        h,
        Some(offer.clone().with_allowed(DragEffects {
            copy: true,
            ..DragEffects::NONE
        })),
    )
    .unwrap();
    s.dispatch(Input::Down(5, 5));
    s.pointer_move(5, 60);
    s.dispatch(Input::Up(5, 60));
    assert_eq!(end.take(), [([5, 60], None)]);
    assert!(
        log.borrow()
            .iter()
            .all(|(p, e)| *p != DropPhase::Drop && e.is_none())
    );
    assert!(s.unlisten(id));
    s.listen_drop_effect(dest, |phase, _, _| {
        if phase == DropPhase::Drop {
            Some(Move)
        } else {
            Some(Copy)
        }
    })
    .unwrap();
    assert_eq!(s.drop_offer_effect(&offer, [5, 60]), None);
    s.listen_drop_effect(dest, |phase, _, _| {
        assert_ne!(phase, DropPhase::Drop);
        Some(Move)
    })
    .unwrap();
    assert_eq!(
        s.drop_offer_effect(&offer.with_allowed(DragEffects::NONE), [5, 60]),
        None
    );
    s.clear_drag_end_effect();
}

#[test]
fn empty_drag_has_no_mime_and_preserves_explicit_policy() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let h = node(&mut s, 0., Visual::Empty);
    let dest = node(&mut s, 50., Visual::Empty);
    s.render().unwrap();
    let empty = DragOffer::empty();
    assert_eq!(empty.primary(), None);
    assert_eq!(empty.effect_allowed(), None);
    let text = Transfer::Text(String::new());
    let filled = empty.clone().with_formats(vec![text.clone()]).unwrap();
    assert_eq!(filled.primary(), Some(&text));
    s.listen_drop(dest, move |_, _, payload| {
        assert_eq!(payload, &text);
        true
    })
    .unwrap();
    assert_eq!(s.drop_offer_effect(&empty, [5, 60]), None);
    assert_eq!(
        s.drop_offer_effect(&filled, [5, 60]),
        Some(DragEffect::Copy)
    );
    let log = Rc::new(RefCell::new(Vec::new()));
    let seen = log.clone();
    s.listen_drop_effect(dest, move |phase, _, v| {
        assert_eq!(v.types().count(), 0);
        assert!(v.get("text/plain").is_none());
        assert_eq!(v.allowed, DragEffects::ALL);
        if phase == DropPhase::Drop {
            seen.borrow_mut().push(v.effect_allowed());
        }
        Some(DragEffect::Move)
    })
    .unwrap();
    s.listen_drag_source(h, empty.clone()).unwrap();
    s.dispatch(Input::Down(5, 5));
    s.pointer_move(5, 60);
    s.dispatch(Input::Up(5, 60));
    assert_eq!(
        s.drop_offer_effect(&empty.with_allowed(DragEffects::ALL), [5, 60]),
        Some(DragEffect::Move)
    );
    assert_eq!(log.take(), [None, Some(DragEffects::ALL)]);
}

#[test]
fn element_blur_preserves_window_interaction_and_new_focus() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let h = button(&mut s, 0.);
    let next = button(&mut s, 60.);
    s.render().unwrap();
    s.pointer_move(5, 5);
    s.dispatch(Input::Down(5, 5));
    let hint = s
        .anchored_hint(
            next,
            Visual::Empty,
            HintOptions {
                width: Some(60.),
                height: Some(20.),
                ..Default::default()
            },
        )
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.hovered(), Some(h));
    assert_eq!(s.captured(), Some(h));
    let modality = s.last_input_modality();
    s.trace(32);
    assert_eq!(s.blur_if_focused(next), Ok(false));
    assert_eq!(s.blur_if_focused(h), Ok(true));
    assert_eq!(s.blur_if_focused(h), Ok(false));
    assert_eq!(s.focused(), None);
    assert_eq!(
        s.records()
            .filter(|r| r.event == Event::Focus(None))
            .count(),
        1
    );
    assert_eq!(s.hovered(), Some(h));
    assert_eq!(s.captured(), Some(h));
    assert_eq!(s.active_hint(), Some(hint));
    assert_eq!(s.last_input_modality(), modality);
    s.dispatch(Input::Up(5, 5));
    s.dispatch(Input::Focus(next));
    assert_eq!(s.blur_if_focused(h), Ok(false));
    s.remove(h).unwrap();
    assert_eq!(s.blur_if_focused(h), Err(Error::Stale));
    assert_eq!(s.focused(), Some(next));
}

#[test]
fn element_blur_cancels_preedit_and_pending_space() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let h = node(&mut s, 0., Visual::Empty);
    s.text_area(h, "field", "abc").unwrap();
    let b = button(&mut s, 60.);
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    s.edit(Edit::Preedit("文".into(), None));
    assert!(s.editor_selection(h).unwrap().composing);
    assert_eq!(s.blur_if_focused(h), Ok(true));
    assert!(!s.editor_selection(h).unwrap().composing);
    let mut key = KeyInput {
        key: "Space".into(),
        pressed: true,
        ..Default::default()
    };
    s.dispatch(Input::Focus(b));
    assert_eq!(s.button_key(&key), Some(false));
    assert_eq!(s.blur_if_focused(b), Ok(true));
    s.dispatch(Input::Focus(b));
    key.pressed = false;
    assert_eq!(s.button_key(&key), Some(false));
}

#[test]
fn pointer_exclusion_is_independent_of_keyboard_focus_and_capture() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let back = button(&mut s, 0.);
    let top = button(&mut s, 0.);
    s.render().unwrap();
    s.dispatch(Input::Down(5, 5));
    assert_eq!(s.captured(), Some(top));
    s.set_pointer_events(top, false).unwrap();
    assert_eq!(s.focused(), Some(top));
    assert_eq!(s.captured(), Some(top));
    assert_eq!(s.hovered_node(), Some(back));
    assert_eq!(s.hit_test(5, 5), Some(back));
    s.dispatch(Input::Up(5, 5));
    s.dispatch(Input::Focus(back));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(top));
    assert_eq!(s.dispatch(Input::Activate), Some(top));
    s.set_pointer_events(top, true).unwrap();
    assert_eq!(s.hit_test(5, 5), Some(top));
    s.set_pointer_events(s.root(), false).unwrap();
    assert_eq!(s.hit_test(5, 5), Some(top));
    s.remove(top).unwrap();
    assert_eq!(s.set_pointer_events(top, true), Err(Error::Stale));
}

#[test]
fn environment_change_notifications() {
    let mut s = Scene::new(300, 150, 1.).unwrap();
    let actual = system_environment();
    println!("{actual:?}");
    #[cfg(all(windows, feature = "window"))]
    assert!(actual.palette.is_some() && actual.forced_colors.is_some());
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    s.on_system_environment(move |v| log.borrow_mut().push(v));
    let mut a = actual;
    a.forced_colors = Some(true);
    assert!(s.set_system_environment(a));
    assert!(!s.set_system_environment(a));
    let mut b = a;
    b.pointers = None;
    b.forced_colors = Some(false);
    assert!(s.set_system_environment(b));
    assert_eq!(events.take(), [a, b]);
    s.clear_system_environment();
    assert!(s.set_system_environment(a));
    assert!(events.borrow().is_empty());
}

#[test]
fn source_modifiers_sample_release_and_retain_last_on_cancel() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let h = node(&mut s, 0., Visual::Empty);
    let dest = node(&mut s, 50., Visual::Empty);
    s.render().unwrap();
    let source = s.listen_drag_source(h, DragOffer::empty()).unwrap();
    let ctrl = ActivationModifiers {
        ctrl: true,
        ..Default::default()
    };
    let shift = ActivationModifiers {
        shift: true,
        ..Default::default()
    };
    let other = ActivationModifiers {
        alt: true,
        meta: true,
        ..Default::default()
    };
    let log = Rc::new(RefCell::new(Vec::new()));
    let out = log.clone();
    s.on_drag_start(|_, _, _| panic!("replaced"));
    s.on_drag_start_with_modifiers(move |_, _, _, m| {
        out.borrow_mut().push(("start", m, None));
        false
    });
    let out = log.clone();
    s.on_drag_move_with_modifiers(move |_, _, m| out.borrow_mut().push(("move", m, None)));
    let out = log.clone();
    s.on_drag_end_with_modifiers(move |_, _, e, m| out.borrow_mut().push(("end", m, e)));
    let out = log.clone();
    s.listen_drop_effect(dest, move |phase, _, v| {
        if phase == DropPhase::Drop {
            out.borrow_mut().push(("drop", v.modifiers, v.suggested));
        }
        v.suggested
    })
    .unwrap();
    s.dispatch(Input::Down(5, 5));
    s.set_drag_modifiers(ctrl);
    s.pointer_move(5, 60);
    s.set_drag_modifiers(shift);
    s.dispatch(Input::Up(5, 60));
    let moved = Some(DragEffect::Move);
    assert_eq!(
        log.take(),
        [
            ("start", ctrl, None),
            ("move", shift, None),
            ("drop", shift, moved),
            ("end", shift, moved)
        ]
    );
    for remove in [false, true] {
        s.dispatch(Input::Down(5, 5));
        s.set_drag_modifiers(ctrl);
        s.pointer_move(5, 60);
        s.set_drag_modifiers(other);
        s.pointer_move(7, 60);
        s.set_drag_modifiers(shift);
        if remove {
            assert!(s.unlisten(source));
        } else {
            s.cancel_drag();
        }
        s.dispatch(Input::Up(7, 60));
        assert_eq!(
            log.take(),
            [
                ("start", ctrl, None),
                ("move", other, None),
                ("end", other, None)
            ]
        );
    }
}

#[test]
fn inert_subtree_retains_paint_and_revokes_only_its_own_input() {
    let mut s = Scene::new(400, 200, 1.).unwrap();
    let back = button(&mut s, 0.);
    let parent = node(&mut s, 0., Visual::Empty);
    let h = s
        .append(
            parent,
            Style {
                size: Size {
                    width: length(100.),
                    height: length(32.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Rgb(0x226688), 0.),
        )
        .unwrap();
    s.control(h, "Front", Role::Button).unwrap();
    s.set_inert(parent, true).unwrap();
    assert!(!s.focus_eligible(h));
    s.render().unwrap();
    let frame = s.pixels().to_vec();
    let bounds = s.bounds(h).unwrap();
    assert!(s.accessibility_hidden(h));
    assert!(s.semantics(h).is_some());
    assert_eq!(s.hit_test(5, 5), Some(back));
    assert_eq!(s.focus_preserving_modality(h), Err(Error::Invalid));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(back));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(back));
    s.set_inert(h, true).unwrap();
    s.set_inert(parent, false).unwrap();
    assert!(!s.focus_eligible(h));
    s.set_inert(h, false).unwrap();
    assert_eq!(s.focused(), Some(back));
    s.dispatch(Input::Tab(false));
    assert_eq!(s.focused(), Some(h));
    s.blur_if_focused(h).unwrap();
    s.render().unwrap();
    assert_eq!(s.pixels(), frame);
    assert_eq!(s.bounds(h).unwrap(), bounds);
    assert!(!s.accessibility_hidden(h));
    s.dispatch(Input::Down(5, 5));
    assert_eq!(s.captured(), Some(h));
    s.on_raw_input(|_, _| RawReply::default());
    for (id, target) in [(1, h), (2, back)] {
        s.preview_pointer(
            Contact {
                id,
                phase: PointerPhase::Start,
                position: [5., 5.],
                device: PointerDevice::Touch,
                pressure: None,
                tilt: None,
            },
            0,
            Default::default(),
        );
        s.set_pointer_capture(id, Some(target)).unwrap();
    }
    s.set_inert(parent, true).unwrap();
    assert_eq!(s.focused(), None);
    assert_eq!(s.captured(), None);
    assert_eq!(s.pointer_capture(1), None);
    assert_eq!(s.pointer_capture(2), Some(back));
    assert_eq!(s.hovered_node(), Some(back));
    assert_eq!(s.dispatch(Input::Up(5, 5)), None);
    s.set_inert(parent, false).unwrap();
    assert_eq!(s.focused(), None);
    assert_eq!(s.hit_test(5, 5), Some(h));
    s.remove(parent).unwrap();
    assert_eq!(s.set_inert(h, true), Err(Error::Stale));
}

#[test]
fn drag_move_preview_veto_leaves_before_end_and_never_drops() {
    for release in [false, true] {
        let mut s = Scene::new(400, 200, 1.25).unwrap();
        let src = node(&mut s, 0., Visual::Empty);
        let dst = node(&mut s, 50., Visual::Empty);
        s.render().unwrap();
        s.listen_drag_source(
            src,
            DragOffer::new(Transfer::Text("item".into()), None).unwrap(),
        )
        .unwrap();
        let events = Rc::new(RefCell::new(Vec::new()));
        let log = events.clone();
        s.listen_drop(dst, move |phase, _, _| {
            log.borrow_mut().push(match phase {
                DropPhase::Enter => "enter",
                DropPhase::Over => "over",
                DropPhase::Leave => "leave",
                DropPhase::Drop => panic!("vetoed drop"),
            });
            true
        })
        .unwrap();
        s.on_drag_move(|_, _| panic!("replaced observer"));
        let log = events.clone();
        s.on_drag_move_preview(move |h, p, _| {
            if p == [20, 72] {
                return false;
            }
            assert_eq!((h, p), (src, [30, 75]));
            log.borrow_mut().push("veto");
            true
        });
        let log = events.clone();
        s.on_drag_end(move |h, p, ok| {
            assert_eq!((h, p, ok), (src, [30, 75], false));
            log.borrow_mut().push("end");
        });
        s.dispatch(Input::Down(10, 10));
        s.pointer_move(10, 70);
        assert!(s.drag_offer().is_some());
        s.pointer_move(20, 72);
        if !release {
            s.pointer_move(30, 75);
            assert!(s.drag_offer().is_none());
        }
        assert_eq!(s.dispatch(Input::Up(30, 75)), None);
        s.cancel_drag();
        assert_eq!(events.take(), ["enter", "over", "veto", "leave", "end"]);
        s.clear_drag_move_preview();
    }
}
