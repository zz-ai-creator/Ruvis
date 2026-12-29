# Lazy rows and resource budgets

[简体中文](budgets.zh-CN.md) · [Incremental updates](incremental.md) · [Verification](verification.md)

## Architecture and implementation plan

The host owns durable records, I/O, ordering and scheduling. A Scene tracks geometry, stable keys, mounted views and derived caches. Skia CPU and Vulkan consume that tree. The optional APIs require UI support. Check `lazy-rows` and `row-transactions` at revision 1 and `resource-budgets` at revision 2.

| Stage | Contract and acceptance |
|---|---|
| P11-1 | Compare 100k and one million records. Separate construction, first software frame, 256 seeks and 1100 dispersed resizes. Report tails and retained payload. |
| P11-2 | keyed_range takes a starting u64 key, a count, integral logical height and the keyed_list mount callback. No input vector or indexing pass. keyed_visible_range exposes a half-open interval in current scroll geometry. |
| P11-3 | Keep small edits over an immutable base. At more than 512 spans freeze sparse ranges with a sorted directory and a hash table for individual keys. Flatten previous checkpoints to avoid recursive lookup chains. Verify keys on both sides of several checkpoints. |
| P11-4 | edit_keyed_range stages one interval. Sort, retain or splice the supplied vector before publishing. Reject out-of-bounds ranges, invalid heights, duplicate keys inside or outside the range, and excessive extent. Preserve the surviving scroll anchor. |
| P11-5 | Combine the root count limit with set_row_cache_bytes. Charge node and style sizes and owned text capacity at layout. Evict oldest parked roots until both limits hold. Check pixels on return. |
| P11-6 | apply_resource_budget coordinates the supplied decoded ImageCache, software scratch, text high-water mark, existing keyed lists and optional GPU limits. Test eviction and reconstruction under pressure. |
| P11-7 | resource_usage separates image, index, parked, pixel, lifecycle and GPU counters. FrameWindow records bounded interval samples without allocating per push. Query nearest-rank P50/P90/P99/max outside timed work. |
| P11-8 | Run L3, fixed-row soak, grid, Settings, hardware effects and independent host and Explorer comparisons. Preserve the startup and frame gates. |

## Integration

Install a range on an empty viewport. Keys increase by one without wrapping, height is 1 through 1,000,000 and total extent is at most 10¹⁵. Read current application data in the mount callback. Do not block the UI thread on I/O. For advance fetching read the visible range after layout, then deliver data through the host update queue. Update live and parked views together. Nonconsecutive keys and variable initial heights use keyed_list.

For a sorted subsection use scene.edit_keyed_range(list, 40..80, |rows| rows.sort_by_key(|row| row.0)). The transaction covers index changes only. Side effects in the closure cannot be rolled back. An empty range supports insertion. A full-range sort still needs full-range temporary storage. Checkpointing can scan and sort all existing spans. An empty result, shrink below half the base, or a large edit table with at least one span per four rows can trigger full reconstruction.

Apply limits at host-selected checkpoints. Images and software scratch trim immediately. Exceeding the combined entry count clears derived text layouts, metrics and glyphs at this checkpoint. Reapply after cache growth or adding lists. Row eviction occurs during layout. New GPU budgets take effect on submission. Application storage, allocator overhead, child arrays, shared assets, live surfaces and driver allocations remain separate. Byte charges are estimates. The diagnostic scan walks nodes and its pixel total includes software scratch. GPU usage refers to the supplied frame. A zero software-only GPU count gives no information about other windows.

## Reproduction

Run cargo test --locked --release -p ruvis --features ui --test budgets --test checkpoints --test patches --test scale -- --include-ignored --nocapture --test-threads=1. For a paired comparison compile the same checkpoints.rs against both trees. Check [Vulkan](skia-gpu.md) separately. Empty rows isolate native costs. They do not predict host object construction or directory enumeration.

## Checkpoint comparison

> **Historical results.** The figures below refer to the original builds. Current checks use [desktop Skia CPU or Vulkan](skia-gpu.md) and [browser Skia CPU](web-settings.md).

Place the same tests/checkpoints.rs in both 27f0dff and 58cead8. The comparison used independent release directories and `python tools/checkpoint_compare.py BASE CANDIDATE target/pairs.json`. The tool rejects identical binaries and records SHA256 and six pairs in alternating order. Each edit includes a software render call. Check five anchors at the end. Measure peak index payload, individual durations and total time. P99 alone misses the four compactions per run.

An earlier candidate repeatedly looked up the height of each frozen range during prefix reconstruction. Its median update at one million reached 25.95 µs under concurrent load. The final version caches the extent within the existing span variant, recomputing it on splitting or rebasing. Scattered sorting can still grow the number of runs. Periodic compaction offers no hard frame deadline.

## Application checks

RV-Explorer held Ruvue a03e74e and software desktop fixed from 27f0dff to 42518e7 without calling the new APIs. Four alternating rounds at 10k and 100k gave median first row 395.51→468.72 and 394.38→392.65 ms. Peak working sets measured 49.05→49.48 and 68.77→68.31 MiB. Both runs captured 48 scroll frames each. Present P95 was 2.555→5.214 and 4.085→4.592 ms in the first pass and 4.110→4.453 and 4.629→4.634 ms in the memory pass. The baseline initially differed in filename pixels after tail navigation and zoom, then passed unchanged. The candidate passed twice. Projection stayed at 24 rows with 327 mounted nodes. These are compatibility measurements.

The final 58cead8 passed the same Explorer software configuration at 125% scale. Both sizes provided 48 frames each. Six tail returns, two zoom pixel checks and three shutdown checks passed. The performance figures above remain attached to the earlier candidate.

Ruvue a252098 manages on-demand components itself. Neither side called keyed_range, patch_keyed or the budget API. Holding this host fixed across 27f0dff→58cead8, ten 36-step Release offscreen runs per size matched all 720 frame pairs with ten roots at each step. At 100k ready time was 38.11→29.40 ms, working set 19.54→19.53 MiB and click 0.773→0.680 ms, meeting the 200 ms, 100 MiB and 1 ms goals. At one million the respective results were 420.80→350.05 ms, 74.66→74.64 MiB and 0.803→0.733 ms. Maximum ready time at one million rose from 737 to 897 ms. Forward/back scroll rose from 0.799/0.798 to 0.875/0.818 ms. Concurrent load varied. Host projection changes account for most of the memory reduction since the previous integration. The debug full-projection control timed out once and passed unchanged on replay.

## Native measurements

Windows x64 Release, P10→P11. Six alternating pairs. Each column reports the median of its per-run statistic. Maximum means the median of the six worst individual updates. Peak retained index payload uses capacity after each commit and excludes transient allocations. Each version compacted four times.

| Records | P50 µs | P99 µs | Maximum ms | Total for 1100 ms | Peak payload B |
|---:|---:|---:|---:|---:|---:|
| 100000 | 2.85→4.60 | 19.9→23.6 | 5.037→0.126 | 24.236→6.519 | 3483984→272840 |
| 1000000 | 3.85→5.50 | 23.5→20.2 | 66.816→0.129 | 262.821→6.532 | 45409104→272840 |

Median update cost rose at both scales. Range lookup adds overhead while substantially reducing stalls from full reconstruction. These payloads apply to this sparse resize workload. Arbitrary heights or unordered keys may still require per-record storage.

## Backends and regression

Three Windows x64 Settings rounds per version. Frame P50 / P95 in ms. Desktop includes presentation. Browser timings use the host clock. WebGL2 ran through Intel UHD ANGLE D3D11. This application checks general regression without using the new APIs.

| Path | P10 | P11 |
|---|---:|---:|
| Software | 0.430 / 0.640 | 0.356 / 0.473 |
| Intel UHD | 6.916 / 7.142 | 6.919 / 7.135 |
| RTX 3060 Laptop | 6.927 / 7.201 | 6.906 / 7.184 |
| WebGL2 | 0.9 / 1.3 | 0.8 / 1.1 |

Both versions passed the application gates. Intel and NVIDIA progressive first frames measured 76.369→84.515 and 82.434→81.962 ms. The separate effects gate failed. P11 initialization at 43.179 / 259.734 ms exceeded 30 ms on both adapters. Cold draws took 198.783 / 224.718 ms, the latter exceeding 200 ms. Steady medians including synchronization were 1.8722 / 0.5019 ms. Intel exceeded the original P90 of 1.8114 ms. WebGL2 submission at 0.2 ms also exceeded the reference. Original thresholds and failures remain.

Three-round median grid scroll intervals in ms were 6.210→6.726 software, 6.958→6.934 Intel and 6.941→6.935 NVIDIA. Batch updates were 10.603→10.652, 8.890→9.051 and 8.751→8.847. Software scrolling and all batch measurements rose.

In the final empty-row Release probe, installing 100k and one million lazy rows took 1.7 and 1.1 µs. Installation through first frame took 59.9 and 65.0 µs. Both mounted ten roots with zero per-record index payload. Seek P99 including draw measured 35.7 and 34.5 µs. An earlier candidate recorded 60.5 µs at one million. One run cannot establish a consistent 40 µs bound. Preparing the original array-backed million-row index took 1203 µs excluding array creation.

Final L3 passed all 20 stages with 550 workspace passes and 50 ignored. UI passed 479 and desktop GLES passed 520. Strict Clippy, documentation and 12 feature combinations passed. Separate Release runs passed nine budget, patch and scale tests, the checkpoint probe and the 20k-frame fixed-row soak.
All 43 ANGLE tests passed in each adapter configuration. Some cases independently use the default device.
