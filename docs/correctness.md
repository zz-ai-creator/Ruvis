# Correctness and interaction

Scene owns layout, scrolling and semantics. Paint consumes shared geometry and styles. Verify software and GPU separately. Hosts compute CSS values and map events. For each row in order, isolate the case, fix the engine, assert native behavior and compare the host.

| ID | Design and acceptance | Probe |
|---|---|---|
| CSS-43 | Bound each background to its local rectangle. Keep overflowing descendants and damage independent. | `text_bound.py` |
| CSS-31 | Resolve inherited visibility before output. Keep layout and allow visible descendants. Exclude hidden nodes from input and accessibility. | `validator.py --hint` |
| CSS-32 | Separate keyboard eligibility from painted area. Reject disabled, detached and display:none nodes. Never enlarge hit regions. | `relations.py --modal-focus` |
| CSS-33 | Expand the shadow outline before coverage. Preserve square corners and validate zero spread. | `shadows.py --spread` |
| CSS-37 | Use the same corner geometry for mixed and uniform radii. Compare all four orientations. | `text_corners.py` |
| CSS-21 | Route X and Y residuals independently. Separate propagation from host feedback. Keep the single-policy API. | `wheel_xy` |
| CSS-38 | Paint a text box below its border and glyphs. Change and clear without changing metrics. | `text_bound.py` |
| CSS-29 | Derive baseline from font metrics and line box. Validate opaque and translucent glyph composition separately. | `placeholder.py` |

Check initial state, mutation, restoration and partial redraw at 1, 1.25 and 2×. Retain references, pixel counts and peaks. Never tune to a fixture. Use L3 for uncertain impact and report hardware and fallback separately.

## Runtime contract

A layout traversal maintains keyboard order separately from painted commands. An empty control can participate in focus navigation without emitting a draw or gaining a hit rectangle. Visibility only filters the current command. Descendant collection continues with the ancestor geometry. The accessibility-only exclusion still applies to the whole subtree.

Use `set_visibility(h, None)` to inherit and `Some(true)` to override an invisible ancestor. Clear a plain text fill with `set_text_background(h, None)`. The host can probe `visibility`, `text-background` and `scroll-chain-axes` at revision 1. Axes are horizontal then vertical. For a contained axis, enable feedback to collect the residual or disable feedback to suppress it. Reading `take_scroll_boundary` clears the accumulator. No visual edge effect is synthesized.

A layer can include overflow from children. Each background sample is inverse mapped into the local border box. The mixed-radius stroke path subdivides circular centerline arcs into chords, bevels their outer joins and intersects inner offsets. Its coverage triangles use device-space coordinates. The GPU caches CPU-generated corner tiles for untransformed, transparent, uniform-width strokes with integral radii up to 128 device pixels. Other GPU borders keep the analytic shader. The Windows editor path averages the three raw stripe samples before applying the grayscale transfer and hint alpha.

Run `cargo test --locked -p ruvis --features desktop,gles --test correctness`. On Windows, place the trusted ANGLE pair beside the test executable and run it with `--ignored --nocapture` to compare three GPU readbacks with software. This is a separate hardware check. It does not verify WebGL2 or other font rasterizers.

## Ruvue integration checks

The isolated host pinned the local renderer to 0.2.4. The original host required 0.2.3. Both Rust hosts matched Chrome for Tab and two Space presses on a zero-area checkbox (120 → 100 → 120). The three asymmetric corner frames in `text_corners.py --strict` dropped from 276, 92 and 276 differing pixels to zero. The host still needs bindings for visibility, solid text backgrounds and per-axis scroll policy. Run the unclipped text background case again once the host accepts it.
