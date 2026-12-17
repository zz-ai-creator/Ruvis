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
