//! Framework-independent control contracts and render timings.
use ruvis::ui::{taffy::prelude::*, *};
use std::time::Instant;
fn box_at(x: f32, y: f32, w: f32, h: f32) -> Style {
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
    Visual::Panel(Ink::Rgb(0xeeeeee), 4.)
}
fn fixture(k: u32) -> (Scene, Handle, Handle, Handle, Handle) {
    let mut s = Scene::new(360 * k, 200 * k, k as f32).unwrap();
    let group = s
        .append(s.root(), box_at(10., 10., 340., 180.), Visual::Empty)
        .unwrap();
    s.control(group, "Preferences", Role::Group).unwrap();
    let mut h = vec![];
    for (i, (label, role)) in [
        ("Apply", Role::Button),
        ("Name", Role::TextInput),
        ("Choose", Role::Select(false)),
    ]
    .into_iter()
    .enumerate()
    {
        let id = s
            .append(group, box_at(10., 10. + 60. * i as f32, 320., 36.), panel())
            .unwrap();
        if role == Role::TextInput {
            s.text_field(id, label, "Hello").unwrap()
        } else {
            s.control(id, label, role).unwrap();
            s.append(
                id,
                box_at(10., 7., 290., 22.),
                Visual::Text(label.into(), 15., 400, Ink::Rgb(0x202020)),
            )
            .unwrap();
        }
        h.push(id);
    }
    s.render().unwrap();
    (s, group, h[0], h[1], h[2])
}
fn verify(k: u32) {
    let (mut s, group, button, input, select) = fixture(k);
    s.trace(128);
    let scale = k as i32;
    assert_eq!(s.semantic_parent(input), Some(group));
    assert_eq!(
        s.bounds(button).unwrap().unwrap().edges(),
        [20, 20, 340, 56].map(|v| v * scale)
    );
    let text = s
        .display_list()
        .iter()
        .find(|d| matches!(s.properties(d.node).unwrap().0, Visual::Text(..)))
        .unwrap()
        .node;
    let m = s.text_metrics(text, Some(290.)).unwrap();
    assert!(m.width > 0. && m.baseline > 0. && m.baseline < m.height);
    s.dispatch(Input::Tab(false));
    s.render().unwrap();
    assert!(s.control_state(button).unwrap().focus_visible);
    assert_eq!(s.pixels()[(20 * k * 360 * k + 22 * k) as usize], s.accent());
    let xy = 26 * scale;
    s.pointer_move(xy, xy);
    assert!(s.control_state(button).unwrap().hover);
    s.dispatch(Input::Down(xy, xy));
    assert!(s.control_state(button).unwrap().pressed);
    s.set_disabled(button, true).unwrap();
    assert_eq!(s.dispatch(Input::Up(xy, xy)), None);
    assert_eq!(s.hit_test(xy, xy), None);
    s.dispatch(Input::Focus(input));
    s.edit(Edit::All);
    s.edit(Edit::Preedit("ni".into(), Some((2, 2))));
    s.render().unwrap();
    assert!(s.caret_area().is_some());
    assert_eq!(s.editor(input).unwrap().text(), "Hello");
    s.edit(Edit::Commit("你好".into()));
    s.edit(Edit::Undo);
    assert_eq!(s.editor(input).unwrap().text(), "Hello");
    s.edit(Edit::Redo);
    assert_eq!(s.editor(input).unwrap().text(), "你好");
    s.dispatch(Input::Focus(select));
    let popup = s.popup(select, 100., 70., panel()).unwrap();
    let option = s.append(popup, box_at(0., 0., 140., 32.), panel()).unwrap();
    s.control(option, "First", Role::Option(true)).unwrap();
    s.render().unwrap();
    let rect = s.bounds(popup).unwrap().unwrap().edges();
    assert_eq!(rect, [20, 66, 120, 136].map(|v| v * scale));
    assert_eq!(s.focused(), Some(option));
    assert_eq!(s.hit_test(130 * scale, 70 * scale), None);
    s.dispatch(Input::Cancel);
    s.render().unwrap();
    assert_eq!(s.focused(), Some(select));
    assert!(s.bounds(option).is_err());
    assert!(
        s.records()
            .any(|r| matches!(r.event,Event::Edited(h) if h==input))
    );
    if std::env::args().any(|v| v == "--trace") {
        for r in s.records() {
            println!("{r:?}")
        }
    }
    println!(
        "scale={k} baseline={:.2} width={:.2} height={:.2}",
        m.baseline, m.width, m.height
    )
}
fn main() {
    for k in [1, 2] {
        let start = Instant::now();
        let (mut s, _, button, field, _) = fixture(k);
        let first = start.elapsed();
        let mut samples = vec![];
        for i in 0..220 {
            let now = Instant::now();
            let event = if i % 2 == 0 {
                Input::Down(30 * k as i32, 30 * k as i32)
            } else {
                Input::Up(30 * k as i32, 30 * k as i32)
            };
            s.dispatch(event);
            let pressed = s.control_state(button).unwrap().pressed;
            s.apply(vec![Change::Visual(
                button,
                if pressed {
                    Visual::Panel(Ink::Rgb(0x999999), 4.)
                } else {
                    panel()
                },
            )])
            .unwrap();
            s.render().unwrap();
            if i >= 20 {
                samples.push(now.elapsed());
            }
        }
        samples.sort();
        println!(
            "scale={k} first={first:?} p50={:?} p95={:?} retained_pixel_bytes={}",
            samples[99],
            samples[189],
            s.pixel_bytes()
        );
        s.dispatch(Input::Focus(field));
        s.render().unwrap();
        let mut times = Vec::new();
        let mut damaged = 0u64;
        for i in 0..220 {
            let start = Instant::now();
            s.edit(if i % 2 == 0 {
                Edit::Commit("a".into())
            } else {
                Edit::Backspace
            });
            let stats = s.render().unwrap();
            if i >= 20 {
                times.push(start.elapsed());
                for r in stats.regions {
                    let [l, t, r, b] = r.edges();
                    damaged += ((r - l) * (b - t)) as u64
                }
            }
        }
        times.sort();
        println!(
            "edit p50={:?} p95={:?} missed_60hz={} mean_damage={}",
            times[99],
            times[189],
            times.iter().filter(|t| t.as_secs_f64() > 1. / 60.).count(),
            damaged / 200
        );
        verify(k)
    }
}
#[test]
fn native_contract() {
    verify(1);
    verify(2)
}
