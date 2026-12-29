# Incremental GPU painting

> **Historical record.** The commands, APIs and measurements below apply only to the measured revisions. Current guides cover [desktop Skia CPU and Vulkan](skia-gpu.md), [browser Skia CPU](web-settings.md) and [external surfaces](surfaces.md).

[中文](gpu-pipeline.zh-CN.md) · [Submission model](path-submission.md)

The scene owns damage in device pixels. Drawing owns world space, object order and viewport tiles. Canvas2D owns backing coordinates and the command history required for software replay. The GLES driver owns the retained target, textures and draw queue. WebGL2 shares the Rust submission code. The browser chooses its graphics implementation. Software remains available without either feature.

## Implementation sequence and invariants

| Stage | Operation | Validation |
|---|---|---|
| 1 | Compare equal-sized layer mirrors row by row, bound differing texels, pack a single rectangular update. | Change a 4 × 3 region in a 256 × 128 layer. Require 48 bytes, then compare against full reconstruction. |
| 2 | Partition a dirty Drawing tile in paint order. Isolate filters and arbitrary clip paths separately. | Move a path over an unchanged blur. Check no repeated layer upload and compare with a new scene. |
| 3 | Retain the rendered canvas area and restrict invalidation for append-only, local source-over programs. | Compare incremental and fresh frames at multiple scales. |
| 4 | Save the affected backdrop for a translucent path group, draw into the current target, then restore the weighted backdrop. | Check isolation count, overlap, nesting and budget failure. |
| 5 | Keep sorted edge runs for complex shapes in a bounded CPU cache after atlas eviction. | Require exact record reuse after eviction and check direct path counts. |
| 6 | Bound atlas size, comparison storage and live isolation bytes. Rebuild renderer resources after context replacement. | Force a low budget, restore it and verify a complete replay. |
| 7 | Exercise virtual data, continuously updated paths, mixed tiles, editable backing stores and panel groups. | Compare matched release builds, record actual renderers, latency, transfers and final pixels separately. |

Mixed Drawing tiles use the original local raster origin for objects with fractional device bounds. When no direct path remains, the renderer composites the isolated layers into a transparent tile before uploading it. This avoids rounding each edge against the scene independently. The extra tile upload trades bandwidth for consistent coverage. Pure vector tiles keep their direct path.

For source-over solid fills with global alpha, integral device rectangles without clips, filters or shadows only need a temporary buffer for the visible rectangle. Alpha is applied to premultiplied channels before blending. For an untransformed, one-to-one bitmap, Canvas2D compares the backing pixels against the scene image before allocating a snapshot. If the scene is the sole owner and no cached snapshot exists, only the changed rectangle is copied into the existing allocation. Shared images keep immutable snapshot semantics. A changed bitmap may still require a full layer rebuild, and detecting differences still scans rows.

Virtual grids without merged cells compute visible track geometry once per axis and update occupied cell slots in place. Merged cells retain range-aware clipping and deduplication.

## Residency and failure behavior

A mirror is valid only together with its atlas entry, matching size and offset. The comparison uses premultiplied RGBA8. Packing occurs only for rows narrower than the source stride. Layers larger than the atlas are submitted in visible tiles of at most 512 × 512 pixels. Previously clipped tiles are checked when visible. The driver flushes queued references before overwriting live slots. There is no framebuffer readback for comparison.

`Scene::set_gpu_budget` accepts a `GpuBudget`. Defaults are a 2048 × 2048 atlas, 16 MiB for mirrors and packed geometry together, and 128,000,000 bytes for live backdrop regions. A 512 or 1024 atlas and a zero mirror budget are also valid. The mirror queue holds at most 256 entries. The packed canvas index separately retains up to eight programs and 4 MiB. `Stats::gpu_resident_bytes` counts logical atlas capacity, indexed programs and mirror payloads at submission. It excludes retained targets, inactive driver scratch, CPU scene state and driver overhead. `gpu_partial_uploads`, `gpu_saved_bytes`, `gpu_geometry_hits` and `gpu_isolations` describe work in that submission.

After device replacement, call `AngleRenderer::recreate(adapter)`. It creates a fresh offscreen context and discards pending readbacks. Browser hosts must recreate their WebGL2 resources and imports before calling `WebGlRenderer::context_restored()`. The next submission repaints the scene. Desktop presentation has its own retry and reported software fallback. Offscreen failures return errors.

## Composition boundaries

`PathFrame::mixed_tiles` counts segmented tiles. Only source-over graphics can be separated. The GPU directly submits eligible paths and intersects device-aligned rectangular clips before drawing. Masks and filters that require arbitrary CPU work produce isolated premultiplied layers. Per-tile limits of 4096 graphics, 512 pixels per isolated dimension and twice the tile pixel payload bound segmentation. Destination-dependent operations or exceeding these limits keep the ordered bitmap path. Direct path coverage can differ from software antialiasing. Software preserves the original object-local raster origin. An unsupported transformed mixed subtree requires software presentation.

Canvas residency uses the scene framebuffer. On an append, existing immutable operations must match by identity. Only the appended source-over shapes without filters or shadows qualify. Damage includes edge support and is intersected with the scene clip. Replaying the program in that region reconstructs the destination, including overlaps. The backing canvas can always be reconstructed after exposure or resource loss. A matching software layer accepts only the new operations. Changed prefixes, destination-dependent blends, transforms and nonlocal operations keep full invalidation. Packed programs can still require an upload. Pixel access uses software replay.

## Reproducing the comparison

```sh
cargo build --locked --release -p ruvis --features gles --example paint_stress
target/release/examples/paint_stress 1920 32
target/release/examples/paint_stress 3840 32 ADAPTER_LUID
python tools/paint_pairs.py BEFORE AFTER --adapter LUID --frames 64 --rounds 2
python tools/paint_stress.py CHROMIUM --width 1920 --frames 32
python tools/paint_stress.py CHROMIUM --width 3840 --frames 32
```

Native arguments are width, measured frames and optional decimal adapter LUID. Set `RUVIS_STRESS_CASE` to run one case or `RUVIS_STRESS_OUTPUT` to an existing directory to capture final native pixel words. The browser harness requires Playwright. Use the same example source and shaders for the two builds. Keep ANGLE libraries beside the native executable. Run serially on the same adapter with four warmup frames. Both hosts measure updates through submission without swap or synchronized completion. Browser timings use milliseconds, native timings use microseconds. Compare final hashes within each backend and pixel format. Readback is outside timing. Browser linear memory and atlas payloads are distinct from process RSS and hardware utilization.

| Case | Workload |
|---|---|
| 0 | One million rows, 100 columns, frozen first row and column, diagonal scrolling |
| 1 | 100,000 samples rotated continuously, reduced to per-column maxima and submitted in connected path chunks |
| 2 | 10,000 objects with filtered layers, camera pan and zoom, hit testing and a moving selection |
| 3 | Accelerated canvas appending translucent rectangles, reset every 32 updates |
| 4 | 512 rounded panels with shadows, 16 replacements per update |
| 5 | Same canvas operations on CPU followed by bitmap presentation |

The paired runner rejects identical binaries, keeps the host filename constant, reverses run order and writes each result to `report.json` under the target directory. By default it compares cases 0, 1, 2 and 4. Use `--cases 3 5` for the heavier canvas paths. A nonzero exit preserves execution errors and strict renderer or final-frame discrepancies. The browser runner accepts `--mode webgl2` or `--mode ui`, a case list and prebuilt modules via `--wasm UI WEBGL2`. Keep the shader and module revisions paired. Compare the same mode, width, frame count and renderer.

Use `--mode webgl2 --cases 2 4 --restore` to force context loss and compare the recovered frame byte for byte outside the timed loop. This check requires WEBGL_lose_context.
