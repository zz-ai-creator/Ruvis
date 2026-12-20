//! Exercise sibling and modal lifetime on a real desktop.
use ruvis::{
    desktop::{WindowCommand, WindowSpec, run_windows},
    ui::{Ink, Input, Role, Scene, Visual, taffy::prelude::*},
};
use std::{cell::Cell, rc::Rc};
fn main() {
    if std::env::args().any(|arg| arg == "--idle-close") {
        let scene = Scene::new(320, 200, 1.).unwrap();
        let mut spec = WindowSpec::new("Ruvis idle close", scene);
        spec.presented = Box::new(|_, _, _| eprintln!("presented"));
        run_windows(vec![spec]).unwrap();
        eprintln!("returned");
        return;
    }
    let seen = Rc::new(Cell::new(0u8));
    let mut specs = vec![];
    let activations = Rc::new(Cell::new(0));
    for i in 0..3 {
        let mut s = Scene::new(360, 200, 1.).unwrap();
        let h = s
            .append(
                s.root(),
                Style {
                    size: Size {
                        width: percent(1.),
                        height: percent(1.),
                    },
                    ..Default::default()
                },
                Visual::Panel(Ink::Rgb([0x345678, 0x234567, 0x567890][i]), 0.),
            )
            .unwrap();
        s.control(h, "Close", Role::Button).unwrap();
        let mut spec = WindowSpec::new(format!("Window {}", i + 1), s);
        spec.decorated = i != 1;
        spec.transparent = i == 1;
        if i == 2 {
            spec.owner = Some(0);
            spec.modal = true;
        }
        let activated = activations.clone();
        if i == 0 {
            spec.activate = Box::new(move |_, _| activated.set(activated.get() + 1))
        }
        let marked = seen.clone();
        spec.presented = Box::new(move |_, _, wake| {
            if marked.get() & (1 << i) != 0 {
                return;
            }
            marked.set(marked.get() | (1 << i));
            wake.command(WindowCommand::Title(format!("Ready {}", i + 1)));
            if i == 0 {
                wake.input(Input::Click(h));
                let wake = wake.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(800));
                    wake.input(Input::Click(h));
                    wake.close();
                });
            } else if i == 2 {
                let w = wake.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    w.close();
                });
            } else {
                wake.close();
            }
        });
        specs.push(spec)
    }
    run_windows(specs).unwrap();
    assert_eq!(seen.get(), 7);
    assert_eq!(activations.get(), 1)
}
