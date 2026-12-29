# Drawing models and renderers

[Documentation](README.md) · [简体中文](path-submission.zh-CN.md) · [Animated chart](../crates/ruvis/examples/path_frames.rs)

Select a drawing model by what the application needs to keep. Select a renderer independently for the scene. The `ui` feature exposes `path-submission` revision 2. Software remains the default. Enable `skia-gpu` for desktop Vulkan. Browser UI always uses Skia CPU.

## Ownership

| Producer | Kept between updates | Submission |
| --- | --- | --- |
| Scene | Nodes, layout, focus, input, damage | Individual visuals and existing text, image and layer caches |
| [Drawing](drawing.md) | Indexed graphics, camera, visible tiles | `sync_paths` rebuilds dirty tiles in paint order |
| [Canvas2D](canvas.md) | Transform, clip, path, stack and accumulated marks | `recording` plus `sync` snapshots commands into one fixed leaf |

The [shared primitives](../crates/ruvis/src/ui/primitives.rs) preserve shape data, transform, fill rule and order. Skia executes these records on CPU surfaces or through Ganesh.

Ruvis retains text layout, input, clipping and lifetime information. A recording can contain Skia glyph runs, outlines or explicit images. Check the submitted representation separately from the choice of surface.

## Submit a canvas

```rust
use ruvis::ui::{Canvas2D, Scene, Visual, canvas::Brush, taffy::prelude::*};

let mut scene = Scene::new(320, 160, 1.).unwrap();
let leaf = scene.append(scene.root(), Style {
    size: Size { width: length(320.), height: length(160.) },
    ..Default::default()
}, Visual::Empty).unwrap();
let mut canvas = Canvas2D::recording(320, 160).unwrap();
canvas.state.fill = Brush::Solid([20, 110, 160, 255]);
canvas.fill_rect([8., 8., 100., 60.]);
let submission = canvas.sync(&mut scene, leaf).unwrap();
let stats = scene.render().unwrap();
```

Use physical canvas dimensions equal to the leaf's logical size times the scene scale. Submit again after a scale change. A later edit cannot mutate a submitted frame. Call `reset` to start a fresh frame or clear the entire backing rectangle at identity without a clip to retain style and path. Each sync replaces the leaf visual. Avoid syncing unchanged canvases.

| Operation | Representation |
| --- | --- |
| Solid source-over fill, outline, dashed stroke or outline text at unit global alpha without local clip or filters | Direct path packet, including transformed paths and per-color alpha |
| Gradients, bitmaps, clips, blending, partial clears and bounded effects with `accelerated` | [Isolated batch](canvas.md#isolated-gpu-painting) with bitmap fallback outside the limits |
| `recording` with pattern, gradient, image drawing, global opacity, special blend, local clip on a paint, filter, shadow, partial clear or pixel write | Replay preceding commands into CPU pixels and continue as a bitmap until reset or full clear |
| Pixel query, snapshot or finish | Replay into CPU pixels on demand. A query or snapshot keeps the recording usable |
| Drawing with ordinary source-over graphics at unit group opacity | Direct packet per dirty tile |
| Source-over tile with local effects, clips or group opacity | Ordered drawing records with isolated layers where needed |
| Destination-dependent blend or segmentation limit | Rasterize the complete tile to maintain order |

The recorder caches up to 128 small paths in command order. A frame switches to pixels beyond 4,096 operations or 65,536 nonhorizontal edges, or when a path exceeds [vector limits](vectors.md). The ordinary `Canvas2D::new` and `Drawing::sync` stay software-backed. Pixel queries describe the software replay. GPU antialiasing can differ along curves and fractional boundaries. Use explicit framebuffer readback for exact GPU output.

## Host element mapping

The host owns markup and script bindings. Ruvis accepts Rust objects and scene handles.

| Element | Ownership and integration |
| --- | --- |
| `<canvas>` | Immediate drawing. Script commands update a Canvas2D context in order. Submit changes to a leaf with `sync`. |
| `<drawing>` | Dedicated retained viewport. Scripts edit Drawing objects by stable ID. Mount directly with `sync_viewport` without exporting a bitmap. Shapes require no child elements or individual UI nodes. |
| `<surface>` | [Bitmap frames or a native child window on Windows](surfaces.md). Only bitmap frames participate in scene composition. |

## Mount a native drawing viewport

Use an outer host for styling, padding, border, clips and event routing. Reserve an explicitly constrained inner container for the drawing, clip both axes and leave padding, border and scrollbars at zero. Call `drawing.sync_viewport(&mut scene, host, camera)?` after style writes and before rendering. It resolves layout, rounds logical extents up to cover fractional edges and calls `sync_paths`. Hidden or fully clipped views return `None` and retain pending changes. Each drawing owns one mount at a time.

After scene event routing, pass the logical point to `drawing.viewport_point(&scene, point)` and query `drawing.hit(world)`. The mapping checks ancestor clips. The host determines occlusion and routes events. Wake the host and synchronize on the UI thread after object, camera, scale or layout changes. Call `drawing.detach(&mut scene)?` before removing the viewport node. The drawing retains its objects for reuse.

## Select and inspect a renderer

- Call `Scene::render` for software. A vector packet alone proves no hardware activity.
- For a [Vulkan window](skia-gpu.md), call `scene.prefer_skia_gpu(true)`. For repeated offscreen frames keep one `SkiaGpuRenderer::new(adapter)` and call `render(&mut scene, false)`. Pass `true` for a CPU copy. The one-shot `render_skia_gpu()` always reads back. Offscreen failures return errors.
- The [browser host](web-settings.md) displays Skia CPU pixels on Canvas 2D.

On this branch, `gpu_paths` counts vector records replayed on a GPU canvas. The count can include repeated damage passes. Logical geometry budgets do not measure GPU transfers. Inspect `CanvasSubmission` and `PathFrame` for the producer representation. Verify hardware with the actual adapter and driver submission. Use explicit readback for pixel checks.

## Reproduce

```sh
cargo test --locked -p ruvis --features ui --test path_submission
cargo run --release --locked -p ruvis --features skia-gpu --example path_frames -- drawing
cargo run --release --locked -p ruvis --features skia-gpu --example path_frames -- canvas
python tools/path_frames/build.py
python tools/path_frames/test.py <chromium-executable>
```

On Windows, append a decimal DXGI adapter LUID to either native command for hardware. On Windows set `RUVIS_TEST_LUID` and run the test with `--features skia-gpu` and `-- --ignored --nocapture --test-threads=1` for the direct and mixed paths. The browser test needs Playwright and Pillow. Serve the generated `path-frames` directory over HTTP and open `/?canvas` or `/?drawing` to animate.

The fixture moves a vertical marker across 61 bars at 640 × 360. It warms 30 frames and measures 180 updates. Native elapsed time includes update and submission, excluding swap, display latency and validation reads. Browser timing includes presenting to the canvas. Small samples may round to zero with browser clock quantization. Compare process working sets separately from device memory and WebAssembly linear memory. The integer chart requires exact RGB equality. The curved fixture separately reports edge differences and checks interior and exterior pixels.

## Resource lifetime and repeatable measurements

Scene and Canvas2D share a thread-local SVG raster cache. Its key includes source identity, output dimensions, transform and sampling mode. It holds up to 128 entries and 8 MiB of pixel data. Larger rasters bypass retention. Bitmap enlargement keeps the fitted source bounds separate from the damage clip. Canvas patterns keep their own repeat and smoothing rules. Skia applies blur, shadows and gradients. Ruvis supplies filter parameters without a raster lookup cache.

Drawing keeps isolated layers up to 512 × 512 device pixels within a 16 MiB pixel budget per viewport. Changes invalidate the affected object. Camera, scale, viewport size, accent or submission mode changes invalidate the view cache. `PathFrame::reused_layers` counts reuse during synchronization and `cached_layer_bytes` reports retained pixel bytes. See `mixed_tiles` for segmented submissions.

The former atlas counters do not measure Ganesh allocations or cache hits. Check resource use independently of the submission counters.

```sh
cargo run -p ruvis --release --features ui --example paint_bench
cargo build -p ruvis --release --features skia-gpu --example paint_bench
python tools/paint_bench.py BEFORE AFTER --rounds 3
```

Use two executables built from the same benchmark source. On Windows append `--adapter LUID` for each adapter. The runner uses one host filename and alternates build order. It compares all 180 measured frames per case and backend in a separate readback pass. The capture contains little-endian native pixel words. Results under `target/` include raw runs and capture hashes. Output columns are median P50 and P95 submission times in nanoseconds, total upload bytes and peak atlas bytes. The four 128 × 128 workloads alternate SVG sources in Scene, move a marker over a filtered Drawing layer, sample SVG on immediate Canvas2D and replay two alternating accelerated canvas programs. Each warms up for 30 frames. These microbenchmarks measure CPU work through submission, excluding GPU completion, presentation and validation readback.
