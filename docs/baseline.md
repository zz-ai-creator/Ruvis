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
