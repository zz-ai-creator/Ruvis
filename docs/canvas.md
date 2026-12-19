# Immediate drawing with Canvas2D

[Documentation](README.md) · [简体中文](canvas.zh-CN.md) · [Rust API](../crates/ruvis/src/ui/canvas.rs) · [Tests](../crates/ruvis/tests/canvas.rs)

Use `ui::Canvas2D` for a bitmap that accumulates marks, such as a sketch, chart or generated texture. Enable the `ui` feature and check capability `canvas2d` revision 4. The core build remains dependency-free. The context owns its pixels and needs no window or event loop.

## Draw once and present

The example allocates a 320 × 144 bitmap for a 160 × 72 logical box at 2×. Pass its result to `Visual::Picture` and give the node that logical size. Rebuild at the new backing size when display scale changes.

```rust
use ruvis::ui::{Canvas2D, canvas::{Brush, FillRule, Gradient}};

fn panel() -> Result<ruvis::ui::Image, ruvis::ui::Error> {
    let mut c = Canvas2D::new(320, 144)?;
    c.scale(2., 2.);
    c.save();
    c.round_rect([4., 4., 152., 64.], [12.; 4])?;
    c.clip(FillRule::Winding);
    let mut g = Gradient::linear([4., 4.], [156., 68.]);
    g.add_stop(0., [15, 54, 100, 255])?;
    g.add_stop(1., [0, 125, 120, 255])?;
    c.state.fill = Brush::Gradient(g);
    c.fill_rect([0., 0., 160., 72.]);
    c.state.font.size = 18.;
    c.state.fill = Brush::Solid([255; 4]);
    c.fill_text("Overview", [16., 42.]);
    c.restore();
    Ok(c.finish())
}
```

`snapshot()` copies pixels and keeps the context usable. `finish()` transfers ownership. Neither creates a live link to a scene. Replace the picture after editing. For a self-copy, snapshot before calling `draw_image`.

## Choosing a drawing model

| Concern | Canvas2D | [Drawing](drawing.md) |
| --- | --- | --- |
| Persistent data | Premultiplied RGBA8 bitmap | Keyed graphics and a spatial index |
| Editing | Issue commands in order, redraw or overwrite pixels | Replace parts and sync dirty viewport tiles |
| Geometry | Current path or reusable paths, state stack | Per-object matrices, clips and camera |
| Selection | Test a path or stroke in backing coordinates | Query objects in world coordinates |
| Presentation | Snapshot or transfer one image | Sync a dedicated scene container |

Both accept the same path data, fill rules, affine matrices, Porter–Duff operations, blend modes and ordered effects. Match the resolution, initial destination and isolation boundary when comparing results. A canvas isolates one operation. A graphic isolates all its parts together. The lightweight `resources::Canvas` remains available for callers supplying tiny-skia paints directly.

## Integration sequence

1. **Geometry and state.** Set up coordinates, draw a path, save, clip and restore. Verify an asymmetric shape after rotation and nonuniform scaling. Check that an empty clip suppresses drawing.
2. **Paint and resources.** Add gradients, tiled images, dashed strokes and shaped text. Verify source cropping, repeated tiles, font selection and ink bounds before adding effects.
3. **Composition and pixel access.** Test a transparent source against a populated destination, then add filters and a shadow. Compare backing pixels before presenting and compare the same bitmap on every renderer.

### Coordinates and path lifetime

Rectangles use `[x, y, width, height]`, points use `[x, y]` and angles use radians. Positive rotation is clockwise with y increasing downwards. Transforms concatenate in user space. Assign `state.transform` to replace the matrix. Current path commands capture that matrix immediately. The current pen uses the matrix at stroke time. Reusable paths passed to `fill_path`, `stroke_path` and `clip_path` are in user space. `current_path()` returns backing geometry, so use identity when replaying it directly.

`save` copies styles, line settings, transform, filters, font and the shared clip. `restore` on an empty stack does nothing. The path and pixels survive both operations. `begin_path` starts fresh geometry. `reset` clears pixels, path, stack and styles. Clips intersect in backing space. `clear_rect` respects transform and clip while bypassing paint and effects.

Build subpaths with line, quadratic, cubic, tangent arc, circular arc, ellipse and rounded rectangle commands. Circular and elliptical segments use cubic approximations. Rounded corners use clockwise radii from the top left. Stroke caps, joins and miter limits live in `state.line`. Odd dash arrays repeat once and zero-only arrays restore a solid line. Path hit testing uses the vector geometry limits and ignores the paint and clip.

### Paint, images and text

Solid colors and stops are straight RGBA8. Gradients sample the current user space at pixel centers. Linear, two-circle radial and conic geometries support ordered stops including hard edges. A pattern takes an image, repetition along both axes, either axis or neither, and its own transform. Bitmap interpolation uses premultiplied channels. Disable `state.smoothing` for nearest sampling. SVG sources rasterize at their intrinsic dimensions. `draw_image_at` uses natural dimensions. `draw_image` accepts an optional source crop and scales the visible fraction into the corresponding destination area.

Parley shapes a single line. Select installed families or register bytes on this context with `register_font` before measuring, especially in a browser. `measure_text` returns advance, ascent, descent and optional tight ink bounds relative to the anchor. Left, center and right alignment combine with top, middle, alphabetic and bottom baselines. Swash supplies unhinted outlines for fill and stroke. Bitmap-only glyphs have no outline. Native editor LCD rendering and browser font matching can differ.

Use `text_path(value, at)` to capture an untransformed outline at the current font and anchor. Pass it to `Vector::path` and `Graphic::new` for a retained Drawing object. Regenerate geometry when the label or font changes.

By default Canvas2D draws vector outlines. Set `canvas.state.text_masks = true` to reuse the glyph cache for opaque solid text under translation. Fill and stroke have separate unhinted strikes. The cache keys include the font instance, size, glyph and horizontal quarter-pixel phase. The CPU produces coverage and packs the ink bounds into an image. An accelerated canvas can composite that image on the GPU. This is a texture upload, not direct GPU glyph rasterization. The ordinary path recorder keeps outlines. Runs above 256 glyphs, sizes above 96 pixels, ink rectangles above 262,144 pixels, dashes and unsupported strokes fall back to outlines. The option follows save, restore and reset. The extended browser matrix compares both paths separately.

### Composition and bounds

The common solid source-over path paints directly. Other operations rasterize coverage, sample paint, multiply global alpha, apply the filter list in order, add the optional shadow behind the source and composite the group into the clipped destination. `BlendMode::Source` implements copy and `Plus` implements lighter. The source includes transparent pixels outside the shape, so copy can clear pixels within the clip. The blend enum includes all 26 Canvas 2D compositing operations.

Use `canvas::filters` for brightness, contrast, grayscale, hue rotation, inversion, opacity, saturation and sepia. `Effect` also accepts a custom straight-color matrix, blur and drop shadow. Spatial effects use backing pixels and snapped shadow offsets. The radius-based blur uses three box passes per axis. `Effect::GaussianBlur(sigma)` uses a separable kernel through 16 backing pixels of standard deviation and a box approximation above that. Canvas shadow blur maps to half its value in standard deviation. Each drop shadow uses the preceding output. A radius outside 0–4096 is skipped. Offscreen source padding is capped at 2048 pixels per side and omitted if it exceeds the 32 million pixel layer limit. Large effects can therefore truncate at edges.

For discrete CSS channel transfers, use `canvas::filters::css` for contrast, brightness, inversion and opacity. A floating-point color matrix can round differently. Call `Gradient::set_dither(true)` to enable ordered dithering in backing coordinates. It is off by default.

Simple solid fills can use analytic edge coverage for a full circle under a similarity transform, a rotated rectangle or a single quadratic closed by its chord. Compound paths use general rasterization. Run `python tools/canvas/test.py <chrome> --extended` with the browser fixtures built to check additional rotations, radii, shadow widths and Gaussian kernels. The report separates software and WebGL2 differences from the browser reference.

The text report records advance width separately from fill and stroke RGB differences. To isolate the browser rasterizer, install FontTools alongside Playwright and run `python tools/canvas/glyphs.py <chrome>` after building the fixtures. Each sample draws a single glyph with the browser text API and with an independently extracted Inter outline at the same optical size. `glyphs.json` reports sums of absolute alpha differences against default text for the default path, frequent-read text and frequent-read path. The readback hint does not identify the physical device. This diagnostic never replaces the reference image.

`get_image_data` and `put_image_data` use top-down straight RGBA8, independent of all state. Outside reads are transparent black and outside writes are discarded. Premultiplication rounds low-alpha colors. Each bitmap or transfer must contain between 1 and 32,000,000 pixels. Budget four bytes per pixel per RGBA layer, one byte per pixel per clip mask and temporary space for filters. Repeated clips retain masks while saved.

## Verification and backend boundary

Run `cargo test --locked -p ruvis --features ui --test canvas`. The cross-model fixture compares premultiplied bytes after a transform, clip, blur and shadow. On Windows with ANGLE available and `RUVIS_TEST_LUID` set to a decimal adapter LUID, run `cargo test --locked -p ruvis --features desktop,gles --test canvas canvas_angle -- --ignored --nocapture`. This checks hardware selection, rejects fallback and compares the entire RGB output at three scales.

Use `Canvas2D::recording` and `sync` to submit compatible paths to the scene renderer. The regular `new`, `snapshot` and `finish` APIs use software bitmaps. Browser DOM bindings and full JavaScript CanvasRenderingContext2D compatibility are outside the Rust API. See [Drawing models and renderers](path-submission.md).

## Resource lifetime and diagnostics

Clone an immutable `Image` to draw it repeatedly. Within one accelerated program, placements and patterns referring to the same source share one packed payload. Crops, transforms, repetition and sampling remain per operation. Equal pixels in separate images do not share storage. A changed program can upload the payload again.

A recording caches one small read rectangle (up to 4,096 pixels) for eligible integer solid rectangles using source-over. Complex reads, including filters, shadows and nonlocal composition, replay into an immutable full snapshot. A failed program also reuses that snapshot across submissions. Pixel mutations invalidate both caches. Immediate canvases read their backing pixels directly. No read triggers framebuffer transfer.

The context reuses one coverage mask, paint layer and pre-clip copy, each up to 8,388,608 pixels. Larger scratch is temporary. Call `release_buffers()` to discard read and scratch caches without changing the image, active state, pending commands or previously returned snapshots.

`Canvas2D::stats()` reports the current fallback and program size after sync. `shared_image_bytes` counts raw payload bytes avoided in the current program. Snapshot, hit, replay and scratch counters accumulate across resets. `buffer_bytes` covers new snapshot, region and scratch storage only. It excludes the original backing store, returned RGBA data, allocator overhead, and internal library allocations. For actual renderer traffic, `Stats::gpu_canvas_upload_bytes` is the packed-program subset of per-frame `gpu_upload_bytes`. Bitmap fallback is outside that subset. Run `cargo test -p ruvis --features ui --test canvas_resources` for replay and resource checks.

## Isolated GPU painting

Use `Canvas2D::accelerated(w, h)` with `sync(&mut scene, leaf)` for an explicitly sized leaf. Match its physical size to the backing store. Keep a renderer alive across frames. `CanvasSubmission::Paths` describes submitted geometry. Confirm hardware use with the actual renderer, `gpu_paths`, `gpu_layer_bytes` and fallback flags. A software backend can replay the same submission.

Solid source-over paths reuse the compact path pipeline. Moving or removing a cached path invalidates its old and new bounds. Changes to an isolated paint batch invalidate the leaf. Repeated sync without a mutation reuses its compiled data and atlas key. The first advanced paint compiles a separate fragment program on demand. Cold driver compilation can take seconds. Measure it separately from steady-state drawing.

The isolated shader starts with transparent black and applies operations in order before blending the result over the scene. It supports linear, radial and conic gradients, bitmap patterns, cropped images, nearest and bilinear sampling, clip intersections, partial clears, global alpha, Porter-Duff and artistic blending, color matrices, blur and shadows. Path flattening, stroke expansion, text outlines and software replay masks use the CPU. The GPU evaluates coverage and paint per fragment. Source bitmap bytes travel with a changed batch. Avoid resubmitting large changing images through this path.

| Resource | Direct batch limit |
| --- | --- |
| Operations and serialized data | 64 operations, 2 MiB in total |
| Shape or clip | 1,024 nonhorizontal edges each, eight clip paths per operation |
| Paint | 128 gradient stops, 1 MiB per bitmap |
| Effects | Eight filters, at most one final spatial effect with radius up to four backing pixels and 32 source edges |

Unsupported batches, SVG paints and pixel writes use software pixels. Inspect `CanvasSubmission::Bitmap`. Reset or clear the whole unclipped backing store to resume recording. Driver failures remain renderer errors. Pixel queries and exports use software replay and may differ from hardware coverage.

## Offscreen work and transfer

On native targets, create `canvas::FrameWorker::new([w,h], wake)`. Each `submit(sequence, job)` draws an independent frame from transparent black on one thread. It returns the replaced pending sequence if present. An active job can finish. The next completed result overwrites an unread result. Use a nonblocking wake callback and call `take()` on the owner thread. Compare the returned sequence with the current view before installing the image. `join()` discards pending work and waits for the active job.

Use `Canvas2D::encode`, `Image::encode_bitmap` or `drawing::Export::encode` with `canvas::Encoding`. PNG and lossless WebP preserve alpha. JPEG requires quality 1–100 and an RGB matte. Encoding is synchronous on the calling thread. Move a snapshot to a worker to keep it off the UI thread.

For the actual desktop framebuffer, call `AngleRenderer::request_readback()` after rendering. Poll `poll_readback()` on the owning thread in subsequent ticks. One pixel pack buffer may be outstanding. The zero-timeout fence check returns `None` while pending. A successful result contains the original size and top-down RGBA8 even after a resize. Count the returned request bytes separately from synchronous frame statistics. Mapping and copying completed pixels still take CPU time.

The [worker example](../tools/canvas/worker.js) owns a transferred OffscreenCanvas and its own WASM instance. The WebGL2 host uses a pixel pack buffer, a fence and asynchronous polling for explicit exports. Ordinary presentation never calls readback. The worker requires module workers, transferable canvases and the selected context. Missing WebGL2 fails the GPU run.

## Reproduce the comparisons

Run from the repository root with the WASM target, Pillow, Playwright and Chrome available.

```sh
cargo test --locked -p ruvis --features ui --test canvas_pipeline
python tools/canvas/build.py
python tools/canvas/test.py <chrome>
python tools/path_frames/build.py
python tools/path_frames/test.py <chrome> target/run1.json
python tools/path_frames/gate.py --before target/base1.json target/base2.json target/base3.json --after target/run1.json target/run2.json target/run3.json
```

The matrix issues the same commands to browser Canvas2D and both workers. It checks five reference renders per case and compares RGB over white. Any nonzero difference fails. Inspect originals, difference images and channel peaks under `$CARGO_TARGET_DIR/canvas/results` (default `target/canvas/results`). Curve coverage, font outlines, gradient quantization and filter kernels can differ. Run the dynamic chart at least three times per build on the same renderer. The gate compares median P95 submission time (default maximum increase 20%), WASM memory and warmed atlas upload bytes (no increase). Each run excludes 30 warm-up frames and samples 180 updates. These timings exclude GPU completion. For the native transfer test set `RUVIS_TEST_LUID` and run the ignored `accelerated` test with `gles` and the ANGLE libraries available.

## Drawing and Canvas2D regression

Build with `python -B tools/canvas/build.py` and run `python -B tools/canvas/test.py <chrome> --extended --strikes --drawing` with the same Cargo target directory. The report compares RGB on white at 96 × 64. Each reference must be stable across five captures. Drawing replays supported commands independently with `Graphic` and `Drawing::sync_paths`. The report lists excluded operations, GPU path submissions and CPU layers presented by WebGL2. A composited layer verifies the displayed result only.

Drawing revision 3 and Canvas2D revision 5 use Gaussian shadows with sigma equal to half the requested blur width for `Effect::Shadow`. Earlier versions used box passes for this effect. The first shadow on a single opaque axis-aligned rectangle can integrate its coverage directly. `Effect::Blur` retains the three box passes.

## Five-way transparent RGBA regression

~~~sh
python -B tools/canvas/build.py
python -B tools/canvas/test.py <chrome> --rgba
~~~

The independent RGBA suite retains the 197 original scenes and runs 16 additional scenes at device scale factors 1, 1.25, 1.5 and 2. The 288 × 144 CSS pixel scenes cover transparency, translucent composites, complex contours, nested transforms and tile boundaries. Chrome and Ruvis use matching device sizes.

The full `--rgba` run also checks two batches of 300 deterministic holdout scenes each across 12 families and four scales, for 861 comparisons per rendering path. Use `--random` to run only the 600 holdout scenes. The generator checks the input digest before rendering. Inspect alpha separately for self-intersecting cubic paths. Matching RGB on a white background does not establish equivalent coverage.

Each scene derives its seed from the batch seed (`ruvis-holdout-v1` or `ruvis-holdout-v2`) and its name. Each batch of 160 × 96 CSS pixel fixtures includes 25 scenes per family and 75 per scale. The generator checks both digests and verifies that all 600 command sequences are distinct. The report records `fixtureSha256` for `inputs.json` and `secondFixtureSha256` for `inputs-v2.json`. Both WebGL2 backends must submit paths, and Drawing must report zero uploaded software bitmap tiles for these fixtures.

The first batch on Chrome 159.0.8154.59 with ANGLE D3D11 on Intel UHD 0x9A60 matched all five outputs in 273 of 300 cases. Each software backend differed by 8,298 pixels and each WebGL2 backend by 7,765. On the same configuration, 296 of the 300 second-batch scenes matched across all five outputs before further fixes. Two cubic contours differed by three alpha samples in total. Drawing software also differed by 57 alpha samples in a transformed rectangle and a circle tangent to an export tile boundary. Subsequent runs measure regression on the same data. For another independent estimate, add a new seed version while retaining these fixtures.

Chrome getImageData is the reference. Canvas2D and Drawing each render with software and WebGL2. Software reads premultiplied pixels directly or via Drawing export. WebGL2 clears a transparent offscreen RGBA8 target. The worker converts to straight RGBA using browser readback and verifies that every premultiplied byte survives the round trip. The suite saves PNGs, difference masks and report.json in the build's canvas/rgba-results directory. The vsCanvas field compares Drawing to Canvas2D on the same backend. Any RGBA difference from Chrome fails the run. The white RGB suite remains separate.

### Triangle interpolation profile

The shared renderer builds antialiasing strips from device-space contours. The reference implementations are Skia's [GrAATriangulator](https://github.com/google/skia/blob/main/src/gpu/ganesh/geometry/GrAATriangulator.cpp), [GrTriangulator](https://github.com/google/skia/blob/main/src/gpu/ganesh/geometry/GrTriangulator.cpp), [QuadPerEdgeAA](https://github.com/google/skia/blob/main/src/gpu/ganesh/ops/QuadPerEdgeAA.cpp), [StrokeRectOp](https://github.com/google/skia/blob/main/src/gpu/ganesh/ops/StrokeRectOp.cpp) and [GrOvalOpFactory](https://github.com/google/skia/blob/main/src/gpu/ganesh/ops/GrOvalOpFactory.cpp). Unsupported contours retain the existing winding renderer. Both backends consume the same weight planes.

The normalized determinant reciprocal is an empirical model of the Intel UHD 0x9A60 D3D11 rasterizer. An offline WebGL2 probe varies triangle geometry to recover a normalized reciprocal on a uniform 4096-point grid. It uses no scene references or screenshots. Each of 256 intervals has a quadratic minimax approximation. The shared renderer uses this fixed profile on all hosts. Other devices, driver versions and untested geometry can differ. To reproduce the coefficients on the reference machine with NumPy and Playwright, compare the generated file with crates/ruvis/src/ui/primitives/reciprocal.rs. This step is independent of the visual tests.

~~~sh
python -B tools/canvas/reciprocal.py <chrome> target/check-table.rs
~~~
