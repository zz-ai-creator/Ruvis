# Drawing models and renderers

[Documentation](README.md) · [简体中文](path-submission.zh-CN.md) · [Animated chart](../crates/ruvis/examples/path_frames.rs)

Select a drawing model by what the application needs to keep. Select a renderer independently for the scene. The `ui` feature exposes `path-submission` revision 1. Software remains the default. Native GPU submission requires `gles` and an ANGLE runtime. Browser submission requires `webgl2` and a working WebGL2 host.

## Ownership

| Producer | Kept between updates | Submission |
| --- | --- | --- |
| Scene | Nodes, layout, focus, input, damage | Individual visuals and existing text, image and layer caches |
| [Drawing](drawing.md) | Indexed graphics, camera, visible tiles | `sync_paths` rebuilds dirty tiles in paint order |
| [Canvas2D](canvas.md) | Transform, clip, path, stack and accumulated marks | `recording` plus `sync` snapshots commands into one fixed leaf |

The [shared primitives](../crates/ruvis/src/ui/primitives.rs) hold immutable shapes and placements. Fills and stroked outlines share the same winding and even-odd rules. Scene vectors use a single shape collection directly. Packets contain references to geometry and local matrices. Software uses tiny-skia. Native GLES and WebGL2 use the same edge atlas, instanced quads and 4 × 4 coverage shader. The shader clips to the tile before applying the inverse placement. Camera changes reuse the same geometry. The atlas can evict entries under pressure.

Text shaping uses the existing font system. Canvas outline text becomes paths. Scene labels retain their glyph rendering and cache. Pictures use shared image resources. Scene handles ancestor clips and group composition. Canvas and Drawing use common CPU layer filters when isolation is required. The producers keep distinct text, image, invalidation and object semantics. No scene-wide command list or duplicate object index is required.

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
| Source-over tile with local effects, clips or group opacity | [Ordered GPU segments](gpu-pipeline.md) with isolated layers where needed |
| Destination-dependent blend or segmentation limit | Rasterize the complete tile to maintain order |

The recorder caches up to 128 small paths in command order. A frame switches to pixels beyond 4,096 operations or 65,536 nonhorizontal edges, or when a path exceeds [vector limits](vectors.md). The ordinary `Canvas2D::new` and `Drawing::sync` stay software-backed. Pixel queries describe the software replay. GPU antialiasing can differ along curves and fractional boundaries. Use explicit framebuffer readback for exact GPU output.

## Host element mapping

The host owns markup and script bindings. Ruvis accepts Rust objects and scene handles.

| Element | Ownership and integration |
| --- | --- |
| `<canvas>` | Immediate drawing. Script commands update a Canvas2D context in order. Submit changes to a leaf with `sync`. |
| `<drawing>` | Dedicated retained viewport. Scripts edit Drawing objects by stable ID. Mount directly with `sync_viewport` without exporting a bitmap. Shapes require no child elements or individual UI nodes. |
| `<surface>` | External rendering sources. Window, Bitmap and Texture retain their existing bindings and resource lifetimes. |

## Mount a native drawing viewport

Use an outer host for styling, padding, border, clips and event routing. Reserve an explicitly constrained inner container for the drawing, clip both axes and leave padding, border and scrollbars at zero. Call `drawing.sync_viewport(&mut scene, host, camera)?` after style writes and before rendering. It resolves layout, rounds logical extents up to cover fractional edges and calls `sync_paths`. Hidden or fully clipped views return `None` and retain pending changes. Each drawing owns one mount at a time.

After scene event routing, pass the logical point to `drawing.viewport_point(&scene, point)` and query `drawing.hit(world)`. The mapping checks ancestor clips. The host determines occlusion and routes events. Wake the host and synchronize on the UI thread after object, camera, scale or layout changes. Call `drawing.detach(&mut scene)?` before removing the viewport node. The drawing retains its objects for reuse.

## Select and inspect a renderer

- Call `Scene::render` for software. A vector packet alone proves no hardware activity.
- Prefer ANGLE for desktop window presentation. For repeated headless frames keep one `AngleRenderer::new(adapter)` and call `render(&mut scene, false)`. Pass `true` when a CPU copy of the framebuffer is needed. The one-shot `render_angle` always reads back. Offscreen failures return errors.
- Keep a `WebGlRenderer` per browser context. Detach before software rendering and recreate after context loss. Query the browser renderer through the host. Software WebGL implementations do not establish hardware acceleration.

Check `gpu_paths` for actual vector instances including repeated damage passes. `gpu_upload_bytes` counts atlas payload, with `gpu_layer_bytes` identifying the CPU layer subset. Cached sprites can have zero uploads. Each path instance also streams 144 bytes of parameters. `gpu_readback_bytes` counts explicit framebuffer transfers. `gpu_fallback` identifies desktop presentation fallback. A successful texture composition can still include CPU rasterization. Inspect `CanvasSubmission` and the dirty tile counts in `PathFrame` separately.

## Reproduce

```sh
cargo test --locked -p ruvis --features ui --test path_submission
cargo run --release --locked -p ruvis --features gles --example path_frames -- drawing
cargo run --release --locked -p ruvis --features gles --example path_frames -- canvas
python tools/path_frames/build.py
python tools/path_frames/test.py <chromium-executable>
```

Append a decimal DXGI adapter LUID to either native command for hardware. On Windows set `RUVIS_TEST_LUID` and run the test with `--features gles` and `-- --ignored --nocapture --test-threads=1` for the direct and mixed paths. The browser test needs Playwright and Pillow. Serve the generated `path-frames` directory over HTTP and open `/?gpu&canvas` or `/?gpu&drawing` to animate. Omit `gpu` for software.

The fixture moves a vertical marker across 61 bars at 640 × 360. It warms 30 frames and measures 180 updates. Native elapsed time includes update and submission, excluding swap, display latency and validation reads. Browser timing includes presenting to the canvas. Small samples may round to zero with browser clock quantization. Compare process working sets separately from atlas capacity and WebAssembly linear memory. The integer chart requires exact RGB equality. The curved fixture separately reports edge differences and checks interior and exterior pixels.

## Resource lifetime and repeatable measurements

Scene and Canvas2D share a thread-local SVG raster cache. Its key includes source identity, output dimensions, transform and sampling mode. It holds up to 128 entries and 8 MiB of pixel data. Larger rasters bypass retention. Bitmap enlargement keeps the fitted source bounds separate from the damage clip. Canvas patterns keep their own repeat and smoothing rules. Gaussian coefficients, shadow transfer tables and gradient thresholds share immutable storage where their math agrees. The thread-local table cache retains up to 32 tables of at most 4096 floats each.

Drawing keeps isolated layers up to 512 × 512 device pixels within a 16 MiB pixel budget per viewport. Changes invalidate the affected object. Camera, scale, viewport size, accent or submission mode changes invalidate the view cache. `PathFrame::reused_layers` counts reuse during synchronization and `cached_layer_bytes` reports retained pixel bytes. See `mixed_tiles` for segmented submissions.

The GPU atlas reuses updated slots of equal size and flushes queued references before overwriting them. Under pressure it reclaims the least recently used exact fit outside the current frame before growing or resetting. Inspect `Stats::gpu_atlas_replacements` and `gpu_atlas_resets`. A separate index compares up to eight packed canvas programs by exact bytes within a 4 MiB payload limit. It does not retain framebuffer pixels.

```sh
cargo run -p ruvis --release --features ui --example paint_bench
cargo build -p ruvis --release --features gles --example paint_bench
python tools/paint_bench.py BEFORE AFTER --rounds 3
```

Use two executables built from the same benchmark source. On Windows append `--adapter LUID` for each adapter and put the ANGLE libraries beside BEFORE. The runner uses one host filename and alternates build order. It compares all 180 measured frames per case and backend in a separate readback pass. The capture contains little-endian native pixel words. Results under `target/` include raw runs and capture hashes. Output columns are median P50 and P95 submission times in nanoseconds, total upload bytes and peak atlas bytes. The four 128 × 128 workloads alternate SVG sources in Scene, move a marker over a filtered Drawing layer, sample SVG on immediate Canvas2D and replay two alternating accelerated canvas programs. Each warms up for 30 frames. These microbenchmarks measure CPU work through submission, excluding GPU completion, presentation and validation readback.
