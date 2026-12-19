# Your first scene

[Documentation](README.md) · [简体中文](start.zh-CN.md)

Run the [trace example](../crates/ruvis/examples/trace.rs) from the repository root to exercise layout and input without a window.

```sh
cargo run --locked -p ruvis --features ui --example trace
```

The example records one activation. To see how it works, create a binary crate and enable the UI feature.

```toml
[dependencies]
ruvis = { version = "0.2.0", features = ["ui"] }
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

## Build a desktop counter

In a new Rust binary project, add Ruvis and replace `src/main.rs` with the code below.
Run `cargo run` and click the counter, or press Tab and then Enter.

```sh
cargo add ruvis@0.2.0 --features desktop
```

```rust
use ruvis::desktop;
use ruvis::ui::{Change, Ink, Role, Scene, Visual};

fn main() -> Result<(), String> {
    let mut scene = Scene::new(320, 120, 1.0).unwrap();
    let label = |n| Visual::Text(format!("Clicks: {n}"), 24.0, 600, Ink::Accent);
    let button = scene.append(scene.root(), Default::default(), label(0)).unwrap();
    scene.control(button, "Increment counter", Role::Button).unwrap();

    let mut count = 0;
    desktop::run_interactive(
        "Counter",
        scene,
        move |scene, target| {
            if target == button {
                count += 1;
                scene.apply(vec![Change::Visual(button, label(count))]).unwrap();
            }
        },
        |_, _, _| {},
    )
}
```

[Scene ownership and frame lifecycle](architecture.md) · [Pointer, keyboard and focus](input.md)
