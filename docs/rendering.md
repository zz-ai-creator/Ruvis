# Damage, caches and presentation

[Documentation](README.md) · [简体中文](rendering.zh-CN.md)

## Moving an element

When managing a pixel buffer directly, pass both the old and new bounds to `Damage::invalidate`. This clears the previous position and repaints the new one on the next redraw. `Damage::take` returns one clipped bounding rectangle and clears the tracker. Distant changes can include unchanged pixels between them. After resizing, create a new tracker and call `invalidate_all`.

The [Damage example](../crates/ruvis/src/geometry.rs) uses physical pixels and half-open edges.

## Reading frame statistics

`Stats::painted` counts entries intersecting damage. `rasterized` counts raster cache misses. A direct solid fill may repaint with zero misses. When diagnosing a partial update, compare the damage union, individual presentation regions and final pixels. Check both the old and new bounds of moved elements.

## Rendering policy

`Stats::damage` remains the union of invalidated bounds. `Stats::regions` lists the disjoint paint regions. A seventeenth disconnected rectangle collapses the current set to its union. For a reusable native buffer, only changed spans are copied. When more than four rectangles would require separate system blits, the host submits their union after copying. Other buffer ages require a complete copy. `painted` counts layer visits per region, so a background can contribute more than once. Direct solid fills have no raster cache miss.

## Resource policy

`Scene::set_render_cache_budget(bytes)` defaults to 16 MiB per scene. Lowering it trims immediately. Zero disables both reuse paths. The budget covers retained pixels measured by `render_cache_bytes()`, excluding metadata, the framebuffer, live snapshots, fonts and node pixmaps. The cache holds at most 128 fills of up to two million pixels each. Repeated changes to the gradient itself can cause misses. A cold fill computes the complete local rectangle even for partial damage. Transforms, decoration, rounded panels and translucent stops use the general painter.

Inspect `Stats::gradient_hits`, `gradient_builds`, `backdrop_hits` and `composition_bytes` per frame. A hit counts a draw in one damage region. Snapshot reuse saves allocations but still copies the current background. A cached fill never includes children. Run `cargo test --locked --features desktop --lib --test composition` to check the contracts.

## Presentation policy

Call `wake.set_update_interval(Duration::from_secs_f64(1.0 / 60.0))` to pace background updates. The default is zero for immediate requests. Ordered batches still apply on the UI thread. Only requests for presentation are combined. Input, window exposure, resize and timers may present changes sooner. With no pending work, no periodic wake is armed.

For comparisons, distinguish software submission before a window is mapped from the first submission after it is shown. Track rendering separately from queue delay and sample CPU under a common update rate. Use matched source assets and confirm rendered states before collecting timings. See [regressions](../crates/ruvis/tests/performance.rs).

[Profiling and benchmarks](profiling.md) · [Windows GLES and ANGLE D3D11](gles.md)
