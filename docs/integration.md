# Embedding and capability discovery

[Documentation](README.md) · [简体中文](integration.zh-CN.md)

A host creates the scene, owns application state and applies updates. Ruvis exposes a Rust contract with independently versioned capabilities. Query the compiled list before using optional operations. The table below covers common entries.

[CONTRACT_VERSION / CAPABILITIES](../crates/ruvis/src/ui/contract.rs)

Enable `ui` and check `CONTRACT_VERSION` and the requested entries of `CAPABILITIES` before mounting. Each entry is a name and a `u16` revision. These describe the Rust API in this checkout. Handles are opaque and scoped to one scene. There is no stable binary ABI. The dependency-free default exposes geometry only.

| Capability | Revision | Inputs and defaults | Readback and events |
|---|---:|---|---|
| desktop-events | 1 | [Native state and close decisions](desktop.md#native-state-and-close-decisions), desktop feature | Per-window snapshots, display enumeration and deferred close replies. |
| listener-lifecycle | 1 | [Scoped listener tokens](input.md#listener-lifetime) | `unlisten(id)` removes one current registration. |
| text-metrics | 1 | `text_metrics(h, width)` | First baseline, width and height in logical pixels. |
| multiline | 1 | `text_area`, `Edit::Up/Down`, `place_caret_at` | Wrapped rows, selection, IME and history. |
| scene-collection | 1 | `set_paint_only_updates`, `set_collection_pruning`, both enabled by default | Skip layout for paint-only changes and descendants of persistently empty hard clips. Retain node identity and layout. See `Stats::collected` and `Stats::culled_roots` with render timing enabled. |
| scroll-xy | 1 | `scroll_axes`, `scroll_xy`, `wheel_xy`, `reveal` | `horizontal_range`, `scrollbars`. |
| click-settings | 1 | `double_click_settings`, `set_double_click_settings` | Windows desktop queries system time and half the double-click rectangle per axis. Other hosts default to 450 ms and 4 physical pixels per axis. Pass `None` to reset. |
| activation-modifiers | 1 | `activation_modifiers`, `dispatch_with_modifiers` | Copy Shift, Ctrl, Alt and Meta at callback entry. Desktop mouse release and keyboard activation use the triggering edge. Plain and accessibility dispatch supply no modifiers. |
| physical-key-listener | 1 | `on_physical_key`, `listen_physical_key` | Shares the logical key listener slot. Optional host code, unchanged IME and scope rules. |
| clip-bounds | 1 | `clip_bounds` | Reads the last physical draw clip by handle without a layout pass. Excludes pixel masks and sibling occlusion. |
| pointer-group-gestures | 1 | `set_pointer_click` and `listen_gesture` | Enabled pointer groups accept Double on second press and Context on secondary press without keyboard focus. Coordinates are physical client pixels. |
| pointer-group-drag | 1 | `set_pointer_click` and `listen_gesture` | An enabled group can claim Drag and receive Drop or Cancel without keyboard focus. A claimed drag suppresses release activation. |
| overlay-point | 1 | `set_overlay_point` | Independent overlays and hints accept a logical client point. Clear with None. Owner lifetime, focus, flipping and viewport constraints remain active. |
| scroll-events | 1 | `listen_scroll`, `unlisten` | Net logical XY changes after layout, before paint. Multiple writes coalesce. Range-only changes do not fire. Removing the range resets offsets to zero. |
| frame-callbacks | 1 | `request_frame`, `cancel_frame`, `frame_pending` | Once before layout with a shared timestamp. Nested requests wait for the next render. Removing the owner cancels pending work. Desktop schedules visible windows automatically. Custom hosts must drive rendering. Delivery does not acknowledge presentation. |
| list-navigation | 1 | [Direct navigation](lists.md#direct-navigation) by index or key | Last measured viewport or deferred until first positive height. |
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
| vector | 2 | [Visual::Vector](vectors.md) | Geometry, paint, transforms and path hits |
| path-submission | 2 | [Drawing models and renderers](path-submission.md) | Path packets, ordered segments and tile fallback |
| canvas2d | 6 | [Immediate drawing with Canvas2D](canvas.md) | Paths, text, images, compositing and pixel access |
| drawing | 4 | [Indexed drawings and editor viewports](drawing.md) | Retained objects, camera, selection, effects and tile updates |
| affine-matrix | 1 | [Indexed drawings and editor viewports](drawing.md) | Inherited logical matrices and bidirectional point mapping |
| region-export | 1 | [Indexed drawings and editor viewports](drawing.md) | Transparent world regions, RGBA8 and PNG |
| virtual-grid | 1 | [Scene::virtual_grid](grid.md) | Visible slots, merged ranges, selection and table semantics |
| scene | 1 | `Scene::new(u32,u32,f32)` takes physical dimensions and scale. White background, empty root. | `Handle` from append, `Mount` and `Dispose`. |
| layout | 1 | `Change::Layout` replaces boxed Taffy `Style`. Default flex, logical pixels. | `properties`, physical half-open `Draw` bounds and clip. |
| paint | 1 | `Change::Visual` sets Empty, Panel (Ink, radius), Text (String, size, weight, Ink) or Picture (PNG, SVG, JPEG or static WebP). `Accent(u32)` defaults to RGB 16655D. | Read `properties`, `accent`, `pixels` and `Frame(Rect)`. |
| batch | 1 | `apply(Vec<Change>)` validates handles and visual parameters before writing in order. | Layout and Visual report writes, Accent reports a changed value. Invalid batches emit no writes. |
| input-devices | 1 | Contact capture, cursor inheritance, shortcuts and fractional wheels. | [Input devices, selection and data transfer](devices.md) |
| drag-transfer | 1 | Clipboard adapters, sources, targets and window handoff. | [Input devices, selection and data transfer](devices.md) |
| system-clipboard | 1 | Native clipboard formats with the desktop feature. | [Input devices, selection and data transfer](devices.md) |
| text-selection | 1 | Plain text and editor grapheme ranges. | [Input devices, selection and data transfer](devices.md) |
| auto-scroll | 1 | Clock-driven edge scrolling. | [Input devices, selection and data transfer](devices.md) |
| accessible-ranges | 1 | Virtual cell queries, live announcements and editor selection actions. | [Input devices, selection and data transfer](devices.md) |
| input | 1 | `control` registers a label and role. `dispatch(Input)` accepts physical pointer coordinates, Tab direction, activation, focus and cancellation. | `focused`, `captured` and optional activated handle. |
| editor | 1 | `text_field` initializes single-line text. `Edit` operates on grapheme clusters. | SetText marks initialization. Edited marks committed changes through the editing path. Preedit stays provisional. |
| scroll | 1 | `scroll_area` or `virtual_list` with logical vertical offset, initially zero. | `scroll_range` and `Scroll(handle,offset)` for explicit moves. |
| popup | 1 | `popup` mounts a modal overlay. Initially absent. | `active_popup`, focus transitions and disposal. |
| clock | 1 | `timer` and `animate` use nonzero Duration. No jobs by default. | `deadline`, `tick`, `stop`. |
| trace | 1 | `trace(limit)` starts a bounded session. Zero disables it. | `records` borrows, `drain_records` consumes. `snapshot` requires a flushed view. |
| desktop | 1 | Only with `desktop`. Wait-driven window, `Wake::update`, synthetic `input`, resize and close. | Post-presentation callback receives scene, statistics and proxy. |

## Choosing image support

Use `features = ["desktop-svg"]` for a software desktop app with SVG icons, PNG, RGBA buffers, system fonts, text and file clipboard access. Use `ui-svg` for offscreen UI. These profiles retain text shaping and rasterization. Parley selects and shapes fonts, while Swash handles glyphs and outlines. Both share the same font table reader. Windows caches unscaled line metrics per face and preserves the shaper's metrics for non-default variable coordinates.

Add `image-codecs` for JPEG and WebP decoding and encoding, or `clipboard-image` for system image transfers. Without them, unsupported codecs return `Error::Image` and image clipboard calls return an error. Clipboard images may bring in the image crate independently. Existing `ui` and `desktop` keep their full capabilities. Cargo unifies features across consumers. Check `cargo tree -e features -i ruvis` for indirect requests such as `gles` enabling `desktop` or `complex-scripts` enabling `ui`.

## Call order

1. Append nodes, retain their handles, register controls and call `render`. A snapshot owns visible geometry, control metadata, scroll state and committed field values. Treat it as application data. Read visual and layout slots through `properties`. Copy `pixels` separately for image comparison.
2. Route input and use its returned activation once. The application owns application state. Update properties in a batch and render. Traces describe router calls and writes, not every raw platform message. They omit text contents. A direct programmatic edit uses the same editing path as keyboard input. Use `text_field` to reset a field and its history.
3. Trace sequence numbers start at one. A gap means the bounded queue lost old events. Resynchronize with a fresh snapshot. Tracing is off by default. The desktop callback can inspect `records` using the last observed sequence.
4. Dispose on the UI thread. A worker can queue a short constructor via `Wake::update`. Queue acceptance does not imply successful application. A delayed write to a retired handle rejects its whole batch. Stop producing work when the proxy reports closure.

Run `cargo run --locked --features ui --example trace`. The [fixture](../crates/ruvis/examples/trace.rs) emits Down → Focus → Up → Activate → Semantics → Accent → Frame. [Integration tests](../crates/ruvis/tests/contract.rs) check sequence numbers, overflow, stale batches, physical bounds and exact font-independent pixels. The [desktop measurement fixture](../crates/ruvis/examples/settings/measure.rs) exercises delayed input and rejection after shutdown.

## Reordering siblings

Read the direct children with `Scene::child_order(parent)`. Pass a complete permutation to `Scene::reorder_children(parent, &order)`, including each direct child exactly once. Reordering preserves handles and node lifetimes. Handle insertion, removal and reparenting separately.

[Scene ownership and frame lifecycle](architecture.md) · [External windows and bitmap surfaces](surfaces.md) · [Shared textures and synchronization](textures.md)

## Gesture listener lifetime

Keep the registration stable while a drag is active. Calling `on_gesture` or `listen_gesture` again replaces the listener even on the same handle. A replaced owner receives `Cancel` and loses capture. Ordinary painting and layout do not replace listeners. Update shared callback data in place for the same item, and detach when a recycled node changes identity. `Drag` carries physical deltas from the press. `Drop` carries the physical client position.
