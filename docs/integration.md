# Embedding and capability discovery

[Documentation](README.md) · [简体中文](integration.zh-CN.md)

A host creates the scene, owns application state and applies updates. Ruvis exposes a Rust contract with independently versioned capabilities. Query the compiled list before using optional operations. The table below covers common entries.

[CONTRACT_VERSION / CAPABILITIES](../crates/ruvis/src/ui/contract.rs)

Enable `ui` and check `CONTRACT_VERSION` and the requested entries of `CAPABILITIES` before mounting. Each entry is a name and a `u16` revision. These describe the Rust API in this checkout. Handles are opaque and scoped to one scene. There is no stable binary ABI. The dependency-free default exposes geometry only.

| Capability | Revision | Inputs and defaults | Readback and events |
|---|---:|---|---|
| desktop-shell | 1 | Windows multi-window loop, Wake::shell | Pointer popups, owner-bound notification icon and selection events. |
| desktop-frame | 1 | Native frame and output observations | Physical pixels. Work area, cursor and Frame command require Windows. |
| desktop-events | 1 | [Native state and close decisions](desktop.md#native-state-and-close-decisions), `window` feature | Per-window snapshots, display enumeration and deferred close replies. |
| listener-lifecycle | 1 | [Scoped listener tokens](input.md#listener-lifetime) | `unlisten(id)` removes one current registration. |
| text-metrics | 1 | `text_metrics(h, width)` | First baseline, width and height in logical pixels. |
| multiline | 1 | `text_area`, `Edit::Up/Down`, `place_caret_at` | Wrapped rows, selection, IME and history. |
| scene-collection | 1 | `set_paint_only_updates`, `set_collection_pruning`, both enabled by default | Skip layout for paint-only changes and descendants of persistently empty hard clips. Retain node identity and layout. See `Stats::collected` and `Stats::culled_roots` with render timing enabled. |
| scroll-xy | 1 | `scroll_axes`, `scroll_xy`, `wheel_xy`, `reveal` | `horizontal_range`, `scrollbars`. |
| raw-input | 1 | `on_raw_input`, `clear_raw_input`, `listen_scroll_end` | Desktop previews keys outside IME, mouse, touch and wheel. Embedded hosts call `preview_pointer` and `preview_wheel` before native defaults. Use `cancel_pointer_action` on vetoed primary release. Capture redirects logical delivery only. Mouse ID is `u64::MAX`, buttons 1/2/4 mean primary/secondary/middle. Drive deadline and tick for 120 ms scroll settling. |
| drag-empty | 1 | `DragOffer::empty`, `DragOffer::effect_allowed`, `DragView::effect_allowed` | Empty offers advertise no formats and bypass legacy receivers. Use primary() for optional data. None means uninitialized, with the same permissions as explicit ALL. |
| drag-effects | 1 | `listen_drop_effect`, `on_drag_end_effect`, `set_drag_modifiers` | For in-process drags, use `with_formats` for up to 32 ordered formats and 16 MiB total excluding preview. `DragView::types` is available throughout and `get` only at Drop. Ctrl suggests Copy, Shift Move, Alt or Ctrl+Shift Link. Without a request, choose the first allowed of Copy, Move and Link. The receiver may negotiate another allowed effect. Return the final probe result unchanged at Drop. Only a matching result reaches the source. Cancellation returns None. Legacy receivers retain primary data access and accept Copy only. End hooks share one slot. Offline hosts set drag modifiers before movement and release. |
| drag-events | 1 | `on_drag_start`, `on_drag_move`, `on_drag_end` | The nearest registered drag source on the hit path starts at four logical pixels on either axis. No role is required. Hidden nodes, disabled barriers and scope restrictions apply. Hooks receive physical source-client points. Returning true at start cancels without a click or end. Replace the offer for this session only. Move precedes subsequent probes, including release. End reports the actual Drop reply once, or false on cancellation or source disposal. Removing a receiver allows a new target. If window origins are unavailable across windows, retain the last known source point. |
| popup-events | 1 | `on_popup_cancel_request`, `on_popup_closed` | Only an unconsumed Input::Cancel requests dismissal of the top popup. Return true to veto. Each successful disposal reports the retired root and PopupCloseReason once, dependents before owners. Explicit dismiss and removal bypass the request. Hosts dispatching Cancel directly must handle IME composition first. Hints use a separate callback. |
| aria-busy | 1 | `set_busy`, `busy` | Preserve absent, true and false in View.busy. AccessKit exposes only the effective flag. Only changes emit a semantics record. |
| focus-eligibility | 1 | `focus_eligible` | Check current programmatic focus eligibility before layout. Stale or foreign handles return false. Tab order and geometry are ignored. Commit with `focus_preserving_modality` to revalidate. |
| disabled-blur | 1 | `set_disabled_blur` | Opt in to clearing focus on disable and continuing Tab navigation from the former control. |
| tab-origin-end | 1 | `set_tab_origin_end` | When no control has focus, start the next Tab or Shift+Tab at the last eligible stop in the current scope. Resolve at traversal time. Explicit opt-in only. |
| element-behavior | 1 | `set_focusable`, `set_keyboard_activation` | Focus eligibility is independent of keyboard activation. A registered Group may take focus without a click action. Use set_tab_stop to control sequential focus. Nonfocusable buttons retain pointer and accessibility invocation. |
| node-parent | 1 | `node_parent` | Direct layout parent, including anonymous and accessibility-hidden nodes. Root, stale and foreign handles return None. |
| preedit-offsets | 1 | `Editor::preedit_offsets` | With `text-input`, read the provisional range and optional directed cursor in UTF-8 bytes from the start of `display_text()`. Protected and noncomposing editors return `None`. |
| selection-events | 1 | `on_selection_change`, `editor_selection`, `text_selection` | Directed UTF-8 byte endpoints and composition status only. Observe committed changes before edit results. A collapsed caret remains present. Clearing a text selection or detaching an editor emits None. Registration and initial mount do not replay. |
| clipboard-preview | 1 | `on_clipboard_preview`, `dispatch_clipboard` | Only paste receives text after a successful read. Cancel consumes the action. Write replaces copy or cut without deletion and cancels paste. Adapter failures return Err and notify on_clipboard_error. Password fields block copy/cut and read-only fields block cut/paste before I/O. Use trusted menu commands or desktop shortcuts. Direct Edit and Clipboard calls bypass this hook. |
| activation-preview | 1 | `on_activation_preview`, `clear_activation_preview` | A true reply suppresses the activation record and application callback for a valid release, keyboard activation or explicit click. Earlier press and focus effects remain. Read modifiers from the callback argument. |
| composition-focus-transfer | 1 | `on_composition_focus_transfer` | Opt in to committing active preedit before an explicit focus transfer. Passwords, pointer defaults and blur are excluded. |
| composition-before-focus | 1 | `finish_composition_before_focus` | Settle an eligible transfer without moving focus. Recheck the destination after callbacks. |
| composing-key-route | 1 | `on_composing_key_route` | Replace the enabled composing key preview once per edge. True prevents the default action. |
| drag-move-preview | 1 | `on_drag_move_preview` | Return true on a move or release sample to cancel before probing the drop target. |
| relative-mask | 1 | `set_relative_mask` | Resolve circular alpha stops against the local box. The mask preserves layout and hit testing. |
| composition-start | 1 | `on_composition_start`, `clear_composition_start` | The first nonempty editable preedit precedes edit-preview. True skips edit-preview for suppressed preedits and commit and reports Prevented. An empty marker preserves the veto for a following commit. A new nonempty preedit after the marker starts another session. Cancel or blur clears the veto. Direct commits keep the ordinary hooks. The platform owns candidate UI. |
| edit-preview | 1 | `on_edit_preview`, `on_edit_result` | Trusted callbacks around `Scene::edit`. Preedit and cancellation cannot be vetoed. Changed refers to committed text before controlled reconciliation. Never log password or clipboard payloads. Veto clipboard shortcuts before data access. |
| motion-translate3d-zero | 1 | `MotionTransform::Translate3d([MotionLength; 2])` in the ordered transform list represents zero depth only. Keep independent `MotionProperty::Translate` on its own track. | Planar geometry and hit testing match `Translate`. Samples retain the source form, including at zero offset. On Windows a filtered text surface can clip straight edges at its own raster bounds. Explicit compositing hints retain their existing policy. |
| motion-finish | 1 | `Scene::finish_motion` | Hold a finite clock at its end, preserving fill and cancellation. Infinite iterations and unrepresentable end times return `Error::Invalid` without changing the clock. |
| motion-events | 1 | `on_motion_event`, `clear_motion_event` | Samples may arrive before the ID returns. Compare consecutive samples to recover skipped boundaries. After is a phase and may repeat. Explicit cancellation, full replacement and removal report their timing. |
| click-settings | 1 | `double_click_settings`, `set_double_click_settings` | Windows desktop queries system time and half the double-click rectangle per axis. Other hosts default to 450 ms and 4 physical pixels per axis. Pass `None` to reset. |
| activation-modifiers | 1 | `activation_modifiers`, `dispatch_with_modifiers` | Copy Shift, Ctrl, Alt and Meta at callback entry. Desktop mouse release and keyboard activation use the triggering edge. Plain and accessibility dispatch supply no modifiers. |
| physical-key-listener | 1 | `on_physical_key`, `listen_physical_key` | Shares the logical key listener slot. Optional host code, unchanged IME and scope rules. |
| pointer-events | 1 | `set_pointer_events` | Apply the computed value per node. Excludes new pointer hits without changing focus, capture or semantic exposure. |
| system-environment | 1 | `system_environment`, `on_system_environment` | Windows window builds sample high contrast, system colors and pointing devices. Other hosts can supply snapshots. Unknown is distinct from inactive. |
| text-effects | 1 | `set_tab_size`, `set_underline_offset`, `set_text_shadows` | Scene labels only. Custom tabs adjust advances within shaped lines. Text shadows use cached label surfaces bounded by the raster box. |
| slider | 1 | `set_slider`, `on_slider_request` | Hosts supply the current range and implement steps, key handling, pointer capture and drawing. AccessKit requests never implicitly mutate values. |
| file-picker | 1 | `desktop::Wake::pick_files` | Windows desktop only. A trusted host checks activation, expands MIME to extensions, and keeps paths private. A true return indicates queuing only. The callback may run on a worker. |
| drag-source-modifiers | 1 | `on_drag_start_with_modifiers`, `on_drag_move_with_modifiers`, `on_drag_end_with_modifiers` | Each hook shares its legacy slot. The final source probe and end use the release window event snapshot. Cancellation retains the last source sample. |
| event-coordinates | 1 | Scene::padding_point, Scene::event_screen_origin | Unclamped local coordinates and optional native client origin during input. |
| layer-effects | 1 | `set_inset_shadow_layers`, `set_precise_layers`, `set_outline_pattern`, `set_layer_style` | [Layer effects](effects.md) |
| automatic-outline | 1 | `set_automatic_outline` sets the foreground ink or clears the outer outline with `None`. | Applies independently of keyboard focus and honors `set_outline_offset`. |
| gpu-effects | 1 | `Scene::set_gpu_effects` | `Stats::gpu_effect_passes` counts logical steps. Ganesh can combine or split them. |
| gpu-startup | 2 | `SkiaGpuRenderer::prewarm`, `trim_effects` and Windows device preparation | Inspect `gpu_open_time`, `gpu_display_reused`, `gpu_retries` and `provisional`. |
| skia-gpu | 1 | `Scene::prefer_skia_gpu`, `SkiaGpuRenderer` | [Vulkan presentation and readback](skia-gpu.md) |
| top-layer | 1 | `set_top_layer`, `top_layers` | [Layer effects](effects.md) |
| inline-prefix-sources | 1 | `set_inline_prefix_sources` | [Density-aware prefix images](inline.md#text-with-a-leading-image) |
| inline-prefix | 1 | `set_inline_prefix` | [Text with a leading image](inline.md#text-with-a-leading-image) |
| inline-context | 1 | `set_inline_context, set_inline_baseline, font_strut, inline_lines` | [Horizontal lines and baselines](inline.md) |
| inline-text-box | 1 | `set_inline_text_box` | [Inline text edges and leading](inline.md) |
| display-contents | 1 | `set_display_contents` | [Box tree projection](inline.md) |
| size-containment | 1 | `set_size_containment` | [Intrinsic sizing isolation](inline.md) |
| paragraph-style | 1 | `set_paragraph_style, clear_paragraph_style` | [Spacing and wrapping](inline.md) |
| run-styles | 1 | `set_run_styles` | [Span font, fill and decoration](inline.md) |
| editor-typography | 1 | `set_typography, set_editor_colors` | [Editor typography and selection colors](inline.md) |
| text-background | 1 | `set_text_background` | Optional text box fill independent of glyph overflow. |
| visibility | 1 | `set_visibility` | None inherits. Explicit true restores descendants. |
| scroll-chain-axes | 1 | `set_scroll_chain_axes` | Independent horizontal and vertical wheel policy and opt-in residual feedback. |
| element-blur | 1 | `blur_if_focused` | Call before hiding. Only the current focus owner returns true. Stale handles fail. Hover, capture and overlays remain intact. Modal focus confinement still applies. |
| intersection-geometry | 1 | `intersection_geometry`, `IntersectionGeometry` | Query after layout. Logical client x, y, width, height. Pass resolved top, right, bottom, left margins. Query with zero margins for the percentage base. Intermediate clips exclude the root. Some with zero area means contact. No mask, sibling occlusion or rounded-corner test. |
| layout-boxes | 1 | `layout_boxes`, `LayoutBoxes` | Last completed layout, including offscreen boxes. None before layout or under display:none. Content offsets exclude borders. Device sizes use unscrolled content edges snapped independently before transforms. Only mounted nodes have handles. |
| clip-bounds | 1 | `clip_bounds` | Reads the last physical draw clip by handle without a layout pass. Excludes pixel masks and sibling occlusion. |
| empty-clip | 1 | `Scene::set_empty_clip` | Hides the subtree from painting and pointer hit tests while retaining layout, keyboard focus and accessibility semantics. Replace the clip with a convex polygon or clear it with `set_clip_polygon(handle, None)`. |
| scroll-height | 1 | `Scene::scroll_height` | Reads the last layout's vertical scrolling area in logical pixels, including padding but excluding borders and the horizontal scrollbar. Does not force layout. Returns `None` without a layout box. |
| pointer-group-gestures | 1 | `set_pointer_click` and `listen_gesture` | Enabled pointer groups accept Double on second press and Context on secondary press without keyboard focus. Coordinates are physical client pixels. |
| pointer-group-drag | 1 | `set_pointer_click` and `listen_gesture` | An enabled group can claim Drag and receive Drop or Cancel without keyboard focus. A claimed drag suppresses release activation. |
| overlay-physical-placement | 1 | `OverlayPlacement` | LeftStart prefers the left side. BottomLeft and BottomRight align physical edges below the anchor. All three ignore local text direction and retain viewport collision handling. BottomStart still follows the anchor direction. |
| overlay-candidates | 1 | `Scene::set_overlay_candidates`, `Scene::selected_overlay_candidate` | Modeless overlays and hints try physical sides and alignments in order before shifting or snapping. The first fit wins. Otherwise prefer a fitting main axis and the least signed primary cross-edge overflow, then the smallest sum of positive overflows. Input order breaks ties. CrossAxis slides along the edge, Tethered also allows overlap while maintaining contact, Free clamps both axes. Query the last visible layout for the zero-based index and candidate. Changing the list or policy clears the result. An empty list restores single placement. Existing viewport size limits apply. |
| web-svg | 1 | `Image::svg_for_web` | With SVG enabled, use web coverage on supported small convex contours. Other shapes use the original Skia picture. |
| overlay-geometry | 1 | `Scene::overlay_geometry` | Read the effective anchor, actual physical side and shifted surface rectangle before device snapping. Both single placements and candidate lists report logical viewport coordinates from the last visible layout. Reading does not trigger layout. |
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
| windows | 1 | `desktop::run_windows`, `WindowSpec`, `Wake::command` | Requires `window`. |
| composition | 1 | `ui` provides group opacity, two-stop linear gradients, affine transforms and frame-clock transitions. | `local_point` and `Stats::composition_bytes`. See [composition rules](style-api.md). |
| positioned-stacking | 1 | `Scene::set_positioned_z_index(handle, Option<i32>)` distinguishes automatic levels from explicit zero. | Only positive, positioned, pointer-excluded leaf decorations may cross automatic ancestors. Clips, effects, transforms, opacity groups, fixed tables and overlays bound the projection. |
| stacking | 1 | `ui` provides `Scene::set_z_index(handle, i32)`, initially zero. | Painting, hit testing and Tab traversal follow the display list. |
| frame-pixels | 1 | `request_frame_pixels()` requires `window`. | CPU window frames draw directly by default. Request a snapshot before drawing or use `set_direct_present(false)` for continuous CPU access. |
| frame-hook | 1 | `desktop::run_with_frame(title, scene, activate, before_render, on_present)` requires `window`. | See the [frame example](../crates/ruvis/examples/frame.rs). |
| native-style | 1 | `ui` supports visibility, clips, auto scroll, panels, text, states and appearance. System appearance tracking requires `window`. | [Calls and limits](style-api.md) |
| vector | 2 | [Visual::Vector](vectors.md) | Geometry, paint, transforms and path hits |
| path-submission | 2 | [Drawing models and renderers](path-submission.md) | Path packets, ordered segments and tile fallback |
| canvas2d | 6 | [Immediate drawing with Canvas2D](canvas.md) | Paths, text, images, compositing and pixel access |
| drawing | 4 | [Indexed drawings and editor viewports](drawing.md) | Retained objects, camera, selection, effects and tile updates |
| affine-matrix | 1 | [Indexed drawings and editor viewports](drawing.md) | Inherited logical matrices and bidirectional point mapping |
| region-export | 1 | [Indexed drawings and editor viewports](drawing.md) | Transparent world regions, RGBA8 and PNG |
| virtual-grid | 1 | [Scene::virtual_grid](grid.md) | Visible slots, merged ranges, selection and table semantics |
| scene | 1 | `Scene::new(u32,u32,f32)` takes physical dimensions and scale. White background, empty root. | `Handle` from append, `Mount` and `Dispose`. |
| viewport-background | 1 | `Scene::set_viewport_background(light, dark)` supplies two opaque RGB clear colors behind the root. `viewport_background()` reads the active RGB. | Both default to white. Changing the effective color invalidates the full viewport without requesting layout. |
| device-pixel-grid | 1 | `Scene::with_device_grid(width, height, scale)` uses physical pixels for viewport edges and label metrics. | Use for a scaled display. |
| page-pixel-grid | 1 | `Scene::with_page_grid(width, height, scale)` also resolves web editor columns, line metrics and typed caret scrolling on the logical page grid. | Glyphs still rasterize at the output resolution. Native fields retain their existing metrics. |
| scene-capacity | 1 | `Scene::with_capacity(width, height, scale, nodes)` reserves layout and scene storage including the root. Zero uses the defaults. | Hints above 32,768 return `Error::Invalid`. The tree can grow beyond the hint. |
| layout | 1 | `Change::Layout` replaces boxed Taffy `Style`. Default flex, logical pixels. | `properties`, physical half-open `Draw` bounds and clip. |
| paint | 1 | `Change::Visual` sets Empty, Panel (Ink, radius), Text (String, size, weight, Ink) or Picture (PNG, SVG, JPEG or static WebP). `Accent(u32)` defaults to RGB 16655D. | Read `properties`, `accent`, `pixels` and `Frame(Rect)`. |
| batch | 1 | `apply(Vec<Change>)` validates handles and visual parameters before writing in order. | Layout and Visual report writes, Accent reports a changed value. Invalid batches emit no writes. |
| input-devices | 1 | Contact capture, cursor inheritance, shortcuts and fractional wheels. | [Input devices, selection and data transfer](devices.md) |
| drag-transfer | 1 | Clipboard adapters, sources, targets and window handoff. | [Input devices, selection and data transfer](devices.md) |
| system-clipboard | 1 | Native text transfers with `clipboard`. | [Input devices, selection and data transfer](devices.md) |
| text-selection | 1 | Plain text and editor grapheme ranges. | [Input devices, selection and data transfer](devices.md) |
| auto-scroll | 1 | Clock-driven edge scrolling. | [Input devices, selection and data transfer](devices.md) |
| accessible-ranges | 2 | Virtual cell queries, live announcements and editor selection actions. Desktop SetValue replaces the full text as one undoable edit without moving focus. Changed values use the cancellable Edit::Commit preview and result hooks. Password, read-only, disabled, hidden and composing fields reject writes. | [Input devices, selection and data transfer](devices.md) |
| input | 1 | `control` registers a label and role. `dispatch(Input)` accepts physical pointer coordinates, Tab direction, activation, focus and cancellation. | `focused`, `captured` and optional activated handle. |
| editor | 1 | `text_field` initializes single-line text. `Edit` operates on grapheme clusters. | SetText marks initialization. Edited marks committed changes through the editing path. Preedit stays provisional. |
| scroll | 1 | `scroll_area` or `virtual_list` with logical vertical offset, initially zero. | `scroll_range` and `Scroll(handle,offset)` for explicit moves. |
| popup | 1 | `popup` mounts a modal overlay. Initially absent. | `active_popup`, focus transitions and disposal. |
| clock | 1 | `timer` and `animate` use nonzero Duration. No jobs by default. | `deadline`, `tick`, `stop`. |
| trace | 1 | `trace(limit)` starts a bounded session. Zero disables it. | `records` borrows, `drain_records` consumes. `snapshot` requires a flushed view. |
| desktop | 1 | With `window`. Wait-driven window, `Wake::update`, synthetic `input`, resize and close. | Post-presentation callback receives scene, statistics and proxy. |

## Fractional rounded panels

By default rotated panels snap local dimensions before mapping them. For software rendering, call `Scene::set_panel_subpixel(h, true)` before rendering to retain fractional local edges and the rotation center on a solid rounded `Visual::Panel` with its own `Affine` rotation. The integer bounds enclose the local contour for damage. Pointer hits use the contour. Decorations, shadows, gradients, images, native controls and editor surfaces keep their ordinary rendering. Disable the option to restore snapping.

## Choosing Cargo features

With no features, Ruvis provides only geometry and damage tracking. The `ui` preset includes `ui-core`, `text-input` and all four still-image formats. The `desktop` preset adds the window, system accessibility, and all clipboard formats. Use individual features instead of a preset to omit capabilities.

| Feature | Includes | If omitted |
| --- | --- | --- |
| `ui-core` | Layout, input, text, semantic state, Drawing, Canvas2D and raw RGBA | Required by all UI features |
| `text-input` | Single-line, password and multiline fields, selection, IME and history | Static text selection and copy remain available. Field APIs are excluded. |
| `large-editor` | `text-input`, line and wrap indexes, and `set_editor_window` | Multiline fields still use full layout with `text-input` |
| `window` | Software desktop host and `ui-core` | Offscreen UI remains available with `ui-core` |
| `skia-gpu` | `desktop` plus the native `ruvis-skia` driver | Software windows remain available with `desktop` |
| `texture` | Standalone slot ownership protocol with a caller-supplied `SyncBackend` | Bitmap surfaces remain available through UI features |
| `svg` | SVG parsing and rasterization | SVG decode returns `Error::Image` |
| `png` | PNG decode, export and screenshots | PNG operations including `Scene::save` return `Error::Image` |
| `jpeg`, `webp` | Each enables its own decoder and encoder | Disabled formats return `Error::Image` |
| `animation` | `webp` and `ui-core`, Skia GIF and animated WebP, GIF first frame via `Image::decode` | No `ui::media` module |
| `apng` | `animation`, `png` and an APNG decoder | `Animation::decode` rejects PNG input |
| `avif` | `animation` and a still AVIF decoder | `Animation::decode` rejects AVIF input |
| `media` | `ui`, `apng` and `avif` | Select individual codecs as needed |
| `clipboard` | Window and native clipboard. Editor shortcuts require `text-input` | No `desktop::SystemClipboard` |
| `clipboard-files`, `clipboard-image` | Each includes `clipboard` and its own transfer format | Disabled transfers return an error |
| `accessibility` | Window and native AccessKit adapter | Scene semantics remain available, but assistive software cannot query the native adapter |

The `ui`, `desktop` and `skia-gpu` presets include PNG, JPEG, SVG and WebP. The `media` preset adds GIF, APNG, animated WebP and still AVIF. Use `window` or `vulkan` for a small window configuration without these public codecs.

For a local checkout, select only the required features in the consuming manifest.

```toml
[dependencies.ruvis]
path = "../Ruvis/crates/ruvis"
default-features = false
features = ["window", "svg", "png", "clipboard-files", "accessibility"]
```

Inspect `ui::CAPABILITIES` for `image-svg`, `image-png`, `image-jpeg`, `image-webp`, `animation`, `apng`, `avif`, `system-clipboard`, `clipboard-files`, `clipboard-image` and `native-accessibility`. The `media` capability identifies the full preset. These flags describe compiled support. Opening a system clipboard can still fail.

Cargo combines requests from dependencies. Check `cargo tree -e features -i ruvis`. The `skia-gpu` preset enables `desktop`, while `complex-scripts`, `media` and `authoring` enable `ui`. Skia draws SVG pictures and handles PNG and JPEG. Windows uses clipboard-win with Skia. Clipboard images on other platforms can pull in the image crate. Compare linked executables with identical profiles. Disabling a public format does not guarantee that its transitive dependencies disappear.

Run `python tools/feature_matrix.py` for isolated dependency and behavior checks. Use `cargo run --locked -p ruvis --release --example frame --features window` for a self-closing native window check. Repeat with `desktop` for the full preset.

`ui-core` requires Skia `textlayout` and embedded ICU data. `complex-scripts` enables `ui` without adding a separate layout engine. See [Text layout](text.md).

## Call order

1. Append nodes, retain their handles, register controls and call `render`. A snapshot owns visible geometry, control metadata, scroll state and committed field values. Treat it as application data. Read visual and layout slots through `properties`. Copy `pixels` separately for image comparison.
2. Route input and use its returned activation once. The application owns application state. Update properties in a batch and render. Traces describe router calls and writes, not every raw platform message. They omit text contents. A direct programmatic edit uses the same editing path as keyboard input. Use `text_field` to reset a field and its history.
3. Trace sequence numbers start at one. A gap means the bounded queue lost old events. Resynchronize with a fresh snapshot. Tracing is off by default. The desktop callback can inspect `records` using the last observed sequence.
4. Dispose on the UI thread. A worker can queue a short constructor via `Wake::update`. Queue acceptance does not imply successful application. A delayed write to a retired handle rejects its whole batch. Stop producing work when the proxy reports closure.

Run `cargo run --locked --features ui --example trace`. The [fixture](../crates/ruvis/examples/trace.rs) emits Down → Focus → Up → Activate → Semantics → Accent → Frame. [Integration tests](../crates/ruvis/tests/contract.rs) check sequence numbers, overflow, stale batches, physical bounds and exact font-independent pixels. The [desktop measurement fixture](../crates/ruvis/examples/settings/measure.rs) exercises delayed input and rejection after shutdown.

## Reordering siblings

Read the direct children with `Scene::child_order(parent)`. Pass a complete permutation to `Scene::reorder_children(parent, &order)`, including each direct child exactly once. Reordering preserves handles and node lifetimes. Handle insertion, removal and reparenting separately.

[Scene ownership and frame lifecycle](architecture.md) · [External windows and bitmap surfaces](surfaces.md) · [Texture slot ownership and synchronization](textures.md)

## Gesture listener lifetime

Keep the registration stable while a drag is active. Calling `on_gesture` or `listen_gesture` again replaces the listener even on the same handle. A replaced owner receives `Cancel` and loses capture. Ordinary painting and layout do not replace listeners. Update shared callback data in place for the same item, and detach when a recycled node changes identity. `Drag` carries physical deltas from the press. `Drop` carries the physical client position.

## Absolute flex sizing

Absolute flex containers with automatic width and at least one automatic horizontal inset measure growing zero-basis children by content before distributing space. The available width uses the containing padding box minus the scrollbar gutter, resolved horizontal insets and margins. Explicit widths and boxes constrained on both sides keep their normal layout.

## Software text and presentation

Desktop Skia CPU draws into the window buffer by default. A preserved buffer can take a damage-only update. After a resize, lost buffer or target change, the first draw repaints the entire target. After a direct frame, `Scene::pixels()` is empty and `save()` requires a capture first.

- For a screenshot, call `request_frame_pixels()` before the draw and request a redraw. Read or save the pixels in the next successful presentation callback. A subsequent direct frame releases the snapshot. A GPU capture synchronizes the device. The next window frame without readback releases the snapshot.
- For continuous CPU inspection, call `set_direct_present(false)` before the first frame. Call it with `true` to resume direct presentation. For headless rendering, `Scene::render()` maintains its own buffer on demand.
- After layout retires at least half of a large virtual view, Ruvis shrinks the node map and related lists. When the tree has peaked at 1,024 nodes or more and both the live count and explicit reservation are at most a third of that peak, the next layout rebuilds Taffy storage. Public handles and child order remain stable. Subsequent lookups map handles to internal slots. At this rebuild, if the scene holds more than two cached text entries per live node, it clears derived text entries without changing the configured budgets. Freed heap pages may remain resident.

Absolute plain leaf labels with explicit lengths on both axes can redraw changed text at the same size and weight without recomputing layout. Other fixed-width leaves require matching line metrics and content that still fits. Shaping and clip changes can invalidate the proof. Use `Scene::set_paint_only_updates(false)` for layout comparisons.

During bulk updates, short, unbounded labels with the default style can borrow a Skia text blob from the previous frame. Text, size, weight, scale, subpixel offset and antialiasing must match. The destination determines position, ink, clipping and damage. The temporary index is released after the update.

`Scene::set_label_reuse_budget(bytes)` bounds the positioned glyph run cache. Zero disables both this cache and reuse across labels. Its default is 512 KiB per scene. `recycled_label_bytes()` estimates the payload and keys. Immutable blobs can still be retained by the current display list after run cache eviction. `set_render_cache_budget(bytes)` separately limits retained commands, images of the background and gradient recordings. `render_cache_bytes()` estimates their cost and may count shared references conservatively. Neither counter includes process-wide Skia caches, all native overhead or all application resources. Use `trim_window_caches()` to discard derived data without changing the configured budget.

`Stats::retained_keys` counts entries whose keys survived a visual-only update. Reusing keys does not exclude redraw when damage intersects an entry. `Stats::painted` counts command-region intersections. A list rebuild can still reuse native pictures.

Use `ui::resources::{Stroke, StrokeDash}` or their reexports in `ui::canvas`. Callers previously passing the corresponding tiny-skia types must construct the Ruvis types instead. The vector API accepts an even on/off interval list with a finite positive period. Canvas2D also accepts odd lists and repeats them before sending the pattern to Skia.

For desktop software frames, `Stats::copy_time` includes damage preparation and buffer copying. `post_time` measures the host presentation call through return. Their sum is `swap_time`. These durations exclude client-side update handling and do not measure monitor scanout.

## Native Skia GPU integration

Compile with `skia-gpu` on Windows, Linux or macOS. Before opening a desktop window, call `scene.prefer_skia_gpu(true)`. This requests Vulkan 1.1. On each presented frame inspect `Stats::gpu_renderer` and `gpu_fallback`. A provisional software frame can precede device creation on Windows. A capability revision describes the API. The runtime still needs a suitable driver and window surface.

For one diagnostic frame, `Scene::render_skia_gpu()` creates an offscreen context and reads the image back. For repeated draws, keep `SkiaGpuRenderer::new(None)` on its creating thread. `render(&mut scene, false)` leaves `scene.pixels()` at the last CPU-visible image. Pass `true` for a synchronous snapshot, or call `request_readback()` and poll `poll_readback()` until it returns a frame. Only one request may be pending. Offscreen failures return an error. After device loss use `recreate` and redraw.

Desktop readback is disabled by default. `set_skia_gpu_readback(true)` synchronizes the retained image for inspection. `Stats::vk_present_time` is the host time spent presenting, already included in `swap_time`. With render timing enabled, `device_ns` can contain an earlier queue sample or be absent. Keep both measurements separate from monitor scanout.

### External content

Use a [bitmap surface](surfaces.md) for straight-alpha RGBA8 input. On Windows an external renderer may present into a child window. The [`texture` protocol](textures.md) tracks ownership independently. There is no shared texture import path.

The [browser UI](web-settings.md) renders with Skia CPU through Emscripten. The example build script selects `ui,skia-safe/textlayout,skia-webp` and supplies the matching linker flags.
