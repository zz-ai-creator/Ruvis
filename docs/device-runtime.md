# GPU device lifetime and presentation stability

> **Historical record.** The commands, APIs and measurements below apply only to the measured revisions. Current guides cover [desktop Skia CPU and Vulkan](skia-gpu.md), [browser Skia CPU](web-settings.md) and [external surfaces](surfaces.md).

The Windows desktop host owns device policy. The GLES driver owns EGL handles, the program cache and GL state. Software stays the default. Browser WebGL2 uses the browser's own context lifecycle. No Windows adapter identifier is inferred from a browser renderer string.

## Implementation and validation plan

1. **P12-1 Measurement.** Launch independent child windows from a software controller. Collect visible and hardware timestamps, EGL phases, first swap and process duration. The process measurement includes both windows, the requested idle gap and shutdown. Never subtract a child-relative timestamp to estimate teardown.
2. **P12-2 Ownership.** Upgrade a live display for the exact adapter key on its owning thread. A default key is distinct from an explicit LUID. Each window creates a private context and surface. Reuse one context across frames of the same window. Never share VAOs, textures or back buffers between windows.
3. **P12-3 Preparation.** Choose the first eligible prewarm request, union effects for enabled requests on that adapter and reserve one worker. The worker validates the renderer and links programs without constructing draw buffers or atlases. Destroy its context and release its EGL thread before adoption. A failed preparation permits the normal foreground attempt.
4. **P12-4 Programs.** Construct each shader variant once. Promote memory hits in place, resolve disk paths lazily and validate binary links. Keep the existing capacity, driver namespace, invalidation and source compilation path. The cache lock never spans a driver call.
5. **P12-5 Idle devices.** In run_windows, set_angle_retention defaults to zero and caps each lease at 30 seconds. Keep at most two adapter keys. Replace the same key and evict the earliest deadline on overflow. Wait for the next expiration without polling. Suspend and memory pressure clear idle pins.
6. **P12-6 Recovery.** A deferred redraw leaves the idle lease intact. Reset releases the matching idle pin and startup handoff. Live siblings still own their display. A successful hardware present invalidates the software presentation. Replay a failed swap once with full damage, then fall back for software-compatible scenes. External D3D textures still require hardware.
7. **P12-7 Diagnostics.** Desktop Stats.gpu_open_time sums foreground opens during a successfully submitted frame. gpu_display_reused describes the context, gpu_retries counts replays, program_memory_hits is a subset of program_hits. Resident bytes count tracked allocations only. Use the application stages for queue, EGL and delayed timer samples. Keep raw outliers.
8. **P12-8 Acceptance.** Compare matched Release builds, verify renderer identity and unchanged pixels, exercise expiry, recreation and injected failures. Cross-check Ruvue windows and Explorer navigation separately. Software, hardware and WebGL2 results are distinct. Keep every original startup and frame threshold.

```powershell
python tools/verify.py L3
python tools/device_lifetime.py $effects $intel $nvidia --rounds 3 --progressive
python tools/application_performance.py $settings $intel $nvidia --runtime --rounds 3 --targets --chrome $chrome
python tools/gpu_start.py $effects $intel $nvidia --chrome $chrome --startup-targets --baseline $p7
```

## Release comparison

Windows x64 · ANGLE D3D11 · bbf920e → a6e2aed · Medians of three runs in ms.

| Settings | First / 首屏 | Ready / 就绪 | Median / 中位 | P95 |
|---|---:|---:|---:|---:|
| Windows CPU |46.824→48.880|46.824→48.880|0.355→0.344|0.497→0.505|
| Intel UHD |76.660→88.340|76.660→88.340|6.916→6.919|7.176→7.171|
| Intel progressive |58.130→51.898|85.941→80.337|6.892→6.916|7.201→7.768|
| RTX 3060 Laptop |878.816→858.898|878.816→858.898|6.920→6.922|7.256→7.182|
| RTX progressive |49.082→62.612|503.126→514.243|6.922→6.939|7.184→7.212|
| Web CPU |188.8→180.3|188.8→180.3|2.5→2.7|3.3→5.0|
| WebGL2 Intel UHD |184.2→181.4|184.2→181.4|0.9→0.9|1.2→1.3|

Both builds passed the application thresholds. Desktop GPU resident bytes stayed at 4,792,624. Intel EGL peak rose from 8.154 to 27.269 ms. The first direct RTX run took 1714.558 ms. The progressive path exposes usable software content while GPU readiness still depends on the driver.

With the candidate, retaining the device across a 20 ms gap reduced second-window median from 74.767 to 34.505 ms on Intel and 285.540 to 38.082 ms on NVIDIA. Foreground opens with retention took 2.459 and 1.847 ms respectively. Both loaded five programs from memory. The baseline already supported retention, with second-window medians of 49.692 and 38.362 ms. Independent runs do not establish a causal improvement. Grid batch intervals for software, Intel and NVIDIA changed from 10.697/9.614/9.208 to 11.015/8.989/8.250 ms.

The separate effect gate failed. Intel and NVIDIA disk init took 102.089/354.543 ms against a 30 ms limit, cold first draw took 346.691/245.602 ms against 200 ms and synchronized steady medians reached 2.2304/0.7606 ms above the reference P90. WebGL2 submission met the 0.1 ms reference. Keep failures in the comparison.

Ruvue a252098 exercised modal ownership, rebuilds and shutdown. Eleven windows reused displays with three memory hits each. All 148 logged Intel frames had zero fallback or retries. Alternating host first-frame medians were 326.88→322.62 ms for Intel and 37.60→44.71 ms for software. Explorer with Ruvue a03e74e passed nine picker cases, 48 scrolls each for 10k and 100k and three exit cases per backend and revision. Intel 100k working set rose from 133.14 to 134.47 MiB. No discrete GPU or physical device loss was tested in those apps.

## Paired diagnostics

Run the original gates in both orders with isolated output directories. Any failed run yields a failing exit status. The reference is the original P7 results.json, and the two executables are the P11 and P12 effect_matrix builds with matching ANGLE DLLs. Adapter arguments are machine-specific LUIDs.

Across two runs per build, Intel and NVIDIA median worker times changed from 48.80→44.65 and 259.68→245.28 ms. Prepared foreground opens took 1.59→1.48 and 1.20→1.10 ms. Disk initialization took 43.92→44.21 and 251.50→246.39 ms. All four runs failed startup. Cold draw medians were 178.02→171.17 and 176.09→168.20 ms. Synchronized medians were 1.678→1.746 and 0.458→0.430 ms. Individual Intel samples still failed. These small samples cannot establish a stable speedup.

Local L3 passed 20 stages including 12 feature configurations. Workspace tests passed 551 with 50 ignored. Separate runs covered nine release tests, the 20k-frame soak and 43 ANGLE tests per adapter configuration including injected swap failures. Some tests choose the default device independently. The macOS rerun covered the base revision only.

```powershell
python tools/device_pairs.py $baseEffects $effects $p7 $intel $nvidia
```

## Isolating startup and frame latency

Run the following after building both Release executables. The diagnostic preserves the gpu_start exit code as a failure if any invocation fails. Each disk sample contains 40 synchronized frames after the 12 readbacks. P90 and P95 use nearest ranks. The summary gives the median of each per-run statistic. Keep individual results when judging a gate.

The blur shader maps the active scratch rectangle into texture coordinates once per fragment. It preserves tap order, drops transparent samples outside the active rectangle and clamps extended samples even when a larger pooled texture is reused. A cached premultiplied inset shadow composites directly over current content. The hardware test compares translucent backgrounds with a trimmed cache at three sizes.

For a known short gap, hold AngleRenderer::display_lease() across destruction of a Windows offscreen renderer and creation of the next one on the same thread and adapter. Release promptly and never pin a failed device. This pins no GL context. It cannot help a new process. The cold gate does not take a lease.

Four separate D3D11 probes with default flags measured median device creation alone at 33.54 ms on Intel and 232.05 ms on NVIDIA. The first NVIDIA sample took 1412.85 ms. These probes create and import an external device and do not measure internal ANGLE calls. No device flags or power policies were changed in production.

```powershell
python tools/d3d_start.py $angleDirectory $intel
python tools/d3d_start.py $angleDirectory $nvidia
python tools/device_pairs.py $baseEffects $effects $p7 $intel $nvidia --trace --pairs 4
```

Four alternating Release pairs against cb00ba0 on Windows x64. Each value is the median across four runs in ms. The steady columns measure synchronized completion. All eight invocations failed the initialization gate. Both adapters passed the steady gate in every candidate run. NVIDIA cold draw increased and exceeded 200 ms once. Its steady P90 also increased from 0.632 to 0.732 ms. The measured device initialization regression remains open.

| GPU | init | eglInitialize | cold draw | steady | steady P95 |
|---|---:|---:|---:|---:|---:|
| Intel UHD |46.51→45.45|41.84→40.98|207.31→189.41|1.757→1.624|1.999→1.748|
| RTX 3060 Laptop |257.17→262.88|250.93→256.34|176.76→195.11|0.476→0.440|0.844→0.819|

The separate original gate failed startup with Intel and NVIDIA init times of 46.177/252.170 ms and cold draws of 201.471/193.366 ms. Steady completion at 1.5895/0.4365 ms and WebGL2 submission at 0.1 ms passed. All 20 L3 stages passed, with 551 workspace tests passing and 51 ignored. Both adapter configurations passed 44 separately invoked tests each. Some tests select the default device.

## Device creation and first effect draw

Native GLES queues the effect program when the patch scan finds direct work.
Backdrop draws can proceed before the first effect needs the link result.
The effect viewport survives program changes until extent or orientation changes.
Full overwrites by non-discarding filters use replacement blending and retain
damage tracking. WebGL2 keeps its clear path.

On RTX 3060 Laptop, rotating three builds through 36 fresh processes with
separate caches gave the following medians in milliseconds. P90 is computed
within each steady run before taking the median. First draw includes GPU
completion and excludes initialization.

| Build | First draw | Steady P90 | Initialization plus first draw |
| --- | ---: | ---: | ---: |
| a6e2aed | 183.36 | 0.632 | 633.50 |
| 99a27c1 | 187.41 | 0.680 | 623.28 |
| Queued links | 179.92 | 0.441 | 623.51 |

Four separate paired rounds against 99a27c1 showed NVIDIA steady P90 falling
from 0.715 to 0.526 ms but first draw rising from 179.32 to 202.03 ms.
The two overruns took 299.91 and 224.95 ms, including link waits of 257.03
and 184.87 ms. Intel steady P90 fell from 1.753 to 1.645 ms. All eight
startup checks failed. The standalone gate also failed disk-cache startup
on Intel and NVIDIA (51.96 and 305.04 ms against 30 ms) and Intel first draw
(307.84 ms against 200 ms). Steady and browser checks passed.

The ANGLE probe verifies the adapter LUID after timing. Four initializations
after two seconds idle took 781–1438 ms with system-wide DxgKrnl D0 requests.
Immediate recreation took 243–250 ms without those requests. Direct D3D11
creation showed similar ranges of 767–1545 and 235–247 ms. This association
does not identify each request's adapter or establish physical power state.
Keep actual idle samples and fresh process samples separate.

```powershell
python tools/gpu_power.py $angleDirectory $nvidia --angle --pairs 4 --idle 2
python tools/gpu_compare.py $original $previous $candidate --adapters $nvidia --cycles 4
```

## Window handoff and filter linking

When a new child requests the adapter of an active sibling, the event thread
takes a display lease before creating the child window. The sibling can close
before the child draws. The lease bridges that gap and is released after the
open attempt. Contexts and surfaces remain private. Reset and memory pressure
can discard this pin. Idle retention deadlines still apply to closed windows.

With progressive startup and prewarming enabled, a cold window can present
software once even if another adapter prevents a background reservation.
A pending worker signals completion. Otherwise the first software present
requests one follow-up draw. A matching live or retained display goes straight
to hardware. A change of adapter invalidates that fast path. Explicit delay,
reset and hardware-only textures keep their own startup policies.

Small two-dimensional filters and separable passes share one shader tap loop.
A row-major walk retains summation order, transparent edges skip invalid taps
and clamped edges use the active extent. This reduces the number of loops and
texture fetch sites the linker must lower. Check both link latency and steady
GPU completion, since these costs can move independently.

In ten alternating cold launches per build and adapter against 10a699c,
the median remaining link wait fell from 152.10 to 134.65 ms on NVIDIA
and from 155.55 to 135.61 ms on Intel. First draw P90 fell from 413.36
to 184.11 ms and from 322.50 to 166.32 ms respectively. Each adapter still
exceeded 200 ms once, both in the fifth candidate round. Concurrent builds
limit attribution. Median steady P90 changed from 0.529 to 0.495 ms on
NVIDIA and from 1.656 to 1.737 ms on Intel.

Across three real-window trials per mode, the candidate's first visible
frame with direct versus progressive startup took 406.68 versus 51.64 ms
on NVIDIA and 252.72 versus 71.99 ms on Intel. Releasing versus keeping the
display gave second hardware frames at 277.61 versus 39.31 ms and 277.18
versus 123.02 ms. These within-build comparisons measure policy choices.
They do not establish an improvement over the previous progressive path.
The standalone gate still failed both cached startup limits and Intel first
draw and steady time. WebGL2 submission was 0.1 ms on the final run and
0.3 ms on the earlier failed run. Keep all results.

A separate two-pair ABBA run confirmed the direction of steady P90 on Intel (1.675 to 1.693 ms) and NVIDIA (0.482 to 0.448 ms). All four invocations failed startup. Candidate median disk initialization took 47.02 and 259.70 ms, including 42.65 and 253.22 ms inside eglInitialize.

## Starting before scene construction

On Windows with GLES, an application that knows its adapter up front can
start one worker while constructing the first scene. The second
argument to the worker constructor selects whether to link effects as well.
Pass the same adapter to the scene. Do not open a second renderer during
preparation. Dropping the ticket disconnects the handoff but does not abort
a driver call. Without a ticket, the ordinary host starts preparation after
the application has supplied its scene.

```rust,ignore
let ticket = ruvis::desktop::AngleStartup::begin(adapter, false);
let mut scene = build_scene();
scene.set_angle_adapter(adapter);
scene.prefer_angle(true);
ticket.run_interactive("Editor", scene, activate, presented)?;
```

Measure with `python tools/application_performance.py settings.exe $intel $nvidia --early --runtime --targets --rounds 4`.
The clock starts before preparation and scene construction. The early path
waits for a hardware presentation. Progressive startup separately measures
the first visible software frame and hardware readiness.

The filter program keeps the small square kernel in a single row-major loop.
Long separable passes have their own loop with an incremental texture address,
so they carry no square-kernel cursor or per-tap kernel dispatch. Both paths
retain the same weights, tap order, active bounds and byte quantization.

Against 5c060e0 in ten alternating runs per build and adapter, Intel median
steady P90 dropped from 1.805 to 1.659 ms and NVIDIA rose from 0.426 to
0.473 ms. First draw medians rose from 156.89 to 164.21 ms and 159.00
to 162.63 ms. All 40 first draws stayed under 200 ms. Cached initialization
still failed the 30 ms limit at 46.35 and 249.76 ms. A separate Intel sweep
found mixed small-kernel performance and faster long passes. At sigma 12,
both shader versions differed from software by 572 and 592 pixels on two
frames of a 320 by 224 isolated blur. This strict check remains open.

Four Settings rounds gave normal versus early first presentation medians
of 78.74 versus 77.13 ms on Intel and 575.59 versus 666.03 ms on NVIDIA.
Six alternating pairs after three seconds idle gave 92.01 versus 94.93 ms
and 833.64 versus 830.90 ms respectively. Scene setup took around 1 ms.
There is no demonstrated consistent speedup for this small scene. Keep
early preparation opt-in and use progressive startup for early interaction.
