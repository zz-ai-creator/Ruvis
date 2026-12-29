# Runtime performance and resource efficiency

> **Historical record.** The commands, APIs and measurements below apply only to the measured revisions. Current guides cover [desktop Skia CPU and Vulkan](skia-gpu.md), [browser Skia CPU](web-settings.md) and [external surfaces](surfaces.md).

[中文](runtime-efficiency.zh-CN.md) · [Startup](application-performance.md) · [Device lifetime](device-lifetime.md)

## Architecture and implementation plan

1. P6-1. Split input queue time, frame CPU work, submission and time inside EGL. Measure GPU execution independently.
2. P6-2. Keep synchronized desktop presentation by default. Offer explicit interval-zero presentation on Windows for demand-driven workloads. Never add an idle polling loop.
3. P6-3. Fixed virtual leaves retain their slot handles and boxes while rebinding text. A custom layout still takes the full measurement path.
4. P6-4. Skip transparent runs during untransformed software compositing. Keep exact premultiplied blending and damage clipping.
5. P6-5. Transfer matching label rasters across overlapping logical ranges without retaining offscreen content. Keep row callbacks and semantic identity separate.
6. P6-6. Bound transient storage after peak workloads and preserve explicit memory budgets.
7. P6-7. Avoid allocating unused surfaces during shader preparation. Measure cold and cached ANGLE starts independently.
8. P6-8. Replay Settings and Web Settings with real interaction, compare both hardware adapters and software. Keep original device and presentation gates. External hosts need an independently rebuilt application before attribution.

## Contract

Use `set_render_timing(true)` on a desktop Scene for the extra device diagnostics. For queued input, add `queue_time` and `present_time` to recover the time to presentation. The latter includes `swap_time`, which contains `egl_time` on ANGLE. These are elapsed host times. Where EXT_disjoint_timer_query is available, `device_ns` is the latest available earlier GPU sample from scene submission through the last instance batch. It excludes the presentation blit. Four pending queries cap outstanding work. No polling loop, forced synchronization or CPU pixel readback is required. Unavailable and disjoint results do not stand for zero.

Windows GLES applications can request `scene.set_immediate_present(true)` before rendering. The request applies to the current window surface and is renewed on recreation. Disable it to return to interval one. The driver may clamp the interval. Tearing, extra power usage and backpressure are possible. Use only with demand-driven rendering. A faster swap return does not prove lower physical display latency.

Plain fixed rows compare the current provider output with prior content at the same logical index. A changed label, different glyph phase, custom wrapping, selection or nonstandard geometry prevents inappropriate reuse. Existing handles and actions stay in slot order. The optimization does not change keyed or variable-height layouts. Large software scratch allocations (at least 1 MiB) expire after 120 submissions without use. Large GPU atlases (over 512 pixels per side) retire at the next frame boundary after 120 inactive submissions. New content reallocates on demand. These thresholds do not create timer wakeups.

```powershell
cargo build --locked -p ruvis --release --features desktop,gles --example settings
cargo test --locked -p ruvis --release --features desktop,gles --test motion fixed_label_soak -- --ignored --nocapture
python -B tools/settings/build.py --release
python -B tools/settings/scroll.py $previous $settings --rounds 11 --target
python -B tools/application_performance.py $settings $intel $nvidia --rounds 5 --chrome $chrome --runtime --targets
```

## Windows x64 · Settings

On the same machine in Release, alternate baseline `7a66f7f` and candidate for 11 rounds of 300 software scrolls with 100,000 rows and seven slots. Median across per-round medians fell 50.4% from 259.1 to 128.5 µs. P95 fell from 300.8 to 144.6 µs and P99 from 328 to 160 µs. This excludes window swaps.

Values below are milliseconds. Each of five rounds discards the first 20 of 120 scrolls. Take the median across rounds for each statistic. Desktop measures queue to present return. Browser measures event dispatch through submission and excludes waiting for the next animation frame. Ready means the first submission with the final backend. Both adapters used ANGLE D3D11. WebGL2 used Intel UHD. Driver and power state affect startup.

| Mode | First | Ready | Scroll | Scroll P95 |
|---|---:|---:|---:|---:|
| software | 52.637 | 52.637 | 0.359 | 0.457 |
| gpu Intel UHD | 86.159 | 86.159 | 6.847 | 7.035 |
| progressive Intel UHD | 52.805 | 80.845 | 6.858 | 7.025 |
| immediate Intel UHD | 80.062 | 80.062 | 0.455 | 1.271 |
| gpu RTX 3060 Laptop | 833.574 | 833.574 | 6.849 | 7.103 |
| progressive RTX 3060 Laptop | 52.365 | 541.209 | 6.841 | 7.084 |
| immediate RTX 3060 Laptop | 341.842 | 341.842 | 0.638 | 0.967 |
| web-software | 162.600 | 162.600 | 2.500 | 2.900 |
| webgl2 | 171.800 | 171.800 | 0.900 | 1.200 |

Direct GPU median EGL wait and asynchronous device time in µs, synchronized / interval zero. Samples are pooled across five steady-state runs.

- Intel UHD · EGL 6498.0 / 140.5 · GPU 429.22 / 175.0
- RTX 3060 Laptop · EGL 6555.0 / 395.5 · GPU 22.53 / 23.52

All three presentation modes produced identical verification bytes per adapter. Every desktop scroll sample had zero layout and measurement passes and at most one rasterization. The million-row soak at 1.25× restored identical pixels after repeated round trips over 20,000 scrolls. Scene-managed pixel storage ended at 541248 bytes with a peak of 578112 bytes. This excludes other process allocations.

Isolated RV-Explorer builds captured 48 scroll frames each in directories of 10,000 and 100,000 entries. Median present times were 2.089 and 1.904 ms. Three standalone Vaymuu scene editor launches presented on Intel ANGLE with zero reported readbacks and a median time to visible window of 53.94 ms. These application smoke tests do not measure version-to-version speedups.

Existing application and window checks passed. The offscreen effect comparisons against paired software and the GPU and WebGL2 baselines passed. **The device startup gate still failed.** Intel / NVIDIA disk-cache initialization took 32.78 / 253.62 ms, both above 30 ms. Cold first frames took 232.88 / 193.54 ms, with Intel above 200 ms. Prepared device initialization took 1.37 / 1.06 ms, but the total including preparation was 58.64 / 274.84 ms. Prewarming moves part of the cost off the critical path. Keep measuring startup independently.
