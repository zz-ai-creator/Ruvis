# GPU startup and rendering stability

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

```powershell
python -B tools/verify.py L3
cargo build --locked --release -p ruvis --features desktop,gles --example effect_matrix
cargo build --locked --release -p ruvis --features webgl2 --target wasm32-unknown-unknown --example effect_matrix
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
