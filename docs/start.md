# Your first scene

[Documentation](README.md) · [简体中文](start.zh-CN.md)

Run the [trace example](../crates/ruvis/examples/trace.rs) from the repository root to exercise layout and input without a window.

```sh
cargo run --locked -p ruvis --features ui --example trace
```

The example records one activation. To see how it works, create a binary crate beside the checkout and depend on the local source.

```toml
[dependencies]
ruvis = { path = "../Ruvis/crates/ruvis", features = ["ui"] }
```

Put this in `src/main.rs` and run `cargo run`. The panel has an accessible name and no visible text. The last assertion checks the center pixel.

```rust
use ruvis::ui::{taffy::prelude::*, Change, Ink, Input, Role, Scene, Visual};

fn main() {
    let mut scene = Scene::new(160, 64, 1.0).unwrap();
    let button = scene.append(
        scene.root(),
        Style {
            size: Size { width: length(120.), height: length(40.) },
            ..Default::default()
        },
        Visual::Panel(Ink::Accent, 6.),
    ).unwrap();
    scene.control(button, "Save", Role::Button).unwrap();
    scene.render().unwrap();

    scene.dispatch(Input::Down(10, 12));
    assert_eq!(scene.dispatch(Input::Up(10, 12)), Some(button));
    scene.apply(vec![Change::Accent(0x6244ce)]).unwrap();
    let frame = scene.render().unwrap();
    assert!(frame.damage.is_some());
    assert_eq!(scene.pixels()[20 * 160 + 60] & 0xffffff, 0x6244ce);
}
```

Render before dispatching pointer input so hit testing uses resolved bounds. The activation identifies the handle. The application decides how to update it. To see a visible window, run the [desktop example](../README.md#run-settings).

[Scene ownership and frame lifecycle](architecture.md) · [Pointer, keyboard and focus](input.md)
