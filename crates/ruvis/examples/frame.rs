//! Apply keyboard focus styling before the current presentation.
use ruvis::{
    desktop,
    ui::{taffy::prelude::*, *},
};
fn main() {
    let mut s = Scene::new(320, 160, 1.).unwrap();
    s.set_direct_present(false);
    let button = s
        .append(
            s.root(),
            Style {
                size: Size {
                    width: percent(1.),
                    height: percent(1.),
                },
                ..Default::default()
            },
            Visual::Empty,
        )
        .unwrap();
    s.control(button, "Continue", Role::Button).unwrap();
    let mut phase = 0;
    const IDLE: u32 = 0x42516a;
    const FOCUSED: u32 = 0x2059bf;
    desktop::run_with_frame(
        "Frame styles",
        s,
        |_, _| {},
        move |scene| {
            let color = if scene.control_state(button).unwrap().focus_visible {
                FOCUSED
            } else {
                IDLE
            };
            scene
                .apply(vec![Change::Visual(
                    button,
                    Visual::Panel(Ink::Rgb(color), 0.),
                )])
                .unwrap();
        },
        |scene, _, wake| {
            let bounds = scene.bounds(button).unwrap().unwrap().edges();
            let center = (bounds[3] / 2 * bounds[2] + bounds[2] / 2) as usize;
            let state = scene.control_state(button).unwrap();
            assert_eq!(
                scene.pixels()[center],
                if state.focus_visible { FOCUSED } else { IDLE }
            );
            match phase {
                0 => {
                    phase = 1;
                    assert!(wake.input(Input::Down(10, 10)));
                    assert!(wake.input(Input::Up(10, 10)));
                }
                1 if scene.focused() == Some(button) && !state.pressed => {
                    phase = 2;
                    assert!(wake.input(Input::Tab(false)));
                }
                2 if state.focus_visible => {
                    phase = 3;
                    wake.close();
                }
                _ => {}
            }
        },
    )
    .unwrap();
    assert_eq!(phase, 3);
}
