# Profiling and benchmarks

[Documentation](README.md) · [简体中文](profiling.zh-CN.md)

## Offscreen workload

```sh
cargo run --locked --release -p ruvis --features ui --example baseline
```

The example emits CSV to stdout. Each process creates an 800 × 600 scene at scale 1 with a 32 px text field and a 568 px viewport over 100 fixed 32 px buttons. It uses the software renderer without a window, a script engine or a compositor.

| Phase | Timed work |
| --- | --- |
| first | Scene creation through the first rendered frame, starting inside main |
| rebuild | Ten fresh scenes in the same process, excluding teardown |
| idle1000 | 300 samples of 1,000 clean render calls each |
| scroll | Wheel at (400, 300), 83 steps of 32 px each way, clamped at 2,632 and zero |
| edit | Append one ASCII character per frame for 100 frames |
| batch100 | Alternate visible label strings Row and Item for all 100 text nodes in one batch per frame for 100 frames |
| blocked | Sleep the rendering thread for a requested 100 ms |
| recovery | Commit one character and render after the stall |

Measurements include mutations and software rendering where applicable. Times are microseconds, using nearest-rank percentiles. Run five separate processes and report the median of each column across runs. A single observation has no tail distribution. First render excludes process loading and may reuse OS caches. Idle measures call cost, not idle CPU. Blocking deliberately stops rendering. This test does not measure input-to-display latency, memory, GPU presentation or sustained frame rate.

## Scene timing and panel diagnostics

Call `scene.set_render_timing(true)` before rendering to request wall-clock durations in each returned `Stats`. Timing is disabled by default. Durations are zero when disabled. Use uninstrumented runs for acceptance.

| Duration | Scope |
| --- | --- |
| `layout_time` | Resolve layout, scrolling, overlays and visible nodes |
| `text_layout_time` | Subset of layout covering text leaf callbacks and baseline computation |
| `paint_time` | Submit damaged regions to the renderer, excluding window presentation |
| `text_paint_time` | Subset of software paint covering text and editor content, including compositing |

Sum each field separately across renders in one action. Never add the nested text durations to their parents. Standalone measurement, float flow preparation and presentation are outside the text counters. Measurement counts include cache hits.

```sh
cargo run --locked --release -p ruvis --features ui --example baseline -- --panels
cargo run --locked --release -p ruvis --features ui --example baseline -- --verify
```

The panel sweep isolates solid fill, square borders, rounded borders, rounded child clipping and text on rounded rows. Each scroll uses 82 full steps and one 8 px step in each direction. The text case also replaces all 100 labels on each of 100 frames. Verification compares all 266 frames with an independent scene using per-edge colors and a full-surface repaint. Run verification separately from timing.

Opaque uniform panels fill the constant interior of each scanline while retaining scalar edge coverage. Transforms, gradients and independent edge colors retain the general path. No previous-frame pixels are copied. The per-scene text metric cache retains at most 1,024 numerical results. Each key admits up to 128 text bytes and 512 bytes of family names and string descriptors. Wrapping and ellipsis retain their width constraint. Cached glyph buffers have a separate 32-entry limit.

## Desktop workload

The Windows desktop probe reuses the software fixture without a preliminary offscreen render. It runs in a visible native window. Build with Rust and run the optional matrix driver with Python 3.10 or newer. Install the matched [ANGLE libraries](gles.md) beside the release executable. Replace the sample variables with current decimal DXGI LUIDs and distinct renderer substrings. Omit both GPU arguments for software only.

```powershell
cargo build --locked --release -p ruvis --features gles --example baseline
$exe = "target/release/examples/baseline.exe"
& $exe --window software
& $exe --window angle $integratedLuid Intel
python tools/desktop_baseline.py $exe target/desktop-results --gpu $integratedLuid Intel --gpu $discreteLuid NVIDIA
```

Use a new output directory. Run on an idle desktop and keep the client unobscured without interacting with it. The driver starts a fresh process for each pass, rotates order across three rounds, saves executable and library hashes, and reports the median of each run's nearest-rank P50 and P95 in microseconds. A single first-frame sample per process describes startup with the current OS and driver caches.

- `run_with_frame_at_scale` fixes content scale at 1. Both logical and physical dimensions must equal 800 × 600. Ordinary windows still follow monitor DPI. IME caret coordinates and accessibility bounds use physical client pixels.
- Each run requires 369 acknowledgements. The first frame precedes 166 scroll steps, one queued focus input, 100 single-character commits, 100 full label changes and one recovery edit after a 100 ms UI-thread sleep. Each operation waits for the previous presentation. Scroll and edit operations use the scene API in the frame hook. This measures synthetic updates through a real presentation path.
- Every frame checks the backend, including renderer identity, D3D11 and fallback status. GPU readback is off. Missing libraries, mismatched devices, fallback, unfinished runs and extra presentations invalidate the matrix.
- `callback_us` spans dispatch to callback entry, including accessibility and IME synchronization. The first timer starts before scene construction. `interval_us` measures consecutive callback entries and includes the block on recovery. `present_us` covers desktop draw entry through present or swap return, including resizing, frame-hook work, rendering and any synchronous waiting. `queued_us` covers the focus event from Wake::input enqueue to present return. These CPU wall times cannot establish GPU execution time, displayed FPS or input-to-photon latency.

## Measuring Windows processes

Run from the workspace root on an interactive Windows desktop with PowerShell.

```powershell
./tools/measure.ps1 -Runs 5
./tools/measure.ps1 -Runs 1 -IdleMs 15000
```

The runner builds the locked Release settings example, opens one window at a time and closes each automatically. Leave the windows unobstructed and avoid input. Each run starts a new process for the empty host, settings and offscreen scrolling. The Rust workloads can also be run with `cargo run --locked --release --features desktop --example settings -- --measure`, substituting `--empty` or `--scroll`. CPU and memory sampling use the Windows runner.

Divide process CPU time by elapsed time. A value of 100% represents one logical core. Record the renderer, build profile, scale, warm-up, sample count and percentile method. Keep verification readback outside timing loops.

[Damage, caches and presentation](rendering.md) · [Platform backends and runtime checks](platforms.md)
