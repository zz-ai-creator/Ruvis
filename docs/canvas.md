# Immediate drawing with Canvas2D

[Documentation](README.md) · [简体中文](canvas.zh-CN.md) · [Rust API](../crates/ruvis/src/ui/canvas.rs) · [Tests](../crates/ruvis/tests/canvas.rs)

Use `ui::Canvas2D` for a bitmap that accumulates marks, such as a sketch, chart or generated texture. Enable the `ui` feature and check capability `canvas2d` revision 1. The core build remains dependency-free. The context owns its pixels and needs no window or event loop.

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

### Composition and bounds

The common solid source-over path paints directly. Other operations rasterize coverage, sample paint, multiply global alpha, apply the filter list in order, add the optional shadow behind the source and composite the group into the clipped destination. `BlendMode::Source` implements copy and `Plus` implements lighter. The source includes transparent pixels outside the shape, so copy can clear pixels within the clip. The blend enum includes all 26 Canvas 2D compositing operations.

Use `canvas::filters` for brightness, contrast, grayscale, hue rotation, inversion, opacity, saturation and sepia. `Effect` also accepts a custom straight-color matrix, blur and drop shadow. Spatial effects use backing pixels, snapped shadow offsets and three box passes per axis. Each drop shadow uses the preceding output. A radius outside 0–4096 is skipped. Offscreen source padding is capped at 2048 pixels per side and omitted if it exceeds the 32 million pixel layer limit. Large effects can therefore truncate at edges.

`get_image_data` and `put_image_data` use top-down straight RGBA8, independent of all state. Outside reads are transparent black and outside writes are discarded. Premultiplication rounds low-alpha colors. Each bitmap or transfer must contain between 1 and 32,000,000 pixels. Budget four bytes per pixel per RGBA layer, one byte per pixel per clip mask and temporary space for filters. Repeated clips retain masks while saved.

## Verification and backend boundary

Run `cargo test --locked -p ruvis --features ui --test canvas`. The cross-model fixture compares premultiplied bytes after a transform, clip, blur and shadow. On Windows with ANGLE available and `RUVIS_TEST_LUID` set to a decimal adapter LUID, run `cargo test --locked -p ruvis --features desktop,gles --test canvas canvas_angle -- --ignored --nocapture`. This checks hardware selection, rejects fallback and compares the entire RGB output at three scales.

CPU drawing feeds the existing software, GLES and WebGL2 picture paths. The ANGLE test measures image presentation. Direct GPU command execution, browser DOM bindings, worker scheduling and browser-wide conformance have separate integration requirements. This API does not implement the JavaScript CanvasRenderingContext2D contract.
