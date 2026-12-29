# GPU startup and rendering stability

> **Historical record.** The commands, APIs and measurements below apply only to the measured revisions. Current guides cover [desktop Skia CPU and Vulkan](skia-gpu.md), [browser Skia CPU](web-settings.md) and [external surfaces](surfaces.md).

[简体中文](gpu-start.zh-CN.md) · [Effect composition](gpu-effects.md)

Probe `gpu-startup = 1`. Software remains the default. Native effects require `Scene::set_gpu_effects(true)`. Update the driver, shaders, WebGL host and WASM together. Custom hosts must supply the new snapshot retention, replay and budget imports.

## Architecture and implementation order

1. **P4-1 Program selection.** Split ordinary quads, analytic paths, Canvas and effects. Flush on pipeline changes. Link paths and effects on first use and restore the previous pipeline. First analytic vector use can still stall.
2. **P4-2 Binary reuse.** A 16 MiB process cache stores desktop programs. For persistence set `RUVIS_PROGRAM_CACHE` to an absolute, writable, private application directory before startup. Identity includes both sources and defines, package version, OS, architecture, adapter argument, vendor, renderer, GL and GLSL versions. A changed identity, invalid checksum, truncation or driver rejection triggers source compilation. Checksums detect corruption only. Never accept untrusted cache directories. Applications manage stale disk files. Browsers own WebGL2 binary caching.
3. **P4-3 Warmup.** Call `AngleRenderer::prewarm(adapter)` before the first ANGLE window. Poll the handle with `is_finished()` during other initialization and join once ready. The worker owns and drops its context, warming quad, mesh, fill and effect programs. It cannot take over a live event thread. WebGL hosts may call `await driver.prewarm()` ahead of first use. KHR_parallel_shader_compile enables asynchronous polling. Otherwise linking may block.
4. **P4-4 Intermediate reuse.** One slot retains the most recent backdrop-independent inset shadow. Match full device bounds, contours, color, sigma and quality exactly. Different shadows replace the slot. Dynamic backdrop sampling still runs each frame. Idle frames submit no draws.
5. **P4-5 Wide kernels.** Default quality is unchanged. With explicit `set_multiscale_blur(true)`, Gaussian sigma above 16 physical pixels and dimensions at least 4 use recursive 2×2 averaging, half sigma and bilinear reconstruction. Round odd dimensions up. Report approximation error separately from the default pixel gate.
6. **P4-6 Recovery.** Desktop offscreen `recreate` drops old resources. Windows retain one retry with full replay before fallback. Stop submitting on WebGL loss. Reconnect the restored context, redirect imports and call `WebGlRenderer::context_restored`. The test keeps the WASM scene and compares the complete restored RGBA output including transparency.
7. **P4-7 Residency.** `GpuBudget::isolation_bytes` limits the snapshot pool and retained slot. Evict the slot before failing an oversized allocation. Reclaim after 120 submissions without snapshots. No idle polling. Between frames use `trim_effects()` or WebGL `trim()`. Inspect `gpu_scratch_bytes`, `gpu_effect_hits` and `gpu_blur_levels`. They exclude driver overhead, swap chains and other process allocations.
8. **P4-8 Gates.** Run each adapter with empty caches, disk reuse, independent cold worker preparation and one truncated file. Keep pixel and transfer checks, idle frames, trimming, context replacement and budget failure/recovery. The Windows hardware workflow accepts `adapter_luid` and archives reports and logs. Regular CI does not validate physical hardware.

## Reproduction and gates

Use a private ignored target directory, matching ANGLE DLLs beside the Windows executable, decimal LUIDs from the current boot, Chrome with hardware acceleration, Pillow and Playwright. Run from the repository root in PowerShell. Keep builds and other graphics tests idle while measuring.

The tool saves raw stdout, diagnostics and JSON under `$CARGO_TARGET_DIR/gpu-start/<run>`. The default gate checks adapter identity, binary reuse counts, scratch limits, first-frame restoration, RGB equality, zero host pixel transfers on timed frames and paired desktop speed. Pass `--baseline <previous-results.json>` to compare steady-state desktop finish and browser submission medians against the matching baseline P90. Use only the same system, driver, browser and power settings. Pass `--startup-targets` to fail if an empty-cache first effect takes at least 200 ms or the next process takes at least 30 ms to initialize. These are separate metrics. A new Ruvis cache does not flush OS or driver caches.

Browser tools now build matched Skia modules on demand. Follow the [browser setup](web-settings.md) to activate Emscripten. Previous WebGL2 measurements describe the earlier implementation.

```powershell
python -B tools/verify.py L3
cargo build --locked --release -p ruvis --features desktop,gles --example effect_matrix
python -B tools/gpu_start.py "$env:CARGO_TARGET_DIR/release/examples/effect_matrix.exe" $intelLuid $nvidiaLuid --chrome $chrome
```

## Windows x64 measurements

Two runs with separate application caches. Times in ms, first / second run. The 192×128 P3 workload animates child opacity and uses conic color, inset shadow, backdrop, Gaussian and subtree shadow. Desktop uses ANGLE D3D11. WebGL2 used Chrome 159.0.8154.108 and Intel UHD D3D11.

Initialization includes EGL, surface-independent resources and basic programs. First effect includes submission and finish on the initialized renderer. It excludes a separate diagnostic readback. Worker time includes a separate empty-cache context and is not free. Both runs failed the optional 200 ms cold-effect and 30 ms disk-init targets on both adapters. Four program hits do not avoid device and context creation. The first use of paths or Canvas is separate.

| Device | Empty init | Empty first effect | Disk init | Disk first effect | Worker | Init after worker |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Intel UHD | 407.8 / 676.8 | 353.0 / 725.8 | 55.4 / 40.4 | 38.4 / 26.5 | 750.5 / 821.3 | 25.6 / 28.5 |
| RTX 3060 Laptop | 2038.8 / 1379.2 | 367.9 / 396.3 | 264.8 / 343.8 | 22.3 / 28.6 | 974.8 / 1050.1 | 128.8 / 246.3 |

| Steady path | Paired software | Submit | Through finish |
| --- | ---: | ---: | ---: |
| Intel UHD | 13.940 / 15.528 | 0.160 / 0.316 | 1.634 / 2.092 |
| RTX 3060 Laptop | 15.301 / 16.647 | 0.179 / 0.234 | 0.515 / 0.591 |
| WebGL2 | 13.4 / 13.8 | 0.1 / 0.1 | 0.1 / 0.1 |

Steady results use each cold process after initialization, strict verification of 12 frames and 40 timed frames without host pixel uploads or readbacks. Browser finish measures host API return only. No display latency or GPU timestamp claim. The inset hit reduces passes from 11 to 8. The scratch pool held 254,016 bytes and released all bytes on trim. Empty cache, disk reuse, independent worker and single-file repair produced 0/4, 4/0, 4/0 and 3/1 hits/source links. Repair time depends on which file was truncated.

For sigma 36 the first run measured 4.750 → 0.906 ms on Intel and 0.382 → 0.259 ms on NVIDIA (median of ten frames per setting). Maximum RGB error was 11 levels on both. Keep this path opt-in. The strict default paths matched software. The browser test forced context loss and recovery with WEBGL_lose_context. The desktop test recreated the context and injected a swap failure in a separate window test. Physical device removal was not performed.

## Windows device handoff

Start `AngleRenderer::prepare_device(adapter)` before any ANGLE renderer. The worker reserves ANGLE exclusively, loads or compiles four programs and releases its context and EGL thread state. Only a context-free display and its libraries travel to the event thread. Poll the returned task with `is_finished()` while doing unrelated CPU work. Join once, call `prepared.attach()` on the event thread and keep the returned lease until the first matching window or offscreen renderer opens. Then drop the lease. Dropping an unused preparation releases the reservation. If startup must wait for the worker, include the wait in latency.

The existing prewarm API still releases the device. The new path avoids reopening the adapter after prewarm. It does not remove the initial device cost. The shader evaluates asymmetric corners in parallel, shares the downsample and upsample fetches and uses the same row-major accumulation loop for 2D and directional filters. The disk key includes the shader source.

Set `RUVIS_ANGLE_TRACE=1` for diagnostic microsecond timings. Context includes display acquisition. Quad, mesh, fill and effects include binary lookup or compilation and persistence. Disable tracing for comparisons. The extra device case uses the repaired disk cache. Its inclusive metric sums preparation, foreground initialization and first effect, excluding fixture construction. It never substitutes for the cold or disk gate.

### Follow-up measurements

Same machine and workload, four runs, milliseconds (min–max). Each cold run used a new application cache. The last two also started a separate empty cache for device handoff. OS caches and adapter power state were uncontrolled.

| Device | Cold init | First effect | Disk init | Foreground init after disk preparation | Steady frame through finish |
|---|---:|---:|---:|---:|---:|
| Intel UHD | 252–324 | 186.88–242.72 | 38.17–48.58 | 1.47–2.15 | 1.42–1.80 |
| RTX 3060 Laptop | 1008–1847 | 186.27–256.38 | 248.93–388.07 | 1.20–1.37 | 0.42–0.60 |

With empty worker caches, the old prewarm path spent another 30.64–38.91 ms (Intel) and 226.52–311.42 ms (NVIDIA) initializing on the foreground thread. Handoff took 1.62–1.73 and 1.38–1.39 ms respectively on that thread. Including preparation and the first effect, the handoff path took 456–510 and 662–702 ms. Do not count these as cold gate passes. Both GPUs met the 200 ms first-effect threshold twice in four attempts. Neither met the 30 ms disk initialization target. All four runs failed the startup gate and passed exact rendering and steady-state checks.

## Windows desktop startup

With the `gles` feature, call `scene.prefer_angle(true)` before entering the desktop loop. Ruvis starts one worker before building the event loop and warming fonts. A one-shot channel delivers the event proxy to the worker. If the loop fails to build, disconnecting the channel lets the worker drop the prepared display. The first initial ANGLE scene selects the adapter and whether to compile the effect program. With `scene.set_angle_prewarm(false)` on that scene the whole loop uses synchronous startup. Use this switch for A/B runs or if the application has already prepared a device. Software-only loops start no worker. Switching backends at runtime uses the normal open path. A software host opening a progressive GPU window later can prepare it in the background when no active or retained display, scheduled GPU window or worker is present. Prefer reuse of a live display on the same adapter.

The worker signals completion through the event queue. While it owns ANGLE the host defers GPU submissions without joining or polling the worker. Software siblings can present. The event thread attaches the device and wakes waiting windows. Each matching window holds its own lease until the first draw attempt or destruction. GL contexts and surfaces stay on their creating threads. A failed worker allows the regular foreground open, including the existing fallback reporting and hardware-only texture restrictions.

Run `python -B tools/window_start.py <effect_matrix.exe> <intelLuid> <nvidiaLuid> --rounds 10` on an interactive Windows desktop. Keep matching ANGLE DLLs next to the example. Every sample starts a fresh process. Alternate synchronous and automatic order per pair, isolate empty application caches and reuse a primed cache per adapter. Time starts at Rust main before fixture construction and ends at the first successful presentation callback. It includes worker time on the critical path and excludes process loading and physical scanout. Diagnostic runs separately compare exact frame bytes, exercise a software sibling and two ANGLE windows, check basic shader selection and test missing DLL fallback. Keep the original offscreen startup thresholds separate.

Windows x64, 125% scale, 240×160 physical client, 10 processes per cell, median / P90 in ms. Same Release binary with and without automatic preparation. Driver caches and GPU power states were uncontrolled.

| Adapter and application cache | Synchronous | Automatic |
|---|---:|---:|
| Intel UHD empty | 528.7 / 588.1 | 492.1 / 552.7 |
| Intel UHD primed | 134.1 / 169.3 | 90.5 / 134.1 |
| RTX 3060 Laptop empty | 1304.0 / 1458.9 | 1142.5 / 1344.1 |
| RTX 3060 Laptop primed | 365.5 / 1153.4 | 346.5 / 374.1 |

Software medians were 89.3 and 85.2 ms in the two batches. The two separate offscreen runs failed the original startup gate. Disk initialization took 43.4 / 37.9 ms on Intel and 245.2 / 272.1 ms on NVIDIA against the 30 ms target. The desktop improvement overlaps device work with window setup. It cannot guarantee those initialization times.

[Settings startup and input measurements](application-performance.md)

## Device initialization and tail latency

Use identical ANGLE libraries and matching Release executable names. Clipping, shadows and inner borders are mutually exclusive. The main fragment program selects a secondary contour and shares one distance calculation. This targets compile work. Device wake remains inside the driver. Starting the worker earlier overlaps device creation with single-window font preparation and event loop construction. Synchronous, delayed and software paths remain available.

```sh
python -B tools/gpu_compare.py before/effect_matrix.exe after/effect_matrix.exe --adapters 92382 102017 --cycles 5
```

Substitute local LUIDs. Each process uses an empty program cache and retains the system driver cache. Ten processes per adapter per build report initialization plus first draw excluding scene construction. Compute the median and nearest-rank p90 of per-process sums. Run the original gate separately without tracing. Baseline b73324d, milliseconds. Other compilation activity was present and GPU power state was uncontrolled.

First rotation set, Intel median eglInitialize 40.41 → 40.17 and main program compile/link 216.69 → 191.95. Total median / p90 fell from 458.78 / 515.16 to 430.71 / 447.64. RTX 3060 Laptop totals increased from 1195.83 / 1697.86 to 1274.50 / 1907.96.

Five separate automatic window warmup rounds through first presentation gave Intel cold 576.72 / 592.61 → 571.14 / 676.35 and disk hit 109.28 / 127.29 → 108.03 / 132.64. RTX cold 1449.58 / 2317.51 → 835.63 / 1386.54 and disk hit 361.21 / 389.17 → 391.62 / 1050.72. With five rounds p90 is the maximum.

Reversing starting order gave Intel totals 463.55 / 767.74 → 438.13 / 511.88 and RTX 1196.16 / 1222.17 → 1177.64 / 1487.43. Pooling the 20 raw samples per adapter per build gives Intel 458.78 / 767.74 → 434.97 / 456.74 and RTX 1196.16 / 1619.05 → 1183.78 / 1907.96. Main program link medians fell from 218.89 and 213.36 to 192.88 and 189.35 respectively. RTX main program p90 rose from 251.76 to 531.50 and needs further investigation. Median eglInitialize changed from 40.79 and 786.48 to 40.99 and 788.54. The device call itself did not accelerate.

Both original gates failed. In Intel / RTX order, disk-hit initialization 44.29 / 276.50 and 43.65 / 251.36 exceeded 30. Cold draws were 200.49 / 185.23 and 192.05 / 172.40. The first Intel run exceeded 200 and its steady median 2.424 exceeded P7 p90. The repeat measured steady 1.631 / 0.513 against paired software 14.039 / 14.681. Median WebGL2 submission was 0.1 in both runs. Keep the original gates. Offscreen improvements do not establish lower window tail latency.

## ANGLE and D3D11 stage diagnostics

On Windows x64 run `python -B tools/d3d_start.py <ANGLE-directory> <decimal-LUID>` in fresh processes. The probe finds the hardware adapter by LUID, calls D3D11CreateDevice and imports the result via EGL_ANGLE_device_creation. It creates no window or shaders. Production delegates adapter selection and device creation to ANGLE. Upstream [Renderer11.cpp](https://github.com/google/angle/blob/main/src/libANGLE/renderer/d3d/d3d11/Renderer11.cpp) functions initializeDXGIAdapter, initializeD3DDevice and compileToExecutable inform the call graph. Exact sources for DLL 2.1.40862 marked 42b1ff22d497 were unavailable. External device timings are independent evidence only.

Ten-process medians in ms for Intel UHD / RTX 3060 Laptop were DXGI factory 6.72 / 6.89, enumeration 0.13 / 0.18, device creation 34.14 / 240.06 and post-import eglInitialize 0.82 / 0.70. Two discrete device creations took 787 and 940 ms. A separate disk-hit window trace spent 1204 of 1531 ms in eglInitialize and 9.2 ms restoring worker programs. Power state was uncontrolled and the internal driver cause remains unknown.

Submit source program links before reading statuses during context startup. Verify each link before persisting its binary. Background preparation includes requested effects, while ordinary contexts keep lazy effects. Drivers may overlap work without additional application threads or contexts. Verify binary hits immediately. The submit-links trace includes submission and binary restoration. Subsequent program fields cover residual waits and persistence only. Compare the entire batch and first frame across revisions.

Baseline 7c6acf0. Ten automatic window startup rounds per build and ten interleaved cold starts per adapter per build using gpu_compare.py --cycles 5. Values are median / p90 in ms.

| GPU | Path | Before | After |
| --- | --- | ---: | ---: |
| Intel | Window cold | 608 / 903 | 458 / 648 |
| RTX | Window cold | 1401 / 1583 | 1224 / 1256 |
| Intel | Window disk | 111 / 124 | 113 / 117 |
| RTX | Window disk | 366 / 398 | 342 / 1119 |
| Intel | Offscreen cold | 443 / 474 | 462 / 503 |
| RTX | Offscreen cold | 1188 / 1736 | 1210 / 1343 |

Both original gates failed. In Intel / RTX order, disk-hit initialization was 43.63 / 1066.46 and 45.31 / 306.41 ms, above 30 ms. Cold draws were 176.43 / 174.59 and 186.72 / 253.99 ms. RTX exceeded 200 ms on the second run. Intel steady 1.850 ms exceeded P7 p90 on the first run. Second-run steady 1.692 / 0.433 ms, paired software 14.433 / 14.897 ms and WebGL2 submissions 0.1 ms in both runs. Discrete cold p90 improved. Disk-hit tail latency and device creation remain open.
