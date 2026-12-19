# M9 performance pass

[Documentation](README.md) · Design history. See [platform support](platforms.md) for current deployment.

[简体中文](performance.zh-CN.md) · [Architecture](m9.md) · [Measurement protocol](measurements.md)

This pass follows the initial M9-9 baseline. CPU presentation, field values and physical clipping remain observable through the same scene API.

| Priority | Area | Implementation | Regression check |
|---|---|---|---|
| P0 | Startup | Desktop scenes with text start font discovery before creating the event loop. First use joins the worker. Discovery falls back to synchronous initialization on spawn failure. | Compare empty and populated windows. Verify first-frame glyphs and fallback. |
| P0 | Pixel memory | Fill square, opaque panels directly. Release clipped layers and shrink oversized backing stores on resize. | `Scene::pixel_bytes` measures backing and cached pixel capacity, excluding source images, fonts, allocator overhead and the OS surface. |
| P0 | Layout and painting | Ignore equal writes for invalidation. Keep intrinsic size for text color changes. Traverse children without cloning child arrays. Group overlapping damage and keep separated areas independent. | Compare partial output to a full repaint, including moves and fractional scaling. |
| P1 | Text | Cache up to 32 shaped buffers of at most 256 UTF-8 bytes each. Key by text, effective size and weight. Reuse text layers across one-pixel rounding changes. | `text_cache_entries` exposes layout and glyph counts. Check recoloring, clipping and bounded churn. |
| P1 | Scheduling | Keep one outstanding redraw request for background writes and combine the next presentation deadline with timer deadlines. | Exercise burst updates, early presentation and the idle state. |

## Rendering policy

`Stats::damage` remains the union of invalidated bounds. `Stats::regions` lists the disjoint paint regions. A seventeenth disconnected rectangle collapses the current set to its union. For a reusable native buffer, only changed spans are copied. When more than four rectangles would require separate system blits, the host submits their union after copying. Other buffer ages require a complete copy. `painted` counts layer visits per region, so a background can contribute more than once. Direct solid fills have no raster cache miss.

A text raster has one extra pixel of slack on each dimension when the allocation limit permits. The content is clipped to its current physical bounds. Covered glyph pixels write directly into empty destinations. Overlap uses the compositing path. The glyph cache resets after a layer exceeds 1,024 entries or a large text run uses a physical font size over 128 px. These are retention limits, not peak allocation limits. Text layout caching is local to a scene and may retain recent field content.

## Presentation policy

Call `wake.set_update_interval(Duration::from_secs_f64(1.0 / 60.0))` to pace background updates. The default is zero for immediate requests. Ordered batches still apply on the UI thread. Only requests for presentation are combined. Input, window exposure, resize and timers may present changes sooner. With no pending work, no periodic wake is armed.

For comparisons, distinguish software submission before a window is mapped from the first submission after it is shown. Track rendering separately from queue delay and sample CPU under a common update rate. Use matched source assets and confirm rendered states before collecting timings. See [regressions](../crates/ruvis/tests/performance.rs).
