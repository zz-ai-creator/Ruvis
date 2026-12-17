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
