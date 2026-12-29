# Window startup and GPU device lifetime

> **Historical record.** The commands, APIs and measurements below apply only to the measured revisions. Current guides cover [desktop Skia CPU and Vulkan](skia-gpu.md), [browser Skia CPU](web-settings.md) and [external surfaces](surfaces.md).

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

## Windows device power and first presentation

Run on a quiet Windows x64 desktop with a local ANGLE directory and current discrete adapter LUID. The uniquely named ETW session requires trace privileges. Raw ETL and XML contain system-wide events and machine details. Keep them in a private build directory. Unrelated workloads can affect the trace. The tool uses tracerpt. The ETL can also be inspected with Windows Performance Toolkit.

```powershell
python -B tools/gpu_power.py <ANGLE-directory> 102017 --pairs 3 --idle 1.5
python -B tools/device_lifetime.py <effect_matrix.exe> 92382 102017 --rounds 5 --progressive
```

The probe brackets D3D11CreateDevice with ETW markers in fresh processes. On Windows 10 build 19045, RTX 3060 Laptop creation after 1.5 seconds idle took 1424, 763 and 923 ms. All three intervals contained DxgKrnl event 237 DpiRequestDevicePowerIrp with DevicePowerState=1 (D0). Immediate retries took 240, 235 and 248 ms with no such IRP. Both groups contained event 236 DpiRequestDevicePowerState. ETW marker durations agreed with independent timing within 33 microseconds and reported zero losses. Adapter handles are trace-local slots without direct LUID mapping. This supports a wake correlation. It does not establish D3cold, wattage or a breakdown inside the driver. Idle gaps are diagnostic only. Runtime adds no delay or artificial GPU activity.

A child opened by a software host can opt into `set_progressive_start(true)`. With no live display, retained lease or scheduled GPU window, preparation runs on a worker while software can handle input. If preparation finishes first, keep the lease through a successful software presentation and request one GPU redraw. Shared textures still require hardware. A matching retained device is reused directly with a fresh context per window. For successive windows on one adapter, set a bounded `set_angle_retention` on the closing scene. The default remains zero. Avoid pinning discrete devices across unrelated work.

Five alternating window rounds, medians in milliseconds. Compare direct and progressive launch on the first child, immediate release and five-second retention on the second. Same adapter program cache, 20 ms gap. Progressive first visibility is software. Each child has its own presentation context and the retained pair initializes one display.

| Adapter | Direct GPU | Progressive visible | Progressive GPU ready | Second GPU after release | Second GPU reused |
| --- | ---: | ---: | ---: | ---: | ---: |
| Intel UHD | 115.5 | 54.8 | 107.2 | 112.3 | 46.0 |
| RTX 3060 Laptop | 996.0 | 52.9 | 384.6 | 270.6 | 40.5 |

The three-round Settings application gate passed. Initially Intel progressive median first presentation took 111.0 ms, exceeding 100 ms. Handling early worker completion gave Intel / RTX first visibility 84.6 / 89.9 ms and GPU readiness 133.1 / 533.0 ms. Direct GPU first visibility was 130.9 / 879.6 ms and desktop software 69.0 ms. Browser software / WebGL2 startup was 211.8 / 185.9 ms. Initial power state was uncontrolled. These samples cannot establish driver acceleration.

The independent offscreen gate still failed. Intel / RTX disk-hit initialization 42.36 / 250.82 ms exceeded 30 ms. Cold draw 182.17 / 207.69 ms exceeded 200 ms on RTX. Intel steady 1.858 ms exceeded P7 p90 1.811 ms. Thresholds are unchanged.
