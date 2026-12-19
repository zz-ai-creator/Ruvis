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

#[cfg(all(windows, feature = "gles"))]
#[test]
#[ignore = "requires ANGLE and a matching hardware adapter"]
fn selected_label_angle() {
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
        s.set_angle_adapter(Some(id));
        let frame = s.render_angle().unwrap();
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
