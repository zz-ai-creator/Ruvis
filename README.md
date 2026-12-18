# Ruvis

Ruvis is a native UI engine project written in Rust. The first alpha provides
pixel geometry and damage tracking for partial redraws. It uses no heap
allocation, supports `no_std` and has no dependencies. Windowing, widgets and
rendering are outside the scope of this release.

[M9 engine architecture and delivery plan](docs/m9.md) · [简体中文](docs/m9.zh-CN.md)

[Integration contract v1](docs/integration.md) · [Initial Release measurements](docs/measurements.md) · [Performance pass](docs/performance.md)

[M10 application and desktop plan](docs/m10.md) · [简体中文](docs/m10.zh-CN.md)

[Optional Windows GLES 3 / ANGLE D3D11 backend](docs/gles.md) · [简体中文](docs/gles.zh-CN.md)

## Run the development version

The default build retains the dependency-free geometry core. Enable `ui` for
a retained scene with offscreen rendering or `desktop` for a native window.
Software remains the default desktop renderer. The optional `gles` feature enables per-window ANGLE selection. See [platform probes](docs/platforms.md) for native library requirements, experimental targets and browser coverage.
Optional builds require Rust 1.96 or newer and system fonts for text. Parley shapes and lays out text for both renderers. Fontique discovers fonts (using system Fontconfig on Linux). Swash rasterizes glyphs, with DirectWrite masks for eligible Windows faces.
Run from the repository root.

```sh
cargo run --locked --features desktop --example settings
cargo run --locked --features desktop --example settings -- --smoke
cargo run --locked --features desktop --example settings -- --history
cargo run --locked --features ui --example trace
cargo test --locked --all-features --all-targets
cargo test --locked --all-features --doc
```

The settings example supports four pages, accent selection and in-memory switches.
Use Tab or Shift+Tab to move focus, Enter or Space to activate and Escape to
cancel a pointer press. Open General → Workspace name to test single-line editing,
selection, clipboard shortcuts and the system input method. Settings last
until the window closes. The demo does not change operating system settings. Smoke mode saves `target/settings.png`, wakes the window from another
thread, verifies a partial update, requests a resize and exits. Use `--snapshot`
for a single offscreen image without opening a window.

Open Notifications or use `--history` for a generated history of 100,000 events.
Scroll with the wheel or focus the list and use the arrow keys, Page Up,
Page Down, Home and End. Open the sort menu and choose an order with the
arrow keys and Enter. Escape dismisses the menu. Reduce motion skips the
menu color transition.

## Workspace

- [crates/ruvis/src](crates/ruvis/src) contains the public library, geometry core, retained UI and desktop host.
- [crates/ruvis-dwrite](crates/ruvis-dwrite) isolates Windows DirectWrite glyph mask generation for the UI feature.
- [crates/ruvis/tests](crates/ruvis/tests) exercises the public API.
- [crates/ruvis/examples](crates/ruvis/examples) contains the settings preview and its artwork.
- [docs](docs/) contains engine design and milestones.

## Track a moving element

Invalidate both the old and new bounds. At frame time, take the smallest
rectangle covering all visible changes. A single bounding box may overdraw
the gap between distant updates.

```rust
use ruvis::{Damage, Rect};

let mut damage = Damage::new(100, 80);
damage.invalidate(Rect::new(-5, 8, 15, 28).unwrap());
damage.invalidate(Rect::new(10, 8, 30, 28).unwrap());
assert_eq!(damage.take(), Rect::new(0, 8, 30, 28));
assert_eq!(damage.take(), None);
```

Coordinates are physical pixels. The origin is the top left. Right and bottom
edges are exclusive. After resizing, create a new tracker and invalidate the
whole surface before presenting.

## License

MIT

[Browser Settings example and input tests](docs/web-settings.md)
