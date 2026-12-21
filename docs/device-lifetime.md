# Window startup and GPU device lifetime

[中文](device-lifetime.zh-CN.md) · [Runtime efficiency](runtime-efficiency.md)

## Architecture and implementation plan

1. P7-1 Trace library loading, platform lookup, EGL initialization, configuration, context, surface binding and shader linking with RUVIS_ANGLE_TRACE. Driver calls include any adapter wake cost. Hardware power state remains unknown.
2. P7-2 Reuse displays by adapter on the same event thread. Keep default and explicit LUIDs separate.
3. P7-3 Isolate contexts, swap chains, atlases and pixels. The multi-window loop can bridge a gap between windows with at most one idle display.
4. P7-4 Key binaries by driver, adapter and shader source. Evict rejected or corrupt entries and relink.
5. P7-5 Simple windows may present software frames on demand before creating a GPU on the next real redraw. Shared textures require hardware immediately.
6. P7-6 Destroy contexts on close. Schedule the lease deadline in the event loop and release on pressure, suspension and shutdown.
7. P7-7 Retain full-frame retry and fallback. Add explicit recovery and handle adapter changes and suspend/resume.
8. P7-8 Verify sequential windows, demand and eviction on both adapters. Repeat software, ANGLE and WebGL2 application tests and existing performance gates.

## Configuration and verification

With Windows desktop `gles`, configure the scene before creating a window. Software remains the default. The two policy settings are independent.

```rust,ignore
scene.prefer_angle(true);
scene.set_angle_start_delay(2);
scene.set_angle_retention(std::time::Duration::from_secs(5));
```

The delay counts successful software presentations marked by `Stats::provisional`. The third redraw in this example opens the device synchronously. Idle scenes never schedule extra frames to consume the counter. Zero restores normal startup. Progressive startup suits sustained workloads with background preparation. Delayed startup suits short-lived windows that may only paint once or twice. Report software readiness separately from GPU readiness.

Retention applies to Windows multi-window hosts. It defaults to zero and is capped at 30 seconds. The event loop must outlive the closing window. The first matching redraw consumes the lease. A new context takes its own reference. The temporary reference expires even if opening fails. Other active windows may hold the same display. Drivers control actual memory and power use. Avoid long retention on discrete adapters.

`scene.request_angle_reset()` marks full damage and rebuilds the desktop context on the next redraw. The host schedules that frame. Physical device loss can require releasing all windows on the display. Tests inject swap failures. Sleep, physical driver resets and hot unplug remain unverified.

```powershell
cargo build --locked --release -p ruvis --features desktop,gles --example effect_matrix --example settings
python -B tools/device_lifetime.py $app $intel $nvidia --rounds 5
python -B tools/window_start.py $app $intel $nvidia --rounds 5
python -B tools/gpu_start.py $app $intel $nvidia --chrome $chrome --startup-targets --baseline $baseline
python -B tools/application_performance.py $settings $intel $nvidia --chrome $chrome --runtime --targets
```

## Adapter isolation and reproduction

Keep window B on its original adapter while switching A to another GPU and back. With only the D3D LUID the second request returned the same EGL display and the renderer did not change. With `EGL_ANGLE_platform_angle_device_id`, pass both halves of the LUID as the generic device ID too. Reject remaining collisions before initialization to prevent terminating another adapter's display. Verify the actual renderer. See [ANGLE platform attributes](https://github.com/google/angle/blob/main/include/EGL/eglext_angle.h) and [display lookup](https://github.com/google/angle/blob/main/src/libANGLE/Display.cpp).

Build with `cargo test --locked -p ruvis --all-features --lib --no-run`. Stage matching ANGLE libraries beside the test binary. Set distinct `RUVIS_TEST_LUID` and `RUVIS_OTHER_LUID` values and run `--ignored --nocapture --test-threads=1 swap_failure_replays_then_falls_back`. Reverse the pair and repeat. The renderer string check requires distinguishable GPU models. Inject one swap failure and then two consecutive failures to check replay, fallback, reset and switching. Readback is confined to correctness checks.

The benchmark uses a software controller with two successive GPU child windows. Request the second window 20 ms after the first closes. Measure the request through first hardware present return, excluding the gap. Independent controls verify two software frames before loading ANGLE and a 60 ms lease expiring over a 250 ms gap. Check renderer, binary hits, context count and initialization count. Find raw traces and phase results in `device-lifetime` under the Cargo target directory.

## Windows x64 · ANGLE D3D11

Median time in milliseconds from the second window request to first GPU presentation across five alternating rounds. Both policies used the same program cache. The second window loaded binaries with no source links. Retention initialized one display per pair. Both policies created two contexts.

| Adapter | Release | Keep 5 s | Reduction | Second eglInitialize without retention |
|---|---:|---:|---:|---:|
| Intel UHD | 56.432 | 26.528 | 53.0% | 21.934 |
| RTX 3060 Laptop | 315.436 | 48.108 | 84.7% | 245.024 |

Settings medians across five rounds in milliseconds. Discard the first 20 of 120 scrolls per round for steady state. Desktop measures through present return. Browser measures through submission and uses Intel UHD for WebGL2. Direct, progressive and interval-zero modes matched verification bytes per adapter. Other build activity contributed to variability. Lease savings apply to subsequent windows in one process only.

| Mode | First | Final backend ready | Scroll | P95 |
|---|---:|---:|---:|---:|
| software | 62.582 | 62.582 | 0.376 | 0.484 |
| gpu Intel UHD | 114.284 | 114.284 | 6.911 | 7.109 |
| progressive Intel UHD | 98.225 | 103.275 | 6.907 | 7.120 |
| immediate Intel UHD | 97.850 | 97.850 | 0.428 | 2.143 |
| gpu RTX 3060 Laptop | 882.221 | 882.221 | 6.908 | 7.259 |
| progressive RTX 3060 Laptop | 78.502 | 564.134 | 6.907 | 7.257 |
| immediate RTX 3060 Laptop | 367.038 | 367.038 | 0.756 | 0.957 |
| web-software | 201.500 | 201.500 | 2.900 | 4.000 |
| webgl2 | 205.700 | 205.700 | 1.100 | 1.400 |

Application, window, paired software, desktop GPU and WebGL2 steady-state checks passed. The 11-round median for software scrolling fell from 386.9 to 174.4 µs against P5, a cumulative gain. **Device startup still failed.** Intel / NVIDIA cold first frames took 182.39 / 182.53 ms, below 200 ms. Disk-cache initialization took 33.28 / 262.42 ms, both above 30 ms. With a prepared device, initialization took 1.58 / 1.09 ms. Including preparation and the first frame gives 66.40 / 272.92 ms. Preparation cost remains part of the evaluation.

Three standalone Vaymuu editor runs reported Intel ANGLE with zero readbacks. Median time to window visibility was 56.63 ms. Visibility can precede scene submission. The isolated application builds kept their existing policies.

RV-Explorer software runs sent 48 scrolls per directory at 10,000 / 100,000 entries. Message-only candidate runs recorded 17 / 0 and 0 / 0 frames with scroll changes. The original physical cursor mode recorded 46 / 48 initially, 46 / 48 on P6 and 48 / 48 on the P7 rerun. Keep the strict assertions and initial failures. Input variability prevents attributing any speed change to the library.
