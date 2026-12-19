# Virtual grids

[Documentation](README.md) · [简体中文](grid.zh-CN.md)

The host owns data. A scene owns the viewport, its scroll offset, visible row and cell slots, and selection. Addresses are zero-based [row, column]. A slot handle is temporary. Keep application state keyed by address.

## Architecture and implementation order

| Layer | Contract | Verification |
| --- | --- | --- |
| Geometry | Two sparse Fenwick indexes store deviations from default sizes. Compute offsets in f64 before converting viewport coordinates to f32. | Compare prefix sums and inverse lookups with a dense reference. |
| Viewport | Resolve frozen prefixes and scrolling suffixes independently. Recycle departing rows and columns. | Jump between the first and millionth row. Check pool size and shared handles. |
| Updates | Invalidate visible cells in a batch. Fetch offscreen values on entry. | Count provider calls and check damage, layout and idle work. |
| Semantics | Expose the visible row hierarchy with full counts, absolute indices, spans, headers and selection. | Inspect the desktop AccessKit tree after scrolling. |
| Spans | Coalesce visible members under a single logical anchor, even when the anchor has scrolled out. | Exercise both viewport edges and frozen seams. |
| Interaction | Map screen positions through the viewport transform. Drag for selection or resize an edge. | Check reverse selection, cancellation and changed offsets. |
| Painting | Reuse solid panels, text caches and batched GPU glyphs. Draw separators through shared gaps. | Compare the same viewport and data on software and hardware. |
| Measurement | Replay identical scrolling and cell replacements at fixed scale. | Record renderer, frame timing, sample counts and fallback status. |

## Using the grid

Enable `ui` and check `("virtual-grid", 1)`. Give an empty child of the scene an explicit viewport size, without padding or borders. Use an outer panel for decorations. The [example](../crates/ruvis/examples/grid.rs) supports mouse wheel, frozen headers, drag selection, dragging either trailing edge, arrow keys and Shift+Arrow. Keyboard handlers installed by the host run first.

```rust
use ruvis::ui::{Scene, VirtualGrid, Visual, taffy::prelude::*};

let mut scene = Scene::new(960, 640, 1.).unwrap();
let viewport = scene.append(scene.root(), Style {
    size: Size { width: percent(1.), height: percent(1.) },
    ..Default::default()
}, Visual::Empty).unwrap();
let mut grid = VirtualGrid::new(1_000_000, 100, 32., 120.).unwrap();
grid.frozen = [1, 1];
grid.headers = [1, 1];
grid.axes[1].resize(0, 144.).unwrap();
scene.virtual_grid(viewport, "Records", grid, |[r,c]| format!("{r},{c}")).unwrap();
scene.render().unwrap();
scene.reveal_grid_cell(viewport, [999_999, 99]).unwrap();
scene.render().unwrap();
assert!(scene.grid_cell(viewport, [999_999, 99]).is_some());
```

- `GridRange` uses inclusive starts and exclusive ends. Axis 0 is rows, axis 1 columns. Scroll arguments remain x then y. `grid_hit` takes physical coordinates. `grid_cell` and `grid_cells` describe the latest layout. Render after structural changes.
- Set `merges` before mounting. A sparse row interval tree and per-node sorted column maps resolve covered addresses to anchors. Overlapping, empty and out-of-range rectangles are rejected. The visible portion keeps the original text origin. When the anchor is offscreen, the text can be clipped away. Selecting any part highlights the whole merged cell.
- `resize_grid_track` and `freeze_grid` keep the current pixel offset subject to clamping. A frozen prefix that fills the viewport disables scrolling on its axis. `select_grid` changes only selection paint and semantics. `grid_selection` returns the logical range even if part is offscreen.
- After updating the backing data, call `update_grid` with a slice of regions. It validates the batch before reading the provider, checks only mounted cells and fetches each intersecting anchor once. No layout pass is needed for a text-only change. A provider runs synchronously on the scene thread. Keep expensive I/O outside it.
- The grid manages its children. Refresh by address and remove the viewport to release its pool. Static tables may use `Role::Table`, `Role::Row`, `Role::Cell`, `Role::ColumnHeader` and `Role::RowHeader` separately. A virtual grid exposes only mounted rows and cells to AccessKit. Its grid is the keyboard focus target. Applications with exhaustive role matches must cover the new roles.

## Limits and cost

Up to one billion tracks per axis, 1 to 1,000,000 logical pixels each. A viewport accepts at most 16,384 visible row-column pairs before coalescing spans. Exceeding this returns `Error::Surface`. Fixed track lookup is constant time. Sparse size overrides and prefix queries take logarithmic time. Additional storage scales with overrides, merged regions and mounted cells. The text provider supplies one label per cell. Changing the grid dimensions or merge definitions requires remounting. Sorting, filtering and editing belong to the host.

Each cell uses a solid background and a clipped label. Shared gaps reveal the viewport color, avoiding a stroke object per edge. Short labels (up to 256 UTF-8 bytes) retain their shaped buffer while bound at the same scale. GPU rendering also reuses the glyph atlas. No full-grid bitmap is allocated.

## Reproducible desktop measurement

```sh
cargo run --locked --features desktop --example grid
cargo build --locked --release --features gles --example grid
```

Deploy [ANGLE](platforms.md) beside the executable. Use `--snapshot=target/grid.png` for a scrolled selection or add `--angle --luid=<decimal>` for hardware readback. On Windows, pass current DXGI LUIDs and distinct renderer substrings to [the runner](../tools/grid_benchmark.py). Supply a new output directory.

```sh
python tools/grid_benchmark.py target/release/examples/grid.exe target/grid-results --adapter <integrated-id> <integrated-name> --adapter <discrete-id> <discrete-name>
```

The runner rotates launch order and rejects fallback, unexpected renderer names, viewport changes and incomplete sequences. At 1920 × 1080 and scale 1 it uses 1,000,000 × 100 tracks, 32 × 120 logical pixels, one frozen row and column. Timed phases are 120 diagonal scrolls (8 px right and 32 px down), 60 single updates and 100 updates of the 495 visible body cells. Initial frames and phase warmups are excluded. No screenshots are read during timing.

Raw samples and `summary.json` report callback intervals, render-through-present time, layout and paint time. Throughput is 1,000 divided by the mean interval in milliseconds. This measures application submissions including event-loop pacing, not physical scanout or isolated GPU execution.
