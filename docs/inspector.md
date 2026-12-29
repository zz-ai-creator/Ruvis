# Inspector and frame diagnostics

[简体中文](inspector.zh-CN.md) · [Guide index](README.md)

## Architecture and implementation sequence

1. Gate the inspector behind an optional feature using ui-core and a JSON encoder. No additional node storage, workers or frame hooks are installed by default.
2. Collect a read-only report on the UI thread from one completed scene, its matching Stats and an optional ImageCache. Pending layout or paint returns None. Walk the mounted tree including overlays and hidden nodes without materializing virtual data.
3. Separate logical boxes from physical draw order, clip and damage. Use the engine pointer test for live picking. Rectan`skia-gpu` in the offline view approximate geometry.
4. Join bounded trace records, current focus and capture, frame timings, backend notices and resource counters. Omit labels, text, pixels, clipboard contents, paths and free-form fallback errors.
5. Exercise the independent offline viewer, input order, redaction, stale handles, hidden nodes, scale factors and feature isolation.

## Use

From this checkout (the feature postdates 0.2.5), run

```sh
cargo run --locked -p ruvis --features inspector --example inspector
```

Open `target/inspector/index.html`. Switch between initial, pressed and released frames. Select a tree node, hover or click a rectangle, toggle Damage and switch between Node, Frame, Events and Paint. Open JSON accepts a single report or a nonempty array such as `target/inspector/frames.json`. Use trusted, size-limited input. No server or network is required.

Enable `ruvis/inspector` and look for `("inspector", 1)` in `ui::CAPABILITIES`.
For software frames use the following sequence. Desktop hosts should pass the same window's Stats from the presentation callback. The caller must pair reports with the correct frame.

```rust
scene.trace(128);
scene.set_render_timing(true);
// Dispatch application input here.
let frame = scene.render()?;
if let Some(report) = scene.inspect(&frame, None) {
    println!("{report}");
}
if let Some(hit) = scene.inspect_pick(40, 30) {
    let node_id = scene.inspect_id(hit)?;
    println!("{node_id}");
}
```

## Report v1

- `size` is physical, `scale` is pixels per logical unit. Nodes are breadth-first with layout parents. IDs encode scene and generational slot as strings, local to this process. Retired handles return Stale.
- `nodes[].box` is nullable. Its logical border size and padding-relative content x/y/width/height are separate from snapped deviceContent width/height. Edges are left, top, right, bottom. scrollY reports offset and maximum. Visibility does not imply pixels were painted. Role descriptions are for display.
- `draw` is ordered. Bounds, clips, damage and regions use physical client edges with exclusive right and bottom. For live picking use inspect_pick. A miss or pending frame returns None. Offline rectan`skia-gpu` omit exact masks and occlusion.
- `events` reads the existing ring without draining it. Deduplicate overlapping reports by seq within one trace session. Resetting capacity also resets sequence. trace(0) clears and disables tracing. capture is primary capture. pointerCaptures pairs explicit pointer IDs with target IDs. Host propagation and raw key content are outside this trace.
- `frame` durations are nanoseconds. Collection and text timings overlap enclosing stages. Native timing is unavailable in the browser. Desktop presentNs includes work through submission, excluding display scanout. Inspect renderer and fallback flags before claiming hardware use.
- `resources` uses resource_usage. pixelBytes includes scratch buffers. textEntries counts entries. imageBytes is null without a supplied cache. These are partial counters, not process totals. notices flag a missing trace prefix, provisional presentation, GPU fallback, effect fallback and readback.
- Capture allocates in proportion to mounted nodes, draws and retained records. Box and visibility queries also walk ancestors. Sample on demand, bound frame history and review coordinates, roles, device names and geometry before sharing.

## Regression

Run `cargo test --locked -p ruvis --features inspector --test inspector`. Add `skia-gpu` to exercise synthetic GPU diagnostics. After running the example, install Python Playwright and run `python tools/test_inspector.py <chrome-executable>`. Test actual device performance and scanout separately.
