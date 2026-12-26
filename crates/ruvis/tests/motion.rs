#![cfg(feature = "ui")]
use ruvis::ui::{Change, Handle, Ink, Input, Role, Scene, Visual, taffy::prelude::*};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};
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
fn row(i: usize) -> Visual {
    Visual::Panel(Ink::Rgb(i as u32), 0.)
}
fn viewport(s: &mut Scene) -> Handle {
    s.append(s.root(), fixed(160., 100.), Visual::Empty)
        .unwrap()
}
#[test]
fn million_rows_reuse_and_clip() {
    let mut s = Scene::new(400, 300, 2.).unwrap();
    let v = viewport(&mut s);
    s.virtual_list(v, 1_000_000, 20., row).unwrap();
    s.render().unwrap();
    let slots = s.virtual_rows(v).unwrap().1.to_vec();
    assert_eq!(slots.len(), 6);
    assert!(!s.wheel(322, 10, 45.));
    assert!(s.wheel(30, 20, 45.));
    let stats = s.render().unwrap();
    assert_eq!(s.virtual_rows(v), Some((2, slots.as_slice())));
    assert_eq!(s.pixels()[0], 2);
    assert_eq!(s.pixels()[400 * 30], 3);
    assert_eq!(s.pixels()[400 * 200], 0xffffff);
    assert_eq!(stats.damage.unwrap().edges(), [0, 0, 320, 200]);
    s.scroll_to(v, 1e10).unwrap();
    s.render().unwrap();
    assert_eq!(s.virtual_rows(v).unwrap().0, 999_995);
    assert_eq!(s.pixels()[400 * 199], 999_999);
    assert!(!s.wheel(100, 100, 12.));
    s.apply(vec![Change::Layout(v, Box::new(fixed(130., 40.)))])
        .unwrap();
    s.render().unwrap();
    assert!(s.virtual_rows(v).unwrap().1.len() <= 3);
    s.remove(v).unwrap();
    s.render().unwrap();
    assert_eq!(s.display_list().len(), 1);
}
#[test]
fn ordinary_scroll_and_popup_focus() {
    let mut s = Scene::new(360, 240, 1.).unwrap();
    let v = viewport(&mut s);
    let child = s.append(v, fixed(120., 180.), row(3)).unwrap();
    s.scroll_area(v, 180.).unwrap();
    s.control(child, "Options", Role::Button).unwrap();
    s.render().unwrap();
    s.wheel(10, 10, 50.);
    s.render().unwrap();
    assert_eq!(s.bounds(child).unwrap().unwrap().edges()[1], -50);
    s.dispatch(Input::Focus(child));
    let menu = s.popup(child, 100., 60., row(5)).unwrap();
    let first = s.append(menu, fixed(100., 30.), row(6)).unwrap();
    let last = s.append(menu, fixed(100., 30.), row(7)).unwrap();
    s.control(first, "First", Role::Button).unwrap();
    s.control(last, "Last", Role::Button).unwrap();
    s.render().unwrap();
    assert_eq!(s.focused(), Some(first));
    assert_eq!(s.hit_test(10, 10), None);
    assert!(!s.wheel(10, 10, -20.));
    s.dispatch(Input::Tab(true));
    assert_eq!(s.focused(), Some(last));
    assert_eq!(s.dispatch(Input::Click(child)), None);
    s.dispatch(Input::Cancel);
    s.render().unwrap();
    assert_eq!(s.focused(), Some(child));
    assert!(s.bounds(menu).is_err());
    s.popup(child, 50., 50., row(2)).unwrap();
    s.render().unwrap();
    s.dispatch(Input::Down(200, 100));
    assert_eq!(s.active_popup(), None);
    assert_eq!(s.captured(), None);
    s.popup(child, 50., 50., row(2)).unwrap();
    s.remove(v).unwrap();
    assert!(s.active_popup().is_none());
}
#[test]
fn deadlines_coalesce_and_retire() {
    let mut s = Scene::new(200, 120, 1.).unwrap();
    let v = viewport(&mut s);
    let calls = Rc::new(Cell::new(0));
    let c = calls.clone();
    let interval = Duration::from_millis(50);
    let id = s
        .timer(v, interval, true, move |_, _| c.set(c.get() + 1))
        .unwrap();
    let now = s.deadline().unwrap() + interval * 8;
    assert_eq!(s.tick(now), 1);
    assert_eq!(calls.get(), 1);
    assert_eq!(s.tick(now), 0);
    assert!(s.stop(id));
    let progress = Rc::new(Cell::new(0.));
    let p = progress.clone();
    s.animate(v, interval, move |_, _, t| p.set(t)).unwrap();
    let start = s.deadline().unwrap();
    s.tick(start + interval / 2);
    assert!((progress.get() - 0.5).abs() < 0.001);
    s.tick(start + interval);
    assert_eq!(progress.get(), 1.);
    assert!(s.deadline().is_none());
    s.timer(v, interval, true, |s, h| s.remove(h).unwrap())
        .unwrap();
    s.timer(v, interval, true, |_, _| panic!("disposed timer ran"))
        .unwrap();
    s.tick(Instant::now() + interval * 5);
    assert!(s.deadline().is_none());
    assert!(s.timer(v, interval, false, |_, _| {}).is_err());
}

#[test]
fn scrolling_keys_and_hidden_anchor() {
    use ruvis::ui::ScrollKey;
    let mut s = Scene::new(300, 200, 1.).unwrap();
    let v = viewport(&mut s);
    s.virtual_list(v, 100, 20., row).unwrap();
    s.control(v, "Events", Role::ScrollArea).unwrap();
    s.render().unwrap();
    for (key, first) in [
        (ScrollKey::End, 95),
        (ScrollKey::Page(-1), 90),
        (ScrollKey::Line(1), 91),
        (ScrollKey::Start, 0),
    ] {
        assert!(s.scroll_key(v, key));
        s.render().unwrap();
        assert_eq!(s.virtual_rows(v).unwrap().0, first);
    }
    let h = s.virtual_rows(v).unwrap().1[0];
    assert!(s.remove(h).is_err());
    let menu = s.popup(v, 80., 60., row(6)).unwrap();
    s.animate(menu, Duration::from_secs(1), |_, _, _| {})
        .unwrap();
    s.render().unwrap();
    s.apply(vec![Change::Layout(
        v,
        Box::new(Style {
            display: Display::None,
            ..fixed(160., 100.)
        }),
    )])
    .unwrap();
    s.render().unwrap();
    assert!(s.active_popup().is_none());
    assert!(s.deadline().is_none());
    assert!(s.virtual_rows(v).unwrap().1.is_empty());
}

#[test]
fn direct_index_scroll_uses_logical_offsets_and_only_mounts_the_destination() {
    use ruvis::ui::{Error, ListAlign::*};
    for scale in [1., 1.25, 2.] {
        let mut s = Scene::new(400, 300, scale).unwrap();
        let v = viewport(&mut s);
        let calls = Rc::new(Cell::new(0));
        let count = calls.clone();
        s.virtual_list(v, 1_000_000, 20., move |i| {
            count.set(count.get() + 1);
            row(i)
        })
        .unwrap();
        assert!(s.scroll_to_index(v, 500_000, Center).unwrap());
        s.render().unwrap();
        assert_eq!(s.virtual_rows(v).unwrap().0, 499_998);
        assert_eq!(calls.get(), 6);
        assert_eq!(s.scroll_range(v).unwrap().0, 9_999_960.);
        assert!(!s.scroll_to_index(v, 500_000, Nearest).unwrap());
        assert!(s.scroll_to_index(v, 500_003, Nearest).unwrap());
        assert_eq!(s.scroll_range(v).unwrap().0, 9_999_980.);
        assert!(s.scroll_to_index(v, 999_999, Start).unwrap());
        s.render().unwrap();
        assert_eq!(s.virtual_rows(v).unwrap().0, 999_995);
        assert_eq!(s.scroll_to_index(v, 1_000_000, Start), Err(Error::Invalid));
        assert_eq!(s.scroll_to_key(v, 2, End), Err(Error::Invalid));
        assert_eq!(s.scroll_range(v).unwrap().0, 19_999_900.);
        assert!(s.scroll_to_index(v, 0, End).unwrap());
        assert_eq!(s.scroll_range(v).unwrap().0, 0.);
    }
}
#[test]
fn keyed_seek_tracks_reorders_and_fractional_heights() {
    use ruvis::ui::{Error, ListAlign::*};
    let mut s = Scene::new(400, 300, 1.).unwrap();
    let v = viewport(&mut s);
    let mut data = vec![(1, 40.5), (2, 100.), (3, 24.5), (4, 210.), (u64::MAX, 30.)];
    s.keyed_list(v, &data, |_, _, _| Ok(())).unwrap();
    s.render().unwrap();
    assert!(s.keyed_row(v, u64::MAX).is_none());
    assert!(s.scroll_to_key(v, u64::MAX, Nearest).unwrap());
    s.render().unwrap();
    assert!(s.keyed_row(v, u64::MAX).is_some());
    assert_eq!(s.scroll_range(v).unwrap().0, 305.);
    assert!(s.scroll_to_index(v, 2, Center).unwrap());
    assert_eq!(s.scroll_range(v).unwrap().0, 102.75);
    assert!(s.scroll_to_key(v, 4, Start).unwrap());
    s.scroll_to(v, 190.).unwrap();
    assert!(!s.scroll_to_key(v, 4, Nearest).unwrap());
    data.swap(1, 2);
    s.update_keyed(v, &data).unwrap();
    s.scroll_to_key(v, 3, Start).unwrap();
    assert_eq!(s.scroll_range(v).unwrap().0, 40.5);
    assert_eq!(
        s.update_keyed(v, &[(3, 30.), (3, 40.)]),
        Err(Error::Invalid)
    );
    assert!(!s.scroll_to_index(v, 1, Start).unwrap());
    s.update_keyed(v, &data[2..]).unwrap();
    assert_eq!(s.scroll_to_key(v, 3, End), Err(Error::Invalid));
    s.scroll_to_index(v, 1, End).unwrap();
    assert_eq!(s.scroll_range(v).unwrap().0, 210.);
}

#[test]
fn queued_seek_follows_keys_but_never_resurrects_removed_targets() {
    use ruvis::ui::{Error, ListAlign::*};
    let mut s = Scene::new(400, 300, 1.).unwrap();
    let v = viewport(&mut s);
    let mut data: Vec<_> = (0..10_000).map(|key| (key, 20.)).collect();
    s.keyed_list(v, &data, |_, _, _| Ok(())).unwrap();
    assert!(s.scroll_to_key(v, 77, Start).unwrap());
    assert!(!s.scroll_to_key(v, 77, Start).unwrap());
    assert_eq!(
        s.scroll_to_index(v, usize::MAX, Center),
        Err(Error::Invalid)
    );
    data.reverse();
    s.update_keyed(v, &data).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_range(v).unwrap().0, 9922. * 20.);
    assert!(s.keyed_row(v, 77).is_some());
    s.apply(vec![Change::Layout(v, Box::new(fixed(160., 0.)))])
        .unwrap();
    s.render().unwrap();
    assert!(s.scroll_to_key(v, 9998, Start).unwrap());
    s.update_keyed(v, &[]).unwrap();
    assert_eq!(s.scroll_to_index(v, 0, Start), Err(Error::Invalid));
    s.scroll_to(v, 0.).unwrap();
    s.update_keyed(v, &data).unwrap();
    s.scroll_to_key(v, 9998, Start).unwrap();
    data.remove(1);
    s.update_keyed(v, &data).unwrap();
    data.insert(1, (9998, 20.));
    s.update_keyed(v, &data).unwrap();
    s.apply(vec![Change::Layout(v, Box::new(fixed(160., 100.)))])
        .unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_range(v).unwrap().0, 0.);
    s.remove(v).unwrap();
    assert_eq!(s.scroll_to_key(v, 77, Start), Err(Error::Stale));
}
#[test]
fn direct_seek_interrupts_coasting_only_for_valid_targets() {
    use ruvis::ui::{Error, ListAlign::*};
    let mut s = Scene::new(400, 300, 1.).unwrap();
    let v = viewport(&mut s);
    s.virtual_list(v, 1000, 20.1, row).unwrap();
    s.render().unwrap();
    s.smooth_scroll(v, [0., 500.], [0., 0.], Duration::from_secs(1))
        .unwrap();
    assert_eq!(s.scroll_to_index(v, 1000, Center), Err(Error::Invalid));
    assert!(s.deadline().is_some());
    for i in [7, 13, 15, 30, 31, 55, 77, 89, 303, 511] {
        s.scroll_to_index(v, i, Start).unwrap();
        s.render().unwrap();
        assert_eq!(s.virtual_rows(v).unwrap().0, i);
    }
    assert!(s.deadline().is_none());
    let ordinary = viewport(&mut s);
    s.scroll_area(ordinary, 1000.).unwrap();
    assert_eq!(s.scroll_to_index(ordinary, 0, Start), Err(Error::Invalid));
}

#[test]
fn deferred_list_navigation_coalesces_and_respects_manual_scroll() {
    use ruvis::ui::{Event, ListAlign::*};
    let mut s = Scene::new(400, 300, 1.).unwrap();
    let v = viewport(&mut s);
    s.virtual_list(v, 100, 20., row).unwrap();
    s.trace(128);
    s.scroll_to_index(v, 20, Start).unwrap();
    s.scroll_to_index(v, 70, End).unwrap();
    s.render().unwrap();
    assert_eq!(s.scroll_range(v).unwrap().0, 1320.);
    assert_eq!(
        s.records()
            .filter(|r| matches!(r.event,Event::Scroll(h,1320.) if h==v))
            .count(),
        1
    );
    assert!(!s.scroll_to_index(v, 70, End).unwrap());
    assert_eq!(
        s.records()
            .filter(|r| matches!(r.event, Event::Scroll(..)))
            .count(),
        1
    );
    let second = viewport(&mut s);
    s.virtual_list(second, 100, 20., row).unwrap();
    s.scroll_to_index(second, 30, Start).unwrap();
    s.scroll_to(second, 0.).unwrap();
    s.render().unwrap();
    assert_eq!(s.virtual_rows(second).unwrap().0, 0);
}

#[test]
fn frame_batch_is_scoped_cancelable_and_uses_one_timestamp() {
    let mut s = Scene::new(200, 200, 1.).unwrap();
    let v = viewport(&mut s);
    let now = Instant::now();
    s.set_clock_time(Some(now));
    let pending = Rc::new(Cell::new(None));
    let token = pending.clone();
    let done = Rc::new(Cell::new(false));
    let mark = done.clone();
    s.request_frame(s.root(), move |scene, t| {
        assert_eq!(t, now);
        assert!(scene.cancel_frame(token.get().unwrap()));
        scene.remove(v).unwrap();
        scene.set_clock_time(Some(now + Duration::from_secs(1)));
        scene
            .request_frame(scene.root(), move |_, next| {
                assert_eq!(next, now + Duration::from_secs(1));
                mark.set(true);
            })
            .unwrap();
    })
    .unwrap();
    let id = s
        .request_frame(s.root(), |_, _| panic!("cancelled"))
        .unwrap();
    pending.set(Some(id));
    s.request_frame(v, |_, _| panic!("removed")).unwrap();
    s.request_frame(s.root(), move |_, t| assert_eq!(t, now))
        .unwrap();
    assert!(!Scene::new(10, 10, 1.).unwrap().cancel_frame(id));
    s.render().unwrap();
    assert!(s.frame_pending() && !done.get());
    assert!(!s.cancel_frame(id));
    s.render().unwrap();
    assert!(done.get() && !s.frame_pending());
    assert!(s.request_frame(v, |_, _| {}).is_err());
}

#[test]
fn scroll_observers_coalesce_seek_wheel_and_clamping() {
    use ruvis::ui::ListAlign;
    let mut s = Scene::new(400, 300, 2.).unwrap();
    let v = viewport(&mut s);
    let log = Rc::new(std::cell::RefCell::new(Vec::new()));
    let out = log.clone();
    let id = s
        .listen_scroll(v, move |e| out.borrow_mut().push(e))
        .unwrap();
    let other = s.listen_scroll(v, |_| panic!("detached")).unwrap();
    assert!(s.unlisten(other));
    s.virtual_list(v, 100, 20., row).unwrap();
    s.scroll_to_index(v, 10, ListAlign::Start).unwrap();
    s.render().unwrap();
    assert_eq!(log.borrow()[0].offset, [0., 200.]);
    s.scroll_to(v, 400.).unwrap();
    s.wheel(20, 20, 40.);
    s.render().unwrap();
    s.render().unwrap();
    assert_eq!(log.borrow().len(), 2);
    assert_eq!(log.borrow()[1].previous, [0., 200.]);
    assert_eq!(log.borrow()[1].offset, [0., 440.]);
    s.scroll_to(v, 99999.).unwrap();
    s.render().unwrap();
    assert_eq!(log.borrow()[2].offset, [0., 1900.]);
    s.remove(v).unwrap();
    assert!(!s.unlisten(id));
    s.render().unwrap();
}

#[test]
fn double_press_uses_time_and_separate_physical_radii() {
    use ruvis::ui::{DoubleClickSettings, Gesture};
    for (dt, x, y, ok) in [
        (101, 0, 0, false),
        (100, 2, 6, true),
        (99, 3, 0, false),
        (99, 0, 7, false),
    ] {
        let mut s = Scene::new(400, 300, 2.).unwrap();
        let v = viewport(&mut s);
        s.control(v, "Test", Role::Button).unwrap();
        s.render().unwrap();
        s.set_double_click_settings(Some(DoubleClickSettings {
            interval: Duration::from_millis(100),
            radius: [2, 6],
        }));
        let seen = Rc::new(Cell::new(false));
        let out = seen.clone();
        s.on_gesture(v, move |_, g| {
            out.set(*g == Gesture::Double(10 + x, 10 + y));
            true
        })
        .unwrap();
        let t = Instant::now();
        s.dispatch_at(Input::Down(10, 10), t);
        s.dispatch_at(Input::Up(10, 10), t);
        s.dispatch_at(Input::Down(10 + x, 10 + y), t + Duration::from_millis(dt));
        assert_eq!(seen.get(), ok);
        s.set_double_click_settings(None);
        assert_eq!(s.double_click_settings(), DoubleClickSettings::system());
    }
}

#[cfg(all(windows, feature = "desktop"))]
#[test]
fn windows_click_thresholds_reach_the_default_router() {
    use ruvis::ui::Gesture;
    let (ms, [w, h]) = ruvis_surface_win::double_click_metrics();
    assert!(ms > 0 && w > 0 && h > 0);
    let (x, y) = ((w / 2) as i32, (h / 2) as i32);
    eprintln!("double click {ms}ms, rectangle {w}x{h}, radius {x}x{y}");
    for (dt, dx, dy, expected) in [
        (ms, x, y, true),
        (ms + 1, 0, 0, false),
        (ms, x + 1, 0, false),
        (ms, 0, y + 1, false),
    ] {
        let mut s = Scene::new(400, 300, 1.).unwrap();
        let v = viewport(&mut s);
        s.control(v, "Action", Role::Button).unwrap();
        s.render().unwrap();
        let seen = Rc::new(Cell::new(false));
        let out = seen.clone();
        s.on_gesture(v, move |_, event| {
            if matches!(event, Gesture::Double(..)) {
                out.set(true);
            }
            true
        })
        .unwrap();
        let t = Instant::now();
        s.dispatch_at(Input::Down(5, 5), t);
        s.dispatch_at(Input::Up(5, 5), t);
        s.dispatch_at(
            Input::Down(5 + dx, 5 + dy),
            t + Duration::from_millis(dt.into()),
        );
        assert_eq!(seen.get(), expected);
    }
}

#[test]
fn raw_preview_capture_and_button_chords() {
    use ruvis::ui::{Contact, PointerDevice::Mouse, PointerPhase::*, RawInput, RawReply};
    let mut s = Scene::new(200, 125, 1.25).unwrap();
    let root = s.root();
    let a = s.append(root, fixed(50., 50.), row(0)).unwrap();
    s.render().unwrap();
    let log = Rc::new(std::cell::RefCell::new(Vec::new()));
    let out = log.clone();
    s.on_raw_input(move |sc, event| {
        assert_eq!(sc.scale_factor(), 1.25);
        out.borrow_mut().push(event.clone());
        RawReply {
            prevent_default: true,
            capture: matches!(
                event,
                RawInput::Pointer {
                    buttons: 1,
                    button: 0,
                    ..
                }
            )
            .then_some(Some(a)),
        }
    });
    let c = Contact {
        id: u64::MAX,
        phase: Start,
        position: [1.5, 2.5],
        pressure: None,
        tilt: None,
        device: Mouse,
    };
    let id = c.id;
    assert!(s.preview_pointer(c, 0, Default::default()));
    assert!(
        matches!(log.borrow()[0],RawInput::Pointer{hit:Some(h),buttons:1,is_primary:true,..} if h==a)
    );
    assert!(s.preview_pointer(
        Contact {
            position: [201., 2.],
            ..c
        },
        2,
        Default::default()
    ));
    assert!(
        matches!(log.borrow()[2],RawInput::Pointer{hit:None,target:Some(h),buttons:3,..} if h==a)
    );
    s.preview_pointer(Contact { phase: End, ..c }, 0, Default::default());
    assert_eq!(s.pointer_capture(id), Some(a));
    s.set_pointer_capture(id, Some(root)).unwrap();
    s.preview_pointer(Contact { phase: End, ..c }, 2, Default::default());
    assert_eq!(s.pointer_capture(id), None);
    assert!(s.set_pointer_capture(id, Some(a)).is_err());
    let edges: Vec<_> = log
        .borrow()
        .iter()
        .filter_map(|e| match e {
            RawInput::Capture { target, gained, .. } => Some((*target, *gained)),
            _ => None,
        })
        .collect();
    assert_eq!(edges, [(a, true), (a, false), (root, true), (root, false)]);
}

#[test]
fn raw_touch_removal_blur_and_keyboard_default() {
    use ruvis::ui::*;
    let mut s = Scene::new(160, 100, 1.).unwrap();
    let root = s.root();
    let a = viewport(&mut s);
    s.render().unwrap();
    s.on_key(root, |_, _| panic!("legacy key should be cancelled"))
        .unwrap();
    let log = Rc::new(std::cell::RefCell::new(Vec::new()));
    let out = log.clone();
    s.on_raw_input(move |_, e| {
        out.borrow_mut().push(e.clone());
        RawReply {
            prevent_default: true,
            ..Default::default()
        }
    });
    assert!(s.route_physical_key(
        &KeyInput {
            pressed: true,
            key: "Tab".into(),
            ..Default::default()
        },
        Some("Tab")
    ));
    assert!(s.preview_wheel([2., 3.], [4., 5.], true, Default::default()));
    for (id, h) in [(1, a), (2, root)] {
        s.preview_pointer(
            Contact {
                id,
                phase: PointerPhase::Start,
                position: [5., 8.],
                device: PointerDevice::Touch,
                pressure: None,
                tilt: None,
            },
            0,
            Default::default(),
        );
        s.set_pointer_capture(id, Some(h)).unwrap();
    }
    assert!(matches!(
        log.borrow()[4],
        RawInput::Pointer {
            is_primary: false,
            ..
        }
    ));
    s.remove(a).unwrap();
    assert_eq!(s.pointer_capture(1), None);
    assert_eq!(s.pointer_capture(2), Some(root));
    s.dispatch(Input::Blur);
    assert_eq!(s.pointer_capture(2), None);
    assert_eq!(
        log.borrow()
            .iter()
            .filter(|e| matches!(
                e,
                RawInput::Pointer {
                    contact: Contact {
                        phase: PointerPhase::Cancel,
                        ..
                    },
                    ..
                }
            ))
            .count(),
        2
    );
    s.clear_raw_input();
    assert!(!s.preview_wheel([0.; 2], [0.; 2], false, Default::default()));
}

#[test]
fn settled_scroll_reschedules_and_unsubscribes() {
    let mut s = Scene::new(160, 100, 1.).unwrap();
    let t = Instant::now();
    let at = |n| t + Duration::from_millis(n);
    s.set_clock_time(Some(t));
    let h = viewport(&mut s);
    s.virtual_list(h, 100, 20., row).unwrap();
    s.render().unwrap();
    let got = Rc::new(Cell::new(None));
    let out = got.clone();
    let listener = s.listen_scroll_end(h, move |e| out.set(Some(e))).unwrap();
    s.scroll_to(h, 10.).unwrap();
    s.render().unwrap();
    s.tick(at(90));
    s.scroll_to(h, 20.).unwrap();
    s.render().unwrap();
    s.tick(at(209));
    assert!(got.get().is_none());
    s.tick(at(210));
    let c = got.take().unwrap();
    assert_eq!(c.previous, [0., 0.]);
    assert_eq!(c.offset, [0., 20.]);
    s.scroll_to(h, 30.).unwrap();
    s.render().unwrap();
    assert!(s.unlisten(listener));
    s.tick(at(400));
    assert!(got.get().is_none());
}

#[test]
fn edit_preview_reports_committed_change_and_ime_cancellation() {
    use ruvis::ui::{Edit, EditOutcome::*};
    let mut s = Scene::new(160, 100, 1.).unwrap();
    let h = viewport(&mut s);
    s.text_field(h, "field", "").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let events = Rc::new(std::cell::RefCell::new(Vec::new()));
    let out = events.clone();
    s.on_edit_preview(move |sc, target, cmd| {
        assert_eq!(target, h);
        if matches!(cmd, Edit::Commit(_)) {
            assert!(sc.editor(h).unwrap().composing());
        }
        matches!(cmd, Edit::Commit(_) | Edit::Preedit(..) | Edit::Paste(_))
    });
    s.on_edit_result(move |sc, target, _, result| {
        assert_eq!(target, h);
        if result == Prevented {
            assert!(!sc.editor(h).unwrap().composing());
        }
        out.borrow_mut().push(result);
    });
    s.edit(Edit::Backspace);
    s.edit(Edit::Type("A".into()));
    s.edit(Edit::Paste("B".into()));
    s.edit(Edit::Preedit("文".into(), None));
    s.edit(Edit::Commit("文".into()));
    assert_eq!(s.editor(h).unwrap().text(), "A");
    s.clear_edit_preview();
    s.edit(Edit::Commit("文".into()));
    assert_eq!(s.editor(h).unwrap().text(), "A文");
    s.set_editor_read_only(h, true).unwrap();
    s.edit(Edit::Delete);
    s.clear_edit_result();
    s.edit(Edit::All);
    assert_eq!(
        *events.borrow(),
        [
            Unchanged, Changed, Prevented, Unchanged, Prevented, Changed, ReadOnly
        ]
    );
}

#[test]
fn pointer_cancel_preserves_popup_and_its_keyboard_focus() {
    let mut s = Scene::new(360, 240, 1.).unwrap();
    let owner = viewport(&mut s);
    s.control(owner, "Owner", Role::Button).unwrap();
    s.render().unwrap();
    let menu = s.popup(owner, 100., 60., row(5)).unwrap();
    let item = s.append(menu, fixed(100., 30.), row(1)).unwrap();
    s.control(item, "Item", Role::Button).unwrap();
    s.render().unwrap();
    let [x, y, _, _] = s.bounds(item).unwrap().unwrap().edges();
    s.dispatch(Input::Down(x + 1, y + 1));
    assert_eq!(s.captured(), Some(item));
    s.cancel_pointer_action();
    assert_eq!(s.active_popup(), Some(menu));
    assert_eq!(s.captured(), None);
    assert_eq!(s.focused(), Some(item));
    assert_eq!(s.dispatch(Input::Up(x + 1, y + 1)), None);
}

#[test]
fn fixed_labels_rebind_without_measurement_or_stale_pixels() {
    for scale in [1., 1.25, 2.] {
        let make = || {
            let mut s = Scene::new(420, 300, scale).unwrap();
            s.set_render_timing(true);
            let h = viewport(&mut s);
            s.virtual_list(h, 1_000_000, 20., |i| {
                Visual::Text(format!("Row {i}"), 14., 400, Ink::Rgb(0))
            })
            .unwrap();
            s.render().unwrap();
            (s, h)
        };
        let (mut s, h) = make();
        let slots = s.virtual_rows(h).unwrap().1.to_vec();
        for offset in [20., 40., 21., 0., 16000000., 15999980.] {
            s.scroll_to(h, offset).unwrap();
            let stats = s.render().unwrap();
            assert_eq!((stats.layout_passes, stats.measurements), (0, 0));
            if offset == 20. {
                assert!(stats.rasterized <= 1, "{}", stats.rasterized);
            }
            assert_eq!(s.virtual_rows(h).unwrap().1, slots);
            let (mut other, v) = make();
            other.scroll_to(v, offset).unwrap();
            other.render().unwrap();
            assert!(s.pixels() == other.pixels());
        }
        s.apply(vec![Change::Layout(slots[0], Box::new(fixed(90., 20.)))])
            .unwrap();
        s.render().unwrap();
        s.scroll_to(h, 100.).unwrap();
        assert!(s.render().unwrap().layout_passes > 0);
    }
}

#[test]
#[ignore = "Long-running release validation of the fixed-row pool"]
fn fixed_label_soak() {
    let mut s = Scene::new(420, 300, 1.25).unwrap();
    let h = viewport(&mut s);
    s.set_render_timing(true);
    s.virtual_list(h, 1_000_000, 20., |i| {
        Visual::Text(format!("Record {i}"), 14., 400, Ink::Rgb(0))
    })
    .unwrap();
    s.render().unwrap();
    let baseline = s.pixels().to_vec();
    let slots = s.virtual_rows(h).unwrap().1.to_vec();
    let mut peak = 0;
    for cycle in 0..100 {
        for i in (1..=100).chain((0..100).rev()) {
            s.scroll_to(h, 20. * f64::from(i)).unwrap();
            let stats = s.render().unwrap();
            assert_eq!((stats.layout_passes, stats.measurements), (0, 0));
            assert!(stats.rasterized <= 2);
            assert_eq!(s.virtual_rows(h).unwrap().1, slots);
            peak = peak.max(s.pixel_bytes());
        }
        assert!(s.pixels() == baseline);
        if cycle % 20 == 0 {
            println!(
                "cycle {cycle} bytes {} peak {peak} caches {:?}",
                s.pixel_bytes(),
                s.text_cache_entries()
            );
        }
    }
    println!("final bytes {} peak {peak}", s.pixel_bytes());
}

#[test]
fn composition_veto_suppresses_direct_following_commit_then_allows_typing() {
    use ruvis::ui::{Edit, EditOutcome};
    let mut s = Scene::new(160, 100, 1.).unwrap();
    let h = viewport(&mut s);
    s.text_field(h, "Field", "").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let starts = Rc::new(Cell::new(0));
    let count = starts.clone();
    s.on_composition_start(move |_, _| {
        count.set(count.get() + 1);
        true
    });
    s.on_edit_preview(|_, _, cmd| {
        assert!(matches!(cmd, Edit::Type(_)));
        false
    });
    s.on_edit_result(|_, _, cmd, result| match cmd {
        Edit::Preedit(..) | Edit::Commit(_) => assert_eq!(result, EditOutcome::Prevented),
        Edit::Type(_) => assert_eq!(result, EditOutcome::Changed),
        _ => unreachable!(),
    });
    for cmd in [
        Edit::Preedit("n".into(), None),
        Edit::Preedit("ni".into(), None),
        Edit::Commit("你".into()),
    ] {
        assert!(s.edit(cmd));
        let e = s.editor(h).unwrap();
        assert_eq!(e.preedit_offsets(), None);
        assert_eq!(e.display_text(), "");
        assert_eq!(e.selection_offsets(), [0, 0]);
    }
    assert_eq!(starts.get(), 1);
    s.edit(Edit::Type("B".into()));
    assert_eq!(s.editor(h).unwrap().text(), "B");
}

#[test]
fn composition_start_veto_survives_empty_preedit_until_commit() {
    use ruvis::ui::{Edit, EditOutcome::*};
    let mut s = Scene::new(160, 100, 1.).unwrap();
    let h = viewport(&mut s);
    s.text_field(h, "field", "").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let calls = Rc::new(Cell::new(0));
    let count = calls.clone();
    s.on_composition_start(move |scene, target| {
        assert_eq!(target, h);
        assert!(!scene.editor(h).unwrap().composing());
        count.set(count.get() + 1);
        count.get() == 1
    });
    let seen = Rc::new(Cell::new(0));
    let preview = seen.clone();
    let started = calls.clone();
    s.on_edit_preview(move |_, _, cmd| {
        if matches!(cmd,Edit::Preedit(s,_) if !s.is_empty()) {
            assert_eq!(started.get(), 2);
        }
        preview.set(preview.get() + 1);
        false
    });
    let outcomes = Rc::new(std::cell::RefCell::new(Vec::new()));
    let log = outcomes.clone();
    s.on_edit_result(move |_, _, _, result| log.borrow_mut().push(result));
    s.edit(Edit::Preedit(String::new(), None));
    assert_eq!(calls.get(), 0);
    for t in ["a", "ab", ""] {
        s.edit(Edit::Preedit(t.into(), None));
    }
    s.edit(Edit::Commit("拒".into()));
    assert_eq!(calls.get(), 1);
    assert_eq!(seen.get(), 1);
    assert_eq!(
        outcomes.take(),
        [Unchanged, Prevented, Prevented, Prevented, Prevented]
    );
    assert_eq!(s.editor(h).unwrap().text(), "");
    for t in ["b", "bc"] {
        s.edit(Edit::Preedit(t.into(), None));
    }
    assert!(s.editor(h).unwrap().composing());
    s.edit(Edit::Commit("许".into()));
    assert_eq!(calls.get(), 2);
    assert_eq!(s.editor(h).unwrap().text(), "许");
    s.on_composition_start(|_, _| true);
    s.edit(Edit::Preedit("v".into(), None));
    s.clear_composition_start();
    s.edit(Edit::Commit("拒".into()));
    s.edit(Edit::Commit("A".into()));
    assert_eq!(s.editor(h).unwrap().text(), "许A");
    s.on_composition_start(|_, _| true);
    s.edit(Edit::Preedit("v".into(), None));
    s.blur_if_focused(h).unwrap();
    s.dispatch(Input::Focus(h));
    s.edit(Edit::Commit("B".into()));
    assert_eq!(s.editor(h).unwrap().text(), "许AB");
}

#[test]
fn composition_veto_restart_after_empty_and_cancel() {
    use ruvis::ui::Edit;
    let mut s = Scene::new(160, 100, 1.).unwrap();
    let h = viewport(&mut s);
    s.text_field(h, "field", "").unwrap();
    s.render().unwrap();
    s.dispatch(Input::Focus(h));
    let calls = Rc::new(Cell::new(0));
    let seen = calls.clone();
    s.on_composition_start(move |_, _| {
        seen.set(seen.get() + 1);
        seen.get() != 2
    });
    s.set_editor_read_only(h, true).unwrap();
    s.edit(Edit::Preedit("blocked".into(), None));
    s.set_editor_read_only(h, false).unwrap();
    s.edit(Edit::Commit("D".into()));
    assert_eq!(calls.get(), 0);
    for v in ["v", "", "", "a"] {
        s.edit(Edit::Preedit(v.into(), None));
    }
    assert_eq!(calls.get(), 2);
    assert!(s.editor(h).unwrap().composing());
    s.edit(Edit::Commit("A".into()));
    s.edit(Edit::Preedit("v".into(), None));
    s.edit(Edit::Cancel);
    s.edit(Edit::Commit("B".into()));
    assert_eq!(calls.get(), 3);
    assert_eq!(s.editor(h).unwrap().text(), "DAB");
}
