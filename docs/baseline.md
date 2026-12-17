# Software rendering baseline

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
