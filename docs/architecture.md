# Scene ownership and frame lifecycle

[Documentation](README.md) · [简体中文](architecture.zh-CN.md)

[Native style and typography](style-typography.md)

[Rendering policy and migration plan](rendering-policy.md) covers Taffy and Skia responsibilities, dependency decisions and resource ownership. Check the [integration contract](integration.md) for current capabilities.

## Visual parity with Chrome

Ruvis uses Chrome as a visual reference for equivalent native drawing operations. The long-term goal covers layout and pixel rounding, text shaping and rasterization, paths, image sampling and layer compositing. Scene, Drawing and Canvas2D share fixes where their drawing semantics agree. Frameworks such as Ruvue handle HTML and CSS semantics and map them to native operations.

Compare logical geometry first, then physical pixels. Pin the browser version, fonts, viewport, scale and rendering backend. Check that repeated reference frames are stable. Record the actual renderer, differing pixel count and maximum error per channel. Report software and GPU results separately for each drawing mode. A passing result applies only to the tested cases and configuration.

### Third-party CSS integration

Use third-party libraries to discover gaps in shared capabilities and catch integration regressions. Preserve the original CSS and template tags. First reproduce the difference in a separate minimal example without the library. Compare computed styles with the native inputs. Ruvue owns CSS parsing, selectors, cascade, inheritance, computed values and bindings. Ruvis owns native layout, text measurement, painting and input. When a fix crosses this boundary, send the owning project the reproduction, expected and actual behavior and required interface.

Fix the underlying algorithm. Never branch on a library name, class, component, specific parameter or combination of parameters to match a screenshot. Do not hardcode pixel offsets, scale factors or color corrections, or simulate missing capabilities with unrelated effects. For example, implement outline spacing for `outline-offset` in native outline geometry. Painting a background or shadow to imitate the gap fails when the underlying content changes.

Verify the fix with a generic test, then repeat the original six-library integration suite and browser comparisons. Report import success, effective styles and visual parity separately. Preserve exact assertions. Record unresolved gaps, reproductions and test results without claiming compatibility for missing features.

## Scene and node lifetime

`Scene::new(width, height, scale)` creates a root in a physical pixel surface. Use `root()` as the first parent. Each call to `append` takes a parent, a Taffy style and a visual. Keep the resulting handle in the owning scene. Removing a subtree invalidates its handles. Check handles held by queued updates before retrying a failed batch.

## From state to pixels

1. Use `control` to attach semantics. Apply layout and visual changes together through `Scene::apply`. The host owns the model and interprets activation.
2. Resolve layout during `render`. Text and images contribute intrinsic profiling. Scrolling and transforms affect the visible result.
3. Read `layout_bounds` for fractional logical [x, y, width, height]. Use `bounds` for a physical rectangle with exclusive right and bottom edges. A missing rectangle is distinct from an invalid handle.
4. Inspect `Stats::regions` for repaint rectangles. `pixels()` borrows the owned buffer after an offscreen render or requested capture. Direct desktop frames leave it empty. Copy it before the next mutation if you need to compare frames.

## Native GPU frames

`skia-gpu` reuses scene layout and paint commands. `ruvis-skia` manages the Vulkan 1.1 instance, graphics queue, Ganesh context and window swapchain. Ganesh draws into a top-left premultiplied RGBA8 surface. Presentation draws that whole surface on the GPU into the acquired RGBA or BGRA window image and synchronizes with a semaphore owned by that image. Size or present-mode changes recreate the swapchain. Scene damage and incremental presentation are separate concerns. Vulkan currently reports `gpu_partial = false`.

`Scene::pixels()` reflects the most recent CPU-visible image. Request readback explicitly to compare GPU output, then verify the window client area separately. The [browser host](web-settings.md) displays Skia CPU pixels on Canvas 2D. See [Skia GPU](skia-gpu.md).

## Example at fractional scale

A 1,100 × 708 pixel window at scale 1.25 spans 880 × 566.4 logical units. Keep fractional positions until mapping edges. Rounding the width of each child separately can change a gap. Pass physical dimensions and the new scale together to `resize` when the window moves between monitors.

## Handling scene errors

| Error | Check first | Recovery |
| --- | --- | --- |
| `Stale` | The handle belongs to another scene or a removed subtree | Resolve the key again against the current scene |
| `Invalid` | Arguments, operation on the root or invalid child order | Validate dimensions and the target before applying the change |
| `Image` | Unsupported format or corrupt input | Keep the previous image or show a placeholder |
| `Surface` | Requested physical framebuffer dimensions | Check the scaled dimensions before allocating again |

See the [Rust declarations](../crates/ruvis/src/ui.rs) for the exact variants. Bind the action to a stable model key when nodes may be replaced between dispatch and completion.

[Embedding and capability discovery](integration.md) · [Damage, caches and presentation](rendering.md)

## Drawing responsibilities

Scene owns UI layout, events and damage. Drawing owns graphics, camera, index and tiles. Canvas2D owns command order, paths and state. Each uses shared primitives directly. UI nodes need no second object tree. See [Drawing models and renderers](path-submission.md).
