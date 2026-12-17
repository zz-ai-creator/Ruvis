//! A deterministic host-side integration trace with no desktop dependencies.
use ruvis::ui::{
    CAPABILITIES, CONTRACT_VERSION, Change, Event, Ink, Input, Role, Scene, Visual,
    taffy::prelude::*,
};

fn main() {
    let mut scene = Scene::new(160, 64, 1.0).unwrap();
    println!("contract {CONTRACT_VERSION} {CAPABILITIES:?}");
    let button = scene
        .append(
            scene.root(),
            Style {
                size: Size {
                    width: length(120.),
                    height: length(40.),
                },
                ..Default::default()
            },
            Visual::Panel(Ink::Accent, 6.),
        )
        .unwrap();
    scene
        .control(button, "Toggle", Role::Switch(false))
        .unwrap();
    scene.render().unwrap();
    scene.trace(32);
    scene.dispatch(Input::Down(10, 12));
    if let Some(h) = scene.dispatch(Input::Up(10, 12)) {
        scene.control(h, "Toggle", Role::Switch(true)).unwrap();
        scene.apply(vec![Change::Accent(0x6244ce)]).unwrap();
    }
    scene.render().unwrap();
    let snapshot = scene.snapshot().unwrap();
    assert_eq!(snapshot.focus, Some(button));
    assert_eq!(snapshot.capture, None);
    let mut activations = 0;
    for r in scene.drain_records() {
        println!("{} {:?}", r.sequence, r.event);
        if r.event == Event::Activate(button) {
            activations += 1;
        }
    }
    assert_eq!(activations, 1);
}
