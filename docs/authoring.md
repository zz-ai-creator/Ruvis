# Document and graphics authoring

[简体中文](authoring.zh-CN.md) · [Drawing](drawing.md) · [Editing](editor.md)

Use the optional `authoring` feature for document layout, vector operations, tiled sources, export and color management. Enable `media` separately for animated formats and still AVIF. Both enable `ui` and need Rust 1.88 or later with the current lockfile. The default geometry build needs neither feature.

## Integration order

| Order | Component | Contract and acceptance |
| --- | --- | --- |
| 1 | Document | Replace and restyle a selection across paragraphs without splitting a grapheme or losing an inline object |
| 2 | Layout window | Scroll ten paragraphs by one in a 100,000-paragraph source and shape one new paragraph |
| 3 | Typography | Pass font features and axes to Parley and preserve visual cursor affinity in mixed directions |
| 4 | Region | Check union, intersection, difference, XOR and signed offsets with holes |
| 5 | Pen | Build a shared winding path from pressure, tilt and smoothed centers |
| 6 | Group | Intersect nested clips, retain unchanged graphics and remove retired IDs |
| 7 | Pyramid | Load only intersecting tiles at the selected level and evict by byte budget |
| 8 | Animation | Verify frame boundaries, looping, decode limits and still AVIF |
| 9 | Output | Export a scaled drawing, check the PDF object table and submit a physical page |
| 10 | Color | Round-trip ICC profiles and preserve values above one during linear composition |

## Storage, layout and editing

A Document stores one string and a list of formatting boundaries per hard paragraph. `Position(row, byte)` uses zero-based paragraph indices and UTF-8 byte offsets. Replacement and formatting require half-open, grapheme-aligned ranges. Newlines split paragraphs. The returned position is the next caret. Inline boxes occupy U+FFFC. Their IDs refer to objects owned by the host.

```rust
use ruvis::ui::authoring::{Document, Format, Position};
let mut doc = Document::new("Sample");
doc.format(Position(0, 0)..Position(0, 6), Format {
    weight: 650,
    features: "'liga' 1".into(),
    axes: "'wght' 650".into(),
    ..Format::default()
}).unwrap();
doc.object(Position(0, 6), 1, [18., 18.]).unwrap();
assert_eq!(doc.layout(0..1, 320.).unwrap(), 1);
assert_eq!(doc.layout(0..1, 320.).unwrap(), 0);
```

The host supplies the visible paragraph range and width. Layout reuse is per paragraph. Editing a long unbroken paragraph reshapes that paragraph. Inserting hard breaks can move later paragraph records. Register custom fonts through `fonts()` before shaping. Font support determines which axes and features take effect.

Use `shaped` to inspect lines and place a Parley cursor from a point. Pass the full cursor to `step` for visual movement. Reacquire it after edits. `fragments` emits monochrome outlines and positioned inline boxes in visual order. Use Canvas2D paths or Drawing graphics for the outlines and resolve the objects in the host. Bitmap-only glyphs need a separate renderer. Document storage is independent of the single-style Scene editor. The host routes IME, selection and history.

## Shared geometry and retention

`Region::from_path` closes and flattens Bézier contours in input coordinates using the retained vector flattener. Apply the desired scale first. Boolean operations use even-odd fill and polygon offsets operate on normalized winding. An empty result has no path. `pen_path` accepts normalized pressure and tilt in degrees, uses tilt magnitude to broaden the tip and filters the center toward the previous sample. Fill the resulting ribbon with the winding rule.

A Group owns leaves keyed by stable IDs. `placed` takes a snapshot, converts group-local clips into leaf coordinates and composes transforms. `include` rejects duplicate IDs. Rebuild the parent snapshot after a child changes. GroupDrawing validates changed leaves and updates its native Drawing in place. Drawing owns the spatial index, damage and tile cache. Blend, opacity and effects belong to individual graphics. A group snapshot does not introduce an extra isolated compositing surface.

## Images and output

Pyramid takes full-resolution source rectangles and a device scale. Level zero is native resolution. Level n divides dimensions by 2ⁿ, rounding up. The loader receives level-local x, y, width and height including partial edge tiles. Supply one immutable source per cache. Returned images may outlive eviction. The caller supplies downsampled data and schedules I/O.

`Animation::decode` stores decoded GIF, APNG and WebP frames or one AVIF still. The RGBA budget is capped at 512 MiB and 4,096 frames. Codec scratch memory is separate. Delay has a one-millisecond minimum. `sample` loops on caller time. Stop playback in the host for finite repeats. Unsupported AVIF profiles return an error.

`Region::svg` emits editable paths. `Drawing::export` rasterizes at the requested scale. Its SVG embeds the transparent PNG. Its PDF places RGB on white paper at 72 points per inch using the supplied DPI. PrintTarget receives a single PDF page and physical dimensions in points. The host selects the printer and handles spooling. Renderers may resample the page.

Use `convert_rgb` on straight floating-point RGB with explicit source and destination profiles. `ColorProfile` accepts ICC data and offers sRGB and Display P3. Use `Linear::over` only on straight RGBA already in the same linear working space. Neither operation changes the scene framebuffer or automatically configures monitor color management.

## Run

```sh
cargo run --locked -p ruvis --features authoring --example authoring -- target/pages
cargo test --locked -p ruvis --features authoring,media --test authoring --test media
```

The [example](../crates/ruvis/examples/authoring.rs) exports a shaped title, inline shape and pen stroke at three times logical resolution.
