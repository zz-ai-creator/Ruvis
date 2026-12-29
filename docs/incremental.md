# Incremental updates and virtualization

[简体中文](incremental.zh-CN.md) · [Scale](scale.md) · [Lists](lists.md)

## Architecture and implementation plan

The application owns records and durable state. Scene stores key order, cumulative heights and mounted views. The software and GPU backends consume the same visible tree. Hosts can detect keyed-patches = 1 in package metadata.

| Stage | Implementation and verification |
|---|---|
| P10-1 | Compare full and incremental submission after insertion, move, deletion, resize, batch editing and reversal. Check pixels and scroll range after each operation. |
| P10-2 | Scene::patch_keyed validates an ordered transaction before publishing it. Insert accepts a gap including the end. Move uses its final zero-based index. Duplicate live keys, missing keys and invalid indices or heights reject the batch. |
| P10-3 | Split the immutable base into continuous ranges and individual changed rows. Recompute cumulative heights for spans. Retain the first visible key and its intra-row displacement when the key survives. Otherwise keep the old offset and clamp to the new range. |
| P10-4 | set_row_cache_limit opts into same-key reuse. Default zero. Retire deleted keys and evict oldest parked roots at layout. Test reuse and remounting separately. |
| P10-5 | For more than eight grid rectangles, sort by column and merge intervals per distinct mounted row span. Include merged cells. Read each matched cell once. |
| P10-6 | Skip list invalidation only with a clean, populated viewport, unchanged visible keys and boundaries, unchanged offset, no scroll bars and no parked roots. Check layout, collection and paint counts. |
| P10-7 | row_stats exposes live and parked counts, hits, misses, evictions, spans, estimated payload, compactions and skipped invalidations. Measure P50/P90/P99 and maximum separately. |
| P10-8 | Run L3, release workloads, Settings on four backends, hardware startup gates and independent host comparisons. Preserve failed runs. |

## Cost and ownership

For S spans, index lookup takes O(log S), key resolution and prefix reconstruction take O(S) with expected constant base lookup. A batch of K scattered edits can take O(K(S+K)). More than 512 spans, fewer than half the original records or an empty result trigger reconstruction on commit. This can allocate a full index and cause latency spikes. Use update_keyed for sorting, filtering or replacing an entire snapshot. The payload estimate covers vector and map entries by capacity, excluding allocator overhead, hash metadata, application records and rendered resources.

Use stable keys. A resize changes geometry only. Apply content changes to the live keyed_row and any parked_row or let the mount callback read current data. A parked root stays mounted with display none. Its callback does not run again on reuse. The limit counts roots (0 through 16384), not bytes. Registered controls, native surfaces, nested scrolls and active pointer ownership prevent parking. Leave caching disabled where unrelated external work must stop on unmount.

## Reproduction

Run cargo test --locked --release -p ruvis --features ui --test patches --test scale -- --include-ignored --nocapture. The update_costs probe alternates order over 100 pairs per operation at 10k and 100k rows, timing submission through software render in a 160×100 viewport. Model mutation and pixel comparison are outside timing. Both sides submit a full snapshot on reversal. The scale probe times 256 seeks including render. Use the [platform checks](platforms.md) and [grid benchmark](grid.md) for independent desktop measurements. Settings measures application regression independently of patch throughput.

## Integration

With Ruvis 70ec16e fixed, Ruvue 5e9dc86 to e16fc63 ran M38 Release in both orders for ten runs per group. All 720 frame pairs matched with ten visible and ten mounted rows. At 100k, median last-row click took 540.486→0.582 ms, projection 539.683→0.0308 ms, first-screen private commit 415.45→298.96 MiB and working set 411.08→296.70 MiB. Median ready time was 971.59→865.16 ms, maximum 1451→1675 ms and forward/back scroll 0.620/0.521→0.635/0.543 ms. Host projection met the 16.67 ms click goal. Full application state remains resident and the 200 ms ready and 100 MiB working-set goals remain open.

RV-Explorer held Ruvue a03e74e fixed across Ruvis 38cc03b and 70ec16e. It projected 24 rows with 327 mounted nodes. Four alternating runs at 100k measured first row 415.28→452.55 ms and working set 67.88→67.90 MiB. Median paint over 48 frames rose from 1.275 to 1.752 ms under concurrent load. Attribution remains open. First row, three returns from the end and zoom pixel checks passed. The older event API needs migration before testing the new host. Neither application directly called patch_keyed.

Three-round median grid scroll intervals in ms measured 7.636→7.115 on software, 6.962→7.035 on Intel and 6.977→6.963 on NVIDIA. Batch figures were 12.506→11.798, 10.219→10.434 and 10.518→9.326 under concurrent compilation. The original batch uses one rectangle. Separate tests exercise overlapping and offscreen regions and merged cells.

With Ruvue e16fc63 fixed, another 720 frame pairs matched across engines. At 100k, ready time measured 814.44→859.64 ms, working set 296.73→296.72 MiB and click 0.555→0.573 ms. The 10k ready measurement moved in the opposite direction at 92.34→83.05 ms.

## Windows x64 measurements

> **Historical results.** The figures below refer to the original builds. Current checks use [desktop Skia CPU or Vulkan](skia-gpu.md) and [browser Skia CPU](web-settings.md).

Settings over three rounds, frame P50 / P95 in ms. Desktop includes presentation. Web uses browser timings. Both versions failed Intel progressive startup during concurrent builds. Both passed unchanged gates in reverse order after compilation. Intel / NVIDIA progressive first frames measured 93.462→81.722 and 78.644→78.011 ms, with GPU readiness at 122.899→279.855 and 532.606→587.077 ms respectively. Software and WebGL2 P95 increased.

| Settings | P9 | P10 |
|---|---:|---:|
| Windows CPU | 0.382 / 0.428 | 0.394 / 0.743 |
| Intel UHD D3D11 | 6.913 / 7.175 | 6.922 / 7.124 |
| RTX 3060 Laptop D3D11 | 6.916 / 7.277 | 6.912 / 7.219 |
| WebGL2 | 1.0 / 1.3 | 1.1 / 1.8 |

At 100k rows in the same engine, µs over 100 pairs. The first two columns show medians. Reversal uses full submission on both sides. After 100 inserts the estimated index payload was 9808 bytes with five visible roots and 102 spans. Million-row seek including rendering had P99 of 34.1 µs and reached 218.8 µs during compilation. The 40 µs goal does not hold consistently. L3 passed 20 stages with 546 workspace passes and 49 ignored. The separate 20k-frame fixed-row soak passed.

| Operation | Full | Patch | Patch P99 |
|---|---:|---:|---:|
| Insert | 2636.4 | 4.6 | 27.6 |
| Move | 2812.5 | 2.9 | 7.0 |
| Remove | 2688.5 | 2.8 | 10.4 |
| Offscreen resize | 606.6 | 0.9 | 3.1 |
| Visible resize | 436.4 | 16.5 | 36.5 |
| Resize 32 | 537.0 | 8.1 | 15.1 |
| Reverse | 92.9 | 92.8 | 124.2 |

The separate GPU gate failed. Intel / NVIDIA cold first draw at 184.88 / 173.30 ms passed the 200 ms limit. Disk-hit initialization at 58.28 / 269.18 ms exceeded 30 ms. Steady medians including synchronization were 1.8333 / 0.4343 ms. Intel exceeded the P7 reference P90 of 1.8114 ms. WebGL2 submission median was 0.1 ms.

All 43 additional ANGLE tests passed under each adapter configuration. Some select the default device. A subsequent desktop-only run in P9→P10 order failed on both versions. Intel and NVIDIA initialization measured 43.134→44.297 and 1096.675→1181.796 ms. Cold draws were 186.707→215.311 and 483.656→521.175 ms. Steady times including synchronization were 1.8275→1.8173 and 0.6243→0.8367 ms. Both P10 steady measurements exceeded the original references in this run. A single pair with variable device state cannot establish causality.
