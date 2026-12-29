# Retained vector graphics

> Skia renders vector records on CPU or desktop Vulkan surfaces. See [GPU setup](skia-gpu.md) and [known differences](skia-migration.zh-CN.md).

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

Geometry and hit testing share the same paths. Compare the edges on the actual target when changing density or transforms.

1. **Geometry.** Validate the input, expand the stroke into a closed outline and retain fill and stroke separately in paint order. Clones share immutable data. Limit each input to 4,096 verbs, coordinates of magnitude at most 1,000,000 and each paint to 4,096 nonhorizontal edges. Adaptive subdivision uses a 1/32 logical pixel control deviation threshold and a depth limit of 16. Invalid or excessive geometry returns `Error::Invalid`.
2. **Scene and input.** Replace geometry with `Change::Visual`. A vector-to-vector edit keeps the handle, focus and layout. Damage covers the node, not individual segments. Register an interactive role and name with `Scene::control`. Hit testing inverse-maps pixel centers, applies ancestor clips and checks the fill or stroke winding. Transparent paint and holes allow hits through. `Vector::contains` tests local geometry alone.
3. **CPU.** Skia rasterizes the retained geometry for desktop software windows and browser canvases.
4. **GPU.** Skia Ganesh replays records on Vulkan. Split complex charts into bounded nodes to limit redraw.
5. **Composition.** Scene clipping and opacity apply to vector nodes. Compare both interiors and antialiased edges against the reference. Offscreen `render_skia_gpu()` reports an error on failure.

## Run and verify

```sh
cargo run --locked --features desktop --example vectors
cargo run --locked --features skia-gpu --example vectors -- --skia-gpu
cargo test --locked --features ui --test vector
cargo test --locked --features skia-gpu --test vector -- --ignored --nocapture --test-threads=1
```

Click the green marker to toggle the curve. Pass `--snapshot=target/plot.png` to save an offscreen frame. For the ignored Windows test, `RUVIS_TEST_LUID` optionally selects a decimal DXGI adapter LUID. Check the renderer and inspect full-frame differences separately from timing.
