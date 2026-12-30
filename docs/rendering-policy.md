# Rendering policy and migration plan

[Documentation](README.md) · [简体中文](rendering-policy.zh-CN.md) · [Frame lifecycle](architecture.md)

Apply this policy to new designs and dependency decisions. See the [candidate validation report (Chinese)](skia-migration.zh-CN.md) for the current scope and open regressions. Check the [feature table](../README.md#choose-a-feature), [integration contract](integration.md) and [limitations](limitations.md) for the capabilities of the current checkout.

## Responsibilities

| Layer | Responsibility |
|---|---|
| Ruvue and other frameworks | Interpret templates, reactive bindings, CSS, selectors, cascade, inheritance and computed values. Component libraries define control appearance and interaction conventions. |
| Ruvis | Expose native APIs and own nodes, events, hit testing, focus, IME, accessibility, animation clocks and resource lifetime. Schedule measurement and layout. Determine paint order, clips, compositing scope, damage and submission timing. |
| Taffy | Compute supported Flex, Grid and Block layouts. Ruvis supplies intrinsic measurements for text and replaced elements. Painting, hit testing and accessibility consume the same geometry. |
| Skia | Draw paths, text, images, gradients, shadows, filters, blends, masks and layers. Use Canvas, Picture, Image and Surface as needed. Share paint semantics between CPU and GPU. |
| Platform adapters | Manage window events, native surfaces, devices, synchronization, presentation and recovery. Keep platform calls in drivers. |

Preserve the allocation-free, dependency-free default `no_std` geometry core. Gate UI, Skia and hardware support by feature and target. Keep general APIs independent of backend object types. The public engine crate continues to forbid `unsafe`.

## Browser reference policy

Use the [CSS specification](https://www.w3.org/TR/css-backgrounds-3/) for semantics. For supported CSS, consult [Blink's paint implementation](https://chromium.googlesource.com/chromium/src/+/main/third_party/blink/renderer/core/paint/) when translating computed styles to drawing operations. Keep native APIs bound to their own contracts.

1. Fix the markup, fonts, viewport, device scale, colors and assets. Check computed style, layout and device bounds first. Compare snapping, background clips, border bleed avoidance, shadows, stacking and group opacity. Record the Chromium revision and the functions consulted.
2. Build an independent [Skia](https://skia.org/docs/user/api/skcanvas_overview/) reference using the same geometry and operations. Match build, backend, pixel format, premultiplication, color space, antialiasing and sampling. Compare identical software paths pixel by pixel and verify partial updates against full repaint.
3. Use a pinned Chrome screenshot for the final page check. Preserve old differences and record version, platform, device scale and GPU. Isolate cross-backend edge differences by count, peak and location. Keep existing thresholds and avoid per-pixel compensation or sample-specific branches.

Blink informs operation selection and compositing semantics. Ruvue computes styles, Taffy lays out boxes, Ruvis schedules operations and Skia executes them. This adds no browser runtime or graphics dependency.

## Dependency decisions

**When Skia meets the functional, visual and resource requirements on the target platform, do not introduce another library or an independent implementation for the same drawing task.** Apply the same rule to layout with Taffy. Evaluate options in order and stop at the first suitable one.

1. Use an enabled Skia operation directly.
2. Compose existing operations while preserving clipping, opacity, sampling and layer order.
3. Evaluate an optional Skia module and its transitive dependencies. Enable it only for builds that need it.
4. For a reproducible gap, compare a minimal native adapter with an additional dependency. Choose the maintainable option that meets the requirements. Specify supported configurations and when to remove the exception.

For new dependencies, feature flags or custom drawing algorithms, include the applicable evidence in the change description.

- **Requirement and gap** — Identify the target, minimal reproduction, attempted operations and concrete failure.
- **Cost** — List direct and transitive dependencies, native libraries, licenses and platform constraints. Compare like builds for cold and incremental build time, distribution size, startup, memory, CPU and interaction P99. Include device memory, copies and synchronization where applicable.
- **Verification and retirement** — Record the executed path, fallback conditions, generic regression tests, unverified cases and criteria for removing the alternative. Dependency counts alone cannot establish a resource saving.

For example, try Skia filters and clips first for a new shadow effect. For paragraph layout, compare Skia Paragraph output, dependency cost and performance against the recorded baseline. Verify line breaking, bidirectional text, font fallback, caret placement, selections and IME behavior as well as glyph drawing.

## Frame and resource ownership

- Preserve the distinct semantics of Scene, Drawing and Canvas2D. Share equivalent drawing operations. Never introduce application, control or screenshot exceptions.
- Prefer drawing directly into a writable host target on desktop. Repaint partially only when previous contents are provably valid. Reconstruct content for unsuitable buffer age, resize, scale changes, restoration and device recreation. Preserve damage on submission failure or force a full redraw next frame.
- Supply surfaces for offscreen output, screenshots, pixel readback and isolated groups as required by their contracts. Give each pixel allocation an owner, purpose and release condition. Avoid a permanent extra full-frame copy per window.
- Ruvis chooses what to cache, the budget and invalidation policy. Prefer Skia recordings and images. Include backdrop sampling, shadow extents and dependencies between layers in damage. Report cache estimates and measured process memory separately. Verify reclamation and recovery on shrink, minimization, memory pressure and destruction.
- Keep software rendering as the default. Route native `skia-gpu` through `ruvis-skia` and Ganesh on Vulkan 1.1. Use Skia CPU in browsers. Preserve text editing, bitmap surfaces and the standalone texture protocol. Review dependencies before introducing a separate UI renderer.
- Record the selected driver and any fallback. Separate [Vulkan deployment and checks](skia-gpu.md), browser Skia CPU and software-driver diagnostics. Retain original ANGLE data with its test conditions. Validate each capability on the new backend before claiming parity.

## Migration plan

Preserve a reproducible baseline at each step. Verify the Windows CPU path first and the GPU path independently. Phase identifiers belong in planning documents only.

| Priority | Work | Exit criteria |
|---|---|---|
| P0 | Pin memory and image baselines, fix reclamation and draw directly into the window | Measure reclamation and direct drawing separately. Remove the redundant full-frame Scene copy from ordinary windows. Test first display, local updates, scale changes, resize, minimize, restore, submission failure and offscreen readback. |
| P1 | Unify Skia drawing entry points | Inventory operations and fallbacks for Scene, Drawing and Canvas2D. Start with paths, clips, gradients, shadows, filters and compositing. Cover migrated operations with generic tests and expose remaining fallbacks. |
| P2 | Reduce retained raster storage | Compare recordings, local images and tiles. Keep full backing images only when justified by savings and budget. Match forced full rendering for moving backdrops, scrolling and occlusion changes. |
| P3 | Audit text and image dependencies | Verify shaping, drawing, editing and each image format separately. Compare dependency trees, distribution sizes and performance with and without optional modules. Document each replacement or retention. |
| P4 | Reduce node and auxiliary layout state | Allocate uncommon fields on demand. Measure live memory across capacity changes and long lists. Preserve removal, handle validity, events and hit testing. |
| P5 | Unify budgets and diagnostics | Account for framebuffers, recordings, fonts, images, temporary layers and device resources separately. Count shared resources once across windows. Verify memory and pixels through repeated creation, resizing, reclamation and restoration. |
| P6 | Verify Skia GPU presentation | Reuse paint semantics. Test offscreen surfaces, native swapchains, device loss and recovery independently. Record hardware, fallback pixels, transfers, synchronization, presentation latency and device memory. Software fallback cannot qualify as a hardware pass. |
| P7 | Retire superseded painting paths | Check actual backend coverage per target, including browser, the standalone texture protocol, shaping and input. Remove superseded drawing code once its replacements have passed visual and lifecycle checks. Keep discrepancies and feature gaps visible. |

## Acceptance

- Use the UI Lab list with 240 rows, 12 visible, at 1050 × 800 physical pixels. Use the 1400 × 1000 physical pixel panel with 16 gradient cards, 384 decorative bars, 16 shadows, 16 backdrop blurs and 48 data labels. Add separate moving backdrop and continuous resize cases.
- Compare the preceding Ruvis build, the candidate and Slint using Skia software rendering. Report pure Ruvis and the Ruvue + Rufluent stack separately. Record reproducible source revisions, build features, fonts, scale, placement and input sequence. Run serially with 10 warm-ups and 120 samples in each order. Measure press to client-area state change and report paint, submission and process CPU time separately.
- At 125% scale, report private working set at first frame, settled idle, after interaction and after pressure reclamation. Include total working set, private commit, sample timing and counts. Provisional pure Ruvis targets are ≤ 8 MiB idle for the list, ≤ 12 MiB idle for the panel, and ≤ 10 ms mean with ≤ 15 ms P99 for panel batch edits. See the [desktop measurements](skia-migration.zh-CN.md) for candidate results and unresolved cases. Keep existing acceptance thresholds.
- Require pixel equality between local and forced full redraw on the same backend at 100%, 125% and 200%. For cross-framework and CPU/GPU comparisons, report geometry, differing pixels and maximum channel error separately. Follow the [visual parity policy](architecture.md#visual-parity-with-chrome) and [verification levels](verification.md). Preserve failed and skipped cases.

### Web SVG edge coverage

For a small opaque path with tangent arcs, compare a direct SVG picture against the web fill at 18, 25, 30 and 36 device pixels. The native software scan and the browser's device-space conic coverage disagree at the boundary. Changing the path, the sampled color or a shared antialias switch would also change the native contract. The optional web entry uses the existing Skia RuntimeEffect and the parsed path. It adds no dependency or persistent full-size surface. Eligibility checks bound the number of segments and reject unsupported paint, transforms and joins. Shader construction failure keeps the original picture. Keep the direct SVG test, mixed contour test and split-damage tests when replacing this adapter. Retire it once direct playback meets both references on the same inputs.
