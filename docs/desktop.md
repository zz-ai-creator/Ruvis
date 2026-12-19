# Desktop event loop and windows

[Documentation](README.md) · [简体中文](desktop.zh-CN.md)

Use `desktop::run_interactive` for activation and presentation callbacks. Use `run_with_frame` to drain application changes before rendering. Keep blocking I/O and decoding on workers. Send a bounded batch through `Wake::update`. Success indicates queue admission. Inspect the presented scene for the visible result.

`desktop::run_with_frame` runs `before_render: impl FnMut(&mut Scene) + 'static` after window resize and before layout and paint. Read input and appearance and write styles for this frame. Geometry still reflects the previous layout. The callback does not schedule another frame. Only a successful presentation triggers `on_present`. Run `cargo run --features desktop --example frame` to verify pointer and keyboard focus changes.

## Multiple windows

Declare windows in owner-first order at startup. Wake handles address individual windows. Closing an owner closes descendants. Windows uses native ownership. Other platforms use host lifecycle and modal input routing. Transparency requests go to the window manager. RGB software buffers cannot guarantee per-pixel desktop transparency. Request a native drag during an active press. AccessKit exposes nested roles, values, disabled, expanded and selected states with focus and activation actions. Character-level assistive editing needs additional integration.

See [window ownership](../crates/ruvis/examples/windows.rs) and [frame callbacks](../crates/ruvis/examples/frame.rs).

[Platform backends and runtime checks](platforms.md) · [Pointer, keyboard and focus](input.md) · [Damage, caches and presentation](rendering.md)
