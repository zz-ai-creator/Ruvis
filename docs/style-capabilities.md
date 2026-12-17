# Native style capabilities

English · [Chinese (Simplified)](style-capabilities.zh-CN.md)

The `ui` feature provides P0 and P1 as `native-style` revision 1. See the [API](style-api.md) and [behavior tests](../crates/ruvis/tests/style.rs). Clients own CSS syntax, selectors, variables, cascade and scripts. P2 remains planned.

## P0 · Verify existing primitives first

- Test signed offsets and margins, independent gaps, grid item alignment and repeated tracks using direct Rust scene construction. Keep logical geometry stable at 1× and 2×. Clients can expand shorthands without new engine syntax.
- Hide and restore a subtree with stable handles. Drop hidden nodes from layout, drawing, semantics and hit tests. Release capture and relocate focus safely. Verify restoration, stale pixel removal and keyboard traversal.
- Intersect ancestor clips for drawing and input. Verify vertical scroll bounds after resize and content removal. Test nested wheel routing at both limits. Distinguish clipped content from scrollable content.

## P1 · Control rendering

- Add alpha-aware paint, solid borders, four radii and an outer shadow. Count border thickness once in layout. Invalidate old and new shadow bounds without enlarging the hit region.
- Share font fallback, line height, alignment, wrapping and ellipsis inputs between measurement and drawing. Test mixed scripts, grapheme clusters and narrow containers.
- Expose hover, pressed, keyboard focus indication, disabled state and platform appearance changes. Verify cancellation, focus loss and disposal. Keep headless inputs deterministic.

## P2 · Composition

Evaluate group opacity, linear gradients, sibling stacking, affine transforms and clock-driven interpolation. Test overlapping children, inverse hit coordinates, singular transforms, clipping and damage. Report extra surfaces and frame cost. Clients derive breakpoints from logical size.
