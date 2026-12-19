# Gallery and measurements

[简体中文](showcase.zh-CN.md) · [Project home](../README.md) · [Profiling](profiling.md)

Run from the repository root with Python 3.10 or later and a native stable Rust toolchain. The [script](../tools/showcase.py) uses only the Python standard library. It prints the output directory under Cargo's target directory. It leaves the checked-in images untouched.

```sh
python tools/showcase.py
```

[Settings](../crates/ruvis/examples/settings.rs) renders its initial Appearance page with `--snapshot`. The [gallery](../crates/ruvis/examples/gallery.rs) renders the other five frames. All use the software renderer at 880 × 566. System fonts can change glyphs and wrapping.

| Image | Example entry point | Rendering path |
| --- | --- | --- |
| [Settings](../assets/showcase/settings.png) | `settings` | Scene layout, text, SVG and controls |
| [Grid](../assets/showcase/grid.png) | `ledger` | Scene virtual grid with generated values and a selected range |
| [Canvas](../assets/showcase/canvas.png) | `waves` | Canvas2D strokes with two gradient brushes |
| [Drawing](../assets/showcase/drawing.png) | `stack` | GroupDrawing export over a Canvas2D grid with text annotations |
| [Document](../assets/showcase/document.png) | `document` | Document fragments and an inline object painted on Canvas2D |
| [Ink](../assets/showcase/pen.png) | `studio` | Vector union, intersection and difference with synthetic pen samples |

For interactive navigation and selection, run the desktop examples separately.

```sh
cargo run --locked -p ruvis --features desktop --example grid
cargo run --locked -p ruvis --features desktop --example drawing
```

## Measurements

The reference configuration used Ruvis [497f1b5](https://github.com/zz-ai-creator/Ruvis/tree/497f1b5), Windows x64, Intel Core i7-11800H, Rust 1.100.1, release profile, software rendering. Timings depend on the machine, system load and fonts. The gallery and the benchmarks exercise different scenes.

```sh
python tools/showcase.py --measure
```

The script launches each workload five times and writes [per-run timings](benchmarks/software.csv) in microseconds. It reports the median of the five P50 values and independently the median of the five P95 values. Timed frames include updates and offscreen rendering. File encoding, display synchronization and window presentation are outside the interval.

| CSV workload | Work per sample | P50 ms | P95 ms |
| --- | --- | ---: | ---: |
| first | Build and paint an 800 × 600 scene once per process | 12.9663 | — |
| scroll | Scroll the 100-row baseline | 0.1876 | 0.2454 |
| edit | Append a character and repaint | 1.0180 | 1.7817 |
| batch100 | Change 100 labels | 0.5434 | 0.6380 |
| history | Scroll 32 px through 100,000 events with seven slots | 0.3151 | 0.3618 |
| 1920-0 | Scroll both axes of a 1,000,000 × 100 grid | 3.2230 | 5.3670 |
| 1920-1 | Rotate 100,000 samples and plot one maximum per bucket | 6.7270 | 9.0470 |
| 1920-2 | Move one marker among 10,000 graphics, hit-test and update camera | 0.0830 | 10.6620 |
| 1920-3 | Canvas2D recorded commands on the software backend | 0.0780 | 0.0940 |
| 1920-4 | Change 16 of 512 panels with shadows | 1.0260 | 1.6350 |
| 1920-5 | Bitmap canvas, 1920 × 1080 | 3.4550 | 5.3710 |
| 3840-5 | Bitmap canvas, 3840 × 2160 | 14.4420 | 18.6500 |

[Baseline](../crates/ruvis/examples/baseline.rs) uses the [offscreen protocol](profiling.md). [Settings scroll](../crates/ruvis/examples/settings/measure.rs) discards 20 frames and measures 300. [Paint stress](../crates/ruvis/examples/paint_stress.rs) discards four frames and measures 60 per case. The camera pans every eight frames and zooms every sixteen, so the median misses the more expensive view changes. Both canvas paths fill one translucent 128 × 64 rectangle per update and reset every 32 frames. The 4K case measures a small edit on a large surface.

### Desktop Settings

On an interactive Windows desktop, run the following command. It opens and closes windows automatically.

```powershell
pwsh -File tools/measure.ps1 -Runs 5 -IdleMs 2500
```

The [Windows harness](../tools/measure.ps1) alternates an empty window and Settings. [Settings samples](benchmarks/settings.csv) include only the populated windows at 1100 × 708 physical pixels. The median from entry into `main` to the first presented callback was **71.68 ms** (67.15–122.49 ms). This excludes process loading. After a 300 ms settling period and 2.5 seconds idle, the median working set was **26.8 MiB** and median private bytes **11.9 MiB**. These are process measurements, not peak usage or per-widget allocations.
