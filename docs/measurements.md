# Standalone Release measurements

[Documentation](README.md)

[简体中文](measurements.zh-CN.md) · [Integration contract](integration.md) · [Windows runner](../tools/measure.ps1)

Run from the workspace root on an interactive Windows desktop with PowerShell.

```powershell
./tools/measure.ps1 -Runs 5
./tools/measure.ps1 -Runs 1 -IdleMs 15000
```

The runner builds the locked Release settings example, opens one window at a time and closes each automatically. Leave the windows unobstructed and avoid input. Each run starts a new process for the empty host, settings and offscreen scrolling. The Rust workloads can also be run with `cargo run --locked --release --features desktop --example settings -- --measure`, substituting `--empty` or `--scroll`. CPU and memory sampling use the Windows runner.

## Windows x86-64 sample

Five runs, 880 × 566 logical pixels, 1100 × 708 physical pixels after scaling. Software presentation. Results are medians across runs. Each startup interval starts at Rust main entry and ends at the first successful presentation callback. It includes scene construction and excludes process creation and display scanout. File and font caches were not flushed.

| Metric | Empty host | Settings |
|---|---:|---:|
| First presentation | 47.83 ms | 112.84 ms |
| First presentation range | 41.50–57.75 ms | 87.77–119.49 ms |
| Working set | 19.59 MiB | 24.17 MiB |
| Private bytes | 9.86 MiB | 12.63 MiB |
| Idle CPU, one logical core | 0% | 0.625% |
| Extra idle presentations per run | 0 | 0 |

Memory is sampled at the end of a 2.5 s idle interval starting 300 ms after readiness. Working set includes resident shared pages. Private bytes measure private committed memory. The settings example adds about 4.58 MiB of working set and 2.77 MiB of private bytes over the same host without controls, artwork or text. Both paths use one executable of about 5.01 MiB. No framework adapter or script engine is loaded. These differences include example content and font initialization.

CPU is the change in process CPU time divided by elapsed time, with 100% equal to one logical core. Short samples ranged from 0–3.75% for the empty host and 0–6.874% for settings. A separate 15 s sample measured 0% and 2.604% respectively, with no extra presentations. Another settings probe returned identical cumulative CPU time at ten successive one-second observations. The cause of the variation is unresolved. Do not infer zero CPU from a quiet surface.

| Workload | Median | P95 | P99 |
|---|---:|---:|---:|
| Desktop compact-mode redraw | 1.167 ms | 1.779 ms | 1.982 ms |
| Synthetic activation enqueue to present | 1.236 ms | 1.829 ms | 2.044 ms |
| Offscreen history scroll | 3.960 ms | 4.410 ms | 4.578 ms |

Each column is the median of five per-run nearest-rank statistics. The desktop fixture sends one `Input::Click` at a time through the event loop, toggles compact layout and queues the next activation after presentation. It discards 20 warmups and measures 200 updates per run. Draw time covers resize checks, layout, rasterization, compositing, buffer copying and software present. Queue latency also includes routing and the application callback. The two intervals overlap. Neither includes hardware input, OS device dispatch, compositor scanout or monitor latency.

The scrolling fixture uses 100,000 generated records and seven reusable slots in an 880 × 566 offscreen scene at scale 1. Each step moves 32 logical pixels and renders. It discards 20 warmups and measures 300 steps per run. The largest per-run scroll P99 was 10.57 ms. This workload excludes native presentation. It does not establish a sustained display frame rate.

Only Windows was measured. Other platforms, GPU rendering, real input-to-photon latency, power use and the cost of framework integration require separate measurements.
