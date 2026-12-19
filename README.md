<p align="center"><img src="assets/branding/icon.svg" width="96" height="96" alt="Ruvis"></p>

# Ruvis

[crates.io](https://crates.io/crates/ruvis) · [API](https://docs.rs/ruvis/latest/ruvis/)

**A retained-mode UI engine for Rust applications and UI frameworks.**

Build a scene once, update individual nodes and redraw the regions that changed. Ruvis handles layout, text, input, accessibility and rendering. Use it from Rust directly or connect a framework through the [scene API](docs/integration.md).

[简体中文](README.zh-CN.md) · [Documentation](docs/README.md) · [Platform support](docs/platforms.md) · [Examples](crates/ruvis/examples) · [First scene](docs/start.md) · [Limitations](docs/limitations.md) · [MIT license](LICENSE)

## Run Settings

Build the UI examples from the repository with a recent stable Rust toolchain (1.96 or later for these examples) and installed system fonts. Linux desktop builds also need a window system and Fontconfig.

```sh
git clone https://github.com/zz-ai-creator/Ruvis.git
cd Ruvis
cargo run --locked -p ruvis --features desktop --example settings
```

Open **General** to edit the workspace name. Open **Notifications** to scroll through 100,000 generated events. Settings stay in memory and disappear when the window closes.

For a browser build, follow [WebAssembly Settings](docs/web-settings.md). For a windowless run, try `cargo run --locked -p ruvis --features ui --example trace`.

Use `--snapshot` to write a frame without opening a window. See [the development guide](CONTRIBUTING.md#check-a-change) for the interactive window smoke test.

## Build a desktop counter

In a new Rust binary project, add Ruvis and replace `src/main.rs` with the code below.
Run `cargo run` and click the counter, or press Tab and then Enter.

```sh
cargo add ruvis@0.1.0 --features desktop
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

## Choose a feature

| Cargo feature | What it enables |
| --- | --- |
| Default (none) | Allocation-free `no_std` pixel geometry and damage tracking, with no dependencies |
| `ui` | Retained scene, Taffy layout, Parley text, editing, images and offscreen software rendering |
| `desktop` | Native window, input, clipboard and accessibility integration, with software rendering by default |
| `gles` | Desktop with optional ANGLE acceleration, selected per scene |
| `webgl2` | Browser GPU submission for a WebAssembly host |
| `authoring` | [Document editing, graphic groups, path operations, color and export](docs/authoring.md) |
| `media` | Animated GIF, APNG, WebP and still AVIF decoding |
| `texture` / `texture-d3d11` | Shared frame protocol / Windows D3D11 texture import |

## Rendering support

| Target | Software | Optional acceleration |
| --- | --- | --- |
| Windows | Desktop | ANGLE D3D11 |
| Linux | Desktop | Experimental ANGLE Vulkan on X11 |
| macOS | Desktop | Experimental ANGLE Metal |
| Browser | WebAssembly + Canvas 2D | WebGL2, implemented by the browser |

ANGLE is loaded at runtime and distributed separately. An enabled feature alone does not prove a GPU is active. See [renderer checks and limitations](docs/platforms.md) for the tested configurations and [Windows deployment](docs/gles.md) for driver setup.

## Contributing

Start with the [development guide](CONTRIBUTING.md). The [documentation index](docs/README.md) links to the integration contract, rendering guides, benchmarks and design history.
