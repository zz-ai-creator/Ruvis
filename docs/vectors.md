# Retained vector graphics

[Documentation](README.md) · [简体中文](vectors.zh-CN.md) · [Interactive example](../crates/ruvis/examples/vectors.rs) · [Indexed drawings and editor viewports](drawing.md)

Enable `ui` with Rust 1.96 or later. Use `Visual::Vector` for geometry that needs independent updates, transforms or input. A `Canvas` remains useful when many operations produce one static image. Hosts can check `("vector", 2)` in `CAPABILITIES`. Exhaustive matches on `Visual` must handle the new variant.

## Draw and edit

```rust
use ruvis::ui::{Change, Ink, Scene, Vector, Visual, taffy::prelude::*};

let mut scene = Scene::new(320, 80, 1.).unwrap();
let style = Style {
    size: Size { width: length(320.), height: length(80.) },
    ..Default::default()
};
let line = Vector::line([8., 40.], [312., 40.], 3., Ink::Accent).unwrap();
let h = scene.append(scene.root(), style, Visual::Vector(line)).unwrap();
scene.render().unwrap();

let points = [[8., 40.], [100., 12.], [312., 40.]];
let plot = Vector::polyline(&points, 3., Ink::Accent).unwrap();
scene.apply(vec![Change::Visual(h, Visual::Vector(plot))]).unwrap();
scene.render().unwrap();
```

Use an explicit layout box. The origin is its upper left. Units are logical pixels. Resizing clips or reveals geometry without stretching it. `Vector::ellipse` takes left, top, width and height. `Vector::path` accepts a `resources::PathBuilder` result, an optional fill with winding or even-odd rule, and an optional solid stroke. Open paths close only for filling. Configure caps, joins and miter limits with `resources::Stroke`. Set Stroke.dash to a canvas::StrokeDash for dashed outlines. Gradient paints are outside this contract.

## Implementation and verification sequence

Both renderers share Canvas2D analytic coverage for eligible circles, rotated rectangles and single quadratic fills. The GPU caches these records by shape and device transform. The following fallback descriptions apply to other geometry.

1. **Geometry.** Validate the input, expand the stroke into a closed outline and retain fill and stroke separately in paint order. Clones share immutable data. Limit each input to 4,096 verbs, coordinates of magnitude at most 1,000,000 and each paint to 4,096 nonhorizontal edges. Adaptive subdivision uses a 1/32 logical pixel control deviation threshold and a depth limit of 16. Invalid or excessive geometry returns `Error::Invalid`.
2. **Scene and input.** Replace geometry with `Change::Visual`. A vector-to-vector edit keeps the handle, focus and layout. Damage covers the node, not individual segments. Register an interactive role and name with `Scene::control`. Hit testing inverse-maps pixel centers, applies ancestor clips and checks the fill or stroke winding. Transparent paint and holes allow hits through. `Vector::contains` tests local geometry alone.
3. **Software.** Rasterize the path and stroke outline with tiny-skia into the node cache. Reuse the cache until paint, size or density changes. Enlarged transformed paths can render at up to four times the base density within the layer budget.
4. **GPU.** GLES and WebGL2 share the instance shader. Four RGBA8 texels encode each directed edge as four little-endian floats. The atlas caches geometry by paint identity. Groups of 16 edges have vertical range headers for skipping irrelevant crossings. The fragment shader inverse-maps a 4 × 4 sample grid and evaluates winding directly. No CPU image of the shape is uploaded. Cost grows with the clipped area and active edges. Split complex charts into bounded nodes. Avoid one full-window node per segment.
5. **Composition.** Ordinary nodes use scene opacity and clipping. Direct transformed GPU rendering supports plain vectors at opacity one, without masks, shadows, outlines or rounded clips. Unsupported transform combinations follow the host fallback policy. `render_angle` returns an error on unsupported scenes. Software and GPU use different antialiasing algorithms. Curved edges can differ even when the interiors match.

## Run and verify

```sh
cargo run --locked --features desktop --example vectors
cargo run --locked --features gles --example vectors -- --angle
cargo test --locked --features ui --test vector
cargo test --locked --features gles --test vector -- --ignored --nocapture
```

Click the green marker to toggle the curve. Pass `--snapshot=target/plot.png` to save a frame without a window. The ANGLE test requires [platform libraries](platforms.md) next to the test executable. On Windows set `RUVIS_TEST_LUID` to a decimal DXGI adapter LUID to pin a device. The test checks shared uploads, CPU raster counts, holes, rotation and multiple atlas rows. It compares solid interiors exactly and reports full-frame differences for curved edges. Offscreen readback is for validation only.
