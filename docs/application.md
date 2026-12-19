# Application infrastructure

[简体中文](application.zh-CN.md) · [Architecture](architecture.md)

Each window owns a Scene. The host supplies contacts, a monotonic clock and display changes. The scene owns capture, scroll offsets, timelines, nodes and damage. Data providers own persistent row state. A platform adapter consumes the last painted geometry for accessibility. The core without default features has no window or rendering dependencies.

## Implementation order and acceptance

| Order | Integration | Check |
| --- | --- | --- |
| 1 | Configure scroll axes and chain policy before enabling motion | A nested viewport consumes its range exactly once |
| 2 | Register one TouchArena per gesture region | A second contact starts a transform and a stationary contact can win a hold |
| 3 | Drive tracks from the scene clock | Pause, resume and reverse preserve the last sample |
| 4 | Install background fields and an alpha mask | Transparent stops reveal the previous surface |
| 5 | Compose filtered groups | Each shadow sees the output of the preceding shadow |
| 6 | Mount visible cell subtrees | Resizing a track retains stable slots and revealing a distant row bounds the mount count |
| 7 | Create owned windows through the desktop event loop | Present both windows and close the owner |
| 8 | Publish geometry and accessible data after layout and paint | Combining marks share a grapheme and protected fields disclose no boxes |

## Input and time

Call `deadline()` after dispatch, wake at the earliest requested instant, then call `tick(now)` and render pending damage. Supply `set_clock_time` before registering gestures or motion for deterministic playback. Use one time origin.

`smooth_scroll` takes a logical destination, per-axis snap intervals and duration. Zero disables snapping on that axis. `fling` takes logical pixels per second and integrates cubic deceleration to velocity times duration divided by three before snapping and clamping. New motion replaces the old clock. Use `stop_scroll` to interrupt it. The default ScrollChain::Edge passes an axis only when it cannot move. Remainder passes the unused distance. Contain stops propagation.

`on_touch_gesture` captures touches at their initial target. A registered region owns taps too. Use ordinary pointer routing for buttons. Consume incremental pan, distance ratio and signed radians about the reported midpoint. Forward cancellation on capture loss. The hold deadline works without a move event.

`timeline` supplies one normalized sample for all properties in a callback. Build one Track per scalar with strictly increasing offsets from zero to one. The outgoing Curve selects easing or a damped spring. Clamp overshoot for bounded properties. Use `pause_timeline`, `reverse_timeline` and `stop` with the returned clock ID.

## Layer pipeline

Install a LayerStyle with `set_layer_style` and pass None to clear it. Use a transparent wrapper for visible backgrounds. Stack up to 16 LayerFill values from bottom to top beneath the node visual. Linear, radial and conic fields use 2–256 ordered stops in the normalized axis-aligned border box. Conic angles increase clockwise in turns from positive X.

The software compositor reconstructs premultiplied subtree color from black and white passes. It applies up to 16 blur, shadow or color matrix operations in order, then multiplies by the mask alpha, blends with the optionally blurred backdrop and applies group opacity. Effects are clipped to the node clip. Reserve room inside the wrapper for shadows. The compositor limits nesting to four levels and each level to 8,388,608 pixels divided by its one-based depth. Damage triggers full repaint while styles are active. Explicit GPU rendering rejects these layers. Use software when these effects are required.

## Ownership and accessibility

Use `virtual_cells` with a label provider and a mount callback. Append children to the supplied cell root. Rebinding or refreshing data can destroy those children. Store durable state by address. Use `resize_grid_track` for rows (axis 0) or columns (axis 1). `accessible_grid_cell` only queries metadata. `request_accessible_cell` also reveals the address on the next layout.

With `run_windows`, queue a Send factory using `Wake::open_window(owned, modal, make)`. Construct the scene on the event thread. A modal requires an owner. Successful enqueue does not confirm presentation. Use the presented callback for that. WindowCommand supports Limits, Resizable, Fullscreen and Monitor. Monitor offsets use logical units. The host handles physical resize and DPI events.

After painting, `accessible_text_boxes` returns visible UTF-8 grapheme starts and clipped physical rectangles. `move_visual_line` selects the nearest caret stop on the adjacent visual line and can extend the selection. Password and IME composition ranges are excluded. AccessKit receives character metrics for fully visible single lines. Wrapped runs retain field bounds. Use `announce` for polite or assertive status updates.

## Verification

```sh
cargo test --locked -p ruvis --features ui --test foundation
cargo run --locked -p ruvis --features desktop --example window_lifecycle
```

The [window example](../crates/ruvis/examples/window_lifecycle.rs) requires an interactive desktop. Separately verify native touch capture, monitor moves with different scale factors and assistive technology on each deployment platform.
