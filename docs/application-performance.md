# Application startup and interaction performance

> **Historical record.** The commands, APIs and measurements below apply only to the measured revisions. Current guides cover [desktop Skia CPU and Vulkan](skia-gpu.md), [browser Skia CPU](web-settings.md) and [external surfaces](surfaces.md).

[简体中文](application-performance.zh-CN.md) · [Device gates](gpu-start.md) · [Runtime efficiency](runtime-efficiency.md)

## Architecture and implementation order

1. **P5-1 Timings.** Record entry, scene construction, first successful presentation and first GPU frame. Track font wait, layout, paint and submission independently. Nested times overlap.
2. **P5-2 Progressive presentation.** Opt in on Windows to render and interact in software during preparation. Replay the current scene in full on handoff. Report hardware only after a successful swap. Hardware textures wait. Preserve synchronous and default warmup modes.
3. **P5-3 Fonts.** Discover system fonts once for concurrent text windows. Keep layout, glyphs and registrations local. Skip discovery for geometry alone.
4. **P5-4 Incremental layout.** Skip solving a clean layout tree while preserving scroll, projection, popup and visible node synchronization. Check invalidation by measurements and pixels.
5. **P5-5 Window resources.** Keep display leases and share validated program binaries by adapter, driver and source. Each context owns its own textures and atlas.
6. **P5-6 Budgets.** Bound caches, release rebuildable resources under pressure or prolonged minimization and restore a full frame without dropping semantic state.
7. **P5-7 Input.** Prioritize input over paced updates. Measure from the earliest queued input through presentation while preserving event order and demand-driven wakeups.
8. **P5-8 Acceptance.** Exercise Settings, a 100,000-row list and Web Settings. Separate readback and timing. Preserve raw samples and same-environment baselines. Run P4 independently.

## Enabling the Windows path

With the `gles` feature call `scene.prefer_angle(true)` and `scene.set_progressive_start(true)` before entering the event loop. Keep device prewarming enabled. The default stays off. While the worker is pending, `Stats::provisional` identifies successful software presentations. If the worker finishes before the first redraw, a progressive window with a prepared display presents software first and requests a redraw for GPU handoff. A retained display reused directly without a worker can present hardware immediately. A provisional frame can process input, so a presentation callback must not restart the model when the device becomes available. Inspect `gpu_renderer` and `gpu_fallback` on subsequent submissions. A provisional software frame can differ from hardware rendering, especially in text and effects. Externally shared D3D11 textures require the hardware path.

On Windows, each UI thread creates a system font manager on first use and keeps it until the thread exits. Reopening scenes on that thread reuses DirectWrite font identities and Skia glyph strikes. Other platforms share a font seed during overlapping window startup on the same thread. Registrations, paragraph collections and shape caches stay per scene.

Resizing invalidates the root even if the previous layout was clean. The 16 MiB program cache shares immutable binaries across contexts. Pressure clears the in-memory cache. Long-minimized windows drop rebuildable GPU contexts at the existing deep trim threshold unless they own live external textures. Visible windows keep their working sets. No driver objects cross contexts.

## Reproducing the comparison

Use an interactive Windows desktop, Python with Playwright, Chrome, a writable Cargo target and the matching ANGLE DLLs beside the executable. Supply current decimal adapter LUIDs. The hardware workflow runs the functional checks for the selected adapter. For local timing run the following commands in PowerShell.

```powershell
cargo build --locked --release -p ruvis --features desktop,gles --example settings
python -B tools/settings/build.py --release
python -B tools/application_performance.py "$env:CARGO_TARGET_DIR/release/examples/settings.exe" $intel $nvidia --chrome $chrome --rounds 5 --targets
```

Each mode uses a separate empty application program cache on its first round and reuses it for the next four. Processes are fresh. Driver and OS caches are uncontrolled. Alternate the order of both GPU modes. Each run switches to History once, then submits 120 wheel events after the requested backend is ready. Verify the final logical offset of 3840. Discard the first 20 latency samples and take the median across rounds of each round's nearest-rank P95. Native input runs from queueing to successful presentation, including swap wait. Web runs from dispatch through JS/WASM submission, excluding the wait for animation frames. Browser startup includes local HTTP and module loading. Neither path measures scanout.

`--targets` requires median progressive startup below the corresponding GPU median and at most 100 ms, plus P95 at most one 60 Hz interval per mode. Require an actual handoff in both the timed batch and a separate empty-cache readback run. Compare final pixels against direct GPU on the same adapter. No readback in timed runs. Inspect `application-perf/<run>/results.json` for milliseconds and per-mode logs for microseconds. Each native sample records queued latency, presentation frame, layout, paint, swap, layout passes, measurements, atlas bytes and upload bytes.

## Windows x64 measurements

Settings Release, Intel UHD and RTX 3060 Laptop, ANGLE D3D11, Chrome 159.0.8154.108 WebGL2 on Intel. Medians over five rounds in ms. Ready means the first successful submission by the requested backend.

| Mode | First | Ready | Scroll P50 | Scroll P95 |
|---|---:|---:|---:|---:|
| Desktop software | 49.669 | 49.669 | 0.524 | 0.687 |
| gpu Intel | 90.569 | 90.569 | 6.919 | 7.147 |
| progressive Intel | 89.272 | 89.441 | 6.925 | 7.109 |
| gpu NVIDIA | 866.020 | 866.020 | 6.918 | 7.188 |
| progressive NVIDIA | 80.005 | 441.619 | 6.917 | 7.229 |
| web-software | 160.000 | 160.000 | 2.600 | 3.300 |
| webgl2 | 164.200 | 164.200 | 0.900 | 1.100 |

First round with empty program caches, direct / progressive startup was 294.7 / 53.4 on Intel and 1056.7 / 53.3 on NVIDIA. Intel presented software first once in five runs, NVIDIA five times. Both separate empty-cache verification runs exercised handoff and matched direct GPU pixels on the same adapter. The previous five-round batch gave median startup of 96.4 / 61.3 on Intel and 849.2 / 64.3 on NVIDIA. Intel gains depend on device readiness. Keep this opt-in. A single paired 300-scroll software run gave 0.271 / 0.277 before and after, with no steady-state speedup observed. Rebinding a row still measures seven slots. Other applications, drivers and operating systems remain unmeasured.

The existing window gate passed. The original offscreen effects gate still failed. Intel and NVIDIA disk initialization took 38.89 / 257.53 against 30. Cold first frames took 215.70 / 189.41 against 200. Paired software, GPU and WebGL2 baseline checks passed. Earlier application presentation does not change the device results.
