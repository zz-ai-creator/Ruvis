# Native style capabilities

[Documentation](README.md)

English · [Chinese (Simplified)](style-capabilities.zh-CN.md)

The `ui` feature provides P0 and P1 as `native-style` revision 1. See the [API](style-api.md) and [behavior tests](../crates/ruvis/tests/style.rs). Clients own CSS syntax, selectors, variables, cascade and scripts. P2 uses `stacking` and `composition` revision 1.

## P0 · Verify existing primitives first

- Test signed offsets and margins, independent gaps, grid item alignment and repeated tracks using direct Rust scene construction. Keep logical geometry stable at 1× and 2×. Clients can expand shorthands without new engine syntax.
- Hide and restore a subtree with stable handles. Drop hidden nodes from layout, drawing, semantics and hit tests. Release capture and relocate focus safely. Verify restoration, stale pixel removal and keyboard traversal.
- Intersect ancestor clips for drawing and input. Verify vertical scroll bounds after resize and content removal. Test nested wheel routing at both limits. Distinguish clipped content from scrollable content.

## P1 · Control rendering

- Add alpha-aware paint, solid borders, four radii and an outer shadow. Count border thickness once in layout. Invalidate old and new shadow bounds without enlarging the hit region.
- Share font fallback, line height, alignment, wrapping and ellipsis inputs between measurement and drawing. Test mixed scripts, grapheme clusters and narrow containers.
- Expose hover, pressed, keyboard focus indication, disabled state and platform appearance changes. Verify cancellation, focus loss and disposal. Keep headless inputs deterministic.

## P2 · Composition

[Composition tests](../crates/ruvis/tests/composition.rs) cover overlapping subtrees, reflection and rotation, inverse hits, singular matrices, clipping, damage and transition retirement. Clients derive breakpoints from logical width. See [calls and limits](style-api.md).

Run `cargo test --release --features desktop --test composition frame_cost -- --ignored --nocapture` for a 320 × 180 panel with one child on a 640 × 360 surface. Each case warms up for 10 frames and samples 100 updates. It reports P50 and P95 update and software drawing times and peak backdrop bytes. Window submission and monitor refresh are excluded.
