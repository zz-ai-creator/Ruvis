# Runtime and memory at scale

[简体中文](scale.zh-CN.md) · [Lists](lists.md) · [Grids](grid.md)

## Architecture and implementation order

Applications own data, ordering and durable state. Scene owns navigation indices, mounted nodes and derived caches. Account separately for application storage, indices, live nodes, software surfaces and GPU residency. Process working set alone cannot identify node costs.

| Stage | Implementation and check |
|---|---|
| P9-1 | Use a 320×240 viewport with empty 24-unit rows at four scales from 1,000 to one million. Check the target and exactly ten live rows plus one viewport after each of 256 sequential and distant seeks. |
| P9-2 | Allocate editor and float flow records on demand. Ordinary nodes carry optional pointers. Active editors incur an extra allocation. |
| P9-3 | Fixed visuals reuse slots. Keyed subtrees retain identity across overlapping windows and unmount on exit. For consecutive keys in either direction with uniform integral heights and total extent at most 2⁵³, validate once and retain only base, count, direction and height. Other inputs retain prefix sums and a hash table. Reject duplicate keys. |
| P9-4 | Cache the last successful grid viewport and offsets. Track and frozen range changes invalidate them. Data and selection updates remain independent. |
| P9-5 | Equal keys and cumulative heights skip layout. Batch surviving row positions and flush before mount callbacks can inspect earlier siblings. |
| P9-6 | At 256 entries keep mask hits from the first 128 glyphs of the current solid run. Search images from the most recent end. |
| P9-7 | Under pressure use ImageCache::set_budget to evict old entries immediately and Scene::trim_window_caches to discard software scratch and derived text and node caches. Live image handles, fonts and GPU resources retain their own lifetimes. Check pixels, mounts and provider calls across eight trims and selection round trips. |
| P9-8 | Alternate matching application builds and record revisions and actual renderers. Settings scrolls 100,000 records. Explorer includes projection and file model costs and is measured separately. |

## Replay

Copy the same crates/ruvis/tests/scale.rs into both isolated source snapshots. Build with separate output directories and pass the two test binaries to the comparison tool. Ten alternating trials report index creation and P50/P90/P99 seek plus software rendering in ns. Windows peak working set includes the input array and test process. Empty rows exclude glyphs and application bindings.

```sh
cargo test --locked --release -p ruvis --features ui --test scale --no-run
python -B tools/scale_compare.py <baseline> <candidate> target/scale.json
python -B tools/verify.py L3
cargo build --locked --release -p ruvis --features skia-gpu --example settings
python -B tools/settings/build.py --release
python -B tools/application_performance.py <settings-exe> <intel-luid> <nvidia-luid> --chrome <chrome> --runtime --targets --rounds 3
```

## Windows x64 comparison

> **Historical results.** The figures below refer to the original builds. Current checks use [desktop Skia CPU or Vulkan](skia-gpu.md) and [browser Skia CPU](web-settings.md).

Release builds of 632a367 and 2103bfc. Index construction uses consecutive integer keys. P90 and P99 increased at one million rows, so the results do not show a uniform frame speedup.

| Metric | Baseline | Candidate |
|---|---:|---:|
| 1k index ms | 0.0428 | 0.01285 |
| 10k index ms | 0.249 | 0.01105 |
| 100k index ms | 2.675 | 0.134 |
| 1M index ms | 57.643 | 1.485 |
| 1M seek P50/P90/P99 µs | 16.7/35.25/40.6 | 16.2/35.65/44.5 |
| Peak process working set MiB | 71.01 | 21.68 |

The separate fixed_label_soak test in motion scrolled a million fixed-height records for 20,000 frames. Pixel storage peaked at 578,112 bytes and ended at 541,248 bytes. Each frame had zero layouts and measurements and at most two rasterizations. Slot identities and return pixels matched.

Explorer with Ruvue a03e74e projects at most 24 rows into 327 mounted scene nodes during scrolling. This path bypasses keyed_list. Four alternating software trials at 125% with 100k entries measured 68.23→67.92 MiB working set and 51.67→51.39 MiB private commit. The application retains records and filter indices. Alternating and sequential trials disagreed on first-row latency.

## Settings scroll across 100,000 records

Windows x64 with Intel UHD and RTX 3060 Laptop on ANGLE D3D11. Chrome WebGL2 used Intel D3D11. The second pass ran candidate then baseline, three rounds per build. Drop 20 of 120 frames and report median round P50 and P95 in ms. Desktop includes presentation waits. Browser timing measures host submission. Hardware tests overlapped this pass, so small differences do not establish a speedup.

| Path | Baseline P50 / P95 | Candidate P50 / P95 |
|---|---:|---:|
| Software | 0.381 / 0.591 | 0.383 / 0.686 |
| Intel | 6.912 / 7.209 | 6.905 / 7.169 |
| NVIDIA | 6.937 / 7.248 | 6.889 / 7.226 |
| WebGL2 | 1.1 / 1.4 | 0.8 / 1.1 |

Both passed the original application gate on replay. During concurrent builds the first baseline Intel progressive presentation took 152.76 ms and failed the limit. The candidate passed. The independent gpu_start.py gate still failed with the original P7 reference and thresholds. Intel / RTX disk-hit initialization took 65.00 / 256.25 ms and cold drawing took 229.34 / 188.86 ms. Steady times including finish passed at 1.417 / 0.467 ms.

## Two-dimensional grid

1920×1080 with 544 mounted items. The original three-round grid_benchmark.py batches measured a software median scroll interval of 7.076→9.767 ms. Four alternating pairs per device then measured median round medians of 7.129→6.856 ms for software scroll and 10.584→10.925 ms for batch updates. RTX scroll was 6.939→6.933 ms. Intel scroll was 6.946→9.522 ms with both layout and paint slowing in two rounds. Six further Intel-only pairs gave 6.961→6.963 ms. The cause of the variability remains open.

L3 workspace tests passed 542 with 48 ignored. All 43 ANGLE cases passed with each of two adapter configurations. Some tests use the default device independently of the selected adapter.
