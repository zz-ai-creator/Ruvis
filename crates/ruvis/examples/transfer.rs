//! Drag a payload within a window or across two scenes. Both accept file drops.
use ruvis::{
    desktop::{WindowSpec, run_windows},
    ui::{taffy::prelude::*, *},
};
use std::{cell::RefCell, rc::Rc};
fn label(value: &str) -> Visual {
    Visual::Text(value.into(), 16., 400, Ink::Rgb(0x172b48))
}
fn row(s: &mut Scene, top: f32, v: Visual) -> Handle {
    s.append(
        s.root(),
        Style {
            position: Position::Absolute,
            inset: Rect {
                left: length(18.),
                right: length(18.),
                top: length(top),
                bottom: auto(),
            },
            size: Size {
                width: auto(),
                height: length(38.),
            },
            ..Default::default()
        },
        v,
    )
    .unwrap()
}
fn window(name: &str, smoke: bool) -> WindowSpec {
    let mut s = Scene::new(390, 164, 1.).unwrap();
    let source = row(&mut s, 16., label(&format!("Drag from {name}")));
    let target = row(&mut s, 60., Visual::Panel(Ink::Rgb(0xcef0ee), 5.));
    let status = row(&mut s, 112., label("Drop on the shaded area"));
    s.set_selectable(status, true).unwrap();
    s.set_cursor(status, Some(Cursor::Text)).unwrap();
    s.set_cursor(source, Some(Cursor::Grab)).unwrap();
    s.set_drag_source(
        source,
        Some(
            DragOffer::new(
                Transfer::Text(name.into()),
                Some(Transfer::Image(
                    16,
                    16,
                    [20, 110, 125, 230].repeat(256).into(),
                )),
            )
            .unwrap(),
        ),
    )
    .unwrap();
    let received = Rc::new(RefCell::new(None));
    let destination = name.to_owned();
    let message = received.clone();
    s.on_drop(target, move |phase, _, data| {
        let text = match data {
            Transfer::Text(t) => format!("Received {t}"),
            Transfer::Files(f) => format!("Received {} file(s)", f.len()),
            _ => return false,
        };
        if phase == DropPhase::Drop {
            println!("{destination}: {text}");
            message.replace(Some(text));
        }
        true
    })
    .unwrap();
    let mut w = WindowSpec::new(format!("Transfer · {name}"), s);
    w.before_render = Box::new(move |s| {
        if let Some(text) = received.take() {
            s.apply(vec![Change::Visual(status, label(&text))]).unwrap();
            s.announce(text, false)
        }
    });
    if smoke {
        let mut started = false;
        let expected = format!("Received {name}");
        w.presented = Box::new(move |scene, _, wake| {
            if started {
                assert_eq!(scene.announcement().unwrap().0, expected);
                assert!(wake.close());
            } else {
                started = true;
                assert!(wake.request_redraw())
            }
        });
        let mut before = w.before_render;
        let mut frame = 0;
        w.before_render = Box::new(move |s| {
            if frame == 1 {
                let [l, t, r, b] = s.bounds(source).unwrap().unwrap().edges();
                let [_, a, _, c] = s.bounds(target).unwrap().unwrap().edges();
                let (x, y, z) = ((l + r) / 2, (t + b) / 2, (a + c) / 2);
                s.dispatch(Input::Down(x, y));
                s.pointer_move(x, z);
                assert!(s.drag_offer().is_some());
                s.dispatch(Input::Up(x, z));
            }
            frame += 1;
            before(s)
        });
    }
    w
}
fn main() {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    run_windows(vec![window("North", smoke), window("South", smoke)]).unwrap()
}
