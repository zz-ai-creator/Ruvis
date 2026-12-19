# Ruvis integration contract v1

[Documentation](README.md)

[简体中文](integration.zh-CN.md) · [Measurements](measurements.md) · [Rust API](../crates/ruvis/src/ui/contract.rs)

[Native style capabilities](style-capabilities.md)

Enable `ui` and check `CONTRACT_VERSION` and the requested entries of `CAPABILITIES` before mounting. Each entry is a name and a `u16` revision. These describe the Rust API in this checkout. Handles are opaque and scoped to one scene. There is no stable binary ABI. The dependency-free default exposes geometry only.

| Capability | Revision | Inputs and defaults | Readback and events |
|---|---:|---|---|
| text-metrics | 1 | `text_metrics(h, width)` | First baseline, width and height in logical pixels. |
| multiline | 1 | `text_area`, `Edit::Up/Down`, `place_caret_at` | Wrapped rows, selection, IME and history. |
| scroll-xy | 1 | `scroll_axes`, `scroll_xy`, `wheel_xy`, `reveal` | `horizontal_range`, `scrollbars`. |
| keyed-list | 1 | `keyed_list`, `update_keyed` | `keyed_row` returns mounted identities. |
| overlay-stack | 1 | `overlay(owner, w, h, visual, modal, side)` | `active_popup`, `dismiss`. |
| gestures | 1 | `on_gesture`, `gesture`, `dispatch_at` | Target to ancestor delivery. |
| canvas | 1 | `Canvas`, `resources::PathBuilder`, `set_clip_radius` | Shared bitmap and rounded subtree masks. |
| image-cache | 1 | `Image::decode_async`, `ImageCache`, `set_image_fit` | Worker result and resident bitmap bytes. |
| image-layout | 1 | `Image::intrinsic_size`, `set_image_position`, `set_image_background`, `set_image_alt` | Logical dimensions, pixels and non-interactive image semantics. |
| easing | 1 | `transition_eased` | Per-property clocks. |
| semantics | 1 | `semantic_parent`, `Role` | Scoped hierarchy. |
| windows | 1 | `desktop::run_windows`, `WindowSpec`, `Wake::command` | Requires desktop. |
| composition | 1 | `ui` provides group opacity, two-stop linear gradients, affine transforms and frame-clock transitions. | `local_point` and `Stats::composition_bytes`. See [composition rules](style-api.md). |
| stacking | 1 | `ui` provides `Scene::set_z_index(handle, i32)`, initially zero. | Painting, hit testing and Tab traversal follow the display list. |
| frame-hook | 1 | `desktop::run_with_frame(title, scene, activate, before_render, on_present)` requires `desktop`. | See the [frame example](../crates/ruvis/examples/frame.rs). |
| native-style | 1 | `ui` supports visibility, clips, auto scroll, panels, text, states and appearance. System appearance tracking requires `desktop`. | [Calls and limits](style-api.md) |
| scene | 1 | `Scene::new(u32,u32,f32)` takes physical dimensions and scale. White background, empty root. | `Handle` from append, `Mount` and `Dispose`. |
| layout | 1 | `Change::Layout` replaces boxed Taffy `Style`. Default flex, logical pixels. | `properties`, physical half-open `Draw` bounds and clip. |
| paint | 1 | `Change::Visual` sets Empty, Panel (Ink, radius), Text (String, size, weight, Ink) or Picture (PNG, SVG, JPEG or static WebP). `Accent(u32)` defaults to RGB 16655D. | Read `properties`, `accent`, `pixels` and `Frame(Rect)`. |
| batch | 1 | `apply(Vec<Change>)` validates handles and visual parameters before writing in order. | Layout and Visual report writes, Accent reports a changed value. Invalid batches emit no writes. |
| input | 1 | `control` registers a label and role. `dispatch(Input)` accepts physical pointer coordinates, Tab direction, activation, focus and cancellation. | `focused`, `captured` and optional activated handle. |
| editor | 1 | `text_field` initializes single-line text. `Edit` operates on grapheme clusters. | SetText marks initialization. Edited marks committed changes through the editing path. Preedit stays provisional. |
| scroll | 1 | `scroll_area` or `virtual_list` with logical vertical offset, initially zero. | `scroll_range` and `Scroll(handle,offset)` for explicit moves. |
| popup | 1 | `popup` mounts a modal overlay. Initially absent. | `active_popup`, focus transitions and disposal. |
| clock | 1 | `timer` and `animate` use nonzero Duration. No jobs by default. | `deadline`, `tick`, `stop`. |
| trace | 1 | `trace(limit)` starts a bounded session. Zero disables it. | `records` borrows, `drain_records` consumes. `snapshot` requires a flushed view. |
| desktop | 1 | Only with `desktop`. Wait-driven window, `Wake::update`, synthetic `input`, resize and close. | Post-presentation callback receives scene, statistics and proxy. |

## Call order

1. Append nodes, retain their handles, register controls and call `render`. A snapshot owns visible geometry, control metadata, scroll state and committed field values. Treat it as application data. Read visual and layout slots through `properties`. Copy `pixels` separately for image comparison.
2. Route input and use its returned activation once. The application owns application state. Update properties in a batch and render. Traces describe router calls and writes, not every raw platform message. They omit text contents. A direct programmatic edit uses the same editing path as keyboard input. Use `text_field` to reset a field and its history.
3. Trace sequence numbers start at one. A gap means the bounded queue lost old events. Resynchronize with a fresh snapshot. Tracing is off by default. The desktop callback can inspect `records` using the last observed sequence.
4. Dispose on the UI thread. A worker can queue a short constructor via `Wake::update`. Queue acceptance does not imply successful application. A delayed write to a retired handle rejects its whole batch. Stop producing work when the proxy reports closure.

Run `cargo run --locked --features ui --example trace`. The [fixture](../crates/ruvis/examples/trace.rs) emits Down → Focus → Up → Activate → Semantics → Accent → Frame. [Integration tests](../crates/ruvis/tests/contract.rs) check sequence numbers, overflow, stale batches, physical bounds and exact font-independent pixels. The [desktop measurement fixture](../crates/ruvis/examples/settings/measure.rs) exercises delayed input and rejection after shutdown.

## Pictures

`Image::decode` accepts PNG, UTF-8 SVG, JPEG and static WebP. It does no file or network lookup. The host supplies bytes and schedules work. Images and caches implement Send and Sync. Share a cache on workers with `Arc<Mutex<ImageCache>>`. The key must identify immutable content. The LRU budget covers decoded bitmap pixels. Live SVG trees are shared through weak references. At most 1,024 entries are retained and keys over 4,096 bytes bypass caching. The budget excludes active images, decoding scratch space and renderer layers.

`Visual::Picture` measures in logical pixels. One definite content dimension sets the other proportionally. Two definite dimensions define the box. The image fits inside padding and border. Stretch, Contain, Cover, Natural and ScaleDown correspond to fill, contain, cover, none and scale-down. Position uses fractions of remaining space, including negative space when cropped. The default is [0.5, 0.5]. Natural dimensions follow display scale.

Apply `set_image_background`, layout border widths and `set_decoration` to the same node. Use `set_clip_radius` for a fixed radius or `set_clip_radius_ratio` for a fraction of the shorter side. A ratio of 0.5 makes a square circular. Opacity applies to the group. `set_image_alt` exposes Role::Image outside the tab order. Blank or absent text removes that role. Software and GLES share the raster layer.

## Text and form controls

The following capabilities use revision 1. The host owns navigation destinations, form submission, validation, group membership, and the bound value. The renderer accepts roles and styles directly.

| Capability | Scene operations | Contract |
| --- | --- | --- |
| `document-roles` | `control`, `button_key` | `Heading(1..=6)` and `Form` are passive landmarks or document structure. `Link` activates on Enter down. Both Space edges are consumed without activation. |
| `text-runs` | `set_text_runs` | Apply a list of `TextRun` values to a text leaf after setting its visual. The text is concatenated in order. An empty list restores uniform styling and retains the current text. |
| `editor-resize` | `text_area`, `set_resize`, `resized_size` | Multiline fields default to `ResizeMode::Both`. Alternatives are `None`, `Horizontal` and `Vertical`. Read the resolved logical border box after layout. Dragged axes survive layout updates. |
| `password` | `text_field`, `set_password` | Enable before first paint. The display masks graphemes, including preedit. Protected fields suppress clipboard export, snapshot values and accessible values. |
| `form-indicators` | `set_native_appearance`, `set_select_indicator`, `set_progress` | Register the role first. Checkbox, mixed checkbox, radio and progress indicators opt in on empty or panel visuals. A select chevron accepts an optional ink. |

A paragraph shares font families, alignment, wrapping and line height. Each run sets text, size, weight, ink, italic and underline. Runs share shaping and line breaking, including float exclusions. They share a hit target and a focus stop. Use separate nodes for independently actionable regions. Font availability affects italic faces. Windows RGB text uses fractional glyph placement. Underline ink avoidance and visible glyph overflow have been checked on the Windows LCD and ANGLE paths.

For key events, call `route_key` first. If unhandled, pass the edge to `button_key`. Dispatch `Input::Activate` only on `Some(true)`. Checkbox and radio controls activate on Space release. Apply updated state through `control`. A host can combine `Select(expanded)`, `Option(selected)`, `set_controls` and an anchored popup. The host chooses the active option and skips disabled entries. Select semantics expose a listbox popup. Progress takes a finite positive maximum, clamps finite values to the range and uses `None` for an animated indeterminate indicator.

The resize grip uses the lower right corner and preserves focus during a drag. Cursor changes and mirrored placement are outside this contract. Set `ResizeMode::None` on fixed fields. For opaque RGB panels with layout padding, `set_editor_subpixel` requests LCD rendering on Windows. Password masks request it automatically. Other surfaces retain grayscale rendering. Use `Editor::display_text` for presentation. Application accessors and undo history retain cleartext. Avoid exporting raw editor state or logging its contents.

Run `cargo test -p ruvis --all-features --locked` for the control regressions. Tests that require ANGLE run separately with the libraries beside the test executable and `--test-threads=1`.

## External presentation

Check `surface-layout` revision 1 for geometry with the `ui` feature. A Windows build with `desktop` also advertises `surface-hwnd` revision 1. Offscreen rendering never creates an operating system window or invokes presentation callbacks.

Use a leaf with a definite size or provide a finite positive natural size. The registration is moved to one node. A host can retain copies of the target on a rendering thread.

```rust
use ruvis::ui::{Error, Handle, ImageFit, Scene, Surface, SurfaceTarget};

fn bind(scene: &mut Scene, node: Handle,
        present: impl FnMut(Option<SurfaceTarget>) + Send + 'static) -> Result<(), Error> {
    scene.set_surface_intrinsic(node, Some([640., 360.]))?;
    scene.set_image_fit(node, ImageFit::Contain)?;
    scene.set_image_position(node, [0.5, 0.5])?;
    scene.set_surface(node, Some(Surface::new(present)))
}
```

On the first visible desktop frame the UI thread creates a child of the actual host. A dedicated worker calls the registration with `Some(target)`. Return after starting the presenter. Read `target.layout()` on subsequent frames, including after scrolling, resizing, or changing display scale. Hiding the element preserves its identity. The child is disabled for pointer interaction so the scene can own input.

On replacement, explicit detachment with `set_surface(node, None)`, node removal, or ordinary host close, the child is hidden and the target becomes inactive. The same worker receives `None`. Stop presenting and release all resources using the window before this call returns. The host keeps processing messages during release. A callback that never returns prevents normal teardown. Never destroy or reparent the borrowed child. Retaining a target does not keep the window alive. Clear intrinsic size separately when a detached node should lose its natural dimensions.

All rectangles use left, top, width and height. The logical content box excludes padding, borders and reserved scrollbars. The fitted box includes cropped pixels. The clip intersects the fitted box, content and ancestor clips. `pixels()` gives physical host coordinates for the whole destination. `local_clip()` gives the child-local physical clip. Convert client input from physical to logical units with `scale` before calling `host_to_source`. Both conversion directions return `None` outside the visible area. The fit options are Stretch, Contain, Cover, Natural and ScaleDown. Position fractions apply to the remaining space even when it is negative.

The child occupies a separate native plane. Use rectangular, opaque, untransformed hosts. Fractional opacity or transforms hide the child. Rounded masks, scene overlays above the child, and capture of external pixels in scene screenshots are outside this contract.

Run `cargo test -p ruvis --features ui --test surfaces` for geometry and `cargo test -p ruvis-surface-win` on Windows for HWND ownership and clipping. On an interactive Windows desktop, run `cargo test -p ruvis --features desktop --lib window_mount_resize_visibility_and_release -- --ignored` for mount, resize, replacement and teardown.

## Composited bitmap surfaces

Create a shared frame on a worker with `SurfaceBitmap::rgba8(width, height, bytes)` (owned buffer) or `SurfaceBitmap::from_rgba8(width, height, &bytes)` (copy). The input is tightly packed straight RGBA8, top row first, up to 32 million pixels. Clones share the premultiplied data. Keep one pending frame per producer, call `Wake::request_redraw()` when the slot changes from empty to occupied, and take it in the frame callback before rendering. Offline callers can install a frame directly and render without a window.

Use `scene.set_surface_bitmap(node, Some(frame))` on an empty or panel node. The frame replaces a window binding and participates in scene clipping, opacity and stacking. Use `set_clip_radius` or `set_clip_radius_ratio` for rounded clipping. A new window binding clears the frame. Passing `None` to the bitmap setter restores the underlying visual. Explicit intrinsic dimensions override the frame size for layout, fitting and source coordinates. Clear that override separately to resume frame sizing. Same-size updates invalidate paint without remeasuring.

Read `surface_layout` and `surface_diagnostics` after layout. Transformed rectangles are host-space bounding boxes. Keep the layout snapshot intact for inverse mapping. Coordinate conversion tests rectangular clips and the local fitted and content boxes, without testing individual alpha samples or rounded masks. Visibility precedes occlusion. Overlap is a potential intersection. Occlusion requires a single later opaque rectangular panel covering the whole visible region. These hints cannot establish visibility through unrelated operating system windows.

Run `cargo test -p ruvis --features ui --test surface_bitmap`. On Windows with ANGLE available, enable `gles` and append `-- --ignored` for hardware validation. Run `cargo test -p ruvis --features desktop --lib bitmap_worker_redraw -- --ignored` on an interactive Windows desktop.

## Texture consumer protocol v1

The optional `texture` feature exposes `ruvis::texture` without enabling UI, GLES or a platform importer. The caller registers resources and validates producer sequence numbers before handoff. Create one `Consumer` per source generation on the rendering thread. Each of three slots can hold one accepted lease. Rejected leases remain the caller's responsibility.

Pass `copy = true` only for the newest visible frame. A newer accepted sequence demotes earlier pending copies, even when the newer frame is hidden. Recycle displaced work with `copy = false`. Call `supersede` when visibility changes without a new submission. Each `poll` tries each outstanding slot once without waiting. Schedule a later poll when it returns true. The attempt limit includes the first try. A host enforcing a wall-clock deadline should close the generation on expiry.

A successful acquire requires a release, even when skipping or when copying fails. `Copied` means the private copy was submitted and the shared slot was released. `Superseded` means release without copying. Both require the producer to acquire ownership again before writing. `Retired` forbids reuse in this generation. Call `close` on teardown or device loss to account for every remaining lease before discarding the consumer. Device loss must also invalidate backend resources. A new registration requires a fresh generation.

Run `cargo test -p ruvis --no-default-features --features texture --test texture` for mock synchronization and accounting.

## Windows D3D11 texture presentation

Enable `texture-d3d11` explicitly. This enables the consumer protocol and GLES. Selecting GLES alone does not enable texture imports. On Windows, select ANGLE with `Scene::prefer_angle(true)` and optionally specify the adapter LUID with `set_angle_adapter`. Use an empty leaf for transformed content. A bound texture requires hardware. Software rendering returns an error. Diagnostic `render_angle` creates a new context on every call and reads back pixels.

Attach `TextureSurface::new(callback)` with `Scene::set_surface_texture`. On every render request, including undamaged frames, the callback receives a temporary `TextureContext`. Do not block or switch graphics contexts inside it. Use the following lifecycle.

1. On a new `generation()`, retire previous leases and register fresh resources. `device()` is the actual hardware LUID. `register(slot, owned_handle, size)` consumes a duplicated NT handle. A generation accepts three slots of the same size up to 256 MiB combined. Each texture is limited to 16,384 per axis and 32 million pixels. Use default usage, one layer, one sample, one mip, RGBA8 UNORM, top-left origin, straight alpha, NT sharing and a keyed mutex. Registration supplies the natural dimensions unless overridden.
2. On the producer device acquire key zero, draw and release key one, publish a strictly increasing sequence and wake the window. `D3d11Producer` provides an optional CPU upload helper. Its `write` attempts immediate acquisition. Call `reclaim` only after rejection. Hardware producers can share their own render targets directly.
3. Call `accept(frame, copy)` on the rendering thread. Route rejected submissions back to the owner. Drain accepted work with `poll` and schedule another redraw if needed. Each slot has four attempts. Hidden frames still require recycling. A copied frame uses one GPU copy into private storage. Sampling and subsequent redraws no longer require producer ownership.
4. Unbind with `set_surface_texture(node, None)`. The host must retire outstanding receipts on callback drop or generation change. GPU objects are reclaimed on the next active driver pass or context teardown. Switching between window, bitmap and texture replaces the old binding.

The texture shader samples in the physical content box and premultiplies before bicubic filtering. Fractional scale may differ from CPU arithmetic by a channel level. Rotations use direct inverse sampling on the GPU, while the bitmap renderer filters an intermediate raster. Arbitrary transformed widget subtrees are unsupported. A shader copy is not a display timestamp.

The independent [Windows benchmark](../tools/texture-bench/README.md) compares a shared producer with a staging readback path. To run hardware checks, set `RUVIS_TEST_LUID` and `RUVIS_OTHER_LUID` to distinct decimal hardware LUIDs, supply the ANGLE libraries, and run `cargo test -p ruvis --features texture-d3d11 --test texture_d3d11 -- --ignored --nocapture --test-threads=1`. Swap the adapters and repeat. Inspect the printed differences separately from the behavior assertions.

## Reordering siblings

Read the direct children with `Scene::child_order(parent)`. Pass a complete permutation to `Scene::reorder_children(parent, &order)`, including each direct child exactly once. Reordering preserves handles and node lifetimes. Handle insertion, removal and reparenting separately.
