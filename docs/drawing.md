# Indexed drawings and editor viewports

[Documentation](README.md) · [简体中文](drawing.zh-CN.md) · [Example](../crates/ruvis/examples/drawing.rs)

Use a [vector node](vectors.md) for an individually laid-out shape. Use `Drawing` to edit many objects in a world independent of layout. A drawing owns retained geometry, spatial bounds and one optional tiled viewport. The application owns tools, document history, persistence and selection policy. Keep application IDs stable across edits. Tile handles are private implementation details and have no per-object focus or accessibility semantics.

## Integration sequence

1. Enable `ui`. Give the drawing a dedicated empty container with a fixed logical size, no border or padding and no other child provider.
2. Keep a `Camera` and a `Drawing` in application state. Build `Graphic` objects from one or more immutable vector parts. Call `set` with a unique u64 key. Reusing a key replaces that object.
3. Project input into world coordinates. Use `hit` for a pointer, `intersecting` for a marquee or `query_bounds` for conservative candidates. Apply edits through `replace_part`, `set` and `remove`.
4. Call `sync` before rendering and after edits, zoom, pan, resize, scale or accent changes. Then render the scene. Call `detach` before reusing the drawing with another parent.
5. Export a world region independently of the camera. Verify incremental changes against a rebuilt view, including clipping, high DPI and effect boundaries.

```rust
use ruvis::ui::{Camera, Drawing, Graphic, Ink, Scene, Vector};

let mut scene = Scene::new(640, 400, 1.).unwrap();
let root = scene.root();
let mut drawing = Drawing::new();
let line = Vector::line([30., 25.], [200., 25.], 4., Ink::Accent).unwrap();
drawing.set(42, Graphic::new(line)).unwrap();
let mut camera = Camera::default();
camera.zoom_at([120., 25.], 2.).unwrap();
assert_eq!(drawing.hit(camera.unproject([120., 25.])), Some(42));
drawing.sync(&mut scene, root, [640, 400], camera).unwrap();
scene.render().unwrap();
let image = drawing.export([20., 15., 200., 30.], 3., 0x008080).unwrap();
assert_eq!(image.size(), [600, 90]);
```

## Coordinates and picking

`Matrix::from_row(a, b, c, d, tx, ty)` maps a point to `(a*x + c*y + tx, b*x + d*y + ty)`. `Scene::set_matrix` pivots at the local top left and replaces the existing center-based transform. `set_transform` switches back. Neither changes layout. Use invertible finite matrices. `local_to_world` and `world_to_local` use collected scene geometry in logical units. They do not test clip membership.

A graphic's transform acts before the camera. Camera magnification ranges from 1/1024 to 1024. Pan uses viewport units. To zoom under a pointer, call `zoom_at` with the viewport point and absolute zoom. Convert physical input through `scene.local_point`, divide by scene scale and call `camera.unproject`. Use `graphic.local_point` to enter the object's own coordinates.

The spatial index groups world bounds by power-of-two cell size. Each object occupies at most four bins. Queries visit occupied columns and rows, remove duplicate keys and sort by depth and ID. Large background objects use coarser bins. A query covering the whole document can still return every object. Coordinates use f32 and lose subpixel precision far from the origin. Keep working geometry near the local origin.

Point hits test the painted outline and every clip in local coordinates. Marquee tests split edges at rectangle and mask boundaries to handle holes and partial intersections. Many intersecting clip edges increase the cost of fine selection. `Vector::distance` measures local distance to painted geometry including stroke thickness. It returns zero inside a fill and infinity without visible geometry. Curved boundaries use flattened segments. Opacity zero excludes an object. Filters and shadows do not extend input targets.

## Damage, layers and filters

A viewport uses 128 logical pixel tiles with shared snapped edges. An edit invalidates the old and new footprints including filter support. `replace_part` reuses unchanged paths and recomputes the enclosing object's bounds. The next sync updates only dirty tiles and preserves layout on fixed-size replacements. `DrawingFrame::tiles` counts rebuilt tiles. `submissions` counts objects per tile, including repeated placements across boundaries. Moving the camera invalidates the viewport. Empty syncs produce no new tiles.

Each graphic composites its parts in order into a transparent layer. Effects use the previous output. Blur uses three separable box passes with an integer physical radius. Shadow copies the input alpha, offsets it to the nearest pixel, applies blur and draws the input on top. Color matrices have four rows of five coefficients acting on normalized straight RGBA and a constant. Positive alpha bias is rejected to keep the transparent exterior empty. The local clip paths intersect after filtering. Group opacity and the blend mode apply once to the result. Modes include source-over, plus, multiply, screen, overlay, darken, lighten, difference, exclusion, hard and soft light, color dodge and burn, hue, saturation, color and luminosity.

Use `sync_paths` to submit reusable paths for dirty tiles. Tiles requiring isolated composition use software images. The regular `sync` method always rasterizes tiles on the CPU. See [Drawing models and renderers](path-submission.md).

## Allocation and export

A graphic accepts up to 32 clips and 32 effects. Blur radius is limited to 256 world units and each shadow offset to 4096. Temporary filter support is bounded at 2048 physical pixels per side and the work layer at eight million pixels. Objects up to 512 pixels per side including their margins can share a local raster across tiles within a sync or export. This temporary cache has a 16 MiB pixel budget. Larger objects use tile-local rasterization with filter margins. Curved edge coverage may depend on rasterization extent.

Viewport and export outputs allow up to 32 million physical pixels. A viewport is limited to 16,384 tiles. `export([x,y,width,height], scale, accent)` rounds dimensions up and renders in 256-pixel blocks. `pixels()` exposes premultiplied RGBA8 in top-down order. `png()` encodes straight alpha. `into_image()` reuses the bitmap. Export includes drawing objects only. It excludes unrelated scene nodes and window decorations.

## Run and verify

```sh
cargo run --locked -p ruvis --features desktop --example drawing
cargo run --locked -p ruvis --features desktop --example drawing -- --export=target/drawing.png
cargo test --locked -p ruvis --features ui --test drawing
```

Drag a disc to move it or drag empty space to pan. Use + and - to zoom, 0 to reset. On Windows the ignored `drawing_angle` test requires ANGLE next to the executable and an explicit decimal `RUVIS_TEST_LUID`. It checks full RGB for composited tiles and interior points for direct transformed geometry at three display scales.

## Retained paint operations

Drawing revision 4 adds `set_paint` and `get_paint`. Paints and graphics share IDs, depth ordering, selection and removal. Use `set_paint` to replace a complete operation. Use `get` and `replace_part` for vector graphics. The paint state accepts Canvas2D brushes, pens, filters, shadow and composite modes. Spatial parameters are in world units. Store local clips in `Paint::clips`, since a clip mask from a different backing store cannot be reused.

```rust
use ruvis::ui::{Drawing, canvas::{Brush, FillRule, Gradient, PathBuilder},
                drawing::{Paint, PaintSource}};

let mut drawing = Drawing::new();
let mut path = PathBuilder::new();
path.move_to(8., 8.);
path.line_to(88., 8.);
path.line_to(48., 56.);
path.close();
let mut ramp = Gradient::linear([8., 8.], [88., 8.]);
ramp.add_stop(0., [26, 99, 218, 255]).unwrap();
ramp.add_stop(1., [20, 180, 120, 255]).unwrap();
let mut paint = Paint::new(PaintSource::Fill(path.finish().unwrap(), FillRule::Winding));
paint.state.fill = Brush::Gradient(ramp);
drawing.set_paint(10, paint).unwrap();
```

Use `PaintSource::Image` for a cropped image, `Brush::Pattern` for tiling, `Paint::pixels` for a clipped RGBA replacement and `PaintSource::Clear` to erase. Register fonts before inserting text. `PaintSource::Text(value, anchor, stroke)` selects fill when stroke is false. Selection uses the unhinted outline. Text must yield a nonempty indexable outline. Cached masks use CPU glyph rasterization and GPU sampling. Vector runs evaluate coverage in the fragment shader.

`sync_paths` compiles compatible operations in tile order using the same bounded paint program as Canvas2D. Nonlocal destination modes such as copy invalidate the entire viewport. Isolated groups and batches exceeding the recorder or shader limits may require software tiles. Inspect `PathFrame::bitmap_tiles`, `image_ops`, `glyph_runs` and renderer submission statistics together. See the [browser regression](canvas.md#drawing-and-canvas2d-regression).
